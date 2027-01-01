use oime_script::{Engine, ErrorKind, Limit, Value};

#[test]
fn propagate_child_limit_to_host_call() {
    let engine = Engine::with_limit(Limit {
        max_collection_len: 2,
        max_string_byte: 4,
        ..Limit::default()
    });
    let identity = engine.eval("return (x) => x;").unwrap();
    let wrap = |leaf| Value::map([("v", Value::list([leaf]))]);
    let valid = wrap(Value::map([
        ("edge", Value::list(["🦀".into(), 0.into()])),
        ("b", Value::NULL),
    ]));
    assert_eq!(
        engine
            .call(&identity, std::slice::from_ref(&valid))
            .unwrap(),
        valid
    );

    for (leaf, kind, reason) in [
        (
            Value::list([1.into(), 2.into(), 3.into()]),
            ErrorKind::Limit,
            "collection length limit exceeded",
        ),
        (
            Value::map([("a", 1.into()), ("b", 2.into()), ("c", 3.into())]),
            ErrorKind::Limit,
            "collection length limit exceeded",
        ),
        (
            Value::map([("abcde", Value::NULL)]),
            ErrorKind::Limit,
            "string byte limit exceeded",
        ),
        ("🦀!".into(), ErrorKind::Limit, "string byte limit exceeded"),
        (f64::NAN.into(), ErrorKind::Runtime, "number must be finite"),
    ] {
        let error = engine.call(&identity, &[wrap(leaf)]).unwrap_err();
        assert_eq!(error.kind, kind);
        assert_eq!(error.message, reason);
    }
}

#[test]
fn track_bound_growth_and_shrinkage_on_replace() {
    let engine = Engine::new();
    let receiver = Engine::with_limit(Limit {
        max_collection_len: 2,
        max_string_byte: 2,
        ..Limit::default()
    });
    let identity = receiver.eval("return (x) => x;").unwrap();
    for (source, is_within_limit) in [
        ("x = ['abc']; x[0] = 0; return x;", true),
        ("x = [0]; x[0] = 'abc'; return x;", false),
        ("x = {a: [1, 2, 3]}; x.a = 0; return x;", true),
        ("x = {a: 0}; x.a = [1, 2, 3]; return x;", false),
        ("x = {}; x.abc = 0; return x;", false),
        ("x = {a: 1, b: 2}; x.c = 3; return x;", false),
        ("x = {a: [{b: 'abc'}]}; x.a[0].b = 0; return x;", true),
        ("x = [{a: [0]}]; x[0].a[0] = [1, 2, 3]; return x;", false),
        ("x = [{a: 'abc'}, {a: 'xyz'}]; x[0].a = 0; return x;", false),
    ] {
        let value = engine.eval(source).unwrap();
        let result = receiver.call(&identity, std::slice::from_ref(&value));
        if is_within_limit {
            assert_eq!(result.unwrap(), value, "{source}");
        } else {
            assert_eq!(result.unwrap_err().kind, ErrorKind::Limit, "{source}");
        }
    }
}

#[test]
fn recompute_value_bound_after_path_update() {
    let version_list = Engine::new()
        .eval("old = [{v: [1, 2, 3]}]; new = old; new[0].v = [9]; return [old, new];")
        .unwrap();
    let version_list = version_list.as_list().unwrap();
    let receiver = Engine::with_limit(Limit {
        max_collection_len: 1,
        ..Limit::default()
    });
    let identity = receiver.eval("return (v) => v;").unwrap();
    let error = receiver.call(&identity, &version_list[..1]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.message, "collection length limit exceeded");
    assert_eq!(
        receiver.call(&identity, &version_list[1..]).unwrap(),
        version_list[1]
    );
}

#[test]
fn enforce_depth_limit_across_list_and_map() {
    let engine = Engine::new();
    let identity = engine.eval("return (x) => x;").unwrap();
    let mut value = Value::NULL;
    for _ in 0..32 {
        value = Value::list([Value::map([("v", value)])]);
    }
    assert!(engine.call(&identity, std::slice::from_ref(&value)).is_ok());
    let error = engine.call(&identity, &[Value::list([value])]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.message, "value nesting limit exceeded");
}

#[test]
fn apply_receiver_collection_limit_to_closure_capture() {
    let producer = Engine::new();
    let closure = producer
        .eval(
            "record = {v: [1, 2, 3]}; return (read) => { if (read) { return record; } return 0; };",
        )
        .unwrap();
    assert_eq!(producer.call(&closure, &[false.into()]).unwrap(), 0.into());
    let receiver = Engine::with_limit(Limit {
        max_collection_len: 2,
        ..Limit::default()
    });
    let error = receiver.call(&closure, &[false.into()]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.message, "collection length limit exceeded");
}

