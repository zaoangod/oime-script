//! 解析器与编译器共享的语法树和运算符。

use std::sync::Arc;

use crate::{Location, Value};

pub(crate) type ExpressionId = usize;
pub(crate) type Block = Vec<Statement>;

#[derive(Debug, Copy, Clone)]
pub(crate) enum Unary {
    Negate,
    Not,
}

#[derive(Debug, Copy, Clone)]
pub(crate) enum Binary {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Equal,
    NotEqual,
    LessThan,
    LessOrEqual,
    GreaterThan,
    GreaterOrEqual,
    In,
    And,
    Or,
    Coalesce,
    Range(bool),
}

impl Binary {
    pub(crate) fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Remainder => "%",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::LessThan => "<",
            Self::LessOrEqual => "<=",
            Self::GreaterThan => ">",
            Self::GreaterOrEqual => ">=",
            Self::In => "in",
            Self::And => "&&",
            Self::Or => "||",
            Self::Coalesce => "??",
            Self::Range(false) => "..",
            Self::Range(true) => "..=",
        }
    }
}

/// 表达式节点存放在平坦数组中，子节点用下标引用，释放长左结合链时也能避免递归析构。
pub(crate) struct Expression {
    pub kind: ExpressionKind,
    pub at: Location,
}

pub(crate) enum ExpressionKind {
    Literal(Value),
    Variable(Arc<str>),
    Placeholder,
    /// 保留分组边界，供连续比较、范围运算和赋值目标检查使用。
    Group(ExpressionId),
    List(Vec<ExpressionId>),
    Map(Vec<(Arc<str>, ExpressionId)>),
    Unary(Unary, ExpressionId),
    Binary(Binary, ExpressionId, ExpressionId),
    Conditional {
        condition: ExpressionId,
        then_value: ExpressionId,
        else_value: ExpressionId,
    },
    Pipe(ExpressionId, ExpressionId),
    Index(ExpressionId, ExpressionId),
    Call(ExpressionId, Vec<ExpressionId>),
    Function {
        name: Option<Arc<str>>,
        parameter_list: Vec<Arc<str>>,
        body: Block,
    },
}

pub(crate) struct Branch {
    pub condition: ExpressionId,
    pub body: Block,
    pub at: Location,
}

pub(crate) struct Statement {
    pub kind: StatementKind,
    pub at: Location,
}

#[derive(Clone)]
pub(crate) struct Binding {
    pub name: Arc<str>,
    pub at: Location,
}

pub(crate) enum StatementKind {
    Call(ExpressionId),
    Assign {
        place: ExpressionId,
        operator: Option<Binary>,
        value: ExpressionId,
    },
    Export(Binding, Option<ExpressionId>),
    Import {
        module: Arc<str>,
        alias: Binding,
    },
    If {
        branch_list: Vec<Branch>,
        otherwise: Block,
    },
    While {
        condition: ExpressionId,
        body: Block,
    },
    For {
        first: Binding,
        second: Option<Binding>,
        iterable: ExpressionId,
        body: Block,
    },
    Break,
    Continue,
    Return(Option<ExpressionId>),
}

pub(crate) struct Tree {
    pub expression_list: Vec<Expression>,
    pub root: Block,
}
