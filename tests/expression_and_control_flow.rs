use oime_script::{Engine, ErrorKind, IntRange, Value};

#[path = "expression_and_control_flow/control_flow.rs"]
mod control_flow;
#[path = "expression_and_control_flow/pipe.rs"]
mod pipe;
#[path = "expression_and_control_flow/value.rs"]
mod value;

fn eval(source: &str) -> Value {
    Engine::new()
        .eval(source)
        .unwrap_or_else(|error| panic!("unexpected error: {error}\nsource:\n{source}"))
}

#[test]
fn check_precedence_short_circuit_and_numeric_precision() {
    let source = r#"
return [
  2 + 3 * (9 - 5) % 7,
  -2 * 3,
  --5,
  7 / 2,
  4 / 2,
  10 - 3 - 2,
  100 / 10 / 2,
  !0 == 1,
  (true == !1) == 2,
  (!0) == 1,
  !(0 == 1),
  !false && true,
  !true || true,
  false && (1 / 0),
  true || (1 / 0),
  0 || 9,
  null || 'fallback',
  'first' && 'second',
  'abc' < 'abd',
  '中文' > 'abc',
  9007199254740993 > 9007199254740992.0,
  9007199254740993 != 9007199254740992.0,
  9223372036854775807 < 9223372036854775808.0,
  9223372036854775807 != 9223372036854775808.0,
  -9223372036854775808 == -9223372036854775808.0,
  -9223372036854775808 > -9223372036854777856.0,
  0 > -0.5,
  0 < 0.5,
  -1 > -1.5,
  -1 < -0.5,
  -1.5 < -1,
  -0.5 < 0,
  -9223372036854775808 / -1,
];
"#;
    assert_eq!(
        eval(source),
        Value::list([
            7.into(),
            (-6).into(),
            5.into(),
            3.5.into(),
            2.0.into(),
            5.into(),
            5.0.into(),
            false.into(),
            false.into(),
            false.into(),
            true.into(),
            true.into(),
            true.into(),
            false.into(),
            true.into(),
            0.into(),
            "fallback".into(),
            "second".into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            9223372036854775808.0.into(),
        ])
    );

    assert_eq!(
        eval("fn flag_map() { return {active: [false]}; } return !flag_map().active[0];"),
        true.into()
    );
    assert_eq!(
        eval("return -1..=3;").as_range(),
        Some(IntRange {
            start: -1,
            end: 3,
            inclusive: true,
        })
    );
    assert_eq!(
        eval("return 1..-3;").as_range(),
        Some(IntRange {
            start: 1,
            end: -3,
            inclusive: false,
        })
    );
}

#[test]
fn preserve_non_null_value_during_coalescing() {
    for expression in ["false", "true", "0", "0.0", "''", "[]", "{}", "1..3"] {
        let target = eval(&format!("return {expression};"));
        let actual = eval(&format!("return {expression} ?? 1 / 0;"));
        assert_eq!(actual.type_name(), target.type_name(), "{expression}");
        assert_eq!(actual, target, "{expression}");
    }
    assert_eq!(eval("return null??null??false??42;"), false.into());
    assert!(eval("return null ?? null;").is_null());
    assert_eq!(eval("return (null ?? (x) => x + 1)(2);"), 3.into());
}

#[test]
fn assign_only_when_variable_is_null() {
    for expression in ["false", "true", "0", "0.0", "''", "[]", "{}", "1..3"] {
        let source = format!("x = {expression}; x ??= 1 / 0; return x;");
        let target = eval(&format!("return {expression};"));
        let actual = eval(&source);
        assert_eq!(actual.type_name(), target.type_name(), "{expression}");
        assert_eq!(actual, target, "{expression}");
    }
    assert_eq!(
        eval("x = null; x ??= null ?? 3 |> $ * 2; x ??= unknown; return x;"),
        6.into()
    );
    assert!(eval("x = null; x ??= null; return x;").is_null());
}

#[test]
fn report_coalescing_assignment_read_and_evaluation_error() {
    let engine = Engine::new();
    for (source, message) in [
        ("x ??= 2;", "unknown name 'x'"),
        (
            "if (false) { x = 1; } x ??= 2;",
            "variable 'x' is uninitialized",
        ),
        ("x = null; x ??= missing;", "unknown name 'missing'"),
    ] {
        let error = engine.eval(source).expect_err(source);
        assert_eq!(error.kind, ErrorKind::Runtime);
        assert_eq!(error.message, message);
    }
}

#[test]
fn bind_coalescing_between_or_and_conditional() {
    for (expression, target) in [
        ("false || null ?? 7", 7.into()),
        ("false ?? true || 7", false.into()),
        ("(false ?? true) || 7", 7.into()),
        ("true ?? false && 7", true.into()),
        ("false ?? true ? 1 : 2", 2.into()),
        ("true ? null ?? 3 : 4", 3.into()),
        ("true ? null : 4 ?? 5", Value::NULL),
        ("2 ?? 3 |> $ + 4", 6.into()),
        ("null |> $ ?? 3 |> $ * 2", 6.into()),
    ] {
        assert_eq!(
            eval(&format!("return {expression};")),
            target,
            "{expression}"
        );
    }
}

