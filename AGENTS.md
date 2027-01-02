# oime-script 仓库指南

## 版本号

除非用户明确要求修改版本号，否则任何情况下都不得修改版本号。

## 项目结构

`oime-script` 是可嵌入 Rust 应用的脚本引擎，宿主 API 位于 `src/lib.rs`。

- `src/lexer.rs` 和 `src/parser.rs` 解析出 `src/syntax.rs` 定义的语法树。`src/compiler.rs` 编译为 `src/code.rs` 定义的字节码，由 `src/vm.rs` 执行。
- `src/value.rs` 和 `src/value/` 负责值类型、集合存储与比较。`src/runtime.rs` 和 `src/runtime/` 负责执行预算、运算、索引、路径更新与迭代。`src/error.rs` 定义错误诊断。
- 全局函数位于 `src/library/global.rs`，可导入的标准库模块位于 `src/library/standard/`。集成测试位于 `tests/`，Rust 宿主及配套脚本示例位于 `examples/`。

按需查阅[架构](docs/architecture.md)、[语法参考](docs/syntax.md)、[标准库](docs/standard/README.md)或 [Rust 宿主指南](docs/embedding.md)。

## 开发与验证

使用 Rust 1.100 或更高版本，在仓库根目录执行以下命令。

| 命令                                            | 用途                       |
|-------------------------------------------------|----------------------------|
| `cargo build --locked`                          | 按锁文件构建库             |
| `cargo run --locked --example module_and_limit` | 运行模块与执行限额示例     |
| `cargo fmt --all -- --check`                    | 检查格式                   |
| `cargo clippy --locked --all-targets`           | 检查库、示例和测试         |
| `cargo test --locked`                           | 运行单元、集成和文档测试   |
| `cargo test --locked --test lexer_and_syntax`   | 单独运行词法与语法测试     |
| `cargo test --locked --test documentation`      | 验证 Markdown 中的脚本示例 |
| `sh tools/doc.sh`                               | 生成四份离线 HTML          |
| `sh tools/doc.sh --check`                       | 检查离线 HTML 是否同步     |

## 代码与文档约定

遵循 Rust 2024 惯例和默认 `rustfmt` 格式。本库禁止使用 `unsafe`。

### 代码命名风格

函数、变量和模块用 `snake_case`，类型用 `UpperCamelCase`，常量用 `SCREAMING_SNAKE_CASE`。所有标识符均遵循以下规则。

- **名词用单数**。集合也用单数，必要时用 `list`、`map` 等说明集合类型。例如用 `token_list`、`module_map`，避免用 `tokens`、`modules`。
- **避免过去式和过去分词**。动作使用动词原形，如 `parse_script`。用名词表示结果，如用 `parse_result` 表示解析结果，避免用 `parsed`。描述当前状态时用 `is_ready` 等短语。
- **避免含义不明或有歧义的缩写**。例如，表示词元数量时用 `token_count`，避免用 `tk_cnt`。通用且在当前语境中含义明确的缩写（如 `vm`）可以保留。

### 测试与文档

- 在对应测试套件中添加 `#[test]` 回归用例，以能描述行为的 `snake_case` 命名。通过 `Engine::eval` 或公开的编译和运行接口验证脚本行为。诊断测试断言错误类型，并按需核对源码位置。资源限制测试覆盖刚好够用和超限的情况。
- 更改语言或标准库行为时，更新相关 Markdown，运行 `sh tools/doc.sh` 并提交生成的离线 HTML，同时运行文档示例测试。页面样式与交互维护在 `docs/template/`，不要手改生成文件。

## 兼容性与发布检查

- 审查公开类型的变化对现有宿主代码的影响。尤其要检查 `Limit` 等类型的结构体字面量、`Arity` 的穷举匹配，以及返回具体映射类型的访问器。
- 核对最低 Rust 版本。用 `cargo tree --locked --target all` 确认依赖树只有本库。若需测试最低依赖版本，使用单独的工作目录，保留仓库的锁文件。
- 运行 `cargo package --locked --list` 核对文件范围，再运行 `cargo package --locked` 验证构建。在 `target/package/` 下本次解包的版本目录中重新执行 `cargo test --locked` 和 `cargo test --locked --examples`，确认示例和文档所需文件齐全。

## 提交与拉取请求

提交标题使用简短的动宾短语，例如 `保留解析错误的源码位置`。拉取请求说明行为变化，附上相关议题链接和已执行的检查。涉及语言行为变更时，可附简短的 `.ime` 示例。
