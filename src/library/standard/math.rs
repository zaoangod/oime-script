//! 标准库 `math` 模块，提供极值、区间裁剪、绝对值与取整。

use std::cmp::Ordering;

use crate::{
    Arity, Value,
    library::{BuiltinFunction, builtin},
    runtime::{Fault, RuntimeResult},
    value::Data,
    vm::Context,
};

pub(super) static MIN_FN: BuiltinFunction = builtin("math.min", Arity::Exact(2), min_fn);
pub(super) static MAX_FN: BuiltinFunction = builtin("math.max", Arity::Exact(2), max_fn);
pub(super) static CLAMP_FN: BuiltinFunction = builtin("math.clamp", Arity::Exact(3), clamp_fn);
pub(super) static ABS_FN: BuiltinFunction = builtin("math.abs", Arity::Exact(1), abs_fn);
pub(super) static FLOOR_FN: BuiltinFunction = builtin("math.floor", Arity::Exact(1), floor_fn);
pub(super) static CEIL_FN: BuiltinFunction = builtin("math.ceil", Arity::Exact(1), ceil_fn);
pub(super) static ROUND_FN: BuiltinFunction = builtin("math.round", Arity::Exact(1), round_fn);

pub(super) static FUNCTION_LIST: &[&BuiltinFunction] = &[&MIN_FN, &MAX_FN, &CLAMP_FN, &ABS_FN, &FLOOR_FN, &CEIL_FN, &ROUND_FN];

fn min_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    extremum(context, argument_list, Ordering::Greater)
}

fn max_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    extremum(context, argument_list, Ordering::Less)
}

fn extremum(context: &mut Context<'_, '_>, argument_list: &[Value], select_right_if: Ordering) -> RuntimeResult<Value> {
    let (left, right) = (&argument_list[0], &argument_list[1]);
    let order = context.budget().compare(left, right)?.ok_or_else(|| {
        Fault::runtime(format!(
            "{} cannot compare {} and {}",
            context.name,
            left.type_name(),
            right.type_name()
        ))
    })?;
    let result = if order == select_right_if {
        right
    } else {
        left
    };
    Ok(result.clone())
}

fn clamp_fn(_context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    let (value, low, high) = (&argument_list[0], &argument_list[1], &argument_list[2]);
    let compare = |left: &Value, right: &Value| {
        left.compare_number(right)
            .ok_or_else(|| Fault::runtime("math.clamp expects three numbers"))
    };
    if compare(low, high)?.is_gt() {
        return Err(Fault::runtime("math.clamp lower bound exceeds upper bound"));
    }
    let result = if compare(value, low)?.is_lt() {
        low
    } else if compare(value, high)?.is_gt() {
        high
    } else {
        value
    };
    Ok(result.clone())
}

fn abs_fn(_context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    match argument_list[0].data {
        Data::Int(value) => value.checked_abs().map(Into::into).ok_or_else(|| Fault::runtime("integer overflow")),
        Data::Float(value) => Ok(value.abs().into()),
        _ => Err(Fault::runtime("math.abs expects a number")),
    }
}

fn floor_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    round_number(&argument_list[0], f64::floor, context.name)
}

fn ceil_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    round_number(&argument_list[0], f64::ceil, context.name)
}

fn round_fn(context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    round_number(&argument_list[0], f64::round, context.name)
}

fn round_number(value: &Value, round: fn(f64) -> f64, name: &str) -> RuntimeResult<Value> {
    match value.data {
        Data::Int(_) => Ok(value.clone()),
        Data::Float(value) => Ok(round(value).into()),
        _ => Err(Fault::runtime(format!("{name} expects a number"))),
    }
}
