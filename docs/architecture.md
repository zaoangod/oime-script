# 编译与执行流程

<!-- markdown-only -->

[语法](syntax.md) · [标准库](standard/README.md) · [Rust 宿主](embedding.md) · **架构** · [离线 HTML 版](architecture.html)

<!-- /markdown-only -->

`Engine::compile_with_name` 把源码编译成可复用的 `Program`，`Engine::run` 执行一次顶层代码并返回 `Module`。下面的脚本可以用来跟踪一个变量从源码到闭包的过程。顶层返回 6，此后从 Rust 调用 `module.call("scale", &[4.into()])` 会得到 8。

```text
factor = 2;
export fn scale(n) { return n * factor; }
factor = 10;
return scale(3);  # => 6
```

## 从源码到字节码

| 阶段       | 产生的数据与关键操作                                                                                                                                                                                                                                              | 实现                                                            |
|------------|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|-----------------------------------------------------------------|
| 编译入口   | 检查源码的 UTF-8 字节数，将源码名传给各阶段。编译成功后，用顶层函数原型构造 `Program` 的入口闭包。                                                                                                                                                                | [Engine::compile_with_name](../src/lib.rs)                      |
| 词法分析   | `lex` 生成带起始行列的 `Token`，跳过空白与注释，保留分号并检查括号配对。扫描时用字节偏移切片，诊断列按 Unicode 标量从 1 起算。                                                                                                                                    | [词法分析器](../src/lexer.rs)                                   |
| 语法分析   | `Parser::pratt` 按优先级构造表达式。`Tree.expression_list` 用下标连接表达式节点，`Block` 按源码顺序保存语句。解析器保留分组括号，供比较、范围和赋值目标检查使用。判断调用语句时，跳过外层分组括号后只接受函数调用。表达式体箭头函数在此转换为一条返回语句。     | [解析器](../src/parser.rs) · [语法树和运算符](../src/syntax.rs) |
| 字节码生成 | 顶层和每个函数分别生成 `Chunk`，其中保存指令、形参数量、局部槽位和捕获关系。每条 `Instruction` 携带源码位置。顶层与函数体末尾都会补上返回 `null` 的指令。                                                                                                         | [编译器](../src/compiler.rs) · [指令和函数原型](../src/code.rs) |

### 名称如何变成槽位

编译器按源码顺序维护每个函数的名称表。读取名称时，`resolve` 先找当前函数的局部槽位，再沿外层函数逐级建立捕获槽位。在示例中，`n` 已是形参，读取 `factor` 则会把「顶层的 `factor` 槽位、`scale` 内接收捕获值的槽位」写入 `Chunk.capture_slot_list`。更深的闭包从直接父帧取值，中间各层都保留对应的槽位。[名称解析与捕获](../src/compiler.rs)

找不到局部或外层绑定时，编译器生成 `Global(name)`，虚拟机在运行时查全局表。`Import(name)` 同样在执行时查引擎的模块表。编译阶段检查的是导入位置、别名冲突等静态约束。若局部变量只在未执行的分支中赋值，读取该槽位会得到「未初始化」错误。`Frame.local_slot_list` 用 `None` 表示这种状态，用 `Some(Value::NULL)` 表示脚本明确赋过 `null`。[编译器](../src/compiler.rs) · [虚拟机](../src/vm.rs)

普通赋值先编译右侧，再由 `bind` 分配或复用目标槽位。复合赋值和路径更新先由 `read` 解析根变量。新建局部绑定时，编译器把槽位和首次绑定的源码位置按顺序记入 `Chunk.binding_list`。形参可以遮蔽全局名称，捕获槽位、递归自引用和管道临时槽位也不参与冲突检查。[赋值编译](../src/compiler.rs)

虚拟机在入帧后、执行第一条指令前检查这些名称。顶层使用运行引擎的全局表，函数使用定义时的全局表快照。遇到同名项立即报告 `Runtime` 错误，主位置指向绑定名，调用栈保留外层调用点。每个新绑定的检查计入原有槽位预算，循环重入时无需重复检查。[调用帧](../src/vm.rs)

