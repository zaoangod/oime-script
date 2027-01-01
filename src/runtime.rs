//! 虚拟机的值运算、路径更新及迭代器。复制集合、处理文本等批量操作会消耗当前执行预算。

mod budget;
mod iterator;
mod operation;
mod update;

use crate::ErrorKind;

pub(crate) use budget::Budget;
pub(crate) use iterator::ValueIterator;
pub(crate) use operation::unary;

pub(crate) struct Fault(pub ErrorKind, pub String);
pub(crate) type RuntimeResult<T> = Result<T, Fault>;

impl Fault {
    pub fn runtime(message: impl Into<String>) -> Self {
        Self(ErrorKind::Runtime, message.into())
    }

    #[cold]
    pub fn limit(message: &str) -> Self {
        Self(ErrorKind::Limit, message.into())
    }
}
