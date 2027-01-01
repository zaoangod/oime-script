//! 标准库 `list` 模块，提供不可变列表的高阶变换、聚合、切片、排序与查询操作。

use std::{cmp::Ordering, collections::btree_map::Entry, ops::Range, slice, sync::Arc};

use super::{
    build_module, clamp_slice_index, collect_char_list, collect_key_list, expect_callable,
    expect_int,
};
use crate::{
    Arity, Value,
    library::BuiltinFunction,
    runtime::{Budget, Fault, RuntimeResult, ValueIterator},
    syntax::Binary,
    value::{Data, ValueMap},
    vm::Context,
};

pub(crate) const NAME: &str = "list";

static FROM: BuiltinFunction = BuiltinFunction {
    name: "list.from",
    arity: Arity::Exact(1),
    call: from_iterable,
};

static JOIN: BuiltinFunction = BuiltinFunction {
    name: "list.join",
    arity: Arity::Exact(2),
    call: join,
};

static MAP: BuiltinFunction = BuiltinFunction {
    name: "list.map",
    arity: Arity::Exact(2),
    call: map,
};

static FILTER: BuiltinFunction = BuiltinFunction {
    name: "list.filter",
    arity: Arity::Exact(2),
    call: filter,
};

static REDUCE: BuiltinFunction = BuiltinFunction {
    name: "list.reduce",
    arity: Arity::Exact(3),
    call: reduce,
};

static GROUP_BY: BuiltinFunction = BuiltinFunction {
    name: "list.group_by",
    arity: Arity::Exact(2),
    call: group_by,
};

static SUM: BuiltinFunction = BuiltinFunction {
    name: "list.sum",
    arity: Arity::Exact(1),
    call: sum,
};

static FLAT_MAP: BuiltinFunction = BuiltinFunction {
    name: "list.flat_map",
    arity: Arity::Exact(2),
    call: flat_map,
};

static FIND: BuiltinFunction = BuiltinFunction {
    name: "list.find",
    arity: Arity::Exact(2),
    call: find,
};

static ANY: BuiltinFunction = BuiltinFunction {
    name: "list.any",
    arity: Arity::Exact(2),
    call: any,
};

static ALL: BuiltinFunction = BuiltinFunction {
    name: "list.all",
    arity: Arity::Exact(2),
    call: all,
};

pub(super) static PUSH: BuiltinFunction = BuiltinFunction {
    name: "list.push",
    arity: Arity::Exact(2),
    call: push,
};

static SLICE: BuiltinFunction = BuiltinFunction {
    name: "list.slice",
    arity: Arity::Range(2, 3),
    call: slice_item,
};

static TAKE: BuiltinFunction = BuiltinFunction {
    name: "list.take",
    arity: Arity::Exact(2),
    call: take,
};

static DROP: BuiltinFunction = BuiltinFunction {
    name: "list.drop",
    arity: Arity::Exact(2),
    call: drop_item,
};

static REVERSE: BuiltinFunction = BuiltinFunction {
    name: "list.reverse",
    arity: Arity::Exact(1),
    call: reverse,
};

static FLATTEN: BuiltinFunction = BuiltinFunction {
    name: "list.flatten",
    arity: Arity::Exact(1),
    call: flatten,
};

static SORT: BuiltinFunction = BuiltinFunction {
    name: "list.sort",
    arity: Arity::Exact(1),
    call: sort,
};

static SORT_BY: BuiltinFunction = BuiltinFunction {
    name: "list.sort_by",
    arity: Arity::Exact(2),
    call: sort_by,
};

static INDEX: BuiltinFunction = BuiltinFunction {
    name: "list.index",
    arity: Arity::Exact(2),
    call: index,
};

static ENUMERATE: BuiltinFunction = BuiltinFunction {
    name: "list.enumerate",
    arity: Arity::Exact(1),
    call: enumerate,
};

static APPLY: BuiltinFunction = BuiltinFunction {
    name: "list.apply",
    arity: Arity::Exact(2),
    call: apply,
};

const MEMBER_LIST: &[(&str, &BuiltinFunction)] = &[
    ("from", &FROM),
    ("join", &JOIN),
    ("map", &MAP),
    ("filter", &FILTER),
    ("reduce", &REDUCE),
    ("group_by", &GROUP_BY),
    ("sum", &SUM),
    ("flat_map", &FLAT_MAP),
    ("find", &FIND),
    ("any", &ANY),
    ("all", &ALL),
    ("push", &PUSH),
    ("slice", &SLICE),
    ("take", &TAKE),
    ("drop", &DROP),
    ("reverse", &REVERSE),
    ("flatten", &FLATTEN),
    ("sort", &SORT),
    ("sort_by", &SORT_BY),
    ("index", &INDEX),
    ("enumerate", &ENUMERATE),
    ("apply", &APPLY),
];

pub(crate) fn module() -> Value {
    build_module(NAME, MEMBER_LIST)
}

