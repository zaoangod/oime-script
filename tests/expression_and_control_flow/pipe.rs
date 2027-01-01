use oime_script::{Engine, ErrorKind, Value};

use super::eval;

#[test]
fn release_pipe_and_closure_input_after_last_use() {
    use std::sync::Arc;

    let mut engine = Engine::new();
    let key: Arc<str> = Arc::from("row");
    let live = Arc::downgrade(&key);
    engine.register_fn("load_row_list", 0, move |_| {
        Ok(Value::list([Value::map([(key.clone(), Value::NULL)])]))
    });
    engine.register_fn("live_row_count", 0, move |_| {
        // The producer owns one key reference, and each distinct row owns one more.
        Ok(((live.strong_count() - 1) as i64).into())
    });

    let result = engine
        .eval(
            "inner_pipe_result = load_row_list() |> length($) + (load_row_list() |> length($)) + live_row_count() + length($);
             after_inner_pipe = live_row_count();
             short_circuit_result = load_row_list() |> (true || length($));
             after_short_circuit = live_row_count();
             pipe_value = load_row_list() |> $;
             while_live = live_row_count();
             pipe_value = null;
             return [inner_pipe_result, after_inner_pipe, short_circuit_result, after_short_circuit, while_live, live_row_count()];",
        )
        .unwrap();
    assert_eq!(
        result.as_list().unwrap(),
        &[
            Value::from(4),
            0.into(),
            true.into(),
            0.into(),
            1.into(),
            0.into(),
        ]
    );
    // 即使 $ 是第一条指令且只读取一次，后续宿主回调仍可观察到本级输入。
    let result = engine
        .eval(
            "n = load_row_list() |> ($[0].row || live_row_count()); return [n, live_row_count()];",
        )
        .unwrap();
    assert_eq!(result, Value::list([1.into(), 0.into()]));
    // 调用临时闭包时，帧不应在局部槽位被覆盖后继续持有原捕获值。
    let result = engine
        .eval(
            "fn make() {
                 row_list = load_row_list();
                 return () => { length(row_list); row_list = null; return live_row_count(); };
             }
             return make()();",
        )
        .unwrap();
    assert_eq!(result, 0.into());
}

#[test]
fn check_pipe_precedence_scope_and_evaluation() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let source = r#"
fn subtract(a, b) { return a - b; }
fn filter(item_list, predicate) {
  output = [];
  for (x in item_list) {
    if (predicate(x)) { output += [x]; }
  }
  return output;
}
fn map(item_list, f) {
  output = [];
  for (x in item_list) { output += [f(x)]; }
  return output;
}
fn reduce(item_list, initial_value, f) {
  accumulator = initial_value;
  for (x in item_list) { accumulator = f(accumulator, x); }
  return accumulator;
}

# Basic chain, multiline & arbitrary argument positions
basic = 1
  |> $ + 2        # 3
  |> $ * 10;      # 30
first_position = 10 |> subtract($, 3);
second_position = 10 |> subtract(3, $);

# Lowest precedence (below || / && / == / <)
fallback_before = null || '默认' |> $ + '!';
fallback_on_null = null |> $ || '默认' |> $ + '!';
fallback_on_number = 123 |> $ || '默认' |> to_string($);
middle_comparison = 5 |> $ > 0 |> to_string($);
concat_and_compare = [1, 2] + [3] |> length($) == 3;
range_pipe = 1..=4 |> length($) * 2;
not_inside = true |> !$;
not_outside = !(1 |> $ == 2);
compare_two = (1 |> $ + 1) == (3 |> $ - 1);
logic_two = (1 |> $ > 0) && (2 |> $ > 1);

# Arbitrary right-hand expressions, nested pipes, literal '$'
index_value = [10, 20, 30] |> $[1];
field = {a: 7} |> $.a;
summary = [10, 20, 30] |> {head: $[0], size: length($)};
identity = 42 |> $;
inner_and_outer_input = 10 |> $ + (2 |> $ * 3) + $;
inner_pipe_input = 10 |> ($ |> $ * 2) |> $ + 1;
outer_input_after_pipe = 1 |> (2 |> $ + 10) + $;
literal_dollar = '$' |> $ + '$';

