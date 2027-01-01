//! 一次执行的工作量计费及值的边界检查。

use super::{Fault, RuntimeResult};
use crate::{Limit, MAX_VALUE_DEPTH, Value};

pub(crate) struct Budget<'a> {
    pub limit: &'a Limit,
    remaining_step_count: u64,
}

impl<'a> Budget<'a> {
    pub fn new(limit: &'a Limit) -> Self {
        Self {
            limit,
            remaining_step_count: limit.max_step,
        }
    }

    #[inline]
    pub fn charge(&mut self, step_count: usize) -> RuntimeResult<()> {
        self.remaining_step_count = self
            .remaining_step_count
            .checked_sub(step_count as u64)
            .ok_or_else(|| Fault::limit("execution step limit exceeded"))?;
        Ok(())
    }

    /// 检查单个集合的长度，并按元素或键的个数扣费。
    pub fn check_item(&mut self, count: usize) -> RuntimeResult<()> {
        if count > self.limit.max_collection_len {
            return Err(Fault::limit("collection length limit exceeded"));
        }
        self.charge(count)
    }

    /// 检查字节上限，每次调用独立按 32 字节向上取整扣费。
    pub fn check_byte(&mut self, count: usize) -> RuntimeResult<()> {
        if count > self.limit.max_string_byte {
            return Err(Fault::limit("string byte limit exceeded"));
        }
        self.charge(count.div_ceil(32))
    }

    /// 只检查值的边界。加载已有值时无需重新计算构造它的工作量。
    #[inline]
    pub fn check(&self, value: &Value) -> RuntimeResult<()> {
        let bound = value.bound();
        if bound.depth > MAX_VALUE_DEPTH {
            return Err(Fault::limit("value nesting limit exceeded"));
        }
        if bound.string_byte > self.limit.max_string_byte {
            return Err(Fault::limit("string byte limit exceeded"));
        }
        if bound.collection_len > self.limit.max_collection_len {
            return Err(Fault::limit("collection length limit exceeded"));
        }
        if bound.non_finite {
            return Err(Fault::runtime("number must be finite"));
        }
        Ok(())
    }
}
