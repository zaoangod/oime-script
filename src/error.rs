//! 编译器和虚拟机共享的诊断类型。

use std::{fmt, sync::Arc};

/// 脚本源码中的位置。行号和列号均从 1 开始。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    /// 源码行号。
    pub line: usize,
    /// 在该行中的列号，按 Unicode 标量计数，一个制表符也占一列。
    pub column: usize,
}

impl Location {
    pub(crate) const START: Self = Self { line: 1, column: 1 };
}

/// 便于宿主按出错原因处理的分类。库外进行 `match` 时需保留通配分支。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// 编译期间遇到的词法、语法或静态约束错误，例如循环外的 `break;`。
    Syntax,
    /// 执行中遇到的名称、类型、参数个数或运算错误。
    Runtime,
    /// 超出 [`Limit`](crate::Limit) 配额、固定的结构或深度上限，或部分批量操作无法预留缓冲区。
    Limit,
    /// 宿主注册的 Rust 回调返回了 `Err(String)`。
    Host,
}

/// 脚本调用者所在的位置。[`Error::trace`] 从最近的调用者向外排列。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallSite {
    /// 发起这次调用的脚本函数名，顶层代码显示为 `<module>`。
    pub function: Arc<str>,
    /// 包含调用点的源码名。
    pub source: Arc<str>,
    /// 调用指令在该源码中的位置。
    pub location: Location,
}

/// 带源码位置的编译或执行错误。`Display` 会输出源码名、行列号、消息及可用的调用栈。
///
/// ```
/// use oime_script::{Engine, Error, ErrorKind};
///
/// let engine = Engine::new();
/// let code = "fn divide(n) { return 1 / n; }\nreturn divide(0);";
/// let program = engine.compile_with_name(code, "ratio.ime")?;
/// let error = engine.run(&program).unwrap_err();
/// assert_eq!(error.kind, ErrorKind::Runtime);
/// assert_eq!(error.source_name.as_ref(), "ratio.ime");
/// assert_eq!(error.location.line, 1);
/// assert_eq!(error.trace[0].location.line, 2);
/// # Ok::<(), Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct Error {
    /// 错误类别。
    pub kind: ErrorKind,
    /// 具体原因，宿主回调错误会附带注册的函数名。
    pub message: String,
    /// 主错误位置所属的源码名。
    pub source_name: Arc<str>,
    /// 编译错误或执行失败的指令位置。尚无脚本位置时使用第 1 行第 1 列。
    pub location: Location,
    /// 除最内层脚本帧外的脚本调用点，由内向外。编译错误的调用栈为空。
    /// 内置函数和宿主回调不单独占用脚本帧。
    pub trace: Vec<CallSite>,
}

impl Error {
    pub(crate) fn new(
        kind: ErrorKind,
        source: &Arc<str>,
        location: Location,
        message: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            message: message.into(),
            source_name: source.clone(),
            location,
            trace: vec![],
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}:{}:{}: {}",
            self.source_name, self.location.line, self.location.column, self.message
        )?;
        for site in &self.trace {
            write!(
                formatter,
                "\n  at {} ({}:{}:{})",
                site.function, site.source, site.location.line, site.location.column
            )?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}
