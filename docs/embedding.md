# Rust 宿主指南

<!-- markdown-only -->

[语法](syntax.md) · [标准库](standard/README.md) · **Rust 宿主** · [架构](architecture.md) · [离线 HTML 版](embedding.html)

<!-- /markdown-only -->

宿主负责读取脚本、提供数据和回调，并决定何时运行顶层代码。第一次接入可从 [README 中的安装说明和最小示例](../README.md#在-rust-项目中使用) 开始。

## 选择执行入口

| 场景                                     | Rust 调用                                 | 得到什么                                                              |
|------------------------------------------|-------------------------------------------|-----------------------------------------------------------------------|
| 对一段源码求值一次                       | `engine.eval(source)?`                    | 顶层 `return` 的 `Value`，自然结束时为 `Value::NULL`                  |
| 编译配置文件，稍后执行或在多个环境中复用 | `engine.compile_with_name(source, name)?` | 可复用的 `Program`，诊断中保留 `name`                                 |
| 初始化脚本，取得导出项                   | `engine.run(&program)?`                   | `Module`，用 `value()` 读顶层返回值，`get(name)` 或 `export()` 读导出 |
| 使用已经初始化的业务规则                 | `module.call("name", &argument_list)?`    | 指定导出函数本次调用的返回值                                          |
| 调用脚本返回的闭包或其他函数值           | `engine.call(&function, &argument_list)?` | 在该引擎的限额下调用函数所得的值                                      |

`compile(source)` 和 `eval(source)` 都使用默认源码名 `<script>`。`compile_with_name` 的第一个参数是源码，第二个参数是显示在诊断中的名字。随程序发布的脚本可以用 `include_str!` 读入，运行时加载的脚本可以用 `std::fs::read_to_string` 读入。顶层的宿主函数调用、模块查找和导出都在 `run` 执行到对应语句时发生。

## 区分编译结果和已初始化的模块

同一个 `Program` 可以在不同的宿主配置下运行。`Program::source_name()` 保留编译时的名称。源码字节数只在编译时检查，`run` 使用当前引擎的全局表、模块表和执行限额。下面的两次 `run` 各自初始化一份规则，旧模块仍按原先的及格线判断。

```rust
use oime_script::{Engine, Error};

fn main() -> Result<(), Error> {
    let mut engine = Engine::new();
    let rule_program = engine.compile_with_name(
        "export fn is_passing(score) { return score >= pass_score; }",
        "grade.ime",
    )?;
    engine.set_global("pass_score", 60);
    let regular = engine.run(&rule_program)?;
    engine.set_global("pass_score", 90);
    let strict = engine.run(&rule_program)?;

    assert_eq!(regular.call("is_passing", &[75.into()])?.as_bool(), Some(true));
    assert_eq!(strict.call("is_passing", &[75.into()])?.as_bool(), Some(false));
    Ok(())
}
```

每次 `run` 都会重新执行顶层语句，包括其中的宿主回调。需要批量处理输入时，保存 `Module` 并多次调用导出函数即可。`Engine`、`Program`、`Module` 和 `Value` 均实现 `Send + Sync`，同一模块可供多个线程并发调用。每次调用有独立的脚本局部变量和步数预算。若 Rust 回调捕获了共享状态，各次调用仍可通过该回调读写同一份状态。

## 在 Rust 和脚本之间传值

`set_global` 适合提供整份脚本共享的只读输入。脚本可直接读取，修改前先赋给其他局部变量。列表和映射沿用写时复制，修改局部副本不会改变宿主原值。要将结果带回 Rust，在脚本中显式返回它。

```rust
use oime_script::{Engine, Error, ErrorKind};

fn main() -> Result<(), Error> {
    let mut engine = Engine::new();
    let program = engine.compile("base += 1;")?;
    engine.set_global("base", 10);
    assert_eq!(engine.run(&program).unwrap_err().kind, ErrorKind::Runtime);
    let total = engine.eval("total = base; for (n in [1, 2]) { total += n; } return total;")?;
    assert_eq!(total.as_i64(), Some(13));
    assert_eq!(engine.eval("return base;")?.as_i64(), Some(10));
    Ok(())
}
```

每次 `run` 在执行第一条顶层语句之前检查顶层绑定。调用脚本函数时，再根据定义时的全局表检查函数体内的新绑定。检查覆盖未执行的分支。若名称冲突，`error.location` 指向首次绑定该名称的位置。全局函数名也受保护，函数形参可以同名。单次请求的数据可以通过形参传入。

| 脚本值               | 从 Rust 构造                                                                    | 在 Rust 中读取                                                                                                               |
|----------------------|---------------------------------------------------------------------------------|------------------------------------------------------------------------------------------------------------------------------|
| `Null`、`Bool`       | `Value::NULL`、`Value::from(true)`                                              | `is_null()`、`as_bool()`                                                                                                     |
| `Int`、`Float`       | `Value::from(42_i64)`、`Value::from(2.5)`                                       | `as_i64()` 只接受整数，`as_f64()` 接受两种数值，大整数转浮点可能丢失精度                                                     |
| `String`             | `Value::from("林")` 或传入 `String`                                             | `as_str()` 借用文本                                                                                                          |
| `List`、`Map`        | `Value::list([1.into()])`、`Value::map([("score", 85.into())])`                 | `as_list()` 借用切片，`as_map()` 借用按字符串键排序的表                                                                      |
| `Range`              | `Value::from(IntRange { start: 1, end: 4, inclusive: false })`                  | `as_range()` 读取起止值及端点是否包含                                                                                        |
| `Function`、`Module` | 从脚本返回函数，或用 `engine.eval("import list; return list;")?` 取得脚本模块值 | `is_callable()` 判断可调用性，`as_module()` 借用模块成员。Rust 的 `Engine::run` 返回的 `Module` 另有 `value()` 和 `export()` |

`Value::default()` 等于 `Value::NULL`。将 `Vec<Value>` 传给 `Value::from` 可以沿用原来的缓冲区。`Value::map` 遇到重复键时保留最后一个值，脚本映射字面量遇到重复键则会报语法错误。`as_map()`、`as_module()` 与 `Module::export()` 借用的表类型都是 `BTreeMap<Arc<str>, Value>`。

`as_module()` 直接借用成员表。宿主通过该表读取成员时，虚拟机不会检查成员值的大小和浮点数有效性。脚本通过 `module.member` 或 `module['member']` 读取时才执行这些检查。

类型访问器 `as_*` 返回 `Option`。如果回调必须收到某种类型，可以将 `None` 转换成说明预期类型的错误。需要在日志中显示实际类型时可用 `value.type_name()`。

## 让脚本调用 Rust

用 `register_fn` 注册可直接调用的全局函数，或用 `register_module` 将相关函数和常量组织为只读模块。下面的目录查询会对未知货号返回宿主错误。

```rust
use std::collections::BTreeMap;
use oime_script::{Engine, Error, ErrorKind};

fn main() -> Result<(), Error> {
    let mut engine = Engine::new();
    let price_map = BTreeMap::from([("pen", 250_i64), ("pad", 400)]);
    engine.register_module("catalog", |module| {
        module.set("currency", "USD").register_fn("price", 1, move |argument_list| {
            let sku = argument_list[0].as_str().ok_or("货号必须是字符串")?;
            let unit_price = price_map.get(sku).ok_or_else(|| format!("未知货号 {sku}"))?;
            Ok((*unit_price).into())
        });
    });

    let unit_price = engine.eval("import catalog; return catalog.price('pen');")?;
    assert_eq!(unit_price.as_i64(), Some(250));
    let error = engine.eval("import catalog; return catalog.price('ink');").unwrap_err();
    assert_eq!(error.kind, ErrorKind::Host);
    assert!(error.message.contains("catalog.price"));
    Ok(())
}
```

回调签名为 `Fn(&[Value]) -> Result<Value, String> + Send + Sync + 'static`。虚拟机先检查实参数量，匹配后才进入回调，所以本例中可以直接读取 `argument_list[0]`。全局函数和模块成员都可用 `register_fn_with_arity` 指定 `Arity::Range(min, max)`（包含两端）或 `Arity::AtLeast(min)`。区间要求 `min <= max`，倒置区间会在注册时触发 panic。

`set_global` 和 `register_fn` 共用全局表，`register_module` 和 `register_module_export` 共用模块表。两张表可以有同名项，各表内后注册的值会覆盖同名项。模块与全局值同名时，`import name;` 会触发全局名称冲突，请用 `import name as alias;` 选择未被全局表占用的别名。

## 将脚本导出提供给另一个脚本

`import rule;` 按名字查询引擎中的注册表。要让两个文件配合，宿主先编译并运行提供方，再用 `register_module_export` 给消费方提供导出表。注册时只复制已执行的导出项。要让消费方读取顶层返回值，需在提供方显式导出对应的绑定。

```rust
use oime_script::{Engine, Error};

fn main() -> Result<(), Error> {
    let mut engine = Engine::new();
    let source = "export fn is_passing(score) { return score >= 60; }";
    let program = engine.compile_with_name(source, "rule.ime")?;
    let rule = engine.run(&program)?;
    engine.register_module_export("rule", &rule);

    let classify = engine.eval("import rule; return (score) => rule.is_passing(score);")?;
    assert_eq!(engine.call(&classify, &[72.into()])?.as_bool(), Some(true));
    Ok(())
}
```

`register_module` 和 `register_module_export` 接受任意字符串作为模块名，但 `import` 只接受非保留字标识符。例如 `business_rule` 可以导入，`business-rule` 和 `if` 无法导入。`has_module` 只检查名称是否已注册。

用 `remove_module` 可撤销注册。替换或移除同名模块会影响后续执行的 `import`，已初始化脚本中捕获的模块仍可使用。导出表也可注册到另一个引擎中，脚本闭包保留定义时的全局绑定，执行时使用发起调用一方的限额。

## 设置预算并读取诊断

`Engine::with_limit` 可覆盖 `Limit::default()` 中的部分字段。下面把一次运行限制为 500 个工作单位，发生错误后仍可用同一引擎执行下一份脚本。

```rust
use oime_script::{Engine, Error, ErrorKind, Limit};

fn main() -> Result<(), Error> {
    let engine = Engine::with_limit(Limit { max_step: 500, ..Limit::default() });
    let program = engine.compile_with_name("fn spin() { while (true) {} }\nspin();", "job.ime")?;
    let error = engine.run(&program).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.source_name.as_ref(), "job.ime");
    assert_eq!(error.location.line, 1);
    assert_eq!(error.trace[0].location.line, 2);
    assert_eq!(engine.eval("return 7;")?.as_i64(), Some(7));
    Ok(())
}
```

`error.kind` 区分语法或静态约束错误（`Syntax`）、执行错误（`Runtime`）、超限（`Limit`）和 Rust 回调返回的错误（`Host`）。`ErrorKind` 标有 `#[non_exhaustive]`，库外使用 `match` 时需要兜底分支。`error.to_string()` 包含源码名、行列、消息和可用的脚本调用栈。

定位错误时，先看 `error.source_name` 和 `error.location`，再从 `error.trace` 由内向外查看脚本调用者。例如脚本顶层执行 `list.map(item_list, check)` 时，如果 Rust 回调 `check` 返回错误，`error.location` 指向 `list.map` 的调用处，`error.trace` 为空。

如果调用失败时还没有脚本帧，位置为第 1 行第 1 列，`trace` 为空。`Module::call` 使用模块的源码名。`Engine::call` 直接调用脚本闭包时使用闭包的定义源码名，调用其他值时使用 `<host>`。

宿主可以先构造 `Value` 并调用 `set_global`。虚拟机在脚本读取全局值、接收调用实参或 Rust 回调返回值时才做相应检查。例如传入 `f64::NAN` 会得到 `Runtime` 错误，传入超过长度上限的字符串会得到 `Limit` 错误。

跨引擎调用也要检查闭包中捕获的值。即使函数体没有走到读取该值的分支，调用也可能在入帧前失败。下面的 `data` 是被捕获的局部变量。若它是通过 `set_global` 提供的全局值，则会在执行相应的全局读取指令时检查。

```rust
use oime_script::{Engine, Error, ErrorKind, Limit};

fn main() -> Result<(), Error> {
    let provider = Engine::new();
    let program = provider.compile_with_name(
        "data = [1, 2]; return (use_data) => use_data ? data : null;",
        "provider.ime",
    )?;
    let module = provider.run(&program)?;
    let consumer = Engine::with_limit(Limit { max_collection_len: 1, ..Limit::default() });
    let error = consumer.call(module.value(), &[false.into()]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.source_name.as_ref(), "provider.ime");
    assert_eq!((error.location.line, error.location.column), (1, 1));
    assert!(error.trace.is_empty());
    Ok(())
}
```

步数预算覆盖字节码指令和内置函数的批量操作。Rust 回调中的 I/O、内存分配和耗时由宿主管理。各项限额的默认值、计量单位与固定上限见 [语法参考的错误与运行限制一节](syntax.md#9-错误类别与运行限制)。