### 控制流如何变成指令

- `if`、`while` 和条件表达式 `cond ? a : b` 共用 `compile_condition`。它生成的 `Branch` 指令弹出条件值，为假时跳转。对于条件表达式，条件为假时直接进入 `b`，为真时执行 `a` 后用 `Jump` 跳过 `b`。两条路径都只在栈上留下所选分支的结果。[条件编译](../src/compiler.rs)
- 编译 `&&`、`||`、`??` 时先复制左值供 `Branch` 判断。`&&` 在左值为假时跳转，`||` 在左值为真时跳转，`??` 在左值非 `null` 时跳转。跳转时栈上保留原左值，跳过右侧指令。否则弹出原左值，再求值右侧。[短路编译](../src/compiler.rs) · [跳转条件](../src/code.rs)
- `name ??= expression;` 只接受变量名。编译器读取变量后直接发出 `Branch`，由它弹出旧值。旧值非 `null` 时跳过右侧表达式和 `Store`，两条路径都不在栈上留下结果。[赋值编译](../src/compiler.rs)
- `for` 的可迭代对象先求值一次。`EnterFor` 创建迭代器，`Next` 将当前元素写入循环变量槽位，循环结束和 `break` 都经过 `ExitFor`。列表和字符串迭代器保留原值及当前位置，范围迭代器逐项计算整数。映射在进入循环时按键数扣费，单变量形式收集键，双变量形式收集键值对，即使第一轮就 `break` 也会完成这一步。[指令执行](../src/vm.rs) · [ValueIterator](../src/runtime/iterator.rs)
- `compile_chain` 沿表达式左侧收集二元运算、管道、下标和调用，再按求值顺序发出指令。管道把左值存入隐藏槽位，右侧每个 `$` 都读取该槽位。右侧求值结束时，VM 清空本级槽位，表达式结果保留在操作数栈上。连续管道复用槽位，嵌套管道按深度分配。若右侧第一条指令是读取唯一的 `$`，且右侧没有函数调用，输入可直接留在栈顶。编译器用两条 `Charge` 保留存取各自的步数和错误位置，省去清理指令。[表达式链](../src/compiler.rs)

编译阶段分别限制结构嵌套和扁平链长度。检查分隔符、递归解析表达式或编译嵌套结构时使用 `MAX_NESTING`（48）。上述左结合链以及连续的 `if` / `else if` 分支按 `MAX_CHAIN`（512）限制。字段访问按一次下标操作计入链长。表达式链超限时，诊断指向按源码顺序计数的第 513 个操作。这些计数与运行期间的调用深度独立。[嵌套上限](../src/lib.rs) · [链长度上限](../src/compiler.rs) · [链长度边界测试](../tests/limit_and_stress/structure.rs)

## 从字节码到导出函数

`Engine::with_limit` 分别构建[全局函数表](../src/library/global.rs)和[模块表](../src/library/standard.rs)。初始模块表包含 `list`、`map`、`math` 和 `string`。虚拟机执行 `import` 时才查找模块，因此宿主可以在编译后、运行前注册或移除模块。

内置函数的静态对象和回调按脚本函数名命名，分别加 `_FN` 和 `_fn` 后缀。例如 `list.push` 对应静态对象 `PUSH_FN` 和回调 `push_fn`。各库的 `FUNCTION_LIST` 按注册顺序保存静态对象的引用。[function_map](../src/library.rs) 用全名的最后一段作为查找键。例如 `list.slice` 用 `slice` 注册，诊断仍显示 `list.slice`。虚拟机用注册全名报告参数个数错误。内置回调可通过 `Context.name` 取得该名称，传给公共参数校验函数。各引擎独立构建映射，共享静态函数对象。虚拟机通过 `list::PUSH_FN` 和 `map::SET_FN` 的地址识别可复用集合存储的调用。

