use oime_script::{Arity, Engine, Error, ErrorKind, Limit, Value};

fn main() -> Result<(), Error> {
    let mut engine = Engine::new();

    // 1. 注册自定义 Rust 模块（含固定参数与 Arity::AtLeast 可变参数函数）
    engine.register_module("text", |module| {
        module
            .register_fn("upper", 1, |argument_list| {
                let text = argument_list[0].as_str().ok_or("expected string")?;
                Ok(text.to_uppercase().into())
            })
            .register_fn_with_arity("join", Arity::AtLeast(1), |argument_list| {
                let separator = argument_list[0]
                    .as_str()
                    .ok_or("separator must be string")?;
                let mut part_list = Vec::with_capacity(argument_list.len() - 1);
                for argument in &argument_list[1..] {
                    part_list.push(argument.as_str().ok_or("join items must be strings")?);
                }
                Ok(part_list.join(separator).into())
            });
    });

    // 2. 运行一份配置脚本，并将其导出表注册为可 import 的模块
    let rule_program = engine.compile_with_name(
        r#"
export pass_score = 60;
export pass_label = 'pass';
export fail_label = 'retry';
"#,
        "rule.ime",
    )?;
    let rule_module = engine.run(&rule_program)?;
    engine.register_module_export("rule", &rule_module);

    // 3. 运行业务脚本，调用导出函数以及脚本返回的箭头函数闭包
    let report_program = engine.compile_with_name(include_str!("report.ime"), "report.ime")?;
    let report_module = engine.run(&report_program)?;

    let score_list = Value::list([85.into(), 52.into(), 60.into()]);
    let report = report_module.call("report", &[score_list])?;
    println!("批量评估:");
    for item in report.as_list().expect("report returns a list") {
        println!("  - {item}");
    }

    let strict_tagger = report_module.call("make_tagger", &[90.into()])?;
    let strict_tag = engine.call(&strict_tagger, &[85.into()])?;
    println!("严格阈值(90)评估 85 分: {strict_tag}");
    assert_eq!(strict_tag.as_str(), Some("RETRY-85"));

    // 4. 用无限循环耗尽 500 步预算。这里预期得到 Limit，打印调用栈后正常退出。
    let sandbox = Engine::with_limit(Limit {
        max_step: 500,
        ..Limit::default()
    });
    let bad_program = sandbox.compile_with_name(
        "fn spin() { while (true) {} }\nfn main() { spin(); }\nmain();",
        "sandbox.ime",
    )?;
    let error = sandbox.run(&bad_program).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    println!("沙盒限额拦截示例:\n{error}");

    Ok(())
}
