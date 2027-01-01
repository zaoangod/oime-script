#![forbid(unsafe_code)]
// 中英文 README 和宿主指南使用仓库相对链接，Rust 示例参与文档测试。
#![cfg_attr(doctest, doc = include_str!("../README.md"))]
#![cfg_attr(doctest, doc = include_str!("../README.en.md"))]
#![cfg_attr(doctest, doc = include_str!("../docs/embedding.md"))]

//! 可嵌入 Rust 应用的脚本引擎，仅依赖 Rust 标准库。
//!
//! 用 [`Engine::eval`] 执行一次脚本并取得顶层 `return` 的值。需要重复执行时，
//! 用 [`Engine::compile_with_name`] 编译出 [`Program`]，再用 [`Engine::run`]
//! 初始化 [`Module`]。每次 [`Module::call`] 都可向导出函数传入一组新的 [`Value`]。
//!
//! [`Engine::register_fn`] 和 [`Engine::register_fn_with_arity`] 把 Rust 回调绑定为全局函数，
//! [`Engine::register_module`] 和 [`Engine::register_module_export`] 提供可由脚本 `import` 的模块。
//! 用 [`Limit`] 配置源码大小与执行预算，用 [`Error`] 读取诊断位置和脚本调用栈。
//!
//! ```
//! use oime_script::{Engine, Error};
//!
//! let engine = Engine::new();
//! let program = engine.compile_with_name("export fn twice(x) { return x * 2; }", "math.ime")?;
//! let module = engine.run(&program)?;
//! assert_eq!(module.call("twice", &[21.into()])?.as_i64(), Some(42));
//! # Ok::<(), Error>(())
//! ```

mod code;
mod compiler;
mod error;
mod lexer;
mod library;
mod parser;
mod runtime;
mod syntax;
mod value;
mod vm;

use std::{collections::BTreeMap, sync::Arc};

pub use error::{CallSite, Error, ErrorKind, Location};
pub use value::{Arity, IntRange, Value};

const MAX_NESTING: usize = 48;
const MAX_VALUE_DEPTH: usize = 64;

/// 编译和执行脚本时使用的资源上限。每次从 Rust 发起运行或调用都会获得新的步数预算，
/// 其中的脚本函数和内置函数共用这份预算。宿主回调自身的工作量由宿主管理。
/// 复合值的嵌套深度另有固定上限 64，计入列表、映射、模块和脚本闭包。
#[derive(Debug, Clone)]
pub struct Limit {
    /// 单份 UTF-8 源码的最大字节数，默认为 256 KiB。仅在编译时检查。
    pub max_source_byte: usize,
    /// 一次执行可消耗的工作单位，涵盖字节码和集合复制等批量操作，默认为 100,000。
    pub max_step: u64,
    /// 同时活跃的脚本调用帧数，默认为 64。执行模块顶层也占一帧。
    /// 内置调用单独计数，最多同时活跃 64 层。
    pub max_call_depth: usize,
    /// 每个列表的元素数或每个映射的键数上限，默认为 16,384。
    /// 模块成员数和整数范围的长度不受此项限制。将范围展开成列表时检查结果长度。
    pub max_collection_len: usize,
    /// 每个 UTF-8 字符串的最大字节数，也适用于映射键，默认为 1 MiB。
    pub max_string_byte: usize,
}

impl Default for Limit {
    fn default() -> Self {
        Self {
            max_source_byte: 256 * 1024,
            max_step: 100_000,
            max_call_depth: 64,
            max_collection_len: 16_384,
            max_string_byte: 1024 * 1024,
        }
    }
}

/// 编译好的字节码。克隆共享同一份不可变代码，可在多个 [`Engine`] 中并发运行。
/// 全局值和导入模块由执行 [`Engine::run`] 的引擎提供。
#[derive(Clone, Debug)]
pub struct Program {
    name: Arc<str>,
    entry: Value,
}

impl Program {
    /// 返回编译时使用的源码名。[`Engine::compile`] 默认使用 `<script>`。
    pub fn source_name(&self) -> &str {
        &self.name
    }
}

/// 在 [`Engine::register_module`] 的回调中构建模块。脚本通过 `import` 读取成员。
#[derive(Debug)]
pub struct ModuleBuilder {
    name: Arc<str>,
    member_map: value::ValueMap,
}

impl ModuleBuilder {
    /// 设置成员值并返回构建器，便于链式注册。同名成员会被替换。
    /// 导入模块时检查整体嵌套深度，脚本读取成员时再检查该值的大小与浮点数有效性。
    pub fn set(&mut self, name: impl Into<Arc<str>>, value: impl Into<Value>) -> &mut Self {
        self.member_map.insert(name.into(), value.into());
        self
    }

    /// 注册固定参数个数的 Rust 回调。诊断使用 `模块名.成员名` 标识回调。
    pub fn register_fn<F>(
        &mut self,
        name: impl Into<Arc<str>>,
        arity: usize,
        function: F,
    ) -> &mut Self
    where
        F: Fn(&[Value]) -> Result<Value, String> + Send + Sync + 'static,
    {
        self.register_fn_with_arity(name, Arity::Exact(arity), function)
    }

