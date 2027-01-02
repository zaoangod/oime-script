//! 创建引擎时分别安装免导入的全局库（`global`）与需 `import` 的标准库模块（`standard`）。
//! 各库用静态表声明函数全名、参数数量和回调。内置回调与脚本共用执行预算。

mod global;
mod standard;

pub(crate) use standard::collection_update;

use std::sync::Arc;

use crate::{Arity, Value, runtime::RuntimeResult, value::ValueMap, vm::Context};

type BuiltinCallback = fn(&mut Context<'_, '_>, &[Value]) -> RuntimeResult<Value>;

pub(crate) struct BuiltinFunction {
    pub name: &'static str,
    pub arity: Arity,
    pub call: BuiltinCallback,
}

const fn builtin(name: &'static str, arity: Arity, call: BuiltinCallback) -> BuiltinFunction {
    BuiltinFunction { name, arity, call }
}

// 注册时取全名的最后一段作为键。函数值保留静态对象，供诊断、相等比较和集合更新使用。
fn function_map(function_list: &[&'static BuiltinFunction]) -> ValueMap {
    function_list
        .iter()
        .map(|&function| {
            let name = function
                .name
                .rsplit_once('.')
                .map_or(function.name, |(_, member)| member);
            (Arc::from(name), Value::builtin(function))
        })
        .collect()
}

pub(crate) fn global() -> ValueMap {
    function_map(global::FUNCTION_LIST)
}

pub(crate) fn standard() -> ValueMap {
    standard::build()
}
