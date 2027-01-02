use oime_script::{Engine, ErrorKind, Value};

fn eval(source: &str) -> Value {
    Engine::new()
        .eval(source)
        .unwrap_or_else(|error| panic!("unexpected error: {error}\nsource:\n{source}"))
}

#[test]
fn check_function_recursion_shadowing_and_fallthrough() {
    let source = r#"
fn factorial(n) {
  if (n <= 1) { return 1; }
  return n * factorial(n - 1);
}
# Rebinding outer name does not break self-recursion of already-captured function reference.
alias = factorial;
factorial = 0;

# Parameter with the same name shadows recursive self-binding.
fn echo(echo) { return echo + 1; }

# Fallthrough and empty return yield null.
fn noop() {}
fn fallthrough() { x = 1; }
fn early(flag) {
  if (flag) { return; }
  return 9;
}

return [alias(6), echo(41), noop(), fallthrough(), early(true), early(false)];
"#;
    assert_eq!(
        eval(source),
        Value::list([720.into(), 42.into(), Value::NULL, Value::NULL, Value::NULL, 9.into(),])
    );
}

#[test]
fn capture_recursive_binding_only_in_inner_closure() {
    let result = eval(
        "fn make() { return () => () => make; }
         snapshot = make;
         get = make();
         make = null;
         return get()() == snapshot;",
    );
    assert_eq!(result, true.into());
}

#[test]
fn parse_expression_and_block_arrow_body() {
    let source = r#"
zero = () => 7;
square = (a) => a * a;
add = (a, b,) => a + b;
multiline = (
  a,
  b,
) =>
  a * 10 + b;
add_three = (a) => (b) => (c) => a + b + c;
wrap = (x) => ({value: x});
empty_map = () => ({});
empty_block = () => {};
block_function = (x) => {
  y = x * 2;
  return y + 1;
};
block_fallthrough = (x) => {
  y = x + 1;
};

# Higher-order / map / list storage & IIFE
method_map = {
  apply: (f, v) => f(v),
  choose: (flag) => flag && square || block_function,
};
function_list = [(x) => x + 1, (x) => { return x * 3; }];

return [
  zero(),
  square(5),
  add(3, 4),
  multiline(2, 9),
  add_three(1)(2)(3),
  wrap(8).value,
  empty_map(),
  empty_block(),
  block_function(4),
  block_fallthrough(4),
  method_map.apply((x) => x + 10, 5),
  method_map.choose(true)(4),
  method_map.choose(false)(4),
  function_list[0](10),
  function_list[1](10),
  ((x) => x * 2)(6),
  (x) => { return x + 2; }(6),
  (() => { return; x = 1; })(),
  to_string(square),
  to_string((x) => x),
];
"#;
    assert_eq!(
        eval(source),
        Value::list([
            7.into(),
            25.into(),
            7.into(),
            29.into(),
            6.into(),
            8.into(),
            Value::map::<&str>([]),
            Value::NULL,
            9.into(),
            Value::NULL,
            15.into(),
            16.into(),
            9.into(),
            11.into(),
            30.into(),
            12.into(),
            8.into(),
            Value::NULL,
            "<function square>".into(),
            "<function <closure>>".into(),
        ])
    );

    // Parenthesized arrow assigned to variable preserves diagnostic label
    assert_eq!(
        eval("f = ((x) => x); return to_string(f);"),
        "<function f>".into()
    );
    // Single-parameter arrow with trailing comma & expression comparisons
    assert_eq!(
        eval("identity = (a,) => a; is_one = (a) => a == 1; return [identity(9), is_one(1), is_one(2)];"),
        Value::list([9.into(), true.into(), false.into()])
    );
    // Compound path assignment evaluates index expression exactly once
    let mut engine = Engine::new();
    let pick_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let callback_pick_count = pick_count.clone();
    engine.register_fn("pick", 0, move |_| {
        let call_number = callback_pick_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        Ok((call_number as i64).into())
    });
    assert_eq!(
        engine.eval("m = {a: [10, 20, 30]}; m.a[pick()] += 5; return m.a;").unwrap(),
        Value::list([10.into(), 25.into(), 30.into()])
    );
    assert_eq!(pick_count.load(std::sync::atomic::Ordering::Relaxed), 1);
}

#[test]
fn name_arrow_function_on_coalescing_assignment() {
    assert_eq!(
        eval("f = null; f ??= (x) => x + 1; return [to_string(f), f(2)];"),
        Value::list(["<function f>".into(), 3.into()])
    );
}

#[test]
fn coalesce_parameter_and_capture_without_changing_outer_value() {
    let source = r#"
default_value = null;
fn choose(value) {
    default_value ??= 7;
    value ??= default_value;
    return value;
}
return [choose(null), choose(false), default_value];
"#;
    assert_eq!(
        eval(source),
        Value::list([7.into(), false.into(), Value::NULL])
    );
}