#[test]
fn propagate_error_from_active_coalescing_operand() {
    let engine = Engine::new();
    for source in [
        "return unknown ?? 1;",
        "if (false) { x = 0; } return x ?? 1;",
        "return {}.key ?? 1;",
        "return [1][2] ?? 1;",
        "return 1 / 0 ?? 1;",
        "return null ?? 1 / 0;",
    ] {
        assert_eq!(
            engine.eval(source).expect_err(source).kind,
            ErrorKind::Runtime
        );
    }
    assert_eq!(eval("return false ?? unknown;"), false.into());
}

#[test]
fn preserve_conditional_value_and_apply_script_truthiness() {
    for (expression, target) in [
        ("true ? false : 1 / 0", false.into()),
        ("false ? missing() : null", Value::NULL),
        ("null ? 1 / 0 : 'ok'", "ok".into()),
        ("0 ? 1 : 2", 1.into()),
        ("'' ? 1 : 2", 1.into()),
        ("[] ? 1 : 2", 1.into()),
        ("{} ? 1 : 2", 1.into()),
    ] {
        assert_eq!(
            eval(&format!("return {expression};")),
            target,
            "{expression}"
        );
    }

    let error = Engine::new()
        .eval("return false ? 1 :\n  1 / 0;")
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert_eq!((error.location.line, error.location.column), (2, 5));
}

#[test]
fn associate_conditional_to_right_between_or_and_pipe() {
    let source = r#"
classify = (x) => x in 1..=3 ? {label: 'yes'} : {label: 'no'};
return [
  true ? false : true ? 2 : 3,
  true ? false ? 1 : 2 : 3,
  false ? 1 : true ? 2 : 3,
  true || false ? 4 : 0,
  5 |> $ > 0 ? $ : 0 |> $ + 1,
  3 |> $ > 0 ? ($ |> $ * 2) + $ : 0,
  {result: false ? 'skip' : classify(2).label}.result,
  (false ? (x) => x : (x) => x * 2)(4),
];
"#;
    assert_eq!(
        eval(source),
        Value::list([
            false.into(),
            2.into(),
            2.into(),
            4.into(),
            6.into(),
            9.into(),
            "yes".into(),
            8.into(),
        ])
    );
}

#[test]
fn control_pipe_scope_with_grouping() {
    let source = r#"
return [
  true ? 1 : 2 |> $ + 10,
  true ? 1 : (2 |> $ + 10),
  true ? (1 |> $ + 10) : 2,
  false && 1 / 0 |> to_string($),
  false && (1 / 0 |> to_string($)),
];
"#;
    assert_eq!(
        eval(source),
        Value::list([11.into(), 1.into(), 11.into(), "false".into(), false.into()])
    );
}

#[test]
fn evaluate_active_operand_once_in_conditional_and_coalescing() {
    use std::sync::{Arc, Mutex};

    let mut engine = Engine::new();
    let call_log = Arc::new(Mutex::new(Vec::new()));
    let log = call_log.clone();
    engine.register_fn("record", 1, move |argument_list| {
        log.lock().unwrap().push(argument_list[0].clone());
        Ok(argument_list[0].clone())
    });
    let source = r#"
value = null;
value ??= record(8);
value ??= record(9);
return [
  record(true) ? record(1) : record(2),
  record(false) ? record(3) : record(4),
  record(null) ?? record(5) ?? record(6),
  record(false) ?? record(7),
  value,
];
"#;
    assert_eq!(
        engine.eval(source).unwrap(),
        Value::list([1.into(), 4.into(), 5.into(), false.into(), 8.into()])
    );
    assert_eq!(
        *call_log.lock().unwrap(),
        [
            Value::from(8),
            true.into(),
            1.into(),
            false.into(),
            4.into(),
            Value::NULL,
            5.into(),
            false.into()
        ]
    );
}

#[test]
fn check_membership_without_standard_library() {
    let mut engine = Engine::new();
    for module in ["list", "map", "string"] {
        assert!(engine.remove_module(module));
    }
    for (expression, target) in [
        ("[1.0, {a: 2}] in [null, [1, {a: 2.0}]]", true),
        ("null in [false, null]", true),
        ("false in [0, null]", false),
        ("1 in []", false),
        ("'key' in {key: null}", true),
        ("'key' in {key: false}", true),
        ("'value' in {key: 'value'}", false),
        ("'🦀界' in 'a🦀界'", true),
        ("'a界' in 'a🦀界'", false),
        ("'' in 'abc'", true),
        ("true == (1 in [1])", true),
        ("[1, 2] |> 2 in $", true),
        ("2 |> $ + 1 in 1..=2 + 1 && !(4 in [3])", true),
    ] {
        let result = engine.eval(&format!("return {expression};")).unwrap();
        assert_eq!(result, target.into(), "{expression}");
    }
}

