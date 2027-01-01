use oime_script::{Engine, ErrorKind, Value};

use super::eval;

#[test]
fn exercise_conditional_loop_control_and_lazy_range() {
    let source = r#"
fn classify(n) {
  if (n < 0) {
    return 'neg';
  } else if (n == 0) {
    return 'zero';
  } else if (n < 10) {
    return 'small';
  } else {
    return 'large';
  }
}

odd_list = [];
for (n in 5..=0) {
  if (n == 1) { break; }
  if (n % 2 == 0) { continue; }
  odd_list += [n];
}

# Reassigning the source variable during iteration does not alter the active iterator.
source_list = [10, 20, 30];
copy_list = [];
for (v in source_list) {
  source_list = [999];
  copy_list += [v];
}

# Nested loops preserve break / continue scoping.
total = 0;
for (i in 0..4) {
  if (i == 1) { continue; }
  if (i == 3) { break; }
  j = 0;
  while (j < 3) {
    j += 1;
    if (j == 2) { continue; }
    if (j == 3) { break; }
    total += 100 + i * 10 + j;
  }
}

# String & Map iteration
text = '';
for (character in 'a界🦀') { text += character; }
key_text = '';
for (key in {c: 3, a: 1, b: 2}) { key_text += key; }

# Extreme lazy ranges
max_last = 0;
for (i in 9223372036854775806..=9223372036854775807) { max_last = i; }
min_last = 0;
for (i in -9223372036854775807..=-9223372036854775808) { min_last = i; }
single_count = 0;
for (i in 2..=2) { single_count += i; }
empty_count = 0;
for (i in 2..2) { empty_count += 1; }
iteration_count = 0;
for (i in 0..9223372036854775807) { iteration_count += 1; break; }

return [
  [classify(-2), classify(0), classify(5), classify(20)],
  odd_list,
  copy_list,
  source_list,
  total,
  text,
  key_text,
  max_last,
  min_last,
  single_count,
  empty_count,
  iteration_count,
];
"#;
    assert_eq!(
        eval(source),
        Value::list([
            Value::list(["neg".into(), "zero".into(), "small".into(), "large".into()]),
            Value::list([5.into(), 3.into()]),
            Value::list([10.into(), 20.into(), 30.into()]),
            Value::list([999.into()]),
            222.into(),
            "a界🦀".into(),
            "abc".into(),
            i64::MAX.into(),
            i64::MIN.into(),
            2.into(),
            0.into(),
            1.into(),
        ])
    );

    // Top-level early return inside loop & empty blocks returning null
    assert_eq!(
        eval("for (i in 0..5) { if (i == 3) { return i * 10; } } return -1;"),
        30.into()
    );
    // Nested `for` + `while` with `continue` at both levels & `for (x in x)` parameter shadowing
    assert_eq!(
        eval(
            r#"
output = [];
for (i in 0..3) {
  j = 0;
  while (j < 2) {
    j += 1;
    if (j == 1) { continue; }
    output += [i * 10 + j];
  }
  if (i == 1) { continue; }
  output += [i];
}
fn sum_over_parameter(x) {
  total = 0;
  for (x in x) { total += x; }
  return [total, x];
}
return [output, sum_over_parameter([1, 2, 3]), sum_over_parameter([])];
"#
        ),
        Value::list([
            Value::list([2.into(), 0.into(), 12.into(), 22.into(), 2.into()]),
            Value::list([6.into(), 3.into()]),
            Value::list([0.into(), Value::list([])]),
        ])
    );
    assert!(eval("if (true) {}").is_null());
    assert!(eval("if (false) { return 1; } else {}").is_null());
    assert!(eval("while (false) {}").is_null());
    assert!(eval("for (x in [1]) {}").is_null());
    assert!(eval("for (k, v in {a: 1}) {}").is_null());
    assert!(eval("return;").is_null());
}