# Arrow functions & user higher-order pipeline
pipe_in_arrow = (x) => x |> $ + 1 |> $ * 2;
total = [1, 2, 3, 4, 5, 6]
  |> filter($, (v) => v % 2 == 0)
  |> map($, (v) => v |> $ * 10)
  |> reduce($, 0, (accumulator, v) => accumulator + v);

return [
  basic,
  first_position,
  second_position,
  fallback_before,
  fallback_on_null,
  fallback_on_number,
  middle_comparison,
  concat_and_compare,
  range_pipe,
  not_inside,
  not_outside,
  compare_two,
  logic_two,
  index_value,
  field,
  summary.head,
  summary.size,
  identity,
  inner_and_outer_input,
  inner_pipe_input,
  outer_input_after_pipe,
  literal_dollar,
  pipe_in_arrow(3),
  total,
];
"#;
    assert_eq!(
        eval(source),
        Value::list([
            30.into(),
            7.into(),
            (-7).into(),
            "默认!".into(),
            "默认!".into(),
            "123".into(),
            "true".into(),
            true.into(),
            8.into(),
            false.into(),
            true.into(),
            true.into(),
            true.into(),
            20.into(),
            7.into(),
            10.into(),
            3.into(),
            42.into(),
            26.into(),
            21.into(),
            13.into(),
            "$$".into(),
            8.into(),
            120.into(),
        ])
    );

    // Single evaluation of the input even with multiple '$' references.
    let mut engine = Engine::new();
    let tick_count = Arc::new(AtomicUsize::new(0));
    let callback_tick_count = tick_count.clone();
    engine.register_fn("tick", 0, move |_| {
        Ok((callback_tick_count.fetch_add(1, Ordering::Relaxed) as i64 + 10).into())
    });
    let value = engine.eval("return tick() |> $ + $ + $;").unwrap();
    assert_eq!(value, 30.into());
    assert_eq!(tick_count.load(Ordering::Relaxed), 1);

    // Left-to-right evaluation order: left faults before evaluating right.
    let division_error = engine
        .eval("return 1 / 0 |> unknown_function($);")
        .unwrap_err();
    assert_eq!(division_error.kind, ErrorKind::Runtime);
    assert!(
        division_error.message.contains("division by zero"),
        "{division_error}"
    );

    // Single value is never auto-unpacked; arity mismatch reports clear Runtime error + location.
    let arity_error = engine
        .run(
            &engine
                .compile_with_name(
                    "fn a() { return [1, 2]; }\nfn b(x, y) { return x + y; }\nreturn a() |> b($);",
                    "arity.ime",
                )
                .unwrap(),
        )
        .unwrap_err();
    assert_eq!(arity_error.kind, ErrorKind::Runtime);
    assert_eq!(
        (arity_error.location.line, arity_error.location.column),
        (3, 16)
    );
    assert!(
        arity_error.message.contains("b expects 2 arguments, got 1"),
        "{arity_error}"
    );
}

#[test]
fn evaluate_pipe_argument_once_and_discard_call_result() {
    use std::sync::{Arc, Mutex};

    let mut engine = Engine::new();
    let log = Arc::new(Mutex::new(Vec::new()));
    let callback_log = log.clone();
    engine.register_fn("record", 1, move |argument_list| {
        callback_log
            .lock()
            .unwrap()
            .push(argument_list[0].to_string());
        Ok(argument_list[0].clone())
    });

    let result = engine
        .eval(
            r#"
record('a' |> $ + 'b');
(record('c'));
((record('d' |> record($) |> $ + 'e')));
"#,
        )
        .unwrap();
    assert!(result.is_null());
    assert_eq!(*log.lock().unwrap(), ["ab", "c", "d", "de"]);
}