`Program` 的入口闭包在运行时从引擎取得全局表。每次 `Engine::run` 都创建新的虚拟机，初始化操作数栈、帧栈、预算与导出表。示例的执行顺序如下。[运行入口](../src/lib.rs) · [指令执行](../src/vm.rs)

| 顶层操作                   | 虚拟机内的变化                                                                                                                       |
|----------------------------|--------------------------------------------------------------------------------------------------------------------------------------|
| `factor = 2;`              | `Store` 把整数 2 写入顶层的局部槽位。                                                                                                |
| `export fn scale(n) { … }` | `Closure` 按捕获关系复制当前的 2，并保存定义帧的全局表快照。编译器生成的 `Duplicate`、`Store`、`Export` 使顶层变量和导出表都持有这个闭包。 |
| `factor = 10;`             | `Store` 将顶层槽位改为 10。闭包仍持有先前复制的 2。                                                                                  |
| `return scale(3);`         | `Call` 为 `scale` 建帧，填入实参 3 和捕获值 2。函数返回 6，顶层再将这个值返回给宿主。                                                |

脚本函数共享一个操作数栈。虚拟机借用当前帧的指令，`Call` 从栈上取出被调用值与实参，调用前检查参数个数。最多三个实参可直接用固定长度的数组传递。脚本调用会压入新帧，帧持有函数原型。定义时的全局表与当前引擎相同时，帧直接借用引擎的全局表，否则保留原快照。具名函数还可通过专用槽位引用自身。每帧保存进入时的栈长度，`Return` 恢复该长度后压入一个返回值。这样普通脚本递归只增加虚拟机帧。[调用帧](../src/vm.rs)

每个虚拟机最多保留一块备用的局部变量缓冲区。子帧返回时先释放其中的值，下次调用按新函数的槽位数重新初始化。具名函数在没有同名形参时预留自引用槽位。只有编译器在函数体或内层闭包中解析到对该绑定的读取时，虚拟机才会在入帧时填入函数值。复用缓冲区或跳过未用的自引用都不影响槽位计费。

`Module::call` 从已执行的导出表中取出函数，用模块初始化时保存的引擎启动一次新调用。对示例传入 4 时只执行 `scale` 的字节码，捕获值仍为 2。若将同一闭包交给另一引擎的 `Engine::call`，它沿用定义时的绑定，本次执行受发起调用的引擎限额约束。[Program 与 Module](../src/lib.rs)

## 值、限额与错误

**路径更新。** 列表和映射通过 `Arc` 共享底层存储。例如 `row.item_list[i].price += n;` 先读取根值 `row`，从左到右求出路径中的键，再求右侧的值。此时虚拟机释放局部槽位对旧根值的引用，操作数栈仍持有根值。`Budget::update` 沿路径从独占的父容器中暂时移出子值，保留键和子值的原边界。遇到共享容器时只克隆子值的引用。完成加法后从叶到根写回，独占容器复用存储，共享容器按需复制，两者按相同的集合长度扣费。全部检查成功后，`Update` 写回新根。失败时丢弃临时路径，持有旧值的变量和闭包始终能读取原价格。[值表示](../src/value.rs) · [路径更新](../src/runtime/update.rs) · [写回指令](../src/vm.rs)

**标准库参数。** [公共校验函数](../src/library/standard.rs) 检查切片端点、非负整数和回调。列表按元素数换算下标，字符串按 Unicode 标量换算。`take` 和 `drop` 把数量限制在列表长度内，`repeat` 则在分配前检查结果字节数。短路遍历与完整遍历分别计费，`list.find`、`list.any` 和 `list.all` 只为实际访问的元素及相应回调扣费。

**标准库更新。** 对 `item_list = list.push(item_list, item)` 和 `m = m |> map.set($, key, value)` 这类调用，虚拟机在所有参数求值后按内置函数的身份选择更新路径。`Frame::release_input_before_store` 只查看接下来连续的 `ClearPipe` 和紧随其后的一条 `Store`。当槽位与输入共享同一块存储时，虚拟机可以提前释放这个引用。只要还有快照或其他参数持有旧值，写入就会复制。两条路径都按完整结果长度扣费。`map.set` 与路径赋值共用 [Budget::set_map_entry](../src/runtime/update.rs)，先检查键的字节数，再按写入后的映射长度扣费。[列表](../src/library/standard/list.rs) · [映射](../src/library/standard/map.rs)

