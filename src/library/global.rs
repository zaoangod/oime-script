//! 全局函数 `length`、`to_string`、`type` 和 `assert`。

use crate::{
    Arity, Value,
    library::{BuiltinFunction, builtin},
    runtime::{Fault, RuntimeResult},
    value::Data,
    vm::Context,
};

pub(super) static TYPE_FN: BuiltinFunction = builtin("type", Arity::Exact(1), type_fn);
pub(super) static LENGTH_FN: BuiltinFunction = builtin("length", Arity::Exact(1), length_fn);
pub(super) static ASSERT_FN: BuiltinFunction = builtin("assert", Arity::Range(1, 2), assert_fn);
pub(super) static TO_STRING_FN: BuiltinFunction = builtin("to_string", Arity::Exact(1), to_string_fn);

pub(super) static FUNCTION_LIST: &[&BuiltinFunction] = &[&TYPE_FN, &LENGTH_FN, &ASSERT_FN, &TO_STRING_FN];

fn length_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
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
    Ok(i64::try_from(count).map_err(|_| Fault::runtime("length exceeds integer range"))?.into())
}

fn to_string_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let value = &argument_list[0];
    if value.as_str().is_some() {
        return Ok(value.clone());
    }
    let text = value.to_string();
    context.budget().check_byte(text.len())?;
    Ok(text.into())
}

fn type_fn(_context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    Ok(argument_list[0].type_name().into())
}

fn assert_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let message = match argument_list.get(1) {
        Some(value) => value.as_str().ok_or_else(|| Fault::runtime("assert expects a string message"))?,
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