#[test]
fn iterate_with_a_loop_variable_pair() {
    let source = r#"
# Map: lexicographical (key, value) & source mutation isolation
score_map = {physics: 85, english: 78, math: 92};
pass_map = {};
map_order = [];
for (subject, score in score_map) {
  score_map = {other: 0};
  map_order += [subject + '=' + to_string(score)];
  if (score >= 80) {
    pass_map[subject] = score;
  }
}

# List: (index, item), continue/break, and COW update by index
number_list = [5, 3, 8, 1];
even_pair_list = [];
for (i, n in number_list) {
  number_list[i] = n * 10;
  if (i == 3) { break; }
  if (i % 2 == 1) { continue; }
  even_pair_list += [[i, n]];
}

# String: (char_index, char) counting Unicode scalars
crab_index_list = [];
character_pair_list = [];
for (i, character in 'a🦀界🦀') {
  character_pair_list += [[i, character]];
  if (character == '🦀') {
    crab_index_list += [i];
  }
}

# Range: (step_index, value) ascending, descending, single, empty, and extreme bounds
ascending_pair_list = [];
for (i, n in 10..12) { ascending_pair_list += [[i, n]]; }
descending_pair_list = [];
for (i, n in 5..=3) { descending_pair_list += [[i, n]]; }
single_pair = [];
for (i, n in 2..=2) { single_pair += [[i, n]]; }
empty_pair = [];
for (i, n in 2..2) { empty_pair += [[i, n]]; }
max_pair = [];
for (i, n in 9223372036854775806..=9223372036854775807) { max_pair += [[i, n]]; }
min_pair = [];
for (i, n in -9223372036854775807..=-9223372036854775808) { min_pair += [[i, n]]; }

# Discard key with `_`, multiline header, function-level scope retention, and source shadowing
total_price = 0;
for (
  _,
  price in {apple: 300, bread: 500}
) {
  total_price += price;
}

fn first_from_first_variable(x) {
  for (x, y in x) {
    return [x, y];
  }
}
fn first_from_second_variable(y) {
  for (x, y in y) {
    return [x, y];
  }
}

# Nested paired loops with independent break / continue
pair_list = [];
for (i, row in [[10, 20], [30, 40], [50, 60]]) {
  if (i == 1) { continue; }
  for (j, cell in row) {
    if (i == 2 && j == 1) { break; }
    pair_list += [i * 100 + j * 10 + cell];
  }
}

return [
  pass_map,
  map_order,
  score_map,
  number_list,
  even_pair_list,
  crab_index_list,
  character_pair_list,
  ascending_pair_list,
  descending_pair_list,
  single_pair,
  empty_pair,
  max_pair,
  min_pair,
  total_price,
  first_from_first_variable({a: 7}),
  first_from_second_variable([9]),
  pair_list,
];
"#;
    assert_eq!(
        eval(source),
        Value::list([
            Value::map([("math", 92.into()), ("physics", 85.into())]),
            Value::list(["english=78".into(), "math=92".into(), "physics=85".into()]),
            Value::map([("other", 0.into())]),
            Value::list([50.into(), 30.into(), 80.into(), 10.into()]),
            Value::list([
                Value::list([0.into(), 5.into()]),
                Value::list([2.into(), 8.into()]),
            ]),
            Value::list([1.into(), 3.into()]),
            Value::list([
                Value::list([0.into(), "a".into()]),
                Value::list([1.into(), "🦀".into()]),
                Value::list([2.into(), "界".into()]),
                Value::list([3.into(), "🦀".into()]),
            ]),
            Value::list([
                Value::list([0.into(), 10.into()]),
                Value::list([1.into(), 11.into()]),
            ]),
            Value::list([
                Value::list([0.into(), 5.into()]),
                Value::list([1.into(), 4.into()]),
                Value::list([2.into(), 3.into()]),
            ]),
            Value::list([Value::list([0.into(), 2.into()])]),
            Value::list([]),
            Value::list([
                Value::list([0.into(), (i64::MAX - 1).into()]),
                Value::list([1.into(), i64::MAX.into()]),
            ]),
            Value::list([
                Value::list([0.into(), (i64::MIN + 1).into()]),
                Value::list([1.into(), i64::MIN.into()]),
            ]),
            800.into(),
            Value::list(["a".into(), 7.into()]),
            Value::list([0.into(), 9.into()]),
            Value::list([10.into(), 30.into(), 250.into()]),
        ])
    );

    let engine = Engine::new();
    for (bad, needle) in [
        ("for (k, v in []) {} return k;", "uninitialized"),
        ("for (k, v in {}) {} return v;", "uninitialized"),
        ("for (k, v in 10) {}", "cannot iterate"),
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