fn expect_list<'a>(value: &'a Value, name: &str) -> RuntimeResult<&'a [Value]> {
    value
        .as_list()
        .ok_or_else(|| Fault::runtime(format!("{name} expects a list as first argument")))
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

fn charge_sort_budget(
    context: &mut Context<'_, '_>,
    key_list: &[Value],
    kind: SortKind,
) -> RuntimeResult<()> {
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
        SortKind::Number => left
            .compare_number(right)
            .expect("validated finite numbers"),
        SortKind::String => left.as_str().unwrap().cmp(right.as_str().unwrap()),
    }
}

fn from_iterable(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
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

fn join(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.join")?;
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

fn map(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.map")?;
    let callback = expect_callable(&argument_list[1], "list.map")?;
    context.budget().check_item(item_list.len())?;
    let mut output = Vec::with_capacity(item_list.len());
    for item in item_list {
        output.push(context.call(callback, slice::from_ref(item))?);
    }
    Ok(output.into())
}

fn filter(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.filter")?;
    let predicate = expect_callable(&argument_list[1], "list.filter")?;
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

fn reduce(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.reduce")?;
    let callback = expect_callable(&argument_list[2], "list.reduce")?;
    context.budget().charge(item_list.len())?;
    let mut accumulator = argument_list[1].clone();
    for item in item_list {
        accumulator = context.call(callback, &[accumulator, item.clone()])?;
    }
    Ok(accumulator)
}

fn group_by(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.group_by")?;
    let key_function = expect_callable(&argument_list[1], "list.group_by")?;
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
                    let mut tree = group_list
                        .into_iter()
                        .map(|(key, item_list)| (key, item_list.into()))
                        .collect();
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
        group_list
            .into_iter()
            .map(|(key, item_list)| (key, item_list.into())),
    ))
}

fn group_key(
    context: &mut Context<'_, '_>,
    key_function: &Value,
    item: &Value,
) -> RuntimeResult<Arc<str>> {
    let key = context.call(key_function, slice::from_ref(item))?;
    match key.data {
        Data::String(key) => Ok(key),
        _ => Err(Fault::runtime(
            "list.group_by callback must return a string",
        )),
    }
}

fn insert_group_item(
    budget: &mut Budget<'_>,
    group_map: &mut ValueMap,
    key: Arc<str>,
    item: &Value,
) -> RuntimeResult<()> {
    // 每个比较单位覆盖最多 32 个键字节，也包含短键的比较成本。
    let level_count = (usize::BITS - group_map.len().leading_zeros()).max(1) as usize;
    budget.charge(level_count.saturating_mul(key.len().div_ceil(32).max(1)))?;
    match group_map.entry(key) {
        Entry::Occupied(mut entry) => {
            let Data::List(group) = &mut entry.get_mut().data else {
                unreachable!("groups contain only lists");
            };
            Arc::get_mut(group)
                .expect("groups are owned until returned")
                .push(item.clone());
        }
        Entry::Vacant(entry) => {
            budget.charge(1)?;
            entry.insert(Value::from(vec![item.clone()]));
        }
    }
    Ok(())
}

fn sum(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.sum")?;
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

fn flat_map(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.flat_map")?;
    let callback = expect_callable(&argument_list[1], "list.flat_map")?;
    context.budget().charge(item_list.len())?;
    let max_len = context.budget().limit.max_collection_len;
    let mut output = Vec::new();
    for item in item_list {
        let callback_result = context.call(callback, slice::from_ref(item))?;
        let part = callback_result
            .as_list()
            .ok_or_else(|| Fault::runtime("list.flat_map callback must return a list"))?;
        let next_len = output
            .len()
            .checked_add(part.len())
            .ok_or_else(|| Fault::limit("collection length limit exceeded"))?;
        if next_len > max_len {
            return Err(Fault::limit("collection length limit exceeded"));
        }
        context.budget().charge(part.len())?;
        output.extend_from_slice(part);
    }
    Ok(output.into())
}

fn find(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.find")?;
    let predicate = expect_callable(&argument_list[1], "list.find")?;
    for item in item_list {
        context.budget().charge(1)?;
        if context.call(predicate, slice::from_ref(item))?.truthy() {
            return Ok(item.clone());
        }
    }
    Ok(Value::NULL)
}

fn any(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.any")?;
    let predicate = expect_callable(&argument_list[1], "list.any")?;
    for item in item_list {
        context.budget().charge(1)?;
        if context.call(predicate, slice::from_ref(item))?.truthy() {
            return Ok(true.into());
        }
    }
    Ok(false.into())
}

fn all(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.all")?;
    let predicate = expect_callable(&argument_list[1], "list.all")?;
    for item in item_list {
        context.budget().charge(1)?;
        if !context.call(predicate, slice::from_ref(item))?.truthy() {
            return Ok(false.into());
        }
    }
    Ok(true.into())
}

fn push(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    push_into_list(
        context.budget(),
        argument_list[0].clone(),
        &argument_list[1..],
    )
}

pub(super) fn push_into_list(
    budget: &mut Budget<'_>,
    mut input: Value,
    rest: &[Value],
) -> RuntimeResult<Value> {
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

fn list_range(
    context: &mut Context<'_, '_>,
    source: &Value,
    item_list: &[Value],
    range: Range<usize>,
) -> RuntimeResult<Value> {
    let slice = &item_list[range];
    context.budget().check_item(slice.len())?;
    if slice.len() == item_list.len() {
        return Ok(source.clone());
    }
    Ok(slice.to_vec().into())
}

fn slice_item(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.slice")?;
    let start_raw = expect_int(&argument_list[1], "list.slice expects integer start index")?;
    let start = clamp_slice_index(start_raw, item_list.len());
    let end = match argument_list.get(2) {
        Some(value) => clamp_slice_index(
            expect_int(value, "list.slice expects integer end index")?,
            item_list.len(),
        ),
        None => item_list.len(),
    };
    list_range(context, &argument_list[0], item_list, start.min(end)..end)
}

fn take(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.take")?;
    let count_raw = expect_int(
        &argument_list[1],
        "list.take expects a non-negative integer count",
    )?;
    if count_raw < 0 {
        return Err(Fault::runtime(
            "list.take expects a non-negative integer count",
        ));
    }
    let count = usize::try_from(count_raw)
        .unwrap_or(usize::MAX)
        .min(item_list.len());
    list_range(context, &argument_list[0], item_list, 0..count)
}

fn drop_item(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.drop")?;
    let count_raw = expect_int(
        &argument_list[1],
        "list.drop expects a non-negative integer count",
    )?;
    if count_raw < 0 {
        return Err(Fault::runtime(
            "list.drop expects a non-negative integer count",
        ));
    }
    let skip = usize::try_from(count_raw)
        .unwrap_or(usize::MAX)
        .min(item_list.len());
    list_range(context, &argument_list[0], item_list, skip..item_list.len())
}

fn reverse(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.reverse")?;
    context.budget().check_item(item_list.len())?;
    let output: Vec<Value> = item_list.iter().rev().cloned().collect();
    Ok(output.into())
}

fn flatten(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.flatten")?;
    context.budget().charge(item_list.len())?;
    let max_len = context.budget().limit.max_collection_len;
    let mut total = 0usize;
    for item in item_list {
        let part = item
            .as_list()
            .ok_or_else(|| Fault::runtime("list.flatten expects all list items to be lists"))?;
        total = total
            .checked_add(part.len())
            .ok_or_else(|| Fault::limit("collection length limit exceeded"))?;
        if total > max_len {
            return Err(Fault::limit("collection length limit exceeded"));
        }
    }
    context.budget().check_item(total)?;
    let mut output = Vec::with_capacity(total);
    for item in item_list {
        output.extend_from_slice(item.as_list().unwrap());
    }
    Ok(output.into())
}

fn sort(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.sort")?;
    context.budget().check_item(item_list.len())?;
    let Some(kind) = classify_sort_key(item_list, "list.sort")? else {
        return Ok(argument_list[0].clone());
    };
    charge_sort_budget(context, item_list, kind)?;
    let mut output = item_list.to_vec();
    output.sort_by(|left, right| compare_sort_key(left, right, kind));
    Ok(output.into())
}

fn sort_by(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.sort_by")?;
    let key_function = expect_callable(&argument_list[1], "list.sort_by")?;
    context.budget().check_item(item_list.len())?;
    let mut key_list = Vec::with_capacity(item_list.len());
    for item in item_list {
        key_list.push(context.call(key_function, slice::from_ref(item))?);
    }
    let Some(kind) = classify_sort_key(&key_list, "list.sort_by")? else {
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
            index_list
                .sort_by_key(|&index| key_at(index).as_i64().expect("validated integer keys"));
        }
        SortKind::Number => index_list.sort_by(|&left, &right| {
            compare_sort_key(key_at(left), key_at(right), SortKind::Number)
        }),
        SortKind::String => index_list.sort_by(|&left, &right| {
            compare_sort_key(key_at(left), key_at(right), SortKind::String)
        }),
    }
    // 排序后释放键值，复用同一块缓冲区存放结果。
    let mut output = key_list;
    output.clear();
    output.extend(
        index_list
            .into_iter()
            .map(|index| item_list[position(index)].clone()),
    );
    output.into()
}

fn index(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.index")?;
    let position = context.budget().list_index(item_list, &argument_list[1])?;
    Ok(position.map_or(Value::NULL, |index| (index as i64).into()))
}

fn enumerate(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.enumerate")?;
    context.budget().check_item(item_list.len())?;
    context.budget().charge(item_list.len())?;
    let output: Vec<Value> = item_list
        .iter()
        .enumerate()
        .map(|(position, item)| Value::list([(position as i64).into(), item.clone()]))
        .collect();
    Ok(output.into())
}

fn apply(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let item_list = expect_list(&argument_list[0], "list.apply")?;
    let callback = expect_callable(&argument_list[1], "list.apply")?;
    context.call(callback, item_list)
}
