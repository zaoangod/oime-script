//! 全局函数 `length`、`to_string`、`type` 和 `assert`。

use std::sync::Arc;

use crate::{
    Arity, Value,
    library::BuiltinFunction,
    runtime::{Fault, RuntimeResult},
    value::{Data, ValueMap},
    vm::Context,
};

pub(crate) static LENGTH: BuiltinFunction = BuiltinFunction {
    name: "length",
    arity: Arity::Exact(1),
    call: length,
};

pub(crate) static TO_STRING: BuiltinFunction = BuiltinFunction {
    name: "to_string",
    arity: Arity::Exact(1),
    call: to_string,
};

pub(crate) static TYPE: BuiltinFunction = BuiltinFunction {
    name: "type",
    arity: Arity::Exact(1),
    call: type_of,
};

pub(crate) static ASSERT: BuiltinFunction = BuiltinFunction {
    name: "assert",
    arity: Arity::Range(1, 2),
    call: assert_condition,
};

const GLOBAL_LIST: &[(&str, &BuiltinFunction)] = &[
    ("length", &LENGTH),
    ("to_string", &TO_STRING),
    ("type", &TYPE),
    ("assert", &ASSERT),
];

pub(super) fn build() -> ValueMap {
    GLOBAL_LIST
        .iter()
        .map(|&(name, function)| (Arc::from(name), Value::builtin(function)))
        .collect()
}

fn length(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let value = &argument_list[0];
    let count = match &value.data {
        Data::String(text) => {
            context.budget().check_byte(text.len())?;
            text.chars().count() as u128
        }
        Data::List(list) => list.len() as u128,
        Data::Map(map) => map.len() as u128,
        Data::Range(range) => range.len(),
        _ => {
            return Err(Fault::runtime(
                "length expects a string, list, map or range",
            ));
        }
    };
    Ok(i64::try_from(count)
        .map_err(|_| Fault::runtime("length exceeds integer range"))?
        .into())
}

fn to_string(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let value = &argument_list[0];
    if value.as_str().is_some() {
        return Ok(value.clone());
    }
    let text = value.to_string();
    context.budget().check_byte(text.len())?;
    Ok(text.into())
}

fn type_of(_context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    Ok(argument_list[0].type_name().into())
}

fn assert_condition(
    context: &mut Context<'_, '_>,
    argument_list: &[Value],
) -> RuntimeResult<Value> {
    let message = match argument_list.get(1) {
        Some(value) => value
            .as_str()
            .ok_or_else(|| Fault::runtime("assert expects a string message"))?,
        None => "assertion failed",
    };
    if argument_list[0].truthy() {
        return Ok(Value::NULL);
    }
    if argument_list.len() == 2 {
        context.budget().check_byte(message.len())?;
    }
    Err(Fault::runtime(message))
}