**字符串下标。** 负下标按 Unicode 标量从尾部计数。末尾 32 个标量直接反向读取，更远处只统计足以容纳目标标量的 UTF-8 后缀。若下标越界，该后缀一定覆盖全文。执行预算始终按原字符串的字节数计算。[字符串索引](../src/runtime/update.rs)

**比较与相等。** [运算符实现](../src/runtime/operation.rs) 负责选择运算并按工作量扣费。脚本的 `==` 和 Rust 的 `Value::eq` 共用[结构相等判断](../src/value/comparison.rs)。同一次比较中，每对共享子树只需遍历一次。整数和浮点数混合比较时，先判断范围，再分别比较整数和小数部分，以区分转为浮点数后会丢失精度的大整数。

**工作量与深度。** 每次从 Rust 运行或调用都会创建独立的 `Budget`。执行循环对普通指令每条扣一步，管道临时槽位的清理指令 `ClearPipe` 免计。`prepare_call` 在参数个数匹配后另扣 `1 + 实参数量` 步，顶层入口相当于一次零参数调用。`push_frame` 按全部局部槽位数扣费，包含形参、捕获、预留的自引用和隐藏的管道槽位。创建闭包时还按捕获槽位数扣费。`Budget::check_item` 每项扣一步，`check_byte` 每 32 字节扣一步，不足 32 字节的余数也扣一步。`Budget::check` 只验证值的边界。

`list.join`、`list.sort` 和 `map.merge` 在开始遍历前检查相应的步数。内置函数与脚本共用同一预算，高阶函数通过 `Context::call` 在当前虚拟机中调用回调。`max_call_depth` 计入顶层和脚本回调帧。同时活跃的内置调用有单独的 64 层上限，因为等待回调返回的内置函数会占用 Rust 栈。[指令计步](../src/code.rs) · [执行预算](../src/runtime/budget.rs) · [调用深度](../src/vm.rs) · [内置函数注册](../src/library.rs)

**值的边界。** 列表和映射在共享存储中缓存 `ValueBound`，记录包含容器自身在内的最大深度、最大集合长度、最大字符串字节数和非有限浮点标记。映射键也参与字符串长度计算。写入时只在被替换的子值可能导致某项全局最大值缩小时才复查该层集合。遇到其他子值足以确认原上限时即可停止。唯一最大值缩小时仍需扫描整层。闭包缓存捕获值的边界，模块只缓存包含成员在内的嵌套深度，取出成员时再检查其大小和数值有效性。字符串直接读取 UTF-8 字节长度，浮点数直接判断是否有限。虚拟机在接收值和构造新值时以常数时间检查这些限额，读取已验证的局部槽位时直接复用检查结果。[值构造](../src/value.rs) · [集合与边界缓存](../src/value/collection.rs) · [Budget::check](../src/runtime/budget.rs)

**诊断位置。** 编译阶段用词元或节点位置直接构造 `Error`。执行期间的值运算返回 [Fault](../src/runtime.rs)，宿主回调的 `Err(String)` 在调用处转换为 `ErrorKind::Host`。执行指令时，诊断使用最内层脚本帧刚取出的指令位置。入帧时若发现全局名称冲突，则使用首次绑定该名称的位置。其余脚本帧的调用点由内向外写入 `trace`。没有脚本帧时，位置为第 1 行第 1 列，`trace` 为空。[诊断类型](../src/error.rs) · [调用栈构建](../src/vm.rs)

## 对照测试

