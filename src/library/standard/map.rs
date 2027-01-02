//! 标准库 `map` 模块，提供不可变映射的构造、查询、增删合并、筛选与变换操作。

use std::{collections::HashSet, sync::Arc};

use super::{collect_key_list, expect_callable};
use crate::{
    Arity, Value,
    library::{BuiltinFunction, builtin},
    runtime::{Budget, Fault, RuntimeResult},
    value::{Data, ValueMap},
    vm::Context,
};

pub(super) static SET: BuiltinFunction = builtin("map.set", Arity::Exact(3), set);

pub(super) static FUNCTION_LIST: &[&BuiltinFunction] = &[
    &builtin("map.from", Arity::Exact(1), from_entry),
    &builtin("map.key_list", Arity::Exact(1), key_list),
    &builtin("map.value_list", Arity::Exact(1), value_list),
    &builtin("map.entry_list", Arity::Exact(1), entry_list),
    &builtin("map.get", Arity::Range(2, 3), get),
    &SET,
    &builtin("map.remove", Arity::Exact(2), remove),
    &builtin("map.merge", Arity::Exact(2), merge),
    &builtin("map.pick", Arity::Exact(2), pick),
    &builtin("map.omit", Arity::Exact(2), omit),
    &builtin("map.filter", Arity::Exact(2), filter),
    &builtin("map.transform", Arity::Exact(2), transform),
];

fn expect_map<'a>(value: &'a Value, name: &str, position: &str) -> RuntimeResult<&'a ValueMap> {
    value
        .as_map()
        .ok_or_else(|| Fault::runtime(format!("{name} expects a map as {position} argument")))
}

fn expect_key<'a>(value: &'a Value, name: &str) -> RuntimeResult<&'a str> {
    value
        .as_str()
        .ok_or_else(|| Fault::runtime(format!("{name} expects a string key")))
}

fn expect_key_arc(value: &Value, name: &str) -> RuntimeResult<Arc<str>> {
    match &value.data {
        Data::String(key) => Ok(key.clone()),
        _ => Err(Fault::runtime(format!("{name} expects a string key"))),
    }
}

fn from_entry(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let source = &argument_list[0];
    match &source.data {
        Data::Map(_) => Ok(source.clone()),
        Data::List(pair_list) => {
            context.budget().charge(pair_list.len())?;
            let mut output = ValueMap::new();
            for pair in pair_list.iter() {
                let item_list = pair.as_list().ok_or_else(|| {
                    Fault::runtime("map.from expects a list of [key, value] pairs")
                })?;
                if item_list.len() != 2 {
                    return Err(Fault::runtime(
                        "map.from expects a list of [key, value] pairs",
                    ));
                }
                let Data::String(key) = &item_list[0].data else {
                    return Err(Fault::runtime("map.from expects string keys"));
                };
                context.budget().check_byte(key.len())?;
                output.insert(key.clone(), item_list[1].clone());
            }
            context.budget().check_item(output.len())?;
            Ok(Value::from_map(output))
        }
        _ => Err(Fault::runtime(
            "map.from expects a map or list of [key, value] pairs",
        )),
    }
}

fn key_list(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let map = expect_map(&argument_list[0], "map.key_list", "first")?;
    collect_key_list(context.budget(), map)
}

fn value_list(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let map = expect_map(&argument_list[0], "map.value_list", "first")?;
    context.budget().check_item(map.len())?;
    let output: Vec<Value> = map.values().cloned().collect();
    Ok(output.into())
}

fn entry_list(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let map = expect_map(&argument_list[0], "map.entry_list", "first")?;
    context.budget().check_item(map.len())?;
    context.budget().charge(map.len())?;
    let output: Vec<Value> = map
        .iter()
        .map(|(key, value)| Value::list([Value::scalar(Data::String(key.clone())), value.clone()]))
        .collect();
    Ok(output.into())
}

fn get(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let map = expect_map(&argument_list[0], "map.get", "first")?;
    let key = expect_key(&argument_list[1], "map.get")?;
    context.budget().check_byte(key.len())?;
    Ok(map
        .get(key)
        .cloned()
        .unwrap_or_else(|| argument_list.get(2).cloned().unwrap_or(Value::NULL)))
}

fn set(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    set_in_map(
        context.budget(),
        argument_list[0].clone(),
        &argument_list[1..],
    )
}

pub(super) fn set_in_map(
    budget: &mut Budget<'_>,
    mut input: Value,
    rest: &[Value],
) -> RuntimeResult<Value> {
    let Data::Map(map) = &mut input.data else {
        return Err(Fault::runtime("map.set expects a map as first argument"));
    };
    let key = expect_key_arc(&rest[0], "map.set")?;
    budget.set_map_entry(map, key, rest[1].clone(), None)?;
    Ok(input)
}