    /// 用 [`Arity`] 指定成员函数接受的实参数量。虚拟机在进入回调前检查参数个数。
    ///
    /// # Panics
    ///
    /// 若传入的 [`Arity::Range`] 满足 `min > max`，则会 panic。
    pub fn register_fn_with_arity<F>(
        &mut self,
        name: impl Into<Arc<str>>,
        arity: Arity,
        function: F,
    ) -> &mut Self
    where
        F: Fn(&[Value]) -> Result<Value, String> + Send + Sync + 'static,
    {
        let member = name.into();
        let full_name: Arc<str> = format!("{}.{member}", self.name).into();
        self.member_map
            .insert(member, Value::native(full_name, arity, function));
        self
    }
}

/// 持有宿主的全局绑定、可导入模块和 [`Limit`]。克隆引擎会取得当前绑定的快照。
/// 两张注册表分别按需复制。回调捕获的共享状态仍由各个引擎共用。
#[derive(Clone, Debug)]
pub struct Engine {
    global_map: Arc<value::ValueMap>,
    module_map: Arc<value::ValueMap>,
    limit: Limit,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// 使用默认 [`Limit`] 创建引擎。
    ///
    /// 脚本可以直接调用 `length`、`to_string`、`type`、`assert`，
    /// 也可以通过 `import` 导入 `list`、`map`、`math`、`string`。
    pub fn new() -> Self {
        Self::with_limit(Limit::default())
    }

    /// 使用给定的资源上限创建引擎，预装与 [`Engine::new`] 相同的函数和模块。
    pub fn with_limit(limit: Limit) -> Self {
        Self {
            global_map: Arc::new(library::global()),
            module_map: Arc::new(library::standard()),
            limit,
        }
    }
    /// 返回此引擎编译和执行脚本时使用的上限。
    pub fn limit(&self) -> &Limit {
        &self.limit
    }

    /// 设置脚本只读的全局值。宿主可替换同名绑定，随后初始化的模块可读取新值。
    /// 脚本需要修改时先赋给其他名称，如 `local = config; local.enabled = true;`。
    /// 全局函数也受此限制。脚本函数的形参可以与全局绑定同名。
    /// 虚拟机在读取该值时检查大小、嵌套深度和浮点数有效性。
    pub fn set_global(&mut self, name: impl Into<Arc<str>>, value: impl Into<Value>) {
        Arc::make_mut(&mut self.global_map).insert(name.into(), value.into());
    }

    /// 注册固定参数个数的全局函数。参数个数匹配后才会调用回调，回调返回的错误归为 [`ErrorKind::Host`]。
    pub fn register_fn<F>(&mut self, name: impl Into<Arc<str>>, arity: usize, function: F)
    where
        F: Fn(&[Value]) -> Result<Value, String> + Send + Sync + 'static,
    {
        self.register_fn_with_arity(name, Arity::Exact(arity), function);
    }

    /// 注册全局函数，可用 [`Arity::Range`] 或 [`Arity::AtLeast`] 接受不同数量的实参。
    ///
    /// # Panics
    ///
    /// 若传入的 [`Arity::Range`] 满足 `min > max`，则会 panic。
    pub fn register_fn_with_arity<F>(
        &mut self,
        name: impl Into<Arc<str>>,
        arity: Arity,
        function: F,
    ) where
        F: Fn(&[Value]) -> Result<Value, String> + Send + Sync + 'static,
    {
        let name = name.into();
        self.set_global(name.clone(), Value::native(name, arity, function));
    }

    /// 构建并注册一个只读模块，替换同名注册项。脚本用 `import name;` 或别名读取它。
    /// 注册时不检查名称。要让脚本能导入模块，`name` 必须是非保留字标识符，例如 `business_rules`。
    ///
    /// ```
    /// use oime_script::{Arity, Engine, Error, Value};
    ///
    /// let mut engine = Engine::new();
    /// engine.register_module("config", |module| {
    ///     module.set("fallback", "guest")
    ///         .register_fn_with_arity("first", Arity::AtLeast(1), |argument_list| {
    ///             Ok(argument_list.iter()
    ///                 .find(|value| !value.is_null())
    ///                 .cloned()
    ///                 .unwrap_or(Value::NULL))
    ///         });
    /// });
    /// let value = engine.eval("import config; return config.first(null, config.fallback);")?;
    /// assert_eq!(value.as_str(), Some("guest"));
    /// # Ok::<(), Error>(())
    /// ```
    pub fn register_module(
        &mut self,
        name: impl Into<Arc<str>>,
        build: impl FnOnce(&mut ModuleBuilder),
    ) {
        let name = name.into();
        let mut builder = ModuleBuilder {
            name: name.clone(),
            member_map: value::ValueMap::new(),
        };
        build(&mut builder);
        Arc::make_mut(&mut self.module_map)
            .insert(name.clone(), Value::module(name, builder.member_map));
    }

