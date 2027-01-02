//! 标准库 `math` 模块，提供极值、区间裁剪、绝对值与取整。

use std::cmp::Ordering;

use crate::{
    Arity, Value,
    library::{BuiltinFunction, builtin},
    runtime::{Fault, RuntimeResult},
    value::Data,
    vm::Context,
};

pub(super) static FUNCTION_LIST: &[&BuiltinFunction] = &[
    &builtin("math.min", Arity::Exact(2), |context, argument_list| {
        extremum(context, argument_list, Ordering::Greater, "math.min")
    }),
    &builtin("math.max", Arity::Exact(2), |context, argument_list| {
        extremum(context, argument_list, Ordering::Less, "math.max")
    }),
    &builtin("math.clamp", Arity::Exact(3), clamp),
    &builtin("math.abs", Arity::Exact(1), abs),
    &builtin("math.floor", Arity::Exact(1), |_, argument_list| {
        round_number(&argument_list[0], f64::floor, "math.floor")
    }),
    &builtin("math.ceil", Arity::Exact(1), |_, argument_list| {
        round_number(&argument_list[0], f64::ceil, "math.ceil")
    }),
    &builtin("math.round", Arity::Exact(1), |_, argument_list| {
        round_number(&argument_list[0], f64::round, "math.round")
    }),
];

fn extremum(
    context: &mut Context<'_, '_>,
    argument_list: &[Value],
    select_right_if: Ordering,
    name: &str,
) -> RuntimeResult<Value> {
    let (left, right) = (&argument_list[0], &argument_list[1]);
    let order = context.budget().compare(left, right)?.ok_or_else(|| {
        Fault::runtime(format!(
            "{name} cannot compare {} and {}",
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

fn clamp(_context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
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

fn abs(_context: &mut Context<'_, '_>, argument_list: &[Value]) -> RuntimeResult<Value> {
    match argument_list[0].data {
        Data::Int(value) => value
            .checked_abs()
            .map(Into::into)
            .ok_or_else(|| Fault::runtime("integer overflow")),
        Data::Float(value) => Ok(value.abs().into()),
        _ => Err(Fault::runtime("math.abs expects a number")),
    }
}

fn round_number(value: &Value, round: fn(f64) -> f64, name: &str) -> RuntimeResult<Value> {
    match value.data {
        Data::Int(_) => Ok(value.clone()),
        Data::Float(value) => Ok(round(value).into()),
        _ => Err(Fault::runtime(format!("{name} expects a number"))),
    }
}