#[test]
fn capture_by_value_across_scope_and_isolate_each_call() {
    let source = r#"
base = 2;
fn outer(factor) {
  return () => (x) => x * factor + base;
}
snapshot = outer(3);
base = 100;

# Each invocation gets fresh locals copied from captured snapshot.
counter = 3;
next = () => {
  counter += 1;
  return counter;
};
counter = 50;

# Anonymous reassignment captures previous binding instead of self-referencing.
scale = (n) => n * 2;
scale = (n) => scale(n) + 1;

# Loop variable inside closure can iterate over outer captured variable of same name.
item_list = [10, 20];
first_item = () => {
  for (item_list in item_list) {
    return item_list;
  }
};
first_pair = () => {
  for (item_list, value in item_list) {
    return [item_list, value];
  }
};

# Closures created inside a paired `for` loop capture each iteration's (k, v) by value.
getter_list = [];
for (k, v in {b: 2, a: 1}) {
  getter_list += [() => k + ':' + to_string(v)];
}

return [
  snapshot()(4),
  next(),
  next(),
  counter,
  scale(5),
  first_item(),
  first_pair(),
  item_list,
  [getter_list[0](), getter_list[1]()],
];
"#;
    assert_eq!(
        eval(source),
        Value::list([
            14.into(),
            4.into(),
            4.into(),
            50.into(),
            11.into(),
            10.into(),
            Value::list([0.into(), 10.into()]),
            Value::list([10.into(), 20.into()]),
            Value::list(["a:1".into(), "b:2".into()]),
        ])
    );
}

#[test]
fn report_uninitialized_capture_only_on_read() {
    let engine = Engine::new();
    let closure = engine
        .eval("if (false) { x = 1; } f = (read) => read ? x : 0; x = 99; return f;")
        .unwrap();
    assert_eq!(engine.call(&closure, &[false.into()]).unwrap(), 0.into());
    let error = engine.call(&closure, &[true.into()]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert!(error.message.contains("uninitialized"), "{error}");
}

#[test]
fn check_function_scope_initialization_and_call_order() {
    // Blocks do not introduce new scopes
    assert_eq!(eval("if (true) { v = 5; } return v;"), 5.into());

    let engine = Engine::new();

    // Uninitialized variable in untaken branch
    let error = engine.eval("if (false) { x = 1; } return x;").unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert!(error.message.contains("uninitialized"), "{error}");

    // The closure reads the uninitialized snapshot even after the outer assignment.
    let error = engine.eval("if (false) { x = 1; } f = () => x; x = 99; return f();").unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert!(error.message.contains("uninitialized"), "{error}");

    // Self-referential anonymous arrow cannot see itself before binding exists
    let error = engine.eval("x = () => x; return x();").unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert!(error.message.contains("unknown name 'x'"), "{error}");

    // Loop control cannot cross function boundaries
    for bad in [
        "break;",
        "continue;",
        "while (true) { fn g() { break; } }",
        "while (true) { g = () => { continue; }; }",
        "for (i in [1]) { g = () => { break; }; }",
        "for (k, v in {a: 1}) { g = () => { break; }; }",
        "for (k, v in [1]) { g = () => { continue; }; }",
    ] {
        assert_eq!(
            engine.compile(bad).expect_err(bad).kind,
            ErrorKind::Syntax,
            "{bad}"
        );
    }

    // Strict left-to-right call evaluation order: callee, then arg1, then arg2
    let mut order_engine = Engine::new();
    let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let callback_log = log.clone();
    order_engine.register_fn("record", 1, move |argument_list| {
        let label = argument_list[0].as_str().ok_or("expected string")?.to_owned();
        callback_log.lock().unwrap().push(label.clone());
        Ok(label.into())
    });
    let value = order_engine
        .eval(
            r#"
fn pick() {
  record('callee');
  return (a, b) => a + ':' + b;
}
return pick()(record('arg1'), record('arg2'));
"#,
        )
        .unwrap();
    assert_eq!(value, "arg1:arg2".into());
    assert_eq!(
        *log.lock().unwrap(),
        vec!["callee".to_owned(), "arg1".to_owned(), "arg2".to_owned()]
    );

    // Calling non-callable & wrong arity
    for bad in [
        "1();",
        "fn f(a, b) { return a + b; } f(1);",
        "fn f(a, b) { return a + b; } f(1, 2, 3);",
        "length();",
        "length(1, 2);",
    ] {
        assert_eq!(
            engine.eval(bad).expect_err(bad).kind,
            ErrorKind::Runtime,
            "{bad}"
        );
    }
}

#[test]
fn prevent_callback_from_reading_stale_local() {
    let error = Engine::new()
        .eval(
            "import list;
fn read(flag) {
  if (flag) { x = 42; }
  return x;
}
return list.map([true, false], read);",
        )
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert_eq!(error.message, "variable 'x' is uninitialized");
    assert_eq!((error.location.line, error.location.column), (4, 10));
    assert_eq!(error.trace.len(), 1);
    let caller = &error.trace[0];
    assert_eq!(caller.function.as_ref(), "<module>");
    assert_eq!((caller.location.line, caller.location.column), (6, 16));
}

#[test]
fn release_local_value_on_return() {
    use std::sync::Arc;

    let mut engine = Engine::new();
    let key: Arc<str> = Arc::from("ok");
    let live = Arc::downgrade(&key);
    engine.register_fn("row", 0, move |_| {
        Ok(Value::map([(key.clone(), true.into())]))
    });
    // The producer always holds one reference. A live row holds a second one.
    engine.register_fn(
        "row_alive",
        0,
        move |_| Ok((live.strong_count() > 1).into()),
    );

    let result = engine
        .eval(
            "fn inspect() { local = row(); return row_alive() && local.ok; }
             return [inspect(), row_alive()];",
        )
        .unwrap();
    assert_eq!(result, Value::list([true.into(), false.into()]));
}
