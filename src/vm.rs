//! 在共享操作数栈上解释字节码。脚本间调用通过压入新帧继续同一个执行循环。
//! 高阶内置函数通过 `Context::call` 重入虚拟机，执行到回调返回，共用原有的帧栈和预算。

use std::sync::Arc;

use crate::{
    Arity, CallSite, Engine, Error, ErrorKind, Location, Value,
    code::{BranchCondition, Chunk, Opcode},
    library::{BuiltinFunction, collection_update},
    runtime::{Budget, Fault, RuntimeResult, ValueIterator, unary},
    value::{Closure, Data, ValueMap},
};

/// 同时活跃的内置调用数上限。高阶内置函数等待回调返回时会占用 Rust 栈。
const MAX_BUILTIN_DEPTH: usize = 64;

/// 供内置函数访问当前执行预算并回调脚本/宿主函数的受限上下文。
pub(crate) struct Context<'vm, 'engine> {
    vm: &'vm mut VirtualMachine<'engine>,
}

impl<'engine> Context<'_, 'engine> {
    pub(crate) fn budget(&mut self) -> &mut Budget<'engine> {
        &mut self.vm.budget
    }

    pub(crate) fn call(
        &mut self,
        function: &Value,
        argument_list: &[Value],
    ) -> RuntimeResult<Value> {
        self.vm.call(function, argument_list)
    }
}

struct Frame {
    chunk: Arc<Chunk>,
    global_map: Option<Arc<ValueMap>>,
    instruction_index: usize,
    // 调用者保留的栈长度。Return 恢复此边界后只压入一个返回值。
    base: usize,
    // None 表示所在分支尚未初始化该槽位，Some(Value::NULL) 是有效的脚本值。
    local_slot_list: Vec<Option<Value>>,
    loop_stack: Vec<ValueIterator>,
}

impl Frame {
    // 顶层入口取当前引擎的全局表，运行中创建的闭包沿用定义帧的快照。
    fn global_map<'a>(&'a self, engine: &'a Engine) -> &'a Arc<ValueMap> {
        self.global_map.as_ref().unwrap_or(&engine.global_map)
    }

    fn location(&self) -> Location {
        // 取指后已递增指令下标，诊断应指向刚执行的指令或发起调用的位置。
        self.chunk
            .code
            .get(self.instruction_index.saturating_sub(1))
            .map_or(Location::START, |instruction| instruction.at)
    }

    // 无回调的集合更新可以提前释放即将被覆盖的引用，让独占容器复用存储。
    // 只查看连续的管道清理和紧随其后的一次写入，不能越过其他指令。
    fn release_input_before_store(&mut self, input: &Value) {
        for instruction in &self.chunk.code[self.instruction_index..] {
            let slot = match instruction.opcode {
                Opcode::ClearPipe(slot) | Opcode::Store(slot) => slot,
                _ => break,
            };
            if let Some(original) = &self.local_slot_list[slot]
                && original.has_same_collection_storage(input)
            {
                self.local_slot_list[slot] = None;
            }
            if matches!(instruction.opcode, Opcode::Store(_)) {
                break;
            }
        }
    }
}

pub(crate) fn execute(
    engine: &Engine,
    function: &Value,
    argument_list: &[Value],
    origin: &Arc<str>,
) -> Result<(Value, ValueMap), Error> {
    let mut machine = VirtualMachine {
        engine,
        budget: Budget::new(&engine.limit),
        stack: vec![],
        frame_stack: vec![],
        binding_error_at: None,
        spare_slot_list: Vec::new(),
        builtin_depth: 0,
        export_map: ValueMap::new(),
    };
    let value = machine
        .call(function, argument_list)
        .map_err(|fault| machine.diagnostic(fault, origin))?;
    Ok((value, machine.export_map))
}

struct VirtualMachine<'a> {
    engine: &'a Engine,
    budget: Budget<'a>,
    stack: Vec<Value>,
    frame_stack: Vec<Frame>,
    // 全局名冲突发生在首条指令执行前，位置由绑定本身提供。
    binding_error_at: Option<Location>,
    // 仅在本次执行中复用一块已清空的局部槽位缓冲区。
    spare_slot_list: Vec<Option<Value>>,
    builtin_depth: usize,
    export_map: ValueMap,
}

