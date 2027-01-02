//! 标准库 `list` 模块，提供不可变列表的高阶变换、聚合、切片、排序与查询操作。

use std::{cmp::Ordering, collections::btree_map::Entry, ops::Range, slice, sync::Arc};

use super::{clamp_slice_index, collect_char_list, collect_key_list, expect_callable, expect_non_negative, expect_slice_index};
use crate::{
    Arity, Value,
    library::{BuiltinFunction, builtin},
    runtime::{Budget, Fault, RuntimeResult, ValueIterator},
    syntax::Binary,
    value::{Data, ValueMap},
    vm::Context,
};

pub(super) static FROM_FN: BuiltinFunction = builtin("list.from", Arity::Exact(1), from_fn);
pub(super) static JOIN_FN: BuiltinFunction = builtin("list.join", Arity::Exact(2), join_fn);
pub(super) static MAP_FN: BuiltinFunction = builtin("list.map", Arity::Exact(2), map_fn);
pub(super) static FILTER_FN: BuiltinFunction = builtin("list.filter", Arity::Exact(2), filter_fn);
pub(super) static REDUCE_FN: BuiltinFunction = builtin("list.reduce", Arity::Exact(3), reduce_fn);
pub(super) static GROUP_BY_FN: BuiltinFunction = builtin("list.group_by", Arity::Exact(2), group_by_fn);
pub(super) static SUM_FN: BuiltinFunction = builtin("list.sum", Arity::Exact(1), sum_fn);
pub(super) static FLAT_MAP_FN: BuiltinFunction = builtin("list.flat_map", Arity::Exact(2), flat_map_fn);
pub(super) static FIND_FN: BuiltinFunction = builtin("list.find", Arity::Exact(2), find_fn);
pub(super) static ANY_FN: BuiltinFunction = builtin("list.any", Arity::Exact(2), any_fn);
pub(super) static ALL_FN: BuiltinFunction = builtin("list.all", Arity::Exact(2), all_fn);
pub(super) static PUSH_FN: BuiltinFunction = builtin("list.push", Arity::Exact(2), push_fn);
pub(super) static SLICE_FN: BuiltinFunction = builtin("list.slice", Arity::Range(2, 3), slice_fn);
pub(super) static TAKE_FN: BuiltinFunction = builtin("list.take", Arity::Exact(2), take_fn);
pub(super) static DROP_FN: BuiltinFunction = builtin("list.drop", Arity::Exact(2), drop_fn);
pub(super) static REVERSE_FN: BuiltinFunction = builtin("list.reverse", Arity::Exact(1), reverse_fn);
pub(super) static FLATTEN_FN: BuiltinFunction = builtin("list.flatten", Arity::Exact(1), flatten_fn);
pub(super) static SORT_FN: BuiltinFunction = builtin("list.sort", Arity::Exact(1), sort_fn);
pub(super) static SORT_BY_FN: BuiltinFunction = builtin("list.sort_by", Arity::Exact(2), sort_by_fn);
pub(super) static INDEX_FN: BuiltinFunction = builtin("list.index", Arity::Exact(2), index_fn);
pub(super) static ENUMERATE_FN: BuiltinFunction = builtin("list.enumerate", Arity::Exact(1), enumerate_fn);
pub(super) static APPLY_FN: BuiltinFunction = builtin("list.apply", Arity::Exact(2), apply_fn);

pub(super) static FUNCTION_LIST: &[&BuiltinFunction] = &[
    &FROM_FN,
    &JOIN_FN,
    &MAP_FN,
    &FILTER_FN,
    &REDUCE_FN,
    &GROUP_BY_FN,
    &SUM_FN,
    &FLAT_MAP_FN,
    &FIND_FN,
    &ANY_FN,
    &ALL_FN,
    &PUSH_FN,
    &SLICE_FN,
    &TAKE_FN,
    &DROP_FN,
    &REVERSE_FN,
    &FLATTEN_FN,
    &SORT_FN,
    &SORT_BY_FN,
    &INDEX_FN,
    &ENUMERATE_FN,
    &APPLY_FN,
];

