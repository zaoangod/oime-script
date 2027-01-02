//! 将语法树编译为栈式字节码，解析局部变量、闭包捕获和控制流跳转。

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use crate::{
    Error, ErrorKind, Location, MAX_NESTING, Value,
    code::{BranchCondition, Chunk, Instruction, Opcode},
    syntax::{Binary, Block, Branch, ExpressionId, ExpressionKind, Statement, StatementKind, Tree},
};

/// 单条左结合表达式链及 `if`/`else if` 条件分支链的编译上限。
const MAX_CHAIN: usize = 512;

struct Loop {
    start: usize,
    break_list: Vec<usize>,
}

struct PipeBinding {
    slot: usize,
    has_placeholder: bool,
}

/// 每个函数独立维护局部槽位和循环跳转，顶层脚本也作为一个函数编译。
struct Unit {
    chunk: Chunk,
    slot_map: HashMap<Arc<str>, usize>,
    /// 无同名形参时为具名函数预留自引用槽位。解析到该绑定的读取后才设置 chunk.self_slot。
    self_slot_candidate: Option<usize>,
    /// 当前作用域内不可重赋值的只读绑定（如顶层 `import` 的模块）。
    read_only_set: HashSet<Arc<str>>,
    loop_stack: Vec<Loop>,
    /// 当前活跃的管道槽位栈；仅在所属函数内有效，嵌套管道按深度隔离。
    pipe_stack: Vec<PipeBinding>,
    /// 可复用的隐藏管道槽位池（按嵌套深度索引），扁平管道链复用同一槽位。
    pipe_pool: Vec<usize>,
}

impl Unit {
    fn new(name: Arc<str>, source: Arc<str>, parameter_list: &[Arc<str>]) -> Self {
        let slot_map = parameter_list
            .iter()
            .enumerate()
            .map(|(index, parameter)| (parameter.clone(), index))
            .collect();
        Self {
            chunk: Chunk {
                name,
                source,
                arity: parameter_list.len(),
                local_name_list: parameter_list.to_vec(),
                binding_list: vec![],
                self_slot: None,
                capture_slot_list: vec![],
                code: vec![],
            },
            slot_map,
            self_slot_candidate: None,
            read_only_set: HashSet::new(),
            loop_stack: vec![],
            pipe_stack: vec![],
            pipe_pool: vec![],
        }
    }
    // 形参已在建表时加入。捕获和递归自引用沿用已有绑定，不重复检查全局名。
    fn bind(&mut self, name: &Arc<str>, at: Option<Location>) -> usize {
        if let Some(slot) = self.slot_map.get(name) {
            return *slot;
        }
        let slot = self.chunk.local_name_list.len();
        self.slot_map.insert(name.clone(), slot);
        self.chunk.local_name_list.push(name.clone());
        if let Some(at) = at {
            self.chunk.binding_list.push((slot, at));
        }
        slot
    }
    fn allocate_pipe_slot(&mut self) -> usize {
        let depth = self.pipe_stack.len();
        if let Some(&slot) = self.pipe_pool.get(depth) {
            return slot;
        }
        let slot = self.chunk.local_name_list.len();
        self.chunk.local_name_list.push(Arc::from("<pipe>"));
        self.pipe_pool.push(slot);
        slot
    }
}

pub(crate) fn compile(tree: &Tree, name: &Arc<str>) -> Result<Arc<Chunk>, Error> {
    let unit = Unit::new("<module>".into(), name.clone(), &[]);
    let mut compiler = Compiler {
        tree,
        unit_stack: vec![unit],
        chain: Vec::new(),
    };
    let mut has_non_import = false;
    for statement in &tree.root {
        if matches!(statement.kind, StatementKind::Import { .. }) {
            if has_non_import {
                return Err(compiler.error(
                    statement.at,
                    "import statements must appear at the start of the script",
                ));
            }
        } else {
            has_non_import = true;
        }
        compiler.compile_statement(statement, 0)?;
    }
    // 脚本自然执行到末尾时默认返回 null。
    compiler.emit(Opcode::Constant(Value::NULL), Location::START);
    compiler.emit(Opcode::Return, Location::START);
    Ok(Arc::new(compiler.unit_stack.pop().unwrap().chunk))
}

