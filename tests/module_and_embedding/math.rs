use oime_script::{Engine, ErrorKind, Value};

#[test]
fn verify_module_export() {
    super::assert_module_member_list(
        "math",
        &["abs", "ceil", "clamp", "floor", "max", "min", "round"],
    );
}

#[test]
fn preserve_operand_identity_in_min_max_and_clamp() {
    let engine = Engine::new();
    for (call, target) in [
        ("numeric.min('猫', '狗')", Value::from("狗")),
        ("numeric.max('apple', 'apples')", "apples".into()),
        ("numeric.min(1, 1.0)", 1.into()),
        ("numeric.min(1.0, 1)", 1.0.into()),
        ("numeric.max(1, 1.0)", 1.into()),
        ("numeric.max(1.0, 1)", 1.0.into()),
        (
            "numeric.min(9007199254740993, 9007199254740992.0)",
            9007199254740992.0.into(),
        ),
        (
            "numeric.max(9007199254740992.0, 9007199254740993)",
            9007199254740993_i64.into(),
        ),
        ("numeric.clamp(1.5, 1, 2)", 1.5.into()),
        ("numeric.clamp(1, 1.0, 2.0)", 1.into()),
        ("numeric.clamp(2.0, 1, 2)", 2.0.into()),
        ("numeric.clamp(1, 1.0, 1.0)", 1.into()),
        ("numeric.clamp(-3, -2.5, 1)", (-2.5).into()),
        ("numeric.clamp(3.5, -2.5, 2)", 2.into()),
        (
            "numeric.clamp(9007199254740992.0, 9007199254740993, 9223372036854775807)",
            9007199254740993_i64.into(),
        ),
    ] {
        let actual = engine
            .eval(&format!("import math as numeric; return {call};"))
            .unwrap();
        assert_eq!(actual.type_name(), target.type_name(), "{call}");
        assert_eq!(actual, target, "{call}");
    }
}

#[test]
fn preserve_numeric_type_in_abs_and_rounding() {
    let engine = Engine::new();
    for (call, target) in [
        (
            "math.abs(-9007199254740993)",
            Value::from(9007199254740993_i64),
        ),
        ("math.abs(-2.5)", 2.5.into()),
        ("math.floor(2.75)", 2.0.into()),
        ("math.floor(-2.25)", (-3.0).into()),
        ("math.floor(-9223372036854775808)", i64::MIN.into()),
        ("math.ceil(2.25)", 3.0.into()),
        ("math.ceil(-2.75)", (-2.0).into()),
        ("math.ceil(9223372036854775807)", i64::MAX.into()),
        ("math.round(2.25)", 2.0.into()),
        ("math.round(-2.75)", (-3.0).into()),
        ("math.round(2.5)", 3.0.into()),
        ("math.round(-2.5)", (-3.0).into()),
        ("math.round(9007199254740993)", 9007199254740993_i64.into()),
    ] {
        let actual = engine
            .eval(&format!("import math; return {call};"))
            .unwrap();
        assert_eq!(actual.type_name(), target.type_name(), "{call}");
        assert_eq!(actual, target, "{call}");
    }
}

#[test]
fn check_abs_overflow_and_clear_negative_zero() {
    let engine = Engine::new();
    let error = engine
        .eval("import math; return math.abs(-9223372036854775808);")
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert_eq!(error.message, "integer overflow");

    let zero = engine.eval("import math; return math.abs(-0.0);").unwrap();
    assert_eq!(zero.as_f64().unwrap().to_bits(), 0.0_f64.to_bits());
}

#[test]
fn require_math_import_and_reject_invalid_argument() {
    let engine = Engine::new();
    for name in [
        "math", "min", "max", "clamp", "abs", "floor", "ceil", "round",
    ] {
        let error = engine.eval(&format!("return {name};")).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Runtime, "{name}");
        assert!(error.message.contains("unknown name"), "{error}");
    }

    for call in [
        "math.abs('2')",
        "math.floor(true)",
        "math.ceil(null)",
        "math.round([])",
        "math.abs()",
        "math.round(1, 2)",
        "math.min(1)",
        "math.min(1, 2, 3)",
        "math.max(1)",
        "math.max(1, 2, 3)",
        "math.clamp(1, 2)",
        "math.clamp(1, 2, 3, 4)",
        "math.min(1, '2')",
        "math.min(false, true)",
        "math.max('2', 1)",
        "math.max([], [])",
        "math.clamp('b', 'a', 'c')",
        "math.clamp(1, null, 2)",
        "math.clamp(1, 0, true)",
        "math.clamp(0, 9007199254740993, 9007199254740992.0)",
    ] {
        let source = format!("import math; return {call};");
        assert_eq!(
            engine.eval(&source).expect_err(call).kind,
            ErrorKind::Runtime,
            "{call}"
        );
    }
}
