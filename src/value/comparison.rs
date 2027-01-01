//! 宿主与脚本共用的数值比较和结构相等判断。脚本调用方可按比较工作量扣费。

use std::{cmp::Ordering, collections::HashSet, convert::Infallible, sync::Arc};

use super::{Data, Value};

impl Value {
    pub(crate) fn compare_number(&self, other: &Self) -> Option<Ordering> {
        match (&self.data, &other.data) {
            (Data::Int(left), Data::Int(right)) => Some(left.cmp(right)),
            (Data::Float(left), Data::Float(right)) => left.partial_cmp(right),
            (Data::Int(left), Data::Float(right)) => compare_int_float(*left, *right),
            (Data::Float(left), Data::Int(right)) => {
                compare_int_float(*right, *left).map(Ordering::reverse)
            }
            _ => None,
        }
    }

    pub(crate) fn equal_with<E>(
        &self,
        other: &Self,
        charge: &mut impl FnMut(usize) -> Result<(), E>,
    ) -> Result<bool, E> {
        self.equal_inner(other, charge, &mut HashSet::new())
    }

    // 同一对共享子树只需比较一次，否则逐层重复引用会使结构相等比较产生指数级开销。
    fn equal_inner<E>(
        &self,
        other: &Self,
        charge: &mut impl FnMut(usize) -> Result<(), E>,
        comparison_set: &mut HashSet<(*const (), *const ())>,
    ) -> Result<bool, E> {
        charge(1)?;
        Ok(match (&self.data, &other.data) {
            (Data::Null, Data::Null) => true,
            (Data::Bool(left), Data::Bool(right)) => left == right,
            (Data::Int(_) | Data::Float(_), Data::Int(_) | Data::Float(_)) => {
                self.compare_number(other) == Some(Ordering::Equal)
            }
            (Data::Range(left), Data::Range(right)) => left == right,
            (Data::String(left), Data::String(right)) => {
                if left.len() != right.len() {
                    return Ok(false);
                }
                charge(left.len() / 32)?;
                left == right
            }
            (Data::List(left), Data::List(right)) => {
                if left.len() != right.len() {
                    return Ok(false);
                }
                if !comparison_set.insert((Arc::as_ptr(left).cast(), Arc::as_ptr(right).cast())) {
                    return Ok(true);
                }
                for (left_item, right_item) in left.iter().zip(right.iter()) {
                    if !left_item.equal_inner(right_item, charge, comparison_set)? {
                        return Ok(false);
                    }
                }
                true
            }
            (Data::Map(left), Data::Map(right)) => {
                if left.len() != right.len() {
                    return Ok(false);
                }
                if !comparison_set.insert((Arc::as_ptr(left).cast(), Arc::as_ptr(right).cast())) {
                    return Ok(true);
                }
                for ((left_key, left_value), (right_key, right_value)) in
                    left.iter().zip(right.iter())
                {
                    charge(left_key.len().min(right_key.len()) / 32)?;
                    if left_key != right_key
                        || !left_value.equal_inner(right_value, charge, comparison_set)?
                    {
                        return Ok(false);
                    }
                }
                true
            }
            (Data::Module(left), Data::Module(right)) => Arc::ptr_eq(left, right),
            (Data::Closure(left), Data::Closure(right)) => Arc::ptr_eq(left, right),
            (Data::Native(left), Data::Native(right)) => Arc::ptr_eq(left, right),
            (Data::Builtin(left), Data::Builtin(right)) => std::ptr::eq(*left, *right),
            _ => false,
        })
    }
}

fn compare_int_float(integer: i64, float: f64) -> Option<Ordering> {
    // 2^63 可用 f64 精确表示。先处理 i64 范围外的值，再分别比较整数和小数部分，
    // 可以区分 2^53 以上转成同一 f64 的相邻整数。
    if float.is_nan() {
        return None;
    }
    if float >= 9223372036854775808.0 {
        return Some(Ordering::Less);
    }
    if float < i64::MIN as f64 {
        return Some(Ordering::Greater);
    }
    let order = integer.cmp(&(float as i64));
    if order == Ordering::Equal {
        0.0_f64.partial_cmp(&float.fract())
    } else {
        Some(order)
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        let Ok(equal) = self.equal_with(other, &mut |_| Ok::<_, Infallible>(()));
        equal
    }
}
