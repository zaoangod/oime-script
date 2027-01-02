# oime-script

[![crates.io](https://img.shields.io/crates/v/oime-script.svg)](https://crates.io/crates/oime-script)
[![docs.rs](https://img.shields.io/docsrs/oime-script?label=docs.rs)](https://docs.rs/oime-script)
[![MIT License](https://img.shields.io/crates/l/oime-script.svg)](LICENSE)

[简体中文](README.md) · English

`oime-script` is an embeddable scripting engine for Rust with no third-party dependencies. It compiles scripts to bytecode and lets the host limit execution steps, call depth and collection sizes. You can pass values into a script, register Rust callbacks and call functions that the script exports.

Scripts can call `length`, `to_string`, `type` and `assert` directly. Use `import` to load [`list`](docs/standard/list.md), [`map`](docs/standard/map.md), [`math`](docs/standard/math.md) or [`string`](docs/standard/string.md).

## Add the dependency

Use Rust 1.100 or later. Run this command in your application's root directory to add the crate from crates.io.

```sh
cargo add oime-script@0.0.1-alpha.0
```

Alternatively, add the dependency to your application's `Cargo.toml`.

```toml
[dependencies]
oime-script = "0.0.1-alpha.0"
```

## Embed the engine

Import `oime_script` with an underscore in Rust. In the pipeline below, `$` passes the list to `length`.

```rust
use oime_script::{Engine, Error};

fn main() -> Result<(), Error> {
    let result = Engine::new().eval("return [2, 4, 6] |> length($);")?;
    assert_eq!(result.as_i64(), Some(3));
    Ok(())
}
```

`Engine::eval` returns the script's top-level return value, or `Value::NULL` if the script ends without returning a value.

### Reuse a compiled script

Compile once and call `run` again to apply a new passing score. Each run creates a module that keeps the global values it received.

```rust
use oime_script::{Engine, Error, Value};

fn main() -> Result<(), Error> {
    let mut engine = Engine::new();

    engine.set_global("pass_score", 60);
    let program = engine.compile_with_name(
        "export fn is_passing(score) { return score >= pass_score; }",
        "grade.ime",
    )?;
    let module = engine.run(&program)?;
    assert_eq!(module.call("is_passing", &[75.into()])?, Value::from(true));

    engine.set_global("pass_score", 90);
    let strict = engine.run(&program)?;
    assert_eq!(strict.call("is_passing", &[75.into()])?, Value::from(false));
    Ok(())
}
```

Global bindings such as `pass_score` are read-only in scripts. To adjust a value, assign it to a different local name first, as in `threshold = pass_score; threshold += 5;`.

Each call to an exported function gets a fresh execution budget. Use `Engine::with_limit` to configure limits. The host manages the time, memory and side effects of Rust callbacks.

## Use a local checkout

Get the source from [GitHub](https://github.com/zaoangod/oime-script). If your application and `oime-script` are in sibling directories, replace the version dependency in your application's `Cargo.toml` with a path dependency.

```toml
[dependencies]
oime-script = { path = "../oime-script" }
```

### Run the grading example

Run this command from the `oime-script` repository root.

```sh
cargo run --locked --example module_and_limit
```

The [grading example](examples/module_and_limit.rs) registers two modules and runs [report.ime](examples/report.ime). A score of 85 produces `PASS-85` at the default threshold of 60 and `RETRY-85` at 90. The host then deliberately runs an infinite loop with a 500-step budget. It prints the resulting call trace and exits successfully.

## Reference

- [Language reference](docs/syntax.md) and [offline HTML](docs/syntax.html)
- [Global functions and standard library](docs/standard/README.md) and [offline HTML](docs/standard/index.html)
- [Rust embedding guide](docs/embedding.md) and [offline HTML](docs/embedding.html)
- [Compiler and virtual machine](docs/architecture.md) and [offline HTML](docs/architecture.html)
- [Security notes](SECURITY.md) and [MIT license](LICENSE)
- [Changelog](CHANGELOG.md)

Run `cargo test --locked` to check the library, integration tests and documentation examples. Use `cargo doc --locked --no-deps --open` to browse the Rust API locally.

Open any of the four offline HTML files in a browser. Keep their relative paths intact to navigate between pages. In the source repository, run `sh tools/doc.sh` to regenerate all four pages from Markdown and `sh tools/doc.sh --check` to check for stale output.