    /// 以指定名称注册 [`Module::export`] 中的成员，替换同名模块。
    /// [`Module::value`] 的返回值不会自动导出。模块名遵循 [`Engine::register_module`] 的导入规则。
    /// 导出的闭包保留定义时的宿主全局绑定，在其他引擎中调用时使用发起调用的引擎的限额。
    pub fn register_module_export(&mut self, name: impl Into<Arc<str>>, module: &Module) {
        let name = name.into();
        Arc::make_mut(&mut self.module_map)
            .insert(name.clone(), Value::module(name, module.export_map.clone()));
    }

    /// 移除指定的模块注册项，存在时返回 `true`。已初始化的模块仍可使用先前导入的值。
    pub fn remove_module(&mut self, name: &str) -> bool {
        Arc::make_mut(&mut self.module_map).remove(name).is_some()
    }

    /// 检查指定名称是否已注册，不校验它能否用于 `import`。
    pub fn has_module(&self, name: &str) -> bool {
        self.module_map.contains_key(name)
    }

    /// 以 `<script>` 为源码名编译。全局绑定冲突和模块查找均在运行时检查。
    pub fn compile(&self, source: &str) -> Result<Program, Error> {
        self.compile_with_name(source, "<script>")
    }
    /// 编译给定的源码文本。`name` 用于错误位置和脚本调用栈，可传入宿主读取脚本时使用的文件名。
    /// 语法错误归为 [`ErrorKind::Syntax`]，源码过大或结构超限归为 [`ErrorKind::Limit`]。
    pub fn compile_with_name(
        &self,
        source: &str,
        name: impl Into<Arc<str>>,
    ) -> Result<Program, Error> {
        let name = name.into();
        if source.len() > self.limit.max_source_byte {
            return Err(Error::new(
                ErrorKind::Limit,
                &name,
                Location::START,
                "source byte limit exceeded",
            ));
        }
        let tree = parser::parse(lexer::lex(source, &name)?, &name)?;
        let entry = Value::function(compiler::compile(&tree, &name)?, vec![], None);
        Ok(Program { name, entry })
    }

    /// 在当前环境中执行顶层语句，返回包含执行结果、导出表和环境快照的新 [`Module`]。
    /// 进入顶层或脚本函数时检查该作用域的新绑定。与只读全局名冲突会返回
    /// [`ErrorKind::Runtime`]，即使绑定所在的分支不会执行。
    /// 对同一 [`Program`] 再次调用会重新执行顶层语句。
    pub fn run(&self, program: &Program) -> Result<Module, Error> {
        let (value, export_map) = vm::execute(self, &program.entry, &[], &program.name)?;
        Ok(Module {
            engine: self.clone(),
            name: program.name.clone(),
            value,
            export_map,
        })
    }

    /// 编译并执行脚本，返回顶层 `return` 的值。省略返回值或执行到末尾时得到 [`Value::NULL`]。
    pub fn eval(&self, source: &str) -> Result<Value, Error> {
        Ok(self.run(&self.compile(source)?)?.value)
    }

    /// 用本引擎的限额调用脚本、宿主或内置函数。
    /// 直接调用其他引擎创建的脚本闭包时，先检查捕获值是否符合本次限额。
    /// 闭包仍使用定义时的全局表，其中的值在读取时检查。
    /// 进入脚本调用帧前发生的错误对闭包优先使用其定义源码名，否则使用 `<host>:1:1`。
    pub fn call(&self, function: &Value, argument_list: &[Value]) -> Result<Value, Error> {
        let origin = match &function.data {
            value::Data::Closure(closure) => closure.chunk.source.clone(),
            _ => Arc::from("<host>"),
        };
        Ok(vm::execute(self, function, argument_list, &origin)?.0)
    }
}

/// 一次 [`Engine::run`] 的结果，持有顶层返回值、导出表和初始化时的宿主环境。
/// 脚本通过 `import` 得到的模块值可用 [`Value::as_module`] 读取。
#[derive(Clone, Debug)]
pub struct Module {
    engine: Engine,
    name: Arc<str>,
    value: Value,
    export_map: value::ValueMap,
}

impl Module {
    /// 取得顶层 `return` 的值。空 `return;` 或自然执行到末尾时为 [`Value::NULL`]。
    pub fn value(&self) -> &Value {
        &self.value
    }
    /// 按名称借用已执行的 `export` 所保存的值，找不到时返回 `None`。
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.export_map.get(name)
    }
    /// 借用整个导出表，遍历时按导出名的字典序排列。每个名称保留最后一次执行 `export` 时的值。
    /// 顶层提前返回会跳过后续导出。
    pub fn export(&self) -> &BTreeMap<Arc<str>, Value> {
        &self.export_map
    }

    /// 按导出名调用函数，复用初始化好的模块。每次调用单独分配局部变量和执行预算。
    /// 名称缺失、导出值不可调用或实参数量不符时返回 [`ErrorKind::Runtime`]。
    pub fn call(&self, name: &str, argument_list: &[Value]) -> Result<Value, Error> {
        let value = self.get(name).ok_or_else(|| {
            Error::new(
                ErrorKind::Runtime,
                &self.name,
                Location::START,
                format!("unknown export '{name}'"),
            )
        })?;
        Ok(vm::execute(&self.engine, value, argument_list, &self.name)?.0)
    }
}
