use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use oime_script::{Arity, Engine, ErrorKind, IntRange, Limit, Module, Program, Value};

#[path = "module_and_embedding/collection.rs"]
mod collection;
#[path = "module_and_embedding/global_binding.rs"]
mod global_binding;
#[path = "module_and_embedding/list.rs"]
mod list;
#[path = "module_and_embedding/map.rs"]
mod map;
#[path = "module_and_embedding/math.rs"]
mod math;
#[path = "module_and_embedding/string.rs"]
mod string;

fn assert_module_member_list(name: &str, target: &[&str]) {
    let module = Engine::new().eval(&format!("import {name}; return {name};")).unwrap();
    assert!(module.is_module());
    let member_map = module.as_module().unwrap();
    let member_name_list: Vec<_> = member_map.keys().map(AsRef::as_ref).collect();
    assert_eq!(member_name_list, target);
    for (member, function) in member_map {
        assert_eq!(function.to_string(), format!("<builtin {name}.{member}>"));
    }
}

#[test]
fn preserve_builtin_identity_and_name_across_engine_and_alias() {
    let value = Engine::new()
        .eval("import list as sequence; import map; return [length, sequence.push, map.set, sequence.map];")
        .unwrap();
    let engine = Engine::new();
    assert_eq!(
        value,
        engine
            .eval("import list; import map; return [length, list.push, map.set, list.map];")
            .unwrap()
    );
    let error = engine.eval("import list as sequence; sequence.slice([]);").unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert_eq!(error.message, "list.slice expects 2 to 3 arguments, got 1");
}

#[test]
fn remove_one_standard_module_in_isolation() {
    let name_list = ["list", "map", "string", "math"];
    for module_to_remove in name_list {
        let mut engine = Engine::new();
        assert!(engine.has_module(module_to_remove));
        assert!(engine.remove_module(module_to_remove));
        assert_eq!(
            engine.eval(&format!("import {module_to_remove};")).unwrap_err().kind,
            ErrorKind::Runtime
        );
        for name in name_list {
            assert_eq!(
                engine.has_module(name),
                name != module_to_remove,
                "checking {name} after removing {module_to_remove}"
            );
        }
    }
}

#[test]
fn preserve_each_source_name_on_module_callback_error() {
    let provider = Engine::new();
    let program = provider
        .compile_with_name("export fn divide(n) { return 12 / n; }", "provider.ime")
        .unwrap();
    let mut client = Engine::new();
    client.register_module_export("rule", &provider.run(&program).unwrap());
    let program = client
        .compile_with_name(
            "import rule; import list;\nexport fn run(n) { return [n] |> list.map($, rule.divide); }",
            "consumer.ime",
        )
        .unwrap();
    let module = client.run(&program).unwrap();
    let error = module.call("run", &[0.into()]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert_eq!(error.source_name.as_ref(), "provider.ime");
    assert_eq!((error.location.line, error.location.column), (1, 33));
    assert!(error.to_string().contains("at run (consumer.ime:2:"));
    assert_eq!(
        module.call("run", &[2.into()]).unwrap(),
        Value::list([6.0.into()])
    );
}

#[test]
fn check_host_export_snapshot_and_thread_safety() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Engine>();
    assert_send_sync::<Program>();
    assert_send_sync::<Module>();
    assert_send_sync::<Value>();

    let mut engine = Engine::new();
    let tick_count = Arc::new(AtomicUsize::new(0));
    let callback_tick_count = tick_count.clone();
    engine.register_fn("tick", 0, move |_| {
        callback_tick_count.fetch_add(1, Ordering::Relaxed);
        Ok(Value::NULL)
    });
    engine.set_global("who", "A");

    let program = engine
        .compile_with_name(
            r#"
tick();
version = 1;
export version;
version = 2;
export fn greet(suffix) { return who + ':' + to_string(version) + suffix; }
export get_version = () => version;
export who;
return 'init-ok';
"#,
            "app.ime",
        )
        .unwrap();
    assert_eq!(program.source_name(), "app.ime");

    let first_module = engine.run(&program).unwrap();
    assert_eq!(first_module.value(), &"init-ok".into());
    assert_eq!(first_module.get("version"), Some(&1.into()));
    assert_eq!(first_module.get("who"), Some(&"A".into()));
    assert_eq!(first_module.get("missing"), None);
    let export_key_list: Vec<_> = first_module.export().keys().map(AsRef::as_ref).collect();
    assert_eq!(
        export_key_list,
        vec!["get_version", "greet", "version", "who"]
    );

    // Updating global affects future runs, not existing module snapshots.
    engine.set_global("who", "B");
    let second_module = engine.run(&program).unwrap();
    assert_eq!(
        first_module.call("greet", &["!".into()]).unwrap(),
        "A:2!".into()
    );
    assert_eq!(
        second_module.call("greet", &["?".into()]).unwrap(),
        "B:2?".into()
    );
    assert_eq!(
        engine.call(first_module.get("get_version").unwrap(), &[]).unwrap(),
        2.into()
    );
    assert_eq!(tick_count.load(Ordering::Relaxed), 2);

    // Concurrent calls share immutable Module safely.
    std::thread::scope(|scope| {
        let job_list: Vec<_> = (0..8)
            .map(|index| {
                let module = &first_module;
                scope.spawn(move || {
                    let target = format!("A:2-{index}");
                    assert_eq!(
                        module.call("greet", &[format!("-{index}").into()]).unwrap(),
                        target.into()
                    );
                })
            })
            .collect();
        for job in job_list {
            job.join().unwrap();
        }
    });

    // Early top-level return preserves exports registered before returning.
    let early = engine
        .run(&engine.compile("export a = 1; if (true) { return 99; } export b = 2;").unwrap())
        .unwrap();
    assert_eq!(early.value(), &99.into());
    assert_eq!(early.get("a"), Some(&1.into()));
    assert_eq!(early.get("b"), None);
}