fn remove(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let map = expect_map(&argument_list[0], "map.remove", "first")?;
    let key = expect_key(&argument_list[1], "map.remove")?;
    context.budget().check_byte(key.len())?;
    if !map.contains_key(key) {
        return Ok(argument_list[0].clone());
    }
    context.budget().check_item(map.len() - 1)?;
    let mut output = map.clone();
    output.remove(key);
    Ok(Value::from_map(output))
}

fn merge(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let left = expect_map(&argument_list[0], "map.merge", "first")?;
    let right = expect_map(&argument_list[1], "map.merge", "second")?;
    context.budget().charge(right.len())?;
    // 保持独立的结果容器，避免影响后续深比较对共享子树的计费。
    if left.is_empty() || right.is_empty() || std::ptr::eq(left, right) {
        let source = if left.is_empty() { right } else { left };
        context.budget().check_item(source.len())?;
        return Ok(Value::from_map(source.clone()));
    }
    if left.len() == right.len() && left.keys().eq(right.keys()) {
        // 同一组键可按顺序覆盖，保留左侧键，省去逐键查找与插入。
        context.budget().check_item(left.len())?;
        let mut output = left.clone();
        for (value, replacement) in output.values_mut().zip(right.values()) {
            value.clone_from(replacement);
        }
        return Ok(Value::from_map(output));
    }
    let (smaller, larger) = if left.len() < right.len() {
        (left, right)
    } else {
        (right, left)
    };
    let new_key_count = smaller
        .keys()
        .filter(|key| !larger.contains_key(*key))
        .count();
    let total = larger
        .len()
        .checked_add(new_key_count)
        .ok_or_else(|| Fault::limit("collection length limit exceeded"))?;
    context.budget().check_item(total)?;
    if left.len() <= right.len() / 2 {
        let mut output = right.clone();
        for (key, value) in left {
            // 同名键沿用左侧键的存储和右侧的值。
            let value = output.remove(key).unwrap_or_else(|| value.clone());
            output.insert(key.clone(), value);
        }
        return Ok(Value::from_map(output));
    }
    let mut output = left.clone();
    for (key, value) in right {
        output.insert(key.clone(), value.clone());
    }
    Ok(Value::from_map(output))
}

fn pick(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let map = expect_map(&argument_list[0], "map.pick", "first")?;
    let key_list = argument_list[1]
        .as_list()
        .ok_or_else(|| Fault::runtime("map.pick expects a list of string keys"))?;
    context.budget().charge(key_list.len())?;
    let mut output = ValueMap::new();
    for item in key_list {
        let key = item
            .as_str()
            .ok_or_else(|| Fault::runtime("map.pick expects a list of string keys"))?;
        context.budget().check_byte(key.len())?;
        if let Some((original_key, value)) = map.get_key_value(key) {
            output.insert(original_key.clone(), value.clone());
        }
    }
    context.budget().check_item(output.len())?;
    Ok(Value::from_map(output))
}

fn omit(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let map = expect_map(&argument_list[0], "map.omit", "first")?;
    let key_list = argument_list[1]
        .as_list()
        .ok_or_else(|| Fault::runtime("map.omit expects a list of string keys"))?;
    context.budget().charge(key_list.len())?;
    let mut omit_set = HashSet::with_capacity(key_list.len());
    for item in key_list {
        let key = item
            .as_str()
            .ok_or_else(|| Fault::runtime("map.omit expects a list of string keys"))?;
        context.budget().check_byte(key.len())?;
        omit_set.insert(key);
    }
    context.budget().charge(map.len())?;
    let output = if omit_set.len() <= map.len() / 4 {
        // 少量删键时复制整棵树，只查找待删除的键。
        let mut output = map.clone();
        for key in omit_set {
            output.remove(key);
        }
        output
    } else {
        let mut output = ValueMap::new();
        for (key, value) in map {
            if !omit_set.contains(key.as_ref()) {
                output.insert(key.clone(), value.clone());
            }
        }
        output
    };
    context.budget().check_item(output.len())?;
    Ok(Value::from_map(output))
}

fn filter(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let map = expect_map(&argument_list[0], "map.filter", "first")?;
    let predicate = expect_callable(&argument_list[1], "map.filter")?;
    context.budget().charge(map.len())?;
    let mut output = ValueMap::new();
    for (key, value) in map {
        let key_value = Value::scalar(Data::String(key.clone()));
        if context
            .call(predicate, &[key_value, value.clone()])?
            .truthy()
        {
            output.insert(key.clone(), value.clone());
        }
    }
    context.budget().check_item(output.len())?;
    Ok(Value::from_map(output))
}

fn transform(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let map = expect_map(&argument_list[0], "map.transform", "first")?;
    let callback = expect_callable(&argument_list[1], "map.transform")?;
    context.budget().check_item(map.len())?;
    let mut output = ValueMap::new();
    for (key, value) in map {
        let key_value = Value::scalar(Data::String(key.clone()));
        let callback_result = context.call(callback, &[key_value, value.clone()])?;
        output.insert(key.clone(), callback_result);
    }
    Ok(Value::from_map(output))
}