#[test]
fn match_range_membership_to_iteration_in_either_direction() {
    let source = r#"
import list;
for (r in [-2..2, -2..=2, 2..-2, 2..=-2, 0..0, 0..=0]) {
  item_list = list.from(r);
  for (n in -3..=3) {
    assert((n in r) == (n in item_list));
  }
}
"#;
    eval(source);
}

#[test]
fn report_invalid_membership_at_operator() {
    let engine = Engine::new();
    for (left, right) in [
        ("1", "{}"),
        ("1", "'123'"),
        ("1.0", "1..3"),
        ("'x'", "null"),
        ("'map'", "list"),
        ("0", "1"),
        ("'a'", "123"),
    ] {
        let source = format!("import list;\nreturn {left}\n  in {right};");
        let error = engine.eval(&source).expect_err(&source);
        assert_eq!(error.kind, ErrorKind::Runtime, "{source}");
        assert_eq!(
            (error.location.line, error.location.column),
            (3, 3),
            "{source}"
        );
        assert!(error.message.contains("'in'"), "{error}");
    }
}

#[test]
fn evaluate_each_membership_operand_once_in_order() {
    use std::sync::{Arc, Mutex};

    let mut engine = Engine::new();
    let call_log = Arc::new(Mutex::new(Vec::new()));
    let log = call_log.clone();
    engine.register_fn("record", 1, move |argument_list| {
        log.lock().unwrap().push(argument_list[0].type_name());
        Ok(argument_list[0].clone())
    });
    let result = engine.eval("return record(1) in record([1]);").unwrap();
    assert_eq!(result, true.into());
    assert_eq!(*call_log.lock().unwrap(), ["Int", "List"]);
}

#[test]
fn check_arithmetic_concatenation_and_operator_error() {
    assert_eq!(eval("return 'a' + 'b';"), "ab".into());
    assert_eq!(
        eval("return [1] + [2, 3];"),
        Value::list([1.into(), 2.into(), 3.into()])
    );
    assert_eq!(eval("return 5.5 % 2.0;"), 1.5.into());
    assert_eq!(eval("return 7.5 - 3;"), 4.5.into());
    assert_eq!(eval("return -7 % 3;"), (-1).into());

    let engine = Engine::new();
    for (bad, needle) in [
        ("return 1 / 0;", "division by zero"),
        ("return 1.0 / -0.0;", "division by zero"),
        ("return 5 % 0;", "remainder by zero"),
        ("return 5.0 % -0.0;", "remainder by zero"),
        ("return 9223372036854775807 + 1;", "integer overflow"),
        ("return -9223372036854775808 - 1;", "integer overflow"),
        ("return 9223372036854775807 * 2;", "integer overflow"),
        ("return --9223372036854775808;", "integer overflow"),
        ("return -9223372036854775808 % -1;", "integer overflow"),
        (
            "x = 10000000000.0; for (i in 0..8) { x *= x; } return x;",
            "floating point overflow",
        ),
        ("return -'a';", "cannot negate"),
        ("return 1 + '1';", "'+'"),
        ("return [] - 1;", "'-'"),
        ("return null / 2;", "'/'"),
        ("return false % 2;", "'%'"),
        ("return [] >= {};", "'>='"),
        ("return true < false;", "'<'"),
        ("return !1 < 2;", "'<'"),
        ("return !1 * 2;", "'*'"),
        ("return 'a'..'z';", "'..'"),
        ("return 1.0..=2.0;", "'..='"),
        ("return (1..3)..5;", "'..'"),
        ("return 1..=(3..5);", "'..='"),
        ("return [][-1];", "out of bounds"),
        ("return [1][1];", "out of bounds"),
        ("return 'abc'[3];", "out of bounds"),
        ("return 'abc'[-4];", "out of bounds"),
        ("return [1]['0'];", "integer"),
        ("return {a: 1}.b;", "missing map key"),
        ("return {a: 1}[0];", "string"),
        ("m = {}; m[1] = 0;", "string"),
        ("return (1)[0];", "cannot index"),
        ("s = 'hi'; s[0] = 'x';", "list or map"),
        ("m = {}; m.a.b = 1;", "missing map key"),
        ("m = {}; m.a += 1;", "missing map key"),
        ("for (x in 10) {}", "cannot iterate"),
    ] {
        let error = engine.eval(bad).expect_err(bad);
        assert_eq!(error.kind, ErrorKind::Runtime, "{bad}: {error}");
        assert!(
            error.message.contains(needle),
            "{bad}: expected '{needle}' in '{}'",
            error.message
        );
    }
}