fn expect_list<'a>(value: &'a Value, name: &str) -> RuntimeResult<&'a [Value]> {
    value
        .as_list()
        .ok_or_else(|| Fault::runtime(format!("{name} expects a list as first argument")))
}

fn expect_list_callback<'a>(argument_list: &'a [Value], name: &str) -> RuntimeResult<(&'a [Value], &'a Value)> {
    let item_list = expect_list(&argument_list[0], name)?;
    let callback = expect_callable(&argument_list[1], name)?;
    Ok((item_list, callback))
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum SortKind {
    Number,
    String,
}

fn classify_sort_key(key_list: &[Value], name: &str) -> RuntimeResult<Option<SortKind>> {
    let Some(first) = key_list.first() else {
        return Ok(None);
    };
    let kind = match first.data {
        Data::Int(_) | Data::Float(_) => SortKind::Number,
        Data::String(_) => SortKind::String,
        _ => {
            return Err(Fault::runtime(format!(
                "{name} expects numbers or strings, got {}",
                first.type_name()
            )));
        }
    };
    for key in &key_list[1..] {
        let is_compatible = match kind {
            SortKind::Number => matches!(key.data, Data::Int(_) | Data::Float(_)),
            SortKind::String => matches!(key.data, Data::String(_)),
        };
        if !is_compatible {
            return Err(Fault::runtime(format!(
                "{name} cannot compare {} and {}",
                first.type_name(),
                key.type_name()
            )));
        }
    }
    Ok(Some(kind))
}

fn charge_sort_budget(context: &mut Context<'_, '_>, key_list: &[Value], kind: SortKind) -> RuntimeResult<()> {
    let count = key_list.len();
    let bit_length = (usize::BITS - count.leading_zeros()) as usize;
    let base = count.saturating_mul(bit_length);
    let extra = match kind {
        SortKind::Number => 0,
        SortKind::String => key_list
            .iter()
            .map(|key| key.as_str().unwrap().len())
            .fold(0usize, usize::saturating_add)
            .div_ceil(32)
            .saturating_mul(bit_length.max(1)),
    };
    context.budget().charge(base.saturating_add(extra))
}

fn compare_sort_key(left: &Value, right: &Value, kind: SortKind) -> Ordering {
    match kind {
        SortKind::Number => left.compare_number(right).expect("validated finite numbers"),
        SortKind::String => left.as_str().unwrap().cmp(right.as_str().unwrap()),
    }
}

fn from_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let source = &argument_list[0];
    match &source.data {
        Data::List(_) => Ok(source.clone()),
        Data::Range(range) => {
            let max_len = context.budget().limit.max_collection_len;
            let len = range.len();
            if len > max_len as u128 {
                return Err(Fault::limit("collection length limit exceeded"));
            }
            let count = len as usize;
            context.budget().check_item(count)?;
            let mut iter = ValueIterator::new(source.clone(), false, context.budget())?;
            let mut output = Vec::new();
            output
                .try_reserve_exact(count)
                .map_err(|_| Fault::limit("collection length limit exceeded"))?;
            while let Some(item) = iter.next() {
                output.push(item);
            }
            Ok(output.into())
        }
        Data::String(text) => {
            context.budget().check_byte(text.len())?;
            collect_char_list(context.budget(), text)
        }
        Data::Map(map) => collect_key_list(context.budget(), map),
        _ => Err(Fault::runtime(
            "list.from expects a list, range, string or map",
        )),
    }
}

fn join_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], context.name)?;
    let separator = argument_list[1]
        .as_str()
        .ok_or_else(|| Fault::runtime("list.join expects a string separator"))?;
    if item_list.is_empty() {
        return Ok("".into());
    }
    context.budget().charge(item_list.len())?;
    let byte_limit = context.budget().limit.max_string_byte;
    let mut total_byte_count = 0usize;
    for (index, item) in item_list.iter().enumerate() {
        let part = item
            .as_str()
            .ok_or_else(|| Fault::runtime("list.join expects all list items to be strings"))?;
        if index > 0 {
            total_byte_count = total_byte_count
                .checked_add(separator.len())
                .ok_or_else(|| Fault::limit("string byte limit exceeded"))?;
        }
        total_byte_count = total_byte_count
            .checked_add(part.len())
            .ok_or_else(|| Fault::limit("string byte limit exceeded"))?;
        if total_byte_count > byte_limit {
            return Err(Fault::limit("string byte limit exceeded"));
        }
    }
    context.budget().check_byte(total_byte_count)?;

    let mut output = String::with_capacity(total_byte_count);
    for (index, item) in item_list.iter().enumerate() {
        if index > 0 {
            output.push_str(separator);
        }
        output.push_str(item.as_str().unwrap());
    }
    Ok(output.into())
}

