//! 通过 `import` 导入的标准库模块 `list`、`map`、`math` 和 `string`。

mod list;
mod map;
mod math;
mod string;

use std::{
    array,
    sync::{Arc, LazyLock},
};

use crate::{
    Value,
    library::BuiltinFunction,
    runtime::{Budget, Fault, RuntimeResult},
    value::{Data, ValueMap},
};

type CollectionUpdate = fn(&mut Budget<'_>, Value, &[Value]) -> RuntimeResult<Value>;

static ASCII_CHAR_TABLE: LazyLock<[Value; 128]> =
    LazyLock::new(|| array::from_fn(|byte| Value::from_char(char::from(byte as u8))));

// 仅允许无需回调脚本或宿主的标准函数接管首个实参。别名仍指向同一个静态对象。
pub(crate) fn collection_update(function: &BuiltinFunction) -> Option<CollectionUpdate> {
    if std::ptr::eq(function, &list::PUSH) {
        Some(list::push_into_list)
    } else if std::ptr::eq(function, &map::SET) {
        Some(map::set_in_map)
    } else {
        None
    }
}

pub(super) fn build() -> ValueMap {
    let mut module_map = ValueMap::new();
    module_map.insert(Arc::from(list::NAME), list::module());
    module_map.insert(Arc::from(map::NAME), map::module());
    module_map.insert(Arc::from(math::NAME), math::module());
    module_map.insert(Arc::from(string::NAME), string::module());
    module_map
}

fn clamp_slice_index(index: i64, length: usize) -> usize {
    let len = length as i128;
    let position = if index < 0 {
        len + i128::from(index)
    } else {
        i128::from(index)
    };
    position.clamp(0, len) as usize
}

// 调用方已按输入字节数扣费，这里只计入结果列表的元素数。
fn collect_char_list(budget: &mut Budget<'_>, text: &str) -> RuntimeResult<Value> {
    let is_ascii = text.is_ascii();
    let count = if is_ascii {
        text.len()
    } else {
        text.chars().count()
    };
    budget.check_item(count)?;
    let mut output = Vec::with_capacity(count);
    if count > 0 {
        let ascii = &*ASCII_CHAR_TABLE;
        if is_ascii {
            output.extend(text.bytes().map(|byte| ascii[usize::from(byte)].clone()));
        } else {
            output.extend(text.chars().map(|character| {
                if character.is_ascii() {
                    ascii[character as usize].clone()
                } else {
                    Value::from_char(character)
                }
            }));
        }
    }
    Ok(output.into())
}

fn collect_key_list(budget: &mut Budget<'_>, map: &ValueMap) -> RuntimeResult<Value> {
    budget.check_item(map.len())?;
    Ok(Value::list(
        map.keys()
            .map(|key| Value::scalar(Data::String(key.clone()))),
    ))
}

fn expect_int(value: &Value, message: &str) -> RuntimeResult<i64> {
    value.as_i64().ok_or_else(|| Fault::runtime(message))
}

// 空集合也要检查可调用性。实参数量由虚拟机在真正调用时检查。
fn expect_callable<'a>(value: &'a Value, name: &str) -> RuntimeResult<&'a Value> {
    if value.is_callable() {
        Ok(value)
    } else {
        Err(Fault::runtime(format!(
            "{name} expects a callable function, got {}",
            value.type_name()
        )))
    }
}

fn build_module(
    name: &'static str,
    member_list: &[(&'static str, &'static BuiltinFunction)],
) -> Value {
    let map = member_list
        .iter()
        .map(|&(member, function)| (Arc::from(member), Value::builtin(function)))
        .collect();
    Value::module(name, map)
}