impl VirtualMachine<'_> {
    fn frame(&mut self) -> &mut Frame {
        self.frame_stack.last_mut().expect("active bytecode frame")
    }
    fn pop(&mut self) -> Value {
        self.stack.pop().expect("compiler stack invariant")
    }
    fn top(&self) -> &Value {
        self.stack.last().expect("compiler stack invariant")
    }
    fn tail(&mut self, count: usize) -> Vec<Value> {
        self.stack.split_off(self.stack.len() - count)
    }
    fn push(&mut self, value: Value) -> RuntimeResult<()> {
        self.budget.check(&value)?;
        self.stack.push(value);
        Ok(())
    }
    fn diagnostic(&self, fault: Fault, fallback: &Arc<str>) -> Error {
        let mut stack = self.frame_stack.iter().rev();
        let mut error = if let Some(frame) = stack.next() {
            let at = self.binding_error_at.unwrap_or_else(|| frame.location());
            Error::new(fault.0, &frame.chunk.source, at, fault.1)
        } else {
            Error::new(fault.0, fallback, Location::START, fault.1)
        };
        error.trace = stack
            .map(|frame| CallSite {
                function: frame.chunk.name.clone(),
                source: frame.chunk.source.clone(),
                location: frame.location(),
            })
            .collect();
        error
    }

    fn prepare_call(
        &mut self,
        name: &str,
        arity: Arity,
        argument_list: &[Value],
    ) -> RuntimeResult<()> {
        if !arity.is_valid_count(argument_list.len()) {
            return Err(Fault::runtime(format!(
                "{name} expects {}, got {}",
                arity.describe(),
                argument_list.len()
            )));
        }
        self.budget.charge(1 + argument_list.len())?;
        for argument in argument_list {
            self.budget.check(argument)?;
        }
        Ok(())
    }

    fn push_frame(
        &mut self,
        function: &Value,
        closure: &Closure,
        argument_list: &[Value],
    ) -> RuntimeResult<()> {
        if self.frame_stack.len() >= self.budget.limit.max_call_depth {
            return Err(Fault::limit("script call depth limit exceeded"));
        }
        let count = closure.chunk.local_name_list.len();
        self.budget.charge(count)?;
        let mut local_slot_list = if count > 0 && self.spare_slot_list.capacity() >= count {
            let mut local_slot_list = std::mem::take(&mut self.spare_slot_list);
            local_slot_list.resize(count, None);
            local_slot_list
        } else {
            vec![None; count]
        };
        for (slot, argument) in local_slot_list.iter_mut().zip(argument_list) {
            *slot = Some(argument.clone());
        }
        for ((_, slot), value) in closure
            .chunk
            .capture_slot_list
            .iter()
            .zip(&closure.capture_list)
        {
            local_slot_list[*slot] = value.clone();
        }
        if let Some(slot) = closure.chunk.self_slot {
            local_slot_list[slot] = Some(function.clone());
        }
        // 仅为不同于当前引擎的全局快照增加引用。除自引用槽位外，帧无需保留闭包本身，
        // 临时闭包的捕获值可随局部槽位被覆盖而释放。
        let global_map = closure
            .global_map
            .as_ref()
            .filter(|global_map| !Arc::ptr_eq(global_map, &self.engine.global_map))
            .cloned();
        // 先入栈以保留被调函数的源码和调用链。每个新绑定随槽位计费，只检查一次。
        self.frame_stack.push(Frame {
            chunk: closure.chunk.clone(),
            global_map,
            instruction_index: 0,
            base: self.stack.len(),
            local_slot_list,
            loop_stack: vec![],
        });
        let frame = self.frame_stack.last().unwrap();
        let global_map = frame.global_map(self.engine);
        for &(slot, at) in &frame.chunk.binding_list {
            let name = &frame.chunk.local_name_list[slot];
            if global_map.contains_key(name) {
                self.binding_error_at = Some(at);
                return Err(Fault::runtime(format!(
                    "cannot assign to read-only global variable '{name}'"
                )));
            }
        }
        Ok(())
    }

    fn prepare_builtin(
        &mut self,
        builtin: &BuiltinFunction,
        argument_list: &[Value],
    ) -> RuntimeResult<()> {
        if self.builtin_depth >= MAX_BUILTIN_DEPTH {
            return Err(Fault::limit("builtin call depth limit exceeded"));
        }
        self.prepare_call(builtin.name, builtin.arity, argument_list)
    }

    fn invoke_with_input_transfer(
        &mut self,
        function: &Value,
        argument_list: &mut [Value],
    ) -> RuntimeResult<()> {
        let Data::Builtin(builtin) = function.data else {
            return self.invoke(function, argument_list);
        };
        let Some(update) = collection_update(builtin) else {
            return self.invoke(function, argument_list);
        };
        self.prepare_builtin(builtin, argument_list)?;
        let input = std::mem::take(&mut argument_list[0]);
        self.frame().release_input_before_store(&input);
        let result = update(&mut self.budget, input, &argument_list[1..])?;
        self.push(result)
    }

    fn invoke(&mut self, function: &Value, argument_list: &[Value]) -> RuntimeResult<()> {
        self.budget.check(function)?;
        match &function.data {
            Data::Closure(closure) => {
                self.prepare_call(
                    &closure.chunk.name,
                    Arity::Exact(closure.chunk.arity),
                    argument_list,
                )?;
                self.push_frame(function, closure, argument_list)?;
            }
            Data::Native(native) => {
                self.prepare_call(&native.name, native.arity, argument_list)?;
                let value = (native.call)(argument_list).map_err(|message| {
                    Fault(ErrorKind::Host, format!("{}: {message}", native.name))
                })?;
                self.push(value)?;
            }
            Data::Builtin(builtin) => {
                self.prepare_builtin(builtin, argument_list)?;
                self.builtin_depth += 1;
                let result = (builtin.call)(&mut Context { vm: self }, argument_list);
                self.builtin_depth -= 1;
                let value = result?;
                self.push(value)?;
            }
            _ => {
                return Err(Fault::runtime(format!(
                    "{} is not callable",
                    function.type_name()
                )));
            }
        }
        Ok(())
    }

    fn call(&mut self, function: &Value, argument_list: &[Value]) -> RuntimeResult<Value> {
        // 内置函数同步等待回调结果。停在进入本次调用前的深度，把外层帧留给原执行循环。
        let caller_depth = self.frame_stack.len();
        self.invoke(function, argument_list)?;
        while self.frame_stack.len() > caller_depth {
            self.step()?;
        }
        Ok(self.pop())
    }

    fn step(&mut self) -> RuntimeResult<()> {
        let frame = self.frame_stack.last_mut().expect("active bytecode frame");
        let opcode = &frame.chunk.code[frame.instruction_index].opcode;
        frame.instruction_index += 1;
        if opcode.should_charge_step() {
            self.budget.charge(1)?;
        }
        // 只在值进入操作数栈、导出表或闭包时取得所有权。
        match *opcode {
            Opcode::Constant(ref value) => {
                let value = value.clone();
                self.push(value)?;
            }
            Opcode::Local(slot) => {
                let value = frame.local_slot_list[slot].clone().ok_or_else(|| {
                    Fault::runtime(format!(
                        "variable '{}' is uninitialized",
                        frame.chunk.local_name_list[slot]
                    ))
                })?;
                // 参数、捕获值和写入槽位的值已通过本次执行的边界检查。
                self.stack.push(value);
            }
            Opcode::Global(ref name) => {
                let value = frame
                    .global_map(self.engine)
                    .get(name)
                    .ok_or_else(|| Fault::runtime(format!("unknown name '{name}'")))?
                    .clone();
                self.push(value)?;
            }
            Opcode::Store(slot) => {
                let value = self.pop();
                self.frame().local_slot_list[slot] = Some(value);
            }
            Opcode::Charge => {}
            Opcode::ClearPipe(slot) => frame.local_slot_list[slot] = None,
            Opcode::Export(ref name) => {
                let name = name.clone();
                let value = self.pop();
                self.export_map.insert(name, value);
            }
            Opcode::Import(ref name) => {
                let module = self
                    .engine
                    .module_map
                    .get(name)
                    .ok_or_else(|| Fault::runtime(format!("unknown module '{name}'")))?
                    .clone();
                self.push(module)?;
            }
            Opcode::Pop => {
                self.pop();
            }
            Opcode::Duplicate => {
                self.stack.push(self.top().clone());
            }
            Opcode::Unary(operator) => {
                let value = unary(operator, &self.pop())?;
                self.push(value)?;
            }
            Opcode::Binary(operator) => {
                let right = self.pop();
                let left = self.pop();
                let value = self.budget.binary(operator, left, right)?;
                self.push(value)?;
            }
            Opcode::List(count) => {
                self.budget.check_item(count)?;
                let value_list = self.tail(count);
                self.push(value_list.into())?;
            }
            Opcode::Map(ref key_list) => {
                self.budget.check_item(key_list.len())?;
                for key in key_list.iter() {
                    self.budget.check_byte(key.len())?;
                }
                let value_iter = self.stack.drain(self.stack.len() - key_list.len()..);
                let map = key_list.iter().cloned().zip(value_iter).collect();
                self.push(Value::from_map(map))?;
            }
            Opcode::Index => {
                let key = self.pop();
                let object = self.pop();
                let value = self.budget.index(&object, &key)?;
                self.push(value)?;
            }
            Opcode::Update {
                slot,
                key_count,
                operator,
            } => {
                let right_value = self.pop();
                // 键与右侧都已求值，释放原槽对根容器的引用，使独占值可复用存储。
                // 更新失败会结束本次执行。
                self.frame().local_slot_list[slot] = None;
                let mut path = self.stack.drain(self.stack.len() - key_count - 1..);
                let root = path.next().expect("assignment root");
                let new_root = self.budget.update(root, path, operator, right_value)?;
                self.frame().local_slot_list[slot] = Some(new_root);
            }
            Opcode::Closure(ref chunk) => {
                self.budget.charge(chunk.capture_slot_list.len())?;
                let capture_list = chunk
                    .capture_slot_list
                    .iter()
                    .map(|(parent, _)| frame.local_slot_list[*parent].clone())
                    .collect();
                let global_map = frame.global_map(self.engine).clone();
                let function = Value::function(chunk.clone(), capture_list, Some(global_map));
                self.push(function)?;
            }
            // 常见调用直接在栈上组装实参，省去 split_off 的临时分配。
            Opcode::Call(0) => {
                let function = self.pop();
                self.invoke(&function, &[])?;
            }
            Opcode::Call(1) => {
                let argument = self.pop();
                let function = self.pop();
                self.invoke(&function, &[argument])?;
            }
            Opcode::Call(2) => {
                let second = self.pop();
                let first = self.pop();
                let function = self.pop();
                self.invoke_with_input_transfer(&function, &mut [first, second])?;
            }
            Opcode::Call(3) => {
                let third = self.pop();
                let second = self.pop();
                let first = self.pop();
                let function = self.pop();
                self.invoke_with_input_transfer(&function, &mut [first, second, third])?;
            }
            Opcode::Call(count) => {
                let argument_list = self.tail(count);
                let function = self.pop();
                self.invoke(&function, &argument_list)?;
            }
            Opcode::Return => {
                let value = self.pop();
                let frame = self.frame_stack.pop().unwrap();
                self.stack.truncate(frame.base);
                if (!self.frame_stack.is_empty() || self.builtin_depth > 0)
                    && frame.local_slot_list.capacity() > self.spare_slot_list.capacity()
                {
                    let mut local_slot_list = frame.local_slot_list;
                    local_slot_list.clear();
                    self.spare_slot_list = local_slot_list;
                }
                self.stack.push(value);
            }
            Opcode::Jump(target) => frame.instruction_index = target,
            Opcode::Branch { condition, target } => {
                let value = self.pop();
                let jump = match condition {
                    BranchCondition::Falsy => !value.truthy(),
                    BranchCondition::Truthy => value.truthy(),
                    BranchCondition::NotNull => !value.is_null(),
                };
                if jump {
                    self.frame().instruction_index = target;
                }
            }
            Opcode::EnterFor { use_pair } => {
                let iterator = ValueIterator::new(self.pop(), use_pair, &mut self.budget)?;
                self.frame().loop_stack.push(iterator);
            }
            Opcode::Next { slot, second, end } => {
                let iterator = self.frame().loop_stack.last_mut().unwrap();
                if let Some(second_slot) = second {
                    if let Some((first_value, second_value)) = iterator.next_pair() {
                        self.budget.check(&first_value)?;
                        self.budget.check(&second_value)?;
                        let frame = self.frame();
                        frame.local_slot_list[slot] = Some(first_value);
                        frame.local_slot_list[second_slot] = Some(second_value);
                    } else {
                        self.frame().instruction_index = end;
                    }
                } else if let Some(value) = iterator.next() {
                    self.budget.check(&value)?;
                    self.frame().local_slot_list[slot] = Some(value);
                } else {
                    self.frame().instruction_index = end;
                }
            }
            Opcode::ExitFor => {
                self.frame().loop_stack.pop().unwrap();
            }
        }
        Ok(())
    }
}
