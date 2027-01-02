# oime-script

[![crates.io](https://img.shields.io/crates/v/oime-script.svg)](https://crates.io/crates/oime-script)
[![docs.rs](https://img.shields.io/docsrs/oime-script?label=docs.rs)](https://docs.rs/oime-script)
[![MIT License](https://img.shields.io/crates/l/oime-script.svg)](LICENSE)

简体中文 · [English](README.en.md)

`oime-script` 是一个可嵌入 Rust 应用的脚本引擎，仅依赖 Rust 标准库。引擎将脚本编译成字节码，宿主可限制执行步数、调用深度和集合大小。宿主提供数据和函数，脚本负责计算并返回结果，也可以导出函数供 Rust 重复调用。

脚本使用 `{}` 定义代码块，支持条件、循环、命名函数、箭头函数和按值捕获的闭包。管道运算符 `|>` 将左侧的值绑定到右侧的占位符 `$`。

新建引擎提供四个全局函数 `length`、`to_string`、`type`、`assert`，以及四个通过 `import` 导入的模块 [`list`](docs/standard/list.md)、[`map`](docs/standard/map.md)、[`math`](docs/standard/math.md)、[`string`](docs/standard/string.md)。

## 在 Rust 项目中使用

需要 Rust 1.100 或更高版本。在应用项目的根目录运行以下命令，从 crates.io 添加依赖。

```sh
cargo add oime-script@0.0.1-alpha.0
```

也可以直接在应用的 `Cargo.toml` 中添加依赖。

```toml
[dependencies]
oime-script = "0.0.1-alpha.0"
```

包名用连字符 `oime-script`，Rust 代码中用下划线 `oime_script`。

### 执行一次脚本

`Engine::eval` 编译并执行源码，返回脚本顶层 `return` 的值。执行到末尾或执行空的 `return;` 时得到 `Value::NULL`。

```rust
use oime_script::{Engine, Error};

fn main() -> Result<(), Error> {
    let result = Engine::new().eval("return [2, 4, 6] |> length($);")?;
    assert_eq!(result.as_i64(), Some(3));
    Ok(())
}
```

### 初始化模块并调用导出函数

`compile_with_name` 生成可复用的 `Program`，并保留源码名用于错误诊断。`run` 执行顶层代码，得到一个 `Module`。通过 `Module::call` 可多次调用同一个导出函数。

```rust
use oime_script::{Engine, Error, Value};

fn main() -> Result<(), Error> {
    let mut engine = Engine::new();
    engine.set_global("pass_score", 60);

    let program = engine.compile_with_name(
        r#"
        import map;

        export fn passing_name_list(score_map) {
          return score_map
            |> map.filter($, (name, score) => score >= pass_score)
            |> map.key_list($);
        }
        "#,
        "grade.ime",
    )?;
    let module = engine.run(&program)?;
    let score_map = Value::map([("林", 85.into()), ("陈", 52.into())]);

    let result = module.call("passing_name_list", &[score_map])?;
    assert_eq!(result, Value::list(["林".into()]));
    Ok(())
}
```

脚本可直接读取只读全局值 `pass_score`。如需调整阈值，先写 `threshold = pass_score;`，再修改 `threshold`。

此例可以用同一个 `module` 处理多份成绩表。如果宿主更新了 `pass_score`，再次调用 `engine.run(&program)` 即可让新模块使用新阈值。注册 Rust 回调、自定义模块和配置执行预算的完整示例见 [Rust 宿主指南](docs/embedding.md)。

## 文档入口

| 要做什么                                     | 从哪里开始                                                                       |
|----------------------------------------------|----------------------------------------------------------------------------------|
| 写脚本，查运算符、作用域、管道或模块语法     | [语法参考](docs/syntax.md) · [离线 HTML 版](docs/syntax.html)                    |
| 按功能查找全局函数和标准库 API               | [标准库索引](docs/standard/README.md) · [离线 HTML 版](docs/standard/index.html) |
| 在 Rust 中传值、注册回调、复用模块、处理错误 | [Rust 宿主指南](docs/embedding.md) · [离线 HTML 版](docs/embedding.html)         |
| 修改引擎，定位编译、执行和测试入口           | [编译与执行流程](docs/architecture.md) · [离线 HTML 版](docs/architecture.html)  |
| 查看各版本的变化                             | [修改记录](CHANGELOG.md)                                                         |
| 报告安全问题                                 | [安全说明](SECURITY.md)                                                          |

四份离线 HTML 可直接用浏览器打开，保留相对目录即可在页面间跳转。在源码仓库中修改 Markdown 或页面模板后，运行 `sh tools/doc.sh` 重新生成，运行 `sh tools/doc.sh --check` 检查是否同步。

## 使用本地源码

从 [GitHub 仓库](https://github.com/zaoangod/oime-script) 获取源码。如果应用项目和 `oime-script` 位于同一父目录，可以在应用的 `Cargo.toml` 中改用路径依赖。

```toml
[dependencies]
oime-script = { path = "../oime-script" }
```

### 运行成绩评估示例

在 `oime-script` 仓库根目录运行以下命令。[Rust 宿主](examples/module_and_limit.rs) 注册文本处理函数和评分规则，[脚本](examples/report.ime) 导出批量评分函数 `report` 和生成评分闭包的 `make_tagger`。

```sh
cargo run --locked --example module_and_limit
```

```text
批量评估:
  - PASS-85
  - RETRY-52
  - PASS-60
严格阈值(90)评估 85 分: RETRY-85
沙盒限额拦截示例:
sandbox.ime:1:20: execution step limit exceeded
  at main (sandbox.ime:2:17)
  at <module> (sandbox.ime:3:5)
```

批量评分的及格线是 60 分。宿主随后用 `make_tagger(90)` 生成一个新闭包，所以同样的 85 分会得到不同结果。最后一段调用栈是示例有意触发的步数超限，宿主检查错误类别后正常退出。

## 本地运行与测试

在仓库根目录执行以下命令。

| 命令                                            | 用途                                                                                                   |
|-------------------------------------------------|--------------------------------------------------------------------------------------------------------|
| `cargo build --locked`                          | 构建库                                                                                                 |
| `cargo run --locked --example module_and_limit` | 串联自定义模块、脚本闭包和执行限额。[宿主](examples/module_and_limit.rs) · [脚本](examples/report.ime) |
| `cargo doc --locked --no-deps --open`           | 在浏览器中查看本库的 Rust API 签名和示例                                                               |
| `cargo test --locked`                           | 运行单元、集成和文档测试，包括中英文 README 和宿主指南中的 Rust 示例                                   |
| `cargo test --locked --examples`                | 构建并运行示例测试目标。执行 `main` 请用上面的 `cargo run` 命令                                        |

## 许可证

本项目采用 [MIT 许可证](LICENSE)。
