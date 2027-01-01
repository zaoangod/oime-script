//! 一元和二元运算，以及与标准库共用的比较逻辑。

use std::cmp::Ordering;

use super::{Budget, Fault, RuntimeResult};
use crate::{
    IntRange, Value,
    syntax::{Binary, Unary},
    value::{Data, ValueMap},
};

impl Budget<'_> {
    pub fn compare(&mut self, left: &Value, right: &Value) -> RuntimeResult<Option<Ordering>> {
        if let (Some(left_text), Some(right_text)) = (left.as_str(), right.as_str()) {
            self.charge(left_text.len().min(right_text.len()).div_ceil(32))?;
            Ok(Some(left_text.cmp(right_text)))
        } else {
            Ok(left.compare_number(right))
        }
    }
    pub fn list_index(&mut self, list: &[Value], target: &Value) -> RuntimeResult<Option<usize>> {
        for (position, item) in list.iter().enumerate() {
            if item.equal_with(target, &mut |step_count| self.charge(step_count))? {
                return Ok(Some(position));
            }
        }
        Ok(None)
    }
    fn map_has(&mut self, map: &ValueMap, key: &str) -> RuntimeResult<bool> {
        self.check_byte(key.len())?;
        Ok(map.contains_key(key))
    }
    fn string_has(&mut self, text: &str, substring: &str) -> RuntimeResult<bool> {
        self.check_byte(text.len())?;
        self.check_byte(substring.len())?;
        Ok(text.contains(substring))
    }
    pub fn binary(&mut self, operator: Binary, left: Value, right: Value) -> RuntimeResult<Value> {
        use Binary::*;
        let operand_error = || {
            Fault::runtime(format!(
                "invalid operands for '{}': {} and {}",
                operator.symbol(),
                left.type_name(),
                right.type_name()
            ))
        };
        match operator {
            Equal | NotEqual => {
                let equal = left.equal_with(&right, &mut |step_count| self.charge(step_count))?;
                return Ok((if matches!(operator, Equal) {
                    equal
                } else {
                    !equal
                })
                .into());
            }
            LessThan | LessOrEqual | GreaterThan | GreaterOrEqual => {
                let order = self.compare(&left, &right)?.ok_or_else(operand_error)?;
                return Ok(match operator {
                    LessThan => order == Ordering::Less,
                    LessOrEqual => order != Ordering::Greater,
                    GreaterThan => order == Ordering::Greater,
                    _ => order != Ordering::Less,
                }
                .into());
            }
            In => {
                let is_member = match (&left.data, &right.data) {
                    (_, Data::List(list)) => self.list_index(list, &left)?.is_some(),
                    (Data::String(key), Data::Map(map)) => self.map_has(map, key)?,
                    (Data::String(substring), Data::String(text)) => {
                        self.string_has(text, substring)?
                    }
                    (Data::Int(integer), Data::Range(range)) => {
                        // 升序和降序的半开范围都只排除原来的终点。
                        let low = range.start.min(range.end);
                        let high = range.start.max(range.end);
                        (low..=high).contains(integer) && (range.inclusive || *integer != range.end)
                    }
                    _ => return Err(operand_error()),
                };
                return Ok(is_member.into());
            }
            Range(inclusive) => {
                return Ok(IntRange {
                    start: left.as_i64().ok_or_else(operand_error)?,
                    end: right.as_i64().ok_or_else(operand_error)?,
                    inclusive,
                }
                .into());
            }
            Add => match (&left.data, &right.data) {
                (Data::String(left_text), Data::String(right_text)) => {
                    let length = left_text
                        .len()
                        .checked_add(right_text.len())
                        .ok_or_else(|| Fault::limit("string too large"))?;
                    self.check_byte(length)?;
                    let mut text = String::with_capacity(length);
                    text.push_str(left_text);
                    text.push_str(right_text);
                    return Ok(text.into());
                }
                (Data::List(left_list), Data::List(right_list)) => {
                    let length = left_list
                        .len()
                        .checked_add(right_list.len())
                        .ok_or_else(|| Fault::limit("list too large"))?;
                    self.check_item(length)?;
                    return Ok(Value::list(
                        left_list.iter().chain(right_list.iter()).cloned(),
                    ));
                }
                _ => {}
            },
            _ => {}
        }
        numeric_binary(operator, &left, &right).ok_or_else(operand_error)?
    }
}

fn numeric_binary(operator: Binary, left: &Value, right: &Value) -> Option<RuntimeResult<Value>> {
    use Binary::*;
    if let (Some(left_number), Some(right_number)) = (left.as_i64(), right.as_i64()) {
        let result = match operator {
            Add => left_number.checked_add(right_number),
            Subtract => left_number.checked_sub(right_number),
            Multiply => left_number.checked_mul(right_number),
            Divide => return Some(divide(left_number as f64, right_number as f64)),
            Remainder if right_number == 0 => {
                return Some(Err(Fault::runtime("remainder by zero")));
            }
            Remainder => left_number.checked_rem(right_number),
            _ => return None,
        };
        return Some(
            result
                .map(Into::into)
                .ok_or_else(|| Fault::runtime("integer overflow")),
        );
    }
    let (left_number, right_number) = (left.as_f64()?, right.as_f64()?);
    let value = match operator {
        Add => left_number + right_number,
        Subtract => left_number - right_number,
        Multiply => left_number * right_number,
        Divide => return Some(divide(left_number, right_number)),
        Remainder if right_number == 0.0 => return Some(Err(Fault::runtime("remainder by zero"))),
        Remainder => left_number % right_number,
        _ => return None,
    };
    Some(finite(value))
}

fn divide(dividend: f64, divisor: f64) -> RuntimeResult<Value> {
    if divisor == 0.0 {
        return Err(Fault::runtime("division by zero"));
    }
    finite(dividend / divisor)
}
fn finite(number: f64) -> RuntimeResult<Value> {
    if number.is_finite() {
        Ok(number.into())
    } else {
        Err(Fault::runtime("floating point overflow"))
    }
}
pub(crate) fn unary(operator: Unary, value: &Value) -> RuntimeResult<Value> {
    match (operator, &value.data) {
        (Unary::Not, _) => Ok((!value.truthy()).into()),
        (Unary::Negate, Data::Int(integer)) => Ok(integer
            .checked_neg()
            .ok_or_else(|| Fault::runtime("integer overflow"))?
            .into()),
        (Unary::Negate, Data::Float(float)) => Ok((-float).into()),
        _ => Err(Fault::runtime(format!(
            "cannot negate {}",
            value.type_name()
        ))),
    }
}