| 要核对的行为                                         | 对应测试                                                                                                                                                                                                                                          |
|------------------------------------------------------|---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| 语法、标准库和架构 Markdown 中的脚本示例             | [documentation.rs](../tests/documentation.rs)                                                                                                                                                                                                     |
| 词法、字面量、保留字、箭头函数语法与错误位置         | [lexer_and_syntax.rs](../tests/lexer_and_syntax.rs)                                                                                                                                                                                               |
| 优先级、短路、管道、路径赋值与循环                   | [运算符与条件表达式](../tests/expression_and_control_flow.rs) · [管道](../tests/expression_and_control_flow/pipe.rs) · [值与赋值](../tests/expression_and_control_flow/value.rs) · [控制流](../tests/expression_and_control_flow/control_flow.rs) |
| 名称解析、递归、闭包捕获、未初始化槽位与调用求值顺序 | [function_and_closure.rs](../tests/function_and_closure.rs)                                                                                                                                                                                       |
| 模块导入导出、跨引擎调用、标准库与宿主错误栈         | [模块与宿主](../tests/module_and_embedding.rs) · [全局绑定](../tests/module_and_embedding/global_binding.rs) · [集合共享与写入](../tests/module_and_embedding/collection.rs) · [各标准库模块](../tests/module_and_embedding/)                     |
| 步数与调用深度、长表达式链、嵌套值与畸形输入         | [步数与调用深度](../tests/limit_and_stress.rs) · [大小限制](../tests/limit_and_stress/size.rs) · [值的边界](../tests/limit_and_stress/value_bound.rs) · [结构与畸形输入](../tests/limit_and_stress/structure.rs)                                  |

在仓库根目录运行 `cargo test --locked --test function_and_closure` 可单独核对函数与闭包行为。按主题拆分的测试仍从同名的顶层文件运行。例如，`cargo test --locked --test limit_and_stress structure::` 只运行结构相关的用例。使用 `--exact` 时，可先用 `cargo test --locked --test limit_and_stress -- --list` 查看带模块前缀的完整名称。

`cargo test --locked` 包括单元测试、集成测试和 Rust 文档测试。[库入口](../src/lib.rs) 在文档测试时引入中英文 README 和宿主指南。[脚本示例测试](../tests/documentation.rs) 执行语法参考、标准库和本文中的 `text` 代码块，按 `# =>` 核对结果和嵌套值类型。同一测试套件会核对四份离线 HTML 中的脚本、EBNF 和 Rust 示例是否与 Markdown 一致。

`cargo test --locked --examples` 会构建并运行示例的测试目标。要执行示例的 `main`，请运行 `cargo run --locked --example module_and_limit`。

## 离线文档

在源码仓库根目录运行 `sh tools/doc.sh`。生成器将 `docs/` 下的 `syntax.md`、`embedding.md` 和 `architecture.md` 分别生成为同名 HTML，将 `docs/standard/README.md` 和各模块的 Markdown 合并为 `docs/standard/index.html`。四份 HTML 随源码提交和发布。保留相对目录即可离线互跳。查看源码、测试和 README 链接时，还需保留对应的仓库文件。

`tools/generate_doc.rs` 使用 Rust 标准库调用 `rustdoc`，提取正文、生成目录和稳定锚点，再内联 `docs/template/` 下的布局、样式和脚本。生成工具独立于 Cargo 构建，临时文件放在 `target/`。CI 用项目最低 Rust 版本运行 `sh tools/doc.sh --check`，检查链接和生成结果，不改写文档。若本地 rustdoc 输出不同，可用 `RUSTUP_TOOLCHAIN=1.100.0 sh tools/doc.sh` 复现。

- 脚本使用 `text` 代码块，文法使用 `ebnf`，宿主示例使用 `rust`。
- 语法章节沿用数字编号。标准库模块的二级标题末尾用 `<!-- id:query -->` 等注释指定锚点后缀，改标题时保留后缀。新增模块时同步更新生成器的 `MODULE_LIST` 和文档测试。
- 引用块以粗体标题开头，标题后加 `<!-- warn -->` 可显示警告样式。`<!-- keyword -->` 标记保留字列表。`<!-- markdown-only -->` 和 `<!-- /markdown-only -->` 之间的目录、返回链接等仅用于 Markdown。
