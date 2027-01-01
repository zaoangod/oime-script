//! 编译器生成、虚拟机执行的栈式字节码。每条指令保留对应的源码位置。

use std::sync::Arc;

use crate::{
    Location, Value,
    syntax::{Binary, Unary},
};

#[derive(Clone, Copy)]
pub(crate) enum BranchCondition {
    Falsy,
    Truthy,
    NotNull,
}

impl BranchCondition {
    pub(crate) fn short_circuit(operator: Binary) -> Option<Self> {
        match operator {
            Binary::And => Some(Self::Falsy),
            Binary::Or => Some(Self::Truthy),
            Binary::Coalesce => Some(Self::NotNull),
            _ => None,
        }
    }
}

pub(crate) enum Opcode {
    Constant(Value),
    Local(usize),
    Global(Arc<str>),
    Store(usize),
    /// 只扣一步，不改变栈。省略管道的存取时各留一条，保留原有步数和诊断位置。
    Charge,
    /// 释放本级管道的临时槽位，保留栈顶结果。清理操作不消耗步数。
    ClearPipe(usize),
    Export(Arc<str>),
    Import(Arc<str>),
    Pop,
    Duplicate,
    Unary(Unary),
    Binary(Binary),
    List(usize),
    Map(Arc<[Arc<str>]>),
    Index,
    Update {
        slot: usize,
        key_count: usize,
        operator: Option<Binary>,
    },
    Closure(Arc<Chunk>),
    Call(usize),
    Return,
    Jump(usize),
    Branch {
        condition: BranchCondition,
        target: usize,
    },
    EnterFor {
        use_pair: bool,
    },
    Next {
        slot: usize,
        second: Option<usize>,
        end: usize,
    },
    ExitFor,
}

impl Opcode {
    pub(crate) fn should_charge_step(&self) -> bool {
        !matches!(self, Self::ClearPipe(_))
    }
}

pub(crate) struct Instruction {
    pub opcode: Opcode,
    pub at: Location,
}

pub(crate) struct Chunk {
    pub source: Arc<str>,
    pub name: Arc<str>,
    pub arity: usize,
    pub local_name_list: Vec<Arc<str>>,
    /// 需在入帧时检查的局部绑定，按源码顺序保存槽位及首次绑定的位置。
    pub binding_list: Vec<(usize, Location)>,
    pub self_slot: Option<usize>,
    /// 按捕获顺序保存（定义处的局部槽位，新调用帧的局部槽位）。
    pub capture_slot_list: Vec<(usize, usize)>,
    pub code: Vec<Instruction>,
}