struct Compiler<'a> {
    tree: &'a Tree,
    unit_stack: Vec<Unit>,
    /// 各条表达式链复用同一工作栈，嵌套编译只处理自己的部分。
    chain: Vec<ExpressionId>,
}

impl Compiler<'_> {
    fn unit(&mut self) -> &mut Unit {
        self.unit_stack.last_mut().unwrap()
    }
    fn instruction_index(&self) -> usize {
        self.unit_stack.last().unwrap().chunk.code.len()
    }
    fn emit(&mut self, opcode: Opcode, at: Location) -> usize {
        let instruction_index = self.instruction_index();
        self.unit().chunk.code.push(Instruction { opcode, at });
        instruction_index
    }
    fn patch(&mut self, site: usize, target: usize) {
        match &mut self.unit().chunk.code[site].opcode {
            Opcode::Jump(jump_target)
            | Opcode::Branch {
                target: jump_target,
                ..
            }
            | Opcode::Next {
                end: jump_target, ..
            } => *jump_target = target,
            _ => unreachable!("compiler emitted a non-jump patch site"),
        }
    }
    fn error(&self, at: Location, message: &str) -> Error {
        Error::new(
            ErrorKind::Syntax,
            &self.unit_stack[0].chunk.source,
            at,
            message,
        )
    }
    fn limit_error(&self, at: Location, message: &str) -> Error {
        Error::new(
            ErrorKind::Limit,
            &self.unit_stack[0].chunk.source,
            at,
            message,
        )
    }
    fn ensure_writable(&self, name: &Arc<str>, at: Location) -> Result<(), Error> {
        if self.unit_stack.last().unwrap().read_only_set.contains(name) {
            return Err(self.error(at, &format!("cannot reassign imported module '{name}'")));
        }
        Ok(())
    }

    /// 沿嵌套函数逐级建立捕获槽位，使内层闭包能从直接父帧取得祖先的变量。
    fn resolve(&mut self, level: usize, name: &Arc<str>) -> Option<usize> {
        let unit = &mut self.unit_stack[level];
        if let Some(&slot) = unit.slot_map.get(name) {
            if unit.self_slot_candidate == Some(slot) {
                unit.chunk.self_slot = Some(slot);
            }
            return Some(slot);
        }
        let parent = self.resolve(level.checked_sub(1)?, name)?;
        let unit = &mut self.unit_stack[level];
        let slot = unit.bind(name, None);
        unit.chunk.capture_slot_list.push((parent, slot));
        Some(slot)
    }
    fn read(&mut self, name: &Arc<str>, at: Location) {
        let opcode = match self.resolve(self.unit_stack.len() - 1, name) {
            Some(slot) => Opcode::Local(slot),
            None => Opcode::Global(name.clone()),
        };
        self.emit(opcode, at);
    }
    fn block(&mut self, block: &Block, depth: usize) -> Result<(), Error> {
        for statement in block {
            self.compile_statement(statement, depth)?;
        }
        Ok(())
    }

    fn compile_statement(&mut self, statement: &Statement, depth: usize) -> Result<(), Error> {
        let at = statement.at;
        if depth >= MAX_NESTING {
            return Err(self.limit_error(at, "expression nesting limit exceeded"));
        }
        let next_depth = depth + 1;
        match &statement.kind {
            StatementKind::If {
                branch_list,
                otherwise,
            } => self.compile_if(branch_list, otherwise, next_depth)?,
            StatementKind::Assign {
                place,
                operator,
                value,
            } => {
                self.assign(*place, *operator, *value, at, next_depth)?;
            }
            StatementKind::Export(binding, value) => {
                let name = &binding.name;
                if self.unit_stack.len() > 1 || depth > 0 {
                    return Err(self.error(at, "export is only valid at module top level"));
                }
                if let Some(value) = value {
                    self.ensure_writable(name, at)?;
                    self.compile_expression(*value, Some(name), next_depth)?;
                    let slot = self.unit().bind(name, Some(binding.at));
                    self.emit(Opcode::Duplicate, at);
                    self.emit(Opcode::Store(slot), at);
                } else {
                    self.read(name, at);
                }
                self.emit(Opcode::Export(name.clone()), at);
            }
            StatementKind::Import { module, alias } => {
                if self.unit_stack.len() > 1 || depth > 0 {
                    return Err(self.error(at, "import is only valid at module top level"));
                }
                if self.unit().read_only_set.contains(&alias.name) {
                    return Err(
                        self.error(at, &format!("duplicate import binding '{}'", alias.name))
                    );
                }
                self.emit(Opcode::Import(module.clone()), at);
                let slot = self.unit().bind(&alias.name, Some(alias.at));
                self.unit().read_only_set.insert(alias.name.clone());
                self.emit(Opcode::Store(slot), at);
            }
            StatementKind::While { condition, body } => {
                self.begin_loop();
                let exit = self.compile_condition(*condition, at, next_depth)?;
                self.loop_body(exit, body, false, at, next_depth)?;
            }
            StatementKind::For {
                first,
                second,
                iterable,
                body,
            } => {
                self.ensure_writable(&first.name, at)?;
                if let Some(second) = second {
                    self.ensure_writable(&second.name, at)?;
                }
                self.compile_expression(*iterable, None, next_depth)?;
                self.emit(
                    Opcode::EnterFor {
                        use_pair: second.is_some(),
                    },
                    at,
                );
                let slot = self.unit().bind(&first.name, Some(first.at));
                let second_slot = second
                    .as_ref()
                    .map(|binding| self.unit().bind(&binding.name, Some(binding.at)));
                self.begin_loop();
                let exit = self.emit(
                    Opcode::Next {
                        slot,
                        second: second_slot,
                        end: 0,
                    },
                    at,
                );
                self.loop_body(exit, body, true, at, next_depth)?;
            }
            StatementKind::Break | StatementKind::Continue => {
                let Some(current) = self.unit().loop_stack.last() else {
                    return Err(self.error(at, "loop control used outside a loop"));
                };
                let start = current.start;
                if matches!(statement.kind, StatementKind::Break) {
                    let site = self.emit(Opcode::Jump(0), at);
                    self.unit()
                        .loop_stack
                        .last_mut()
                        .unwrap()
                        .break_list
                        .push(site);
                } else {
                    self.emit(Opcode::Jump(start), at);
                }
            }
            StatementKind::Return(value) => {
                if let Some(value) = value {
                    self.compile_expression(*value, None, next_depth)?;
                } else {
                    self.emit(Opcode::Constant(Value::NULL), at);
                }
                self.emit(Opcode::Return, at);
            }
            StatementKind::Call(expression) => {
                self.compile_expression(*expression, None, depth)?;
                self.emit(Opcode::Pop, at);
            }
        }
        Ok(())
    }

    /// 条件为假时跳转，由调用方回填跳转目标。
    fn compile_condition(
        &mut self,
        condition: ExpressionId,
        at: Location,
        depth: usize,
    ) -> Result<usize, Error> {
        self.compile_expression(condition, None, depth)?;
        Ok(self.emit(
            Opcode::Branch {
                condition: BranchCondition::Falsy,
                target: 0,
            },
            at,
        ))
    }

    fn compile_if(
        &mut self,
        branch_list: &[Branch],
        otherwise: &Block,
        depth: usize,
    ) -> Result<(), Error> {
        if let Some(overflow) = branch_list.get(MAX_CHAIN) {
            return Err(self.limit_error(overflow.at, "if/else-if chain limit exceeded"));
        }
        let mut exit_jump_list = Vec::new();
        for (index, branch) in branch_list.iter().enumerate() {
            let skip = self.compile_condition(branch.condition, branch.at, depth)?;
            self.block(&branch.body, depth)?;
            if index + 1 < branch_list.len() || !otherwise.is_empty() {
                exit_jump_list.push(self.emit(Opcode::Jump(0), branch.at));
            }
            self.patch(skip, self.instruction_index());
        }
        self.block(otherwise, depth)?;
        let end = self.instruction_index();
        for site in exit_jump_list {
            self.patch(site, end);
        }
        Ok(())
    }

    fn compile_expression(
        &mut self,
        expression_id: ExpressionId,
        label: Option<&Arc<str>>,
        depth: usize,
    ) -> Result<(), Error> {
        let node = &self.tree.expression_list[expression_id];
        let at = node.at;
        if depth >= MAX_NESTING {
            return Err(self.limit_error(at, "expression nesting limit exceeded"));
        }
        let next_depth = depth + 1;
        match &node.kind {
            ExpressionKind::Literal(value) => {
                self.emit(Opcode::Constant(value.clone()), at);
            }
            ExpressionKind::Variable(name) => self.read(name, at),
            ExpressionKind::Placeholder => {
                let Some(pipe) = self.unit().pipe_stack.last_mut() else {
                    let message = if self
                        .unit_stack
                        .iter()
                        .any(|unit| !unit.pipe_stack.is_empty())
                    {
                        "cannot capture an outer pipe placeholder '$' in a function. \
                         Save the input in a variable first"
                    } else {
                        "'$' can only be used on the right-hand side of '|>'"
                    };
                    return Err(self.error(at, message));
                };
                pipe.has_placeholder = true;
                let slot = pipe.slot;
                self.emit(Opcode::Local(slot), at);
            }
            // 透传 label，使 `x = (() => 1);` 仍能借用变量名显示诊断；括号嵌套深度已在词法阶段限制。
            ExpressionKind::Group(inner) => self.compile_expression(*inner, label, depth)?,
            ExpressionKind::List(item_list) => {
                for &item in item_list {
                    self.compile_expression(item, None, next_depth)?;
                }
                self.emit(Opcode::List(item_list.len()), at);
            }
            ExpressionKind::Map(pair_list) => {
                for (_, value) in pair_list {
                    self.compile_expression(*value, None, next_depth)?;
                }
                let key_list = pair_list.iter().map(|(key, _)| key.clone()).collect();
                self.emit(Opcode::Map(key_list), at);
            }
            ExpressionKind::Unary(operator, operand) => {
                self.compile_expression(*operand, None, next_depth)?;
                self.emit(Opcode::Unary(*operator), at);
            }
            ExpressionKind::Conditional {
                condition,
                then_value,
                else_value,
            } => {
                let otherwise = self.compile_condition(*condition, at, next_depth)?;
                self.compile_expression(*then_value, None, next_depth)?;
                let end = self.emit(Opcode::Jump(0), at);
                self.patch(otherwise, self.instruction_index());
                self.compile_expression(*else_value, None, next_depth)?;
                self.patch(end, self.instruction_index());
            }
            ExpressionKind::Binary(_, _, _)
            | ExpressionKind::Pipe(_, _)
            | ExpressionKind::Index(_, _)
            | ExpressionKind::Call(_, _) => {
                self.compile_chain(expression_id, next_depth)?;
            }
            ExpressionKind::Function {
                name,
                parameter_list,
                body,
            } => {
                self.compile_function(name.as_ref(), parameter_list, body, label, at, next_depth)?;
            }
        }
        Ok(())
    }

    fn chain_left(&self, expression_id: ExpressionId) -> Option<ExpressionId> {
        match self.tree.expression_list[expression_id].kind {
            ExpressionKind::Binary(_, left, _)
            | ExpressionKind::Pipe(left, _)
            | ExpressionKind::Index(left, _)
            | ExpressionKind::Call(left, _) => Some(left),
            _ => None,
        }
    }

    #[cold]
    fn chain_limit_error(&self, mut root: ExpressionId, mut rest: ExpressionId) -> Error {
        // 从右向左收集到第 MAX_CHAIN + 1 个操作时，rest 已在它的左侧。
        // 两个游标同步左移，rest 到达链首的操作数时，root 正好指向正向第一个超限操作。
        while let Some(next) = self.chain_left(rest) {
            rest = next;
            root = self.chain_left(root).expect("trailing chain node");
        }
        self.limit_error(
            self.tree.expression_list[root].at,
            &format!("expression chain limit exceeded (maximum {MAX_CHAIN} operations)"),
        )
    }

    /// 沿左侧收集二元、管道、下标与调用链节点，再按求值顺序发指令，避免长链消耗编译递归深度。
    fn compile_chain(&mut self, expression_id: ExpressionId, depth: usize) -> Result<(), Error> {
        let mut current = expression_id;
        let base = self.chain.len();
        while let Some(next) = self.chain_left(current) {
            if self.chain.len() - base >= MAX_CHAIN {
                return Err(self.chain_limit_error(expression_id, next));
            }
            self.chain.push(current);
            current = next;
        }
        self.compile_expression(current, None, depth)?;
        while self.chain.len() > base {
            let step_id = self.chain.pop().expect("pending chain node");
            let step_node = &self.tree.expression_list[step_id];
            let step_at = step_node.at;
            match &step_node.kind {
                ExpressionKind::Binary(operator, _, right)
                    if let Some(condition) = BranchCondition::short_circuit(*operator) =>
                {
                    // 短路时保留左值，否则弹出左值并求值右侧。
                    self.emit(Opcode::Duplicate, step_at);
                    let jump = self.emit(
                        Opcode::Branch {
                            condition,
                            target: 0,
                        },
                        step_at,
                    );
                    self.emit(Opcode::Pop, step_at);
                    self.compile_expression(*right, None, depth)?;
                    self.patch(jump, self.instruction_index());
                }
                ExpressionKind::Binary(operator, _, right) => {
                    self.compile_expression(*right, None, depth)?;
                    self.emit(Opcode::Binary(*operator), step_at);
                }
                ExpressionKind::Pipe(_, right) => {
                    let slot = self.unit().allocate_pipe_slot();
                    let store = self.emit(Opcode::Store(slot), step_at);
                    self.unit().pipe_stack.push(PipeBinding {
                        slot,
                        has_placeholder: false,
                    });
                    self.compile_expression(*right, None, depth)?;
                    let binding = self.unit().pipe_stack.pop().unwrap();
                    if !binding.has_placeholder {
                        return Err(self.error(step_at, "pipe right-hand side must reference '$'"));
                    }
                    self.finish_pipe(store, slot, step_at);
                }
                ExpressionKind::Index(_, key) => {
                    self.compile_expression(*key, None, depth)?;
                    self.emit(Opcode::Index, step_at);
                }
                ExpressionKind::Call(_, argument_list) => {
                    for &argument in argument_list {
                        self.compile_expression(argument, None, depth)?;
                    }
                    self.emit(Opcode::Call(argument_list.len()), step_at);
                }
                _ => unreachable!(),
            }
        }
        Ok(())
    }

    /// 右侧第一条指令就读取唯一的 `$` 时，可直接使用栈顶输入。
    /// 含调用时仍保留输入到本级结束，避免改变宿主可观察到的存活期。
    fn finish_pipe(&mut self, store_index: usize, slot: usize, at: Location) {
        let code = &mut self.unit().chunk.code[store_index..];
        if let [store, first, rest @ ..] = code
            && matches!(first.opcode, Opcode::Local(local_slot) if local_slot == slot)
            && !rest.iter().any(|instruction| {
                matches!(instruction.opcode, Opcode::Local(local_slot) if local_slot == slot)
                    || matches!(instruction.opcode, Opcode::Call(_))
            })
        {
            store.opcode = Opcode::Charge;
            first.opcode = Opcode::Charge;
        } else {
            self.emit(Opcode::ClearPipe(slot), at);
        }
    }

    fn compile_function(
        &mut self,
        name: Option<&Arc<str>>,
        parameter_list: &[Arc<str>],
        body: &Block,
        label: Option<&Arc<str>>,
        at: Location,
        depth: usize,
    ) -> Result<(), Error> {
        let source = self.unit().chunk.source.clone();
        let display_name = name
            .or(label)
            .cloned()
            .unwrap_or_else(|| "<closure>".into());
        let mut unit = Unit::new(display_name, source, parameter_list);
        // 赋给变量的匿名函数可借用变量名显示诊断。只有具名声明建立递归自引用。
        if let Some(name) = name
            && !unit.slot_map.contains_key(name)
        {
            unit.self_slot_candidate = Some(unit.bind(name, None));
        }
        self.unit_stack.push(unit);
        self.block(body, depth)?;
        self.emit(Opcode::Constant(Value::NULL), at);
        self.emit(Opcode::Return, at);
        let chunk = self.unit_stack.pop().unwrap().chunk;
        self.emit(Opcode::Closure(Arc::new(chunk)), at);
        Ok(())
    }

    fn begin_loop(&mut self) {
        let start = self.instruction_index();
        self.unit().loop_stack.push(Loop {
            start,
            break_list: vec![],
        });
    }

    fn loop_body(
        &mut self,
        exit: usize,
        body: &Block,
        has_iterator: bool,
        at: Location,
        depth: usize,
    ) -> Result<(), Error> {
        self.block(body, depth)?;
        let active = self.unit().loop_stack.pop().unwrap();
        self.emit(Opcode::Jump(active.start), at);
        let end = self.instruction_index();
        self.patch(exit, end);
        for site in active.break_list {
            self.patch(site, end);
        }
        if has_iterator {
            self.emit(Opcode::ExitFor, at);
        }
        Ok(())
    }

    // bind 留到右侧编译完毕，确保 x = () => x 可以捕获旧绑定。
    // 复合赋值和路径更新先解析根变量，以便复用已捕获的槽位。
    fn assign(
        &mut self,
        place: ExpressionId,
        operator: Option<Binary>,
        value: ExpressionId,
        at: Location,
        depth: usize,
    ) -> Result<(), Error> {
        let mut root = place;
        let mut path = vec![];
        while let ExpressionKind::Index(parent, key) = self.tree.expression_list[root].kind {
            if path.len() >= MAX_NESTING {
                return Err(self.limit_error(at, "assignment path is too deep"));
            }
            path.push(key);
            root = parent;
        }
        let ExpressionKind::Variable(name) = &self.tree.expression_list[root].kind else {
            return Err(self.error(
                at,
                "assignment needs a variable or a path rooted in a variable",
            ));
        };
        // 直接重绑定导入模块在编译期拒绝；修改模块成员留待运行时报只读错误。
        if path.is_empty() {
            self.ensure_writable(name, at)?;
        } else if matches!(operator, Some(Binary::Coalesce)) {
            return Err(self.error(at, "'??=' requires a single variable name"));
        }
        if !path.is_empty() || operator.is_some() {
            self.read(name, at);
        }
        if let Some(Binary::Coalesce) = operator {
            // ??= 是语句。Branch 弹出旧值，非 null 时直接跳过右侧求值和写回。
            let jump = self.emit(
                Opcode::Branch {
                    condition: BranchCondition::NotNull,
                    target: 0,
                },
                at,
            );
            self.compile_expression(value, Some(name), depth)?;
            let slot = self.unit().bind(name, Some(at));
            self.emit(Opcode::Store(slot), at);
            self.patch(jump, self.instruction_index());
            return Ok(());
        }
        for key in path.iter().rev() {
            self.compile_expression(*key, None, depth)?;
        }
        let label = if path.is_empty() && operator.is_none() {
            Some(name)
        } else {
            None
        };
        self.compile_expression(value, label, depth)?;
        let name_at = self.tree.expression_list[root].at;
        let slot = self.unit().bind(name, Some(name_at));
        if path.is_empty() {
            if let Some(operator) = operator {
                self.emit(Opcode::Binary(operator), at);
            }
            self.emit(Opcode::Store(slot), at);
        } else {
            self.emit(
                Opcode::Update {
                    slot,
                    key_count: path.len(),
                    operator,
                },
                at,
            );
        }
        Ok(())
    }
}