#[test]
fn run_score_report_within_default_budget() {
    let mut engine = Engine::new();
    let text = engine
        .compile(
            "import string;
             export upper = string.upper;
             export join = (separator, left, right) => left + separator + right;",
        )
        .unwrap();
    engine.register_module_export("text", &engine.run(&text).unwrap());
    engine.register_module("rule", |rule| {
        rule.set("pass_score", 60).set("pass_label", "pass").set("fail_label", "retry");
    });
    let program = engine.compile_with_name(include_str!("../examples/report.ime"), "report.ime").unwrap();
    let module = engine.run(&program).unwrap();

    let score_list = Value::list([85, 52, 60].into_iter().cycle().take(500).map(Value::from));
    let target = Value::list(["PASS-85", "RETRY-52", "PASS-60"].into_iter().cycle().take(500).map(Value::from));
    assert_eq!(module.call("report", &[score_list]).unwrap(), target);

    let range = engine.eval("return 59..=60;").unwrap();
    assert_eq!(
        module.call("report", &[range]).unwrap(),
        Value::list(["RETRY-59".into(), "PASS-60".into()])
    );
}

#[test]
fn check_import_export_alias_and_engine_isolation() {
    let mut provider = Engine::new();
    provider.set_global("secret", 100);
    provider.register_module("arithmetic", |builder| {
        builder
            .set("pi", std::f64::consts::PI)
            .register_fn("double", 1, |argument_list| {
                let number = argument_list[0].as_i64().ok_or("expected integer")?;
                Ok((number * 2).into())
            })
            .register_fn_with_arity("add", Arity::Range(2, 3), |argument_list| {
                let mut sum = 0_i64;
                for argument in argument_list {
                    sum += argument.as_i64().ok_or("expected integer")?;
                }
                Ok(sum.into())
            })
            .register_fn_with_arity("sum", Arity::AtLeast(1), |argument_list| {
                let mut sum = 0_i64;
                for argument in argument_list {
                    sum += argument.as_i64().ok_or("expected integer")?;
                }
                Ok(sum.into())
            });
    });

    assert!(provider.has_module("math"));
    assert!(provider.has_module("arithmetic"));

    let helper_program = provider
        .compile(
            r#"
import arithmetic as numeric;
export fn compute(n) { return numeric.add(numeric.double(n), secret); }
export numeric;
"#,
        )
        .unwrap();
    let helper_module = provider.run(&helper_program).unwrap();
    provider.register_module_export("helper", &helper_module);
    provider.set_global("secret", 999);

    // Another engine without `secret` or `arithmetic` can call exported closures from `helper`.
    let mut consumer = Engine::with_limit(Limit {
        max_string_byte: 8,
        ..Limit::default()
    });
    consumer.register_module_export("helper", &helper_module);
    assert!(!consumer.has_module("arithmetic"));
    assert!(consumer.has_module("helper"));
    assert_eq!(
        consumer
            .eval("import helper as tool; return [tool.compute(5), tool.numeric.sum(1, 2, 3), tool.numeric['pi'] > 3.14];")
            .unwrap(),
        Value::list([110.into(), 6.into(), true.into()])
    );

    // Removing module doesn't affect already-initialized modules, only future imports.
    let consumer_module = consumer
        .run(&consumer.compile("import helper; export fn run() { return helper.compute(2); }").unwrap())
        .unwrap();
    assert!(consumer.remove_module("helper"));
    assert!(!consumer.has_module("helper"));
    assert!(!consumer.remove_module("helper"));
    assert_eq!(consumer_module.call("run", &[]).unwrap(), 104.into());
    assert_eq!(
        consumer.eval("import helper;").unwrap_err().kind,
        ErrorKind::Runtime
    );

    // Syntax errors for import/export placement and readonly module bindings.
    let engine = Engine::new();
    for bad in [
        "fn f() { import math; }",
        "if (true) { import math; }",
        "while (false) { import math; }",
        "for (i in [1]) { import math; }",
        "fn f() { export a = 1; }",
        "if (true) { export a = 1; }",
        "if (true) { export fn f() {} }",
        "x = 1; import math;",
        "import math; x = 1; import math as numeric;",
        "import math; math = 1;",
        "import math; math += 1;",
        "import math as numeric; numeric = 1;",
        "import math; fn math() {}",
        "import math; export math = 1;",
        "import math; export fn math() {}",
        "import math; for (math in [1]) {}",
        "import math; for (math, v in {a: 1}) {}",
        "import math; for (k, math in {a: 1}) {}",
        "import math; import math;",
        "import math; import other as math;",
        "export import math;",
        "import 123;",
        "import math as;",
    ] {
        assert_eq!(
            engine.compile(bad).expect_err(bad).kind,
            ErrorKind::Syntax,
            "{bad}"
        );
    }

    // Shadowing imported module inside a function is allowed.
    assert_eq!(
        engine
            .eval(
                r#"
import math;
fn with_parameter(math) { return math + 1; }
fn with_local() { math = 10; return math; }
fn with_loop_pair() {
  for (k, math in {a: 10}) {
    return [k, math];
  }
}
return [with_parameter(5), with_local(), with_loop_pair(), type(math)];
"#,
            )
            .unwrap(),
        Value::list([6.into(), 10.into(), Value::list(["a".into(), 10.into()]), "Module".into(),])
    );

    // Runtime module errors
    for bad in [
        "import missing;",
        "import math; return math.missing;",
        "import math; return math[0];",
        "import math; math.abs = 1;",
        "import math; return length(math);",
        "import math; for (k in math) {}",
        "import math; for (k, v in math) {}",
    ] {
        assert_eq!(
            engine.eval(bad).expect_err(bad).kind,
            ErrorKind::Runtime,
            "{bad}"
        );
    }

    // Flexible arity errors
    assert_eq!(
        provider.eval("import arithmetic; arithmetic.add(1);").unwrap_err().kind,
        ErrorKind::Runtime
    );
    assert_eq!(
        provider.eval("import arithmetic; arithmetic.add(1, 2, 3, 4);").unwrap_err().kind,
        ErrorKind::Runtime
    );
    assert_eq!(
        provider.eval("import arithmetic; arithmetic.sum();").unwrap_err().kind,
        ErrorKind::Runtime
    );
}

