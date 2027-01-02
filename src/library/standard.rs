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
    library::{BuiltinFunction, function_map},
    runtime::{Budget, Fault, RuntimeResult},
    value::{Data, ValueMap},
};

type CollectionUpdate = fn(&mut Budget<'_>, Value, &[Value]) -> RuntimeResult<Value>;

static ASCII_CHAR_TABLE: LazyLock<[Value; 128]> = LazyLock::new(|| array::from_fn(|byte| Value::from_char(char::from(byte as u8))));

// 通过 PUSH_FN 和 SET_FN 的地址识别可接管首个实参的内置函数。别名也指向同一个静态对象。
// 这两条更新路径都不会回调脚本或宿主。
pub(crate) fn collection_update(function: &BuiltinFunction) -> Option<CollectionUpdate> {
    if std::ptr::eq(function, &list::PUSH_FN) {
        Some(list::push_into_list)
    } else if std::ptr::eq(function, &map::SET_FN) {
        Some(map::set_in_map)
    } else {
        None
    }
}

pub(super) fn build() -> ValueMap {
    [
        ("list", list::FUNCTION_LIST),
        ("map", map::FUNCTION_LIST),
        ("math", math::FUNCTION_LIST),
        ("string", string::FUNCTION_LIST),
    ]
    .into_iter()
    .map(|(name, function_list)| {
        (
            Arc::from(name),
            Value::module(name, function_map(function_list)),
        )
    })
    .collect()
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
        map.keys().map(|key| Value::scalar(Data::String(key.clone()))),
    ))
}

// 保留原始整数。切片按各自的长度单位处理负下标，省略终点时字符串无需先统计标量数。
fn expect_slice_index(argument_list: &[Value], name: &str) -> RuntimeResult<(i64, Option<i64>)> {
    let index = |value: &Value, role: &str| {
        value
            .as_i64()
            .ok_or_else(|| Fault::runtime(format!("{name} expects integer {role} index")))
    };
    let start = index(&argument_list[1], "start")?;
    let end = argument_list.get(2).map(|value| index(value, "end")).transpose()?;
    Ok((start, end))
}

// 只验证类型和符号。截断到集合长度或检查输出大小由调用方决定。
fn expect_non_negative(value: &Value, name: &str, role: &str) -> RuntimeResult<i64> {
    value
        .as_i64()
        .filter(|&number| number >= 0)
        .ok_or_else(|| Fault::runtime(format!("{name} expects a non-negative integer {role}")))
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