#[test]
fn check_module_member_on_assignment_read() {
    let mut engine = Engine::with_limit(Limit {
        max_collection_len: 2,
        max_string_byte: 4,
        ..Limit::default()
    });
    engine.register_module("config", |builder| {
        builder
            .set("data", Value::list([1.into(), 2.into(), 3.into()]))
            .set("text", "hello")
            .set("bad", f64::NAN)
            .set("ok", Value::list([1.into()]));
    });
    let check = |statement: &str, kind, message: &str| {
        let error = engine
            .eval(&format!("import config;\n{statement}"))
            .unwrap_err();
        assert_eq!(error.kind, kind, "{statement}");
        assert_eq!(error.message, message, "{statement}");
        assert_eq!(error.location.line, 2, "{statement}");
    };
    for statement in [
        "return config.data;",
        "config.data[0] /= 0;",
        "config.data[3] = 0;",
    ] {
        check(
            statement,
            ErrorKind::Limit,
            "collection length limit exceeded",
        );
    }
    for statement in ["return config.text;", "config['text'] += 1;"] {
        check(statement, ErrorKind::Limit, "string byte limit exceeded");
    }
    for statement in ["return config.bad;", "config.bad += 1;"] {
        check(statement, ErrorKind::Runtime, "number must be finite");
    }
    // Direct assignment never reads the old member. Valid nested writes are read-only too.
    for statement in ["config.bad = 1;", "config.ok[0] += 1;"] {
        check(statement, ErrorKind::Runtime, "cannot modify a module");
    }
}

#[test]
fn validate_host_value_depth_and_equality_with_subtree_reuse() {
    let engine = Engine::new();

    // Lists up to depth 64 succeed; depth 65 hits Limit.
    assert!(
        engine
            .eval("v = 0; for (i in 0..64) { v = [v]; } return v;")
            .is_ok()
    );
    assert_eq!(
        engine
            .eval("v = 0; for (i in 0..65) { v = [v]; } return v;")
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );

    // Closures capturing closures also count toward MAX_VALUE_DEPTH (64).
    assert_eq!(
        engine
            .eval("f = 0; for (i in 0..65) { f = () => f; } return f;")
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );

    // Modules propagate member nesting depth.
    let mut module_engine = Engine::new();
    let depth_50_module = module_engine
        .run(
            &module_engine
                .compile("v = 0; for (i in 0..50) { v = [v]; } export v;")
                .unwrap(),
        )
        .unwrap();
    module_engine.register_module_export("depth_50_module", &depth_50_module);
    assert!(
        module_engine
            .eval("import depth_50_module; wrapper = depth_50_module; for (i in 0..13) { wrapper = [wrapper]; } return wrapper;")
            .is_ok()
    );
    assert_eq!(
        module_engine
            .eval("import depth_50_module; wrapper = depth_50_module; for (i in 0..14) { wrapper = [wrapper]; } return wrapper;")
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );

    // Shared DAG subtrees compare in linear time; exponential string growth stops on Limit.
    let tight = Engine::with_limit(Limit {
        max_step: 2000,
        ..Limit::default()
    });
    assert_eq!(
        tight
            .eval("a = [0]; b = [0]; for (i in 0..20) { a = [a, a]; b = [b, b]; } return a == b;")
            .unwrap(),
        true.into()
    );
    assert_eq!(
        tight
            .eval("a = [0]; b = [0]; for (i in 0..20) { a = [a, a]; b = [b, b]; } return b in [a];")
            .unwrap(),
        true.into()
    );
    assert_eq!(
        tight
            .eval("import list; return list.sort(list.from(1..=1000));")
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );
    assert_eq!(
        tight
            .eval("s = 'a'; while (true) { s += s; }")
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );

    // Host values obey receiving engine's limits & reject non-finite floats (NaN, +-Inf).
    let mut host = Engine::with_limit(Limit {
        max_string_byte: 4,
        ..Limit::default()
    });
    host.set_global("big", Value::list([Value::map([("large", 1.into())])]));
    host.set_global("nan_value", Value::from(f64::NAN));
    host.set_global("positive_infinity", Value::from(f64::INFINITY));
    host.set_global("negative_infinity", Value::from(f64::NEG_INFINITY));
    assert_eq!(host.eval("return big;").unwrap_err().kind, ErrorKind::Limit);
    for name in ["nan_value", "positive_infinity", "negative_infinity"] {
        assert_eq!(
            host.eval(&format!("return {name};")).unwrap_err().kind,
            ErrorKind::Runtime,
            "{name}"
        );
    }

    // Module with > max_collection_len members can still be imported; member limits checked on read.
    let mut member_limit_engine = Engine::with_limit(Limit {
        max_collection_len: 2,
        max_string_byte: 4,
        ..Limit::default()
    });
    member_limit_engine.register_module("big", |builder| {
        builder
            .set("a", 1)
            .set("b", 2)
            .set("c", 3)
            .set("long", "12345")
            .set("inf", f64::INFINITY);
    });
    assert_eq!(
        member_limit_engine
            .eval("import big; return big.c;")
            .unwrap(),
        3.into()
    );
    assert_eq!(
        member_limit_engine
            .eval("import big; return big.long;")
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );
    assert_eq!(
        member_limit_engine
            .eval("import big; return big.inf;")
            .unwrap_err()
            .kind,
        ErrorKind::Runtime
    );
}