// map 和 sort_by 都按输入顺序对每个元素调用一次回调。排序键的类型检查在所有回调结束后执行。
fn map_item(context: &mut Context<'_, '_>, item_list: &[Value], callback: &Value) -> RuntimeResult<Vec<Value>> {
    context.budget().check_item(item_list.len())?;
    let mut output = Vec::with_capacity(item_list.len());
    for item in item_list {
        output.push(context.call(callback, slice::from_ref(item))?);
    }
    Ok(output)
}

fn map_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let (item_list, callback) = expect_list_callback(argument_list, context.name)?;
    Ok(map_item(context, item_list, callback)?.into())
}

fn filter_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let (item_list, predicate) = expect_list_callback(argument_list, context.name)?;
    context.budget().charge(item_list.len())?;
    let mut output = Vec::new();
    for item in item_list {
        if context.call(predicate, slice::from_ref(item))?.truthy() {
            output.push(item.clone());
        }
    }
    context.budget().check_item(output.len())?;
    Ok(output.into())
}

fn reduce_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], context.name)?;
    let callback = expect_callable(&argument_list[2], context.name)?;
    context.budget().charge(item_list.len())?;
    let mut accumulator = argument_list[1].clone();
    for item in item_list {
        accumulator = context.call(callback, &[accumulator, item.clone()])?;
    }
    Ok(accumulator)
}

fn group_by_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let (item_list, key_function) = expect_list_callback(argument_list, context.name)?;
    context.budget().check_item(item_list.len())?;
    let mut group_list: Vec<(Arc<str>, Vec<Value>)> = Vec::new();
    let mut remaining = item_list.iter();
    while let Some(item) = remaining.next() {
        let key = group_key(context, key_function, item)?;
        // 单调输入只需和上一个分组比较，可按字典序直接收集结果。
        context.budget().charge(key.len().div_ceil(32).max(1))?;
        if let Some((previous, group)) = group_list.last_mut() {
            match key.cmp(previous) {
                Ordering::Equal => {
                    group.push(item.clone());
                    continue;
                }
                Ordering::Less => {
                    context.budget().charge(group_list.len())?;
                    let mut tree = group_list.into_iter().map(|(key, item_list)| (key, item_list.into())).collect();
                    insert_group_item(context.budget(), &mut tree, key, item)?;
                    for item in remaining {
                        let key = group_key(context, key_function, item)?;
                        insert_group_item(context.budget(), &mut tree, key, item)?;
                    }
                    return Ok(Value::from_map(tree));
                }
                Ordering::Greater => {}
            }
        }
        context.budget().charge(1)?;
        group_list.push((key, vec![item.clone()]));
    }
    Ok(Value::map(
        group_list.into_iter().map(|(key, item_list)| (key, item_list.into())),
    ))
}

fn group_key(context: &mut Context<'_, '_>, key_function: &Value, item: &Value) -> RuntimeResult<Arc<str>> {
    let key = context.call(key_function, slice::from_ref(item))?;
    match key.data {
        Data::String(key) => Ok(key),
        _ => Err(Fault::runtime(
            "list.group_by callback must return a string",
        )),
    }
}

fn insert_group_item(budget: &mut Budget<'_>, group_map: &mut ValueMap, key: Arc<str>, item: &Value) -> RuntimeResult<()> {
    // 每个比较单位覆盖最多 32 个键字节，也包含短键的比较成本。
    let level_count = (usize::BITS - group_map.len().leading_zeros()).max(1) as usize;
    budget.charge(level_count.saturating_mul(key.len().div_ceil(32).max(1)))?;
    match group_map.entry(key) {
        Entry::Occupied(mut entry) => {
            let Data::List(group) = &mut entry.get_mut().data else {
                unreachable!("groups contain only lists");
            };
            Arc::get_mut(group).expect("groups are owned until returned").push(item.clone());
        }
        Entry::Vacant(entry) => {
            budget.charge(1)?;
            entry.insert(Value::from(vec![item.clone()]));
        }
    }
    Ok(())
}