#[test]
fn check_trace_host_error_and_value_accessor() {
    let mut engine = Engine::new();
    engine.register_fn("boom", 0, |_| Err("disk full".to_owned()));
    engine.register_fn_with_arity("head", Arity::AtLeast(1), |argument_list| {
        Ok(argument_list[0].clone())
    });
    let error = engine.eval("return head();").unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert!(error.message.contains("at least 1"));

    let program = engine
        .compile_with_name(
            "fn leaf() { boom(); }\nfn middle() { leaf(); }\nexport fn top() { middle(); }",
            "trace.ime",
        )
        .unwrap();
    let module = engine.run(&program).unwrap();
    let error = module.call("top", &[]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Host);
    assert_eq!(error.source_name.as_ref(), "trace.ime");
    assert_eq!(error.location.line, 1);
    assert!(error.message.contains("boom: disk full"), "{error}");
    assert_eq!(error.trace.len(), 2);
    assert_eq!(error.trace[0].function.as_ref(), "middle");
    assert_eq!(error.trace[0].location.line, 2);
    assert_eq!(error.trace[1].function.as_ref(), "top");
    assert_eq!(error.trace[1].location.line, 3);

    // Calling missing export & calling non-callable via Engine::call
    let missing = module.call("nope", &[]).unwrap_err();
    assert_eq!(missing.kind, ErrorKind::Runtime);
    assert_eq!(missing.source_name.as_ref(), "trace.ime");

    let host_error = engine.call(&Value::from(42), &[]).unwrap_err();
    assert_eq!(host_error.kind, ErrorKind::Runtime);
    assert_eq!(host_error.source_name.as_ref(), "<host>");

    // Closure arity mismatch via Engine::call uses closure's source name
    let closure = module.get("top").unwrap();
    let arity_error = engine.call(closure, &[1.into()]).unwrap_err();
    assert_eq!(arity_error.kind, ErrorKind::Runtime);
    assert_eq!(arity_error.source_name.as_ref(), "trace.ime");

    // Direct calls to builtin and native functions use <host> for errors outside script frames.
    let length_function = engine.eval("return length;").unwrap();
    assert_eq!(
        engine.call(&length_function, &["abc".into()]).unwrap(),
        3.into()
    );
    assert_eq!(
        engine.call(&length_function, &[]).unwrap_err().source_name.as_ref(),
        "<host>"
    );
    let head = engine.eval("return head;").unwrap();
    assert_eq!(engine.call(&head, &[7.into()]).unwrap(), 7.into());
    let error = engine.call(&head, &[]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert_eq!(error.source_name.as_ref(), "<host>");
    assert_eq!((error.location.line, error.location.column), (1, 1));
    assert!(error.trace.is_empty());

    // Updating a local copy preserves the host global.
    engine.set_global("config", Value::map([("a", 1.into())]));
    assert_eq!(
        engine.eval("copy = config; copy.a = 9; return copy.a;").unwrap(),
        9.into()
    );
    assert_eq!(engine.eval("return config.a;").unwrap(), 1.into());

    // Value public API accessors
    assert!(Value::default().is_null());
    assert!(closure.is_callable());
    assert!(!Value::from(1).is_callable());
    assert_eq!(Value::from(3_i32).as_i64(), Some(3));
    assert_eq!(Value::from(3_i32).as_f64(), Some(3.0));
    assert_eq!(Value::from(2.5).as_i64(), None);
    assert_eq!(Value::from(2.5).as_f64(), Some(2.5));
    assert_eq!(Value::from(true).as_bool(), Some(true));
    assert_eq!(Value::from(String::from("hi")).as_str(), Some("hi"));
    assert_eq!(
        Value::from(IntRange {
            start: 1,
            end: 5,
            inclusive: false,
        })
        .as_range(),
        Some(IntRange {
            start: 1,
            end: 5,
            inclusive: false,
        })
    );
    assert_eq!(format!("{:?}", Value::from("a")), "\"a\"");
}

#[test]
#[should_panic(expected = "invalid Arity::Range")]
fn panic_on_invalid_engine_arity_range() {
    let mut engine = Engine::new();
    engine.register_fn_with_arity("bad", Arity::Range(3, 1), |_| Ok(Value::NULL));
}

#[test]
#[should_panic(expected = "invalid Arity::Range")]
fn panic_on_invalid_module_arity_range() {
    let mut engine = Engine::new();
    engine.register_module("m", |builder| {
        builder.register_fn_with_arity("bad", Arity::Range(2, 0), |_| Ok(Value::NULL));
    });
}

#[test]
fn preserve_argument_error_order_and_builtin_name_under_alias() {
    let engine = Engine::new();
    for (module, call, requirement) in [
        ("list", "take([], -1)", "a non-negative integer count"),
        ("list", "drop([], 1.0)", "a non-negative integer count"),
        ("list", "slice([], null, false)", "integer start index"),
        ("list", "all([], 1)", "a callable function, got Int"),
        ("string", "slice('', 0, false)", "integer end index"),
        ("string", "repeat('', -1)", "a non-negative integer count"),
        (
            "string",
            "replace('', '', '', -1)",
            "a non-negative integer count",
        ),
        (
            "string",
            "pad_end('', -1, '')",
            "a non-negative integer width",
        ),
        ("string", "strip_suffix('', 1)", "a string suffix"),
        ("string", "has_prefix(0, 1)", "a string as first argument"),
        ("string", "last_index('', 1)", "a string substring"),
        ("map", "remove({}, 0)", "a string key"),
        ("map", "pick({}, [0])", "a list of string keys"),
        ("map", "omit({}, false)", "a list of string keys"),
        ("math", "round('1')", "a number"),
    ] {
        let source = format!("import {module} as lib; lib.{call};");
        let error = engine.eval(&source).expect_err(call);
        let (name, _) = call.split_once('(').unwrap();
        assert_eq!(error.kind, ErrorKind::Runtime, "{call}");
        assert_eq!(
            error.message,
            format!("{module}.{name} expects {requirement}"),
            "{call}"
        );
    }
}
