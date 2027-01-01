use oime_script::{Engine, ErrorKind, Value};

use super::eval;

#[test]
fn check_type_truthiness_conversion_and_equality() {
    let source = r#"
import math;
fn f() {}
g = () => 1;
return [
  type(null),
  type(true),
  type(0),
  type(0.0),
  type(''),
  type([]),
  type({}),
  type(1..3),
  type(math),
  type(f),
  type(g),
  type(length),
  to_string(null),
  to_string(false),
  to_string(42),
  to_string(0.0),
  to_string(-0.0),
  to_string(4 / 2),
  to_string(-3.0),
  to_string(0.5),
  to_string('文本'),
  to_string([1, 2]),
  to_string({a: 1}),
  to_string(1..4),
  to_string(4..=1),
  to_string(math),
  to_string(f),
  to_string(g),
  to_string(() => 1),
  to_string(length),
  to_string(to_string),
];
"#;
    assert_eq!(
        eval(source),
        Value::list([
            "Null".into(),
            "Bool".into(),
            "Int".into(),
            "Float".into(),
            "String".into(),
            "List".into(),
            "Map".into(),
            "Range".into(),
            "Module".into(),
            "Function".into(),
            "Function".into(),
            "Function".into(),
            "null".into(),
            "false".into(),
            "42".into(),
            "0.0".into(),
            "0.0".into(),
            "2.0".into(),
            "-3.0".into(),
            "0.5".into(),
            "文本".into(),
            "<list of 2>".into(),
            "<map of 1>".into(),
            "1..4".into(),
            "4..=1".into(),
            "<module math>".into(),
            "<function f>".into(),
            "<function g>".into(),
            "<function <closure>>".into(),
            "<builtin length>".into(),
            "<builtin to_string>".into(),
        ])
    );

    // Truthiness: only false and null are falsy
    let truthiness = r#"
fn is_truthy(v) {
  if (v) { return true; }
  return false;
}
return [
  is_truthy(null),
  is_truthy(false),
  is_truthy(true),
  is_truthy(0),
  is_truthy(0.0),
  is_truthy(''),
  is_truthy([]),
  is_truthy({}),
  is_truthy(1..1),
  is_truthy(() => false),
];
"#;
    assert_eq!(
        eval(truthiness),
        Value::list([
            false.into(),
            false.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
        ])
    );

    // Structural & identity equality
    let equality = r#"
import math;
import math as numeric;
f = () => 1;
return [
  null == null,
  null == false,
  0 == false,
  -0.0 == 0.0,
  0 == 0.0,
  [1, {a: 2.0}] == [1.0, {a: 2}],
  {b: 1, a: 2} == {a: 2, b: 1},
  {a: 1} != {a: 2},
  1..4 == 1..4,
  1..4 != 1..=4,
  math == numeric,
  f == f,
  (() => 1) == (() => 1),
  length == length,
  length != to_string,
];
"#;
    assert_eq!(
        eval(equality),
        Value::list([
            true.into(),
            false.into(),
            false.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            true.into(),
            false.into(),
            true.into(),
            true.into(),
        ])
    );
}

#[test]
fn reject_old_global_name() {
    let engine = Engine::new();
    for name in ["str", "len"] {
        let error = engine.eval(&format!("return {name}('abc');")).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Runtime);
        assert_eq!(error.message, format!("unknown name '{name}'"));
    }
}

#[test]
fn report_assert_failure_at_call_site() {
    let engine = Engine::new();
    for call in [
        "assert(true)",
        "assert(0, 'ok')",
        "assert('')",
        "assert([])",
        "assert({})",
    ] {
        assert_eq!(
            engine.eval(&format!("return {call};")).unwrap(),
            Value::NULL,
            "{call}"
        );
    }
    for (call, message) in [
        ("assert(null)", "assertion failed"),
        ("assert(false)", "assertion failed"),
        ("assert(false, '')", ""),
        ("assert(null, ' 数量无效 ')", " 数量无效 "),
    ] {
        let source = format!("fn validate() {{\n  {call};\n}}\nvalidate();");
        let error = engine.eval(&source).expect_err(call);
        assert_eq!(error.kind, ErrorKind::Runtime, "{call}");
        assert_eq!(error.message, message);
        assert_eq!(error.location.line, 2);
        assert_eq!(error.trace[0].location.line, 4);
    }
}

#[test]
fn validate_assert_message_type_and_arity() {
    let engine = Engine::new();
    for call in ["assert(true, 1)", "assert(false, null)"] {
        let error = engine.eval(&format!("{call};")).expect_err(call);
        assert_eq!(error.kind, ErrorKind::Runtime, "{call}");
        assert!(
            error.message.to_ascii_lowercase().contains("string"),
            "{error}"
        );
    }
    for call in ["assert()", "assert(true, 'ok', 'extra')"] {
        let error = engine.eval(&format!("{call};")).expect_err(call);
        assert_eq!(error.kind, ErrorKind::Runtime, "{call}");
        assert!(error.message.contains("expects"), "{error}");
    }
}