fn sum_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], context.name)?;
    let budget = context.budget();
    budget.charge(item_list.len())?;
    let mut total = 0.into();
    for item in item_list {
        if !matches!(item.data, Data::Int(_) | Data::Float(_)) {
            return Err(Fault::runtime(
                "list.sum expects all list items to be numbers",
            ));
        }
        total = budget.binary(Binary::Add, total, item.clone())?;
    }
    Ok(total)
}

// flat_map 逐批扣费，flatten 在分配结果前一次扣费。两者使用相同的长度上限。
fn check_list_growth(current: usize, extra: usize, limit: usize) -> RuntimeResult<usize> {
    current
        .checked_add(extra)
        .filter(|&len| len <= limit)
        .ok_or_else(|| Fault::limit("collection length limit exceeded"))
}

fn flat_map_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let (item_list, callback) = expect_list_callback(argument_list, context.name)?;
    context.budget().charge(item_list.len())?;
    let max_len = context.budget().limit.max_collection_len;
    let mut output = Vec::new();
    for item in item_list {
        let callback_result = context.call(callback, slice::from_ref(item))?;
        let part = callback_result
            .as_list()
            .ok_or_else(|| Fault::runtime("list.flat_map callback must return a list"))?;
        check_list_growth(output.len(), part.len(), max_len)?;
        context.budget().charge(part.len())?;
        output.extend_from_slice(part);
    }
    Ok(output.into())
}

// 每次回调前只扣当前项的步数。Some(&Value::NULL) 表示命中了 null，仍须立即短路。
fn find_item<'a>(context: &mut Context<'_, '_>, argument_list: &'a [Value], target: bool) -> RuntimeResult<Option<&'a Value>> {
    let (item_list, predicate) = expect_list_callback(argument_list, context.name)?;
    for item in item_list {
        context.budget().charge(1)?;
        if context.call(predicate, slice::from_ref(item))?.truthy() == target {
            return Ok(Some(item));
        }
    }
    Ok(None)
}

fn find_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    Ok(find_item(context, argument_list, true)?.cloned().unwrap_or(Value::NULL))
}

fn any_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    Ok(find_item(context, argument_list, true)?.is_some().into())
}

fn all_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    Ok(find_item(context, argument_list, false)?.is_none().into())
}

fn push_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    push_into_list(
        context.budget(),
        argument_list[0].clone(),
        &argument_list[1..],
    )
}

pub(super) fn push_into_list(budget: &mut Budget<'_>, mut input: Value, rest: &[Value]) -> RuntimeResult<Value> {
    let Data::List(item_list) = &mut input.data else {
        return Err(Fault::runtime("list.push expects a list as first argument"));
    };
    let len = item_list
        .len()
        .checked_add(1)
        .ok_or_else(|| Fault::limit("collection length limit exceeded"))?;
    budget.check_item(len)?;
    if let Some(item_list) = Arc::get_mut(item_list) {
        item_list.push(rest[0].clone());
        return Ok(input);
    }
    let mut output = Vec::with_capacity(len);
    output.extend_from_slice(item_list);
    output.push(rest[0].clone());
    Ok(output.into())
}

fn list_range(context: &mut Context<'_, '_>, source: &Value, item_list: &[Value], range: Range<usize>) -> RuntimeResult<Value> {
    let slice = &item_list[range];
    context.budget().check_item(slice.len())?;
    if slice.len() == item_list.len() {
        return Ok(source.clone());
    }
    Ok(slice.to_vec().into())
}

fn slice_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], context.name)?;
    let (start, end) = expect_slice_index(argument_list, context.name)?;
    let len = item_list.len();
    let start = clamp_slice_index(start, len);
    let end = end.map_or(len, |index| clamp_slice_index(index, len));
    list_range(context, &argument_list[0], item_list, start.min(end)..end)
}

