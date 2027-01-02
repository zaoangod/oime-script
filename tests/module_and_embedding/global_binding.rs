use oime_script::{Engine, ErrorKind, Value};

#[test]
fn report_global_conflict_at_binding_name() {
    let mut engine = Engine::new();
    engine.set_global("输入", Value::NULL);
    for source in [
        "输入 = 输入;",
        "输入 = null;",
        "输入 += 1;",
        "输入 -= 1;",
        "输入 *= 2;",
        "输入 /= 2;",
        "输入 %= 2;",
        "输入 ??= 2;",
        "输入.item_list[0] += 1;",
        "输入['new'] = 1;",
        "输入[0] = 1;",
        "fn 输入() {}",
        "export 输入 = 1;",
        "export fn 输入() {}",
        "for (输入 in []) {}",
        "for (输入, v in []) {}",
        "for (序号, 输入 in []) {}",
        "import list as 输入;",
    ] {
        let program = engine.compile_with_name(source, "config.ime").unwrap();
        let error = engine.run(&program).expect_err(source);
        assert_eq!(error.kind, ErrorKind::Runtime, "{source}");
        assert_eq!(error.source_name.as_ref(), "config.ime");
        let column = source.split_once("输入").unwrap().0.chars().count() + 1;
        assert_eq!(
            (error.location.line, error.location.column),
            (1, column),
            "{source}"
        );
        assert_eq!(
            error.message,
            "cannot assign to read-only global variable '输入'"
        );
        assert!(error.trace.is_empty());
    }
}

#[test]
fn check_unreachable_binding_before_side_effect() {
    let mut engine = Engine::new();
    engine.register_fn("tick", 0, |_| panic!("unexpected host call"));
    for source in [
        "tick(); if (false) { tick = null; }",
        "tick(); return; length = 1;",
        "tick(); length ??= 1;",
        "tick(); for (assert in []) {}",
        "tick(); fn type() {}",
        "tick(); export to_string = 0;",
    ] {
        let error = engine.eval(source).expect_err(source);
        assert_eq!(error.kind, ErrorKind::Runtime);
        assert!(error.message.contains("read-only global"), "{error}");
    }
    let error = engine
        .eval("tick();\n  type = 1;\nlength = 2;")
        .unwrap_err();
    assert_eq!((error.location.line, error.location.column), (2, 3));
    assert!(error.message.contains("'type'"));
}

#[test]
fn check_current_global_map_and_allow_import_alias_on_each_run() {
    let mut engine = Engine::new();
    let program = engine.compile("count = 1; return count;").unwrap();
    let other = engine.clone();
    assert_eq!(engine.run(&program).unwrap().value(), &1.into());
    engine.set_global("count", 10);
    assert_eq!(engine.run(&program).unwrap_err().kind, ErrorKind::Runtime);
    assert_eq!(other.run(&program).unwrap().value(), &1.into());

    engine.set_global("list", 3);
    let error = engine.eval("import list;").unwrap_err();
    assert_eq!(error.location.column, 8);
    assert!(error.message.contains("read-only global variable 'list'"));
    let program = engine
        .compile("import list as sequence; export count; return sequence.push([list], count ?? 0);")
        .unwrap();
    let module = engine.run(&program).unwrap();
    assert_eq!(module.get("count"), Some(&10.into()));
    assert_eq!(module.value(), &Value::list([3.into(), 10.into()]));
}

#[test]
fn check_definition_snapshot_and_preserve_call_site_on_entry() {
    let mut engine = Engine::new();
    engine.register_fn("tick", 0, |_| panic!("unexpected function body"));
    let program = engine
        .compile_with_name(
            "export fn run() {\n  tick();\n  if (false) { count = 1; }\n}",
            "provider.ime",
        )
        .unwrap();
    engine.set_global("count", 10);
    let module = engine.run(&program).unwrap();
    let mut client = Engine::new();
    let error = client.call(module.get("run").unwrap(), &[]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert_eq!(error.source_name.as_ref(), "provider.ime");
    assert_eq!((error.location.line, error.location.column), (3, 16));
    assert!(error.trace.is_empty());

    client.register_module_export("rule", &module);
    let call = client
        .compile_with_name("import rule;\nrule.run();", "caller.ime")
        .unwrap();
    let error = client.run(&call).unwrap_err();
    assert_eq!(error.source_name.as_ref(), "provider.ime");
    assert_eq!((error.location.line, error.location.column), (3, 16));
    assert_eq!(error.trace.len(), 1);
    assert_eq!(error.trace[0].source.as_ref(), "caller.ime");
    assert_eq!(error.trace[0].location.line, 2);

    let local = client
        .eval("return () => { count = 1; return count; };")
        .unwrap();
    assert_eq!(engine.call(&local, &[]).unwrap(), 1.into());
}

#[test]
fn allow_parameter_and_capture_to_shadow_read_only_global() {
    let mut engine = Engine::new();
    engine.set_global("count", 10);
    let result = engine
        .eval(
            r#"
fn make(count) {
    count += 1;
    return () => { count += 2; return count; };
}
f = make(1);
return [count, f(), f(), ((length) => length + 1)(6)];
"#,
        )
        .unwrap();
    assert_eq!(
        result,
        Value::list([10.into(), 4.into(), 4.into(), 7.into()])
    );
}

#[test]
fn check_length_for_collection_string_and_range() {
    let engine = Engine::new();

    // Core `length` on all supported types & overflow on huge Range
    assert_eq!(
        engine
            .eval("return [length(''), length('a🦀界'), length([1, 2]), length({a: 1, b: 2}), length(1..4), length(1..=4), length(4..1), length(2..2)];")
            .unwrap(),
        Value::list([
            0.into(),
            3.into(),
            2.into(),
            2.into(),
            3.into(),
            4.into(),
            3.into(),
            0.into(),
        ])
    );
    let huge_len = engine
        .eval("return length(-9223372036854775808..=9223372036854775807);")
        .unwrap_err();
    assert_eq!(huge_len.kind, ErrorKind::Runtime);
    assert_eq!(huge_len.message, "length exceeds integer range");

    let invalid = engine.eval("return length(123);").unwrap_err();
    assert_eq!(invalid.kind, ErrorKind::Runtime);
    assert_eq!(
        invalid.message,
        "length expects a string, list, map or range"
    );
}