#[test]
fn index_string_by_unicode_scalar_from_either_end() {
    let engine = Engine::new();
    let index = engine.eval("return (text, index) => text[index];").unwrap();
    for text in [
        "",
        "界",
        "a🦀e\u{301}京0123456789",
        &"abcdefghij".repeat(40),
        &"中文".repeat(100),
        &"🌏🦀".repeat(100),
        &"a🦀界e\u{301}".repeat(80),
    ] {
        let scalar_list: Vec<_> = text.chars().collect();
        let scalar_count = scalar_list.len() as i64;
        for raw_index in (-scalar_count - 1..=scalar_count).chain([i64::MIN, i64::MAX]) {
            let result = engine.call(&index, &[text.into(), raw_index.into()]);
            let position = if raw_index < 0 {
                scalar_count + raw_index
            } else {
                raw_index
            };
            if (0..scalar_count).contains(&position) {
                assert_eq!(
                    result.unwrap(),
                    scalar_list[position as usize].to_string().into()
                );
            } else {
                let error = result.unwrap_err();
                assert_eq!(error.kind, ErrorKind::Runtime);
                assert_eq!(
                    error.message,
                    format!("index {raw_index} out of bounds for length {scalar_count}")
                );
            }
        }
    }
}

#[test]
fn preserve_path_snapshot_and_evaluate_right_side_before_write() {
    let result = eval(
        r#"
        a = [1, 2];
        a[a[0]] += a[1];
        row = {item_list: a};
        snapshot = () => row.item_list[1];
        row.item_list[1] += 3;
        row.extra = row.item_list;
        row.item_list[0] = 8;
        a[0] = 5;
        return [snapshot(), a, row.item_list, row.extra];
    "#,
    );
    assert_eq!(
        result,
        Value::list([
            4.into(),
            Value::list([5.into(), 4.into()]),
            Value::list([8.into(), 7.into()]),
            Value::list([1.into(), 7.into()]),
        ])
    );
}

#[test]
fn isolate_sibling_on_child_update() {
    let result = eval(
        "row = {item_list: [1, 2]};
         row_list = [row, row];
         row = null;
         row_list[-1].item_list[0] += row_list[0].item_list[1];
         row_list[0].item_list[-1] += row_list[1].item_list[0];
         return [row_list[0].item_list, row_list[1].item_list];",
    );
    assert_eq!(
        result,
        Value::list([
            Value::list([1.into(), 5.into()]),
            Value::list([3.into(), 2.into()]),
        ])
    );
}

#[test]
fn check_compound_assignment_and_copy_on_write() {
    let source = r#"
x = 10;
x += 5;
x -= 3;
x *= 2;
x %= 7;
y = x;
y /= 2;

original = {
  score_list: [60, 75],
  child: {count: 1},
};
copy = original;
copy.score_list[-1] += 5;
copy.child.count *= 4;
copy['new-key'] = 'ok';
copy.score_list += [90];

return [
  x,
  y,
  original.score_list,
  copy.score_list,
  original.child.count,
  copy.child.count,
  copy['new-key'],
];
"#;
    assert_eq!(
        eval(source),
        Value::list([
            3.into(),
            1.5.into(),
            Value::list([60.into(), 75.into()]),
            Value::list([60.into(), 80.into(), 90.into()]),
            1.into(),
            4.into(),
            "ok".into(),
        ])
    );
}

#[test]
fn update_local_copy_of_global_in_loop() {
    let mut engine = Engine::new();
    engine.set_global("base", 10);
    engine.set_global(
        "summary",
        Value::map([("score_list", Value::list([10.into()]))]),
    );
    for source in [
        "for (n in [1, 2]) { base += n; }",
        "while (base < 13) { base = base + 1; }",
        "for (n in [1, 2]) { summary.score_list[0] += n; }",
    ] {
        let error = engine.eval(source).expect_err(source);
        assert_eq!(error.kind, ErrorKind::Runtime);
        assert!(error.message.contains("read-only global"), "{error}");
    }
    let result = engine
        .eval(
            "total = base;
             local = summary;
             for (n in [1, 2]) {
                 total += n;
                 local.score_list[0] += n;
             }
             return [base, summary.score_list[0], total, local.score_list[0]];",
        )
        .unwrap();
    assert_eq!(
        result,
        Value::list([10.into(), 10.into(), 13.into(), 13.into()])
    );
    assert_eq!(
        engine
            .eval("return [base, summary.score_list[0]];")
            .unwrap(),
        Value::list([10.into(), 10.into()])
    );
}