fn split_index(value: &Value, name: &str, len: usize) -> RuntimeResult<usize> {
    let count = expect_non_negative(value, name, "count")?;
    Ok(clamp_slice_index(count, len))
}

fn take_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], context.name)?;
    let end = split_index(&argument_list[1], context.name, item_list.len())?;
    list_range(context, &argument_list[0], item_list, 0..end)
}

fn drop_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], context.name)?;
    let len = item_list.len();
    let start = split_index(&argument_list[1], context.name, len)?;
    list_range(context, &argument_list[0], item_list, start..len)
}

fn reverse_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], context.name)?;
    context.budget().check_item(item_list.len())?;
    let output: Vec<Value> = item_list.iter().rev().cloned().collect();
    Ok(output.into())
}

fn flatten_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], context.name)?;
    context.budget().charge(item_list.len())?;
    let max_len = context.budget().limit.max_collection_len;
    let mut total = 0usize;
    for item in item_list {
        let part = item
            .as_list()
            .ok_or_else(|| Fault::runtime("list.flatten expects all list items to be lists"))?;
        total = check_list_growth(total, part.len(), max_len)?;
    }
    context.budget().check_item(total)?;
    let mut output = Vec::with_capacity(total);
    for item in item_list {
        output.extend_from_slice(item.as_list().unwrap());
    }
    Ok(output.into())
}

fn sort_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], context.name)?;
    context.budget().check_item(item_list.len())?;
    let Some(kind) = classify_sort_key(item_list, context.name)? else {
        return Ok(argument_list[0].clone());
    };
    charge_sort_budget(context, item_list, kind)?;
    let mut output = item_list.to_vec();
    output.sort_by(|left, right| compare_sort_key(left, right, kind));
    Ok(output.into())
}

fn sort_by_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let (item_list, key_function) = expect_list_callback(argument_list, context.name)?;
    let key_list = map_item(context, item_list, key_function)?;
    let Some(kind) = classify_sort_key(&key_list, context.name)? else {
        return Ok(Vec::<Value>::new().into());
    };
    charge_sort_budget(context, &key_list, kind)?;
    let output = match u32::try_from(item_list.len()) {
        Ok(len) => sort_by_index(item_list, key_list, kind, 0..len, |index| index as usize),
        Err(_) => sort_by_index(item_list, key_list, kind, 0..item_list.len(), |index| index),
    };
    Ok(output)
}

fn sort_by_index<I: Copy>(
    item_list: &[Value],
    key_list: Vec<Value>,
    kind: SortKind,
    range: impl Iterator<Item = I>,
    position: impl Fn(I) -> usize,
) -> Value {
    let mut index_list: Vec<_> = range.collect();
    let key_at = |index| &key_list[position(index)];
    match kind {
        SortKind::Number if key_list.iter().all(|key| key.as_i64().is_some()) => {
            index_list.sort_by_key(|&index| key_at(index).as_i64().expect("validated integer keys"));
        }
        SortKind::Number => index_list.sort_by(|&left, &right| compare_sort_key(key_at(left), key_at(right), SortKind::Number)),
        SortKind::String => index_list.sort_by(|&left, &right| compare_sort_key(key_at(left), key_at(right), SortKind::String)),
    }
    // 排序后释放键值，复用同一块缓冲区存放结果。
    let mut output = key_list;
    output.clear();
    output.extend(index_list.into_iter().map(|index| item_list[position(index)].clone()));
    output.into()
}

fn index_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], context.name)?;
    let position = context.budget().list_index(item_list, &argument_list[1])?;
    Ok(position.map_or(Value::NULL, |index| (index as i64).into()))
}

fn enumerate_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], context.name)?;
    context.budget().check_item(item_list.len())?;
    context.budget().charge(item_list.len())?;
    let output: Vec<Value> = item_list
        .iter()
        .enumerate()
        .map(|(position, item)| Value::list([(position as i64).into(), item.clone()]))
        .collect();
    Ok(output.into())
}

fn apply_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let (item_list, callback) = expect_list_callback(argument_list, context.name)?;
    context.call(callback, item_list)
}
