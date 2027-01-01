//! 标准库 `math` 模块，提供极值、区间裁剪、绝对值与取整。

use std::cmp::Ordering;

use super::build_module;
use crate::{
    Arity, Value,
    library::BuiltinFunction,
    runtime::{Fault, RuntimeResult},
    value::Data,
    vm::Context,
};

pub(crate) const NAME: &str = "math";

static MIN: BuiltinFunction = BuiltinFunction {
    name: "math.min",
    arity: Arity::Exact(2),
    call: |context, argument_list| extremum(context, argument_list, Ordering::Greater, "math.min"),
};

static MAX: BuiltinFunction = BuiltinFunction {
    name: "math.max",
    arity: Arity::Exact(2),
    call: |context, argument_list| extremum(context, argument_list, Ordering::Less, "math.max"),
};

static CLAMP: BuiltinFunction = BuiltinFunction {
    name: "math.clamp",
    arity: Arity::Exact(3),
    call: clamp,
};

static ABS: BuiltinFunction = BuiltinFunction {
    name: "math.abs",
    arity: Arity::Exact(1),
    call: abs,
};

static FLOOR: BuiltinFunction = BuiltinFunction {
    name: "math.floor",
    arity: Arity::Exact(1),
    call: |_, argument_list| round_number(&argument_list[0], f64::floor, "math.floor"),
};

static CEIL: BuiltinFunction = BuiltinFunction {
    name: "math.ceil",
    arity: Arity::Exact(1),
    call: |_, argument_list| round_number(&argument_list[0], f64::ceil, "math.ceil"),
};

static ROUND: BuiltinFunction = BuiltinFunction {
    name: "math.round",
    arity: Arity::Exact(1),
    call: |_, argument_list| round_number(&argument_list[0], f64::round, "math.round"),
};

const MEMBER_LIST: &[(&str, &BuiltinFunction)] = &[
    ("min", &MIN),
    ("max", &MAX),
    ("clamp", &CLAMP),
    ("abs", &ABS),
    ("floor", &FLOOR),
    ("ceil", &CEIL),
    ("round", &ROUND),
];

pub(crate) fn module() -> Value {
    build_module(NAME, MEMBER_LIST)
}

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
