//! 创建引擎时分别安装免导入的全局库（`global`）与需 `import` 的标准库模块（`standard`）。
//! 内置回调能对批量操作计入当前执行预算。

mod global;
mod standard;

pub(crate) use standard::collection_update;

use crate::{Arity, Value, runtime::RuntimeResult, value::ValueMap, vm::Context};

pub(crate) type BuiltinCallback = fn(&mut Context<'_, '_>, &[Value]) -> RuntimeResult<Value>;

pub(crate) struct BuiltinFunction {
    pub name: &'static str,
    pub arity: Arity,
    pub call: BuiltinCallback,
}

pub(crate) fn global() -> ValueMap {
    global::build()
}

pub(crate) fn standard() -> ValueMap {
    standard::build()
}
