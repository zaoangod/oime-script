use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use oime_script::{Arity, Engine, ErrorKind, Limit, Value};

fn with_step_limit(max_step: u64) -> Engine {
    Engine::with_limit(Limit {
        max_step,
        ..Limit::default()
    })
}

#[test]
fn verify_module_export() {
    super::assert_module_member_list(
        "list",
        &[
            "all",
            "any",
            "apply",
            "drop",
            "enumerate",
            "filter",
            "find",
            "flat_map",
            "flatten",
            "from",
            "group_by",
            "index",
            "join",
            "map",
            "push",
            "reduce",
            "reverse",
            "slice",
            "sort",
            "sort_by",
            "sum",
            "take",
        ],
    );
}

#[test]
fn preserve_item_order_and_call_group_key_once() {
    let mut engine = Engine::new();
    let call_count = Arc::new(AtomicUsize::new(0));
    let callback_count = call_count.clone();
    engine.register_fn("key", 1, move |argument_list| {
        let item = argument_list[0].as_i64().unwrap();
        assert_eq!(
            item,
            3 - callback_count.fetch_add(1, Ordering::Relaxed) as i64
        );
        Ok(if item % 2 == 0 { "even" } else { "odd" }.into())
    });
    let result = engine
        .eval("import list; return [list.group_by([3, 2, 1], key), list.group_by([], key)];")
        .unwrap();
    let part_list = result.as_list().unwrap();
    let group_map = part_list[0].as_map().unwrap();
    assert_eq!(group_map.len(), 2);
    assert_eq!(group_map["even"], Value::list([2.into()]));
    assert_eq!(group_map["odd"], Value::list([3.into(), 1.into()]));
    assert!(part_list[1].as_map().unwrap().is_empty());
    assert_eq!(call_count.load(Ordering::Relaxed), 3);
}

#[test]
fn reject_invalid_group_callback_and_propagate_error() {
    let mut engine = Engine::new();
    engine.register_fn("fail_key", 1, |_| Err("cannot choose a key".into()));
    for (script, kind, message) in [
        ("list.group_by([], 1)", ErrorKind::Runtime, "callable"),
        (
            "list.group_by([1], (x) => x)",
            ErrorKind::Runtime,
            "must return a string",
        ),
        (
            "list.group_by([1], fail_key)",
            ErrorKind::Host,
            "cannot choose a key",
        ),
    ] {
        let error = engine
            .eval(&format!("import list; return {script};"))
            .unwrap_err();
        assert_eq!(error.kind, kind);
        assert!(error.message.contains(message), "{error}");
    }
}

#[test]
fn preserve_sum_type_and_check_each_addition() {
    let engine = Engine::new();
    let output = engine
        .eval("import list; return [list.sum([]), list.sum([3, -2, 4]), list.sum([1, 2.5, -1])];")
        .unwrap();
    let part_list = output.as_list().unwrap();
    assert_eq!(part_list[0].as_i64(), Some(0));
    assert_eq!(part_list[1].as_i64(), Some(5));
    assert_eq!(part_list[2].type_name(), "Float");
    assert_eq!(part_list[2].as_f64(), Some(2.5));

    for (item_list, message) in [
        ("[1, '2']", "expects all list items to be numbers"),
        ("[9223372036854775807, 1, 0.0]", "integer overflow"),
    ] {
        let error = engine
            .eval(&format!("import list; return list.sum({item_list});"))
            .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Runtime, "{error}");
        assert!(error.message.contains(message), "{error}");
    }
    let sum = engine.eval("import list; return list.sum;").unwrap();
    let item_list = Value::list([1.0e308.into(), 1.0e308.into(), (-1.0e308).into()]);
    let error = engine.call(&sum, &[item_list]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert_eq!(error.message, "floating point overflow");
}

#[test]
fn enforce_aggregation_step_budget() {
    let engine = Engine::new();
    let sum = engine.eval("import list; return list.sum;").unwrap();
    let item_list = Value::list([1.into(), 2.into()]);
    assert_eq!(
        with_step_limit(3)
            .call(&sum, std::slice::from_ref(&item_list))
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );
    assert_eq!(
        with_step_limit(4)
            .call(&sum, std::slice::from_ref(&item_list))
            .unwrap(),
        3.into()
    );

    let function_list = engine
        .eval("import list; return [list.group_by, to_string];")
        .unwrap();
    let function_list = function_list.as_list().unwrap();
    let argument_list = [
        Value::list(["1".into(), "2".into()]),
        function_list[1].clone(),
    ];
    // 调用 3 步、列表 2 步，每项回调 2 步、顺序比较和创建分组各 1 步。
    assert_eq!(
        with_step_limit(12)
            .call(&function_list[0], &argument_list)
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );
    assert_eq!(
        with_step_limit(13)
            .call(&function_list[0], &argument_list)
            .unwrap(),
        Value::map([
            ("1", Value::list(["1".into()])),
            ("2", Value::list(["2".into()]))
        ])
    );
}

#[test]
fn charge_long_key_and_keep_group_before_order_inversion() {
    let engine = Engine::new();
    let function_list = engine
        .eval("import list; return [list.group_by, to_string];")
        .unwrap();
    let function_list = function_list.as_list().unwrap();
    let prefix = "a".repeat(32);
    let first_key = format!("{prefix}a");
    let second_key = format!("{prefix}b");
    let argument_list = [
        Value::list([
            second_key.as_str().into(),
            first_key.as_str().into(),
            second_key.as_str().into(),
        ]),
        function_list[1].clone(),
    ];
    // 键跨两个 32 字节单位。乱序时还需转入树并按树的规模计查找费。
    assert_eq!(
        with_step_limit(24)
            .call(&function_list[0], &argument_list)
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );
    assert_eq!(
        with_step_limit(25)
            .call(&function_list[0], &argument_list)
            .unwrap(),
        Value::map([
            (first_key.as_str(), Value::list([first_key.as_str().into()])),
            (
                second_key.as_str(),
                Value::list([second_key.as_str().into(), second_key.as_str().into()])
            ),
        ])
    );
}

#[test]
fn group_by_distinct_key_within_default_budget() {
    let engine = Engine::new();
    let function_list = engine
        .eval("import list; return [list.group_by, (x) => x];")
        .unwrap();
    let function_list = function_list.as_list().unwrap();
    let key_list: Vec<_> = (0..4096)
        .map(|index| Value::from(format!("key-{index:04}")))
        .collect();
    let ascending_input = Value::list(key_list.iter().cloned());
    let descending_input = Value::list(key_list.iter().rev().cloned());
    let group = |item_list| {
        engine
            .call(&function_list[0], &[item_list, function_list[1].clone()])
            .unwrap()
    };
    let group_result = group(ascending_input);
    let result_map = group_result.as_map().unwrap();
    assert_eq!(result_map.len(), key_list.len());
    assert!(
        result_map
            .iter()
            .zip(&key_list)
            .all(|((key, value), target)| {
                key.as_ref() == target.as_str().unwrap()
                    && value.as_list().unwrap() == std::slice::from_ref(target)
            })
    );
    assert_eq!(group(descending_input), group_result);
}

#[test]
fn preserve_original_list_on_push() {
    let output = Engine::new()
        .eval(
            r#"
import list;
base = [1, 2, 3];
push_result = list.push(base, 4);
return [base, push_result];
"#,
        )
        .unwrap();
    let part_list = output.as_list().unwrap();
    assert_eq!(
        part_list[0],
        Value::list([1.into(), 2.into(), 3.into()]),
        "base"
    );
    assert_eq!(
        part_list[1],
        Value::list([1.into(), 2.into(), 3.into(), 4.into()]),
        "push_result"
    );
}

#[test]
fn preserve_iterable_order_in_list_from() {
    let output = Engine::new()
        .eval(
            r#"
import list;
return [
  list.from([1, 2]),
  list.from(1..4),
  list.from(3..=1),
  list.from(2..2),
  list.from('a🦀界'),
  list.from({b: 2, a: 1}),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            Value::list([1.into(), 2.into()]),
            Value::list([1.into(), 2.into(), 3.into()]),
            Value::list([3.into(), 2.into(), 1.into()]),
            Value::list([]),
            Value::list(["a".into(), "🦀".into(), "界".into()]),
            Value::list(["a".into(), "b".into()]),
        ])
    );
}

#[test]
fn join_without_trailing_separator() {
    let output = Engine::new()
        .eval(
            r#"
import list;
return [
  list.join([], ','),
  list.join(['solo'], ','),
  list.join(['a', '🦀', 'c'], '·'),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list(["".into(), "solo".into(), "a·🦀·c".into()])
    );
}

#[test]
fn charge_join_traversal_before_item_validation() {
    let join = Engine::new()
        .eval("import list; return list.join;")
        .unwrap();
    let wrong_separator = [Value::list(["a".into()]), 0.into()];
    let error = with_step_limit(3)
        .call(&join, &wrong_separator)
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert_eq!(error.message, "list.join expects a string separator");

    let invalid = [Value::list(["a".into(), 1.into()]), ",".into()];
    let error = with_step_limit(4).call(&join, &invalid).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.message, "execution step limit exceeded");
    let error = with_step_limit(5).call(&join, &invalid).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert_eq!(
        error.message,
        "list.join expects all list items to be strings"
    );

    // 调用 3 步、遍历 2 步、输出字节 1 步。
    let valid = [Value::list(["a".into(), "b".into()]), ",".into()];
    assert_eq!(
        with_step_limit(5).call(&join, &valid).unwrap_err().kind,
        ErrorKind::Limit
    );
    assert_eq!(
        with_step_limit(6).call(&join, &valid).unwrap(),
        "a,b".into()
    );
}

#[test]
fn map_with_global_module_or_host_callback() {
    let mut engine = Engine::new();
    engine.register_fn("probe", 1, |argument_list| Ok(argument_list[0].clone()));
    let output = engine
        .eval(
            r#"
import list;
builtin_result = [1, 2, 3] |> list.map($, to_string);
library_result = [[1, 2], [3, 4]] |> list.map($, list.reverse);
host_result = [10, 20] |> list.map($, probe);
return [builtin_result, library_result, host_result];
"#,
        )
        .unwrap();
    let part_list = output.as_list().unwrap();
    assert_eq!(
        part_list[0],
        Value::list(["1".into(), "2".into(), "3".into()]),
        "builtin_result"
    );
    assert_eq!(
        part_list[1],
        Value::list([
            Value::list([2.into(), 1.into()]),
            Value::list([4.into(), 3.into()]),
        ]),
        "library_result"
    );
    assert_eq!(
        part_list[2],
        Value::list([10.into(), 20.into()]),
        "host_result"
    );
}

#[test]
fn accept_arrow_function_in_filter_reduce_and_flat_map() {
    let output = Engine::new()
        .eval(
            r#"
import list;
truthy_list = [null, false, 0, '', [], {}, 1] |> list.filter($, (x) => x);
sum_result = [1, 2, 3, 4] |> list.reduce($, 10, (accumulator, x) => accumulator + x);
empty_result = [] |> list.reduce($, 'init', (accumulator, x) => accumulator);
flat_map_result = [1, 2, 3] |> list.flat_map($, (x) => [x, x * 10]);
return [truthy_list, sum_result, empty_result, flat_map_result];
"#,
        )
        .unwrap();
    let part_list = output.as_list().unwrap();
    assert_eq!(
        part_list[0],
        Value::list([
            0.into(),
            "".into(),
            Value::list([]),
            Value::map::<&str>([]),
            1.into(),
        ]),
        "truthy_list"
    );
    assert_eq!(part_list[1], 20.into(), "sum_result");
    assert_eq!(part_list[2], "init".into(), "empty_result");
    assert_eq!(
        part_list[3],
        Value::list([
            1.into(),
            10.into(),
            2.into(),
            20.into(),
            3.into(),
            30.into()
        ]),
        "flat_map_result"
    );
}

#[test]
fn clamp_slice_range_and_accept_negative_index() {
    let output = Engine::new()
        .eval(
            r#"
import list;
return [
  list.slice([10, 20, 30, 40], 1, 3),
  list.slice([10, 20, 30, 40], 2),
  list.slice([10, 20, 30, 40], -3, -1),
  list.slice([10, 20, 30, 40], -999, 999),
  list.slice([10, 20, 30, 40], 3, 1),
  list.slice([10, 20], -9223372036854775808, 9223372036854775807),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            Value::list([20.into(), 30.into()]),
            Value::list([30.into(), 40.into()]),
            Value::list([20.into(), 30.into()]),
            Value::list([10.into(), 20.into(), 30.into(), 40.into()]),
            Value::list([]),
            Value::list([10.into(), 20.into()]),
        ])
    );
}

#[test]
fn preserve_item_order_in_take_drop_reverse_and_flatten() {
    let output = Engine::new()
        .eval(
            r#"
import list;
return [
  list.take([1, 2, 3], 0),
  list.take([1, 2, 3], 2),
  list.take([1, 2, 3], 9),
  list.drop([1, 2, 3], 0),
  list.drop([1, 2, 3], 2),
  list.drop([1, 2, 3], 9),
  list.reverse([1, 2, 3]),
  list.flatten([[1, [2]], [], [3]]),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            Value::list([]),
            Value::list([1.into(), 2.into()]),
            Value::list([1.into(), 2.into(), 3.into()]),
            Value::list([1.into(), 2.into(), 3.into()]),
            Value::list([3.into()]),
            Value::list([]),
            Value::list([3.into(), 2.into(), 1.into()]),
            Value::list([1.into(), Value::list([2.into()]), 3.into()]),
        ])
    );
}

#[test]
fn share_input_buffer_for_full_list_range() {
    let engine = Engine::new();
    let range_function = engine
        .eval(
            "import list;
             return (item_list) => [list.slice(item_list, 0), list.slice(item_list, -99, 99), list.take(item_list, length(item_list)),
                             list.take(item_list, 99), list.drop(item_list, 0)];",
        )
        .unwrap();
    for input in [
        Value::list([1.into(), 2.into(), 3.into()]),
        Value::from(Vec::with_capacity(4)),
    ] {
        let result_list = engine
            .call(&range_function, std::slice::from_ref(&input))
            .unwrap();
        for slice in result_list.as_list().unwrap() {
            assert_eq!(slice, &input);
            assert_eq!(
                slice.as_list().unwrap().as_ptr(),
                input.as_list().unwrap().as_ptr()
            );
        }
    }
}

#[test]
fn sort_integer_and_float_with_precision_and_stability() {
    let output = Engine::new()
        .eval(
            r#"
import list;
number_list = list.sort([9007199254740993, 9007199254740992.0, 1.0, 1, -2]);
number_type_list = list.map(number_list, type);
string_list = list.sort(['b', 'aa', 'a']);
empty_result = list.sort([]);
single_result = list.sort([42]);
return [number_list, number_type_list, string_list, empty_result, single_result];
"#,
        )
        .unwrap();
    let part_list = output.as_list().unwrap();
    assert_eq!(
        part_list[0],
        Value::list([
            (-2).into(),
            1.0.into(),
            1.into(),
            9_007_199_254_740_992.0.into(),
            9_007_199_254_740_993_i64.into(),
        ]),
        "number_list"
    );
    assert_eq!(
        part_list[1],
        Value::list([
            "Int".into(),
            "Float".into(),
            "Int".into(),
            "Float".into(),
            "Int".into(),
        ]),
        "number_type_list"
    );
    assert_eq!(
        part_list[2],
        Value::list(["a".into(), "aa".into(), "b".into()]),
        "string_list"
    );
    assert_eq!(part_list[3], Value::list([]), "empty_result");
    assert_eq!(part_list[4], Value::list([42.into()]), "single_result");
}

#[test]
fn charge_sort_traversal_before_key_validation() {
    let sort = Engine::new()
        .eval("import list; return list.sort;")
        .unwrap();
    let invalid = [Value::list([2.into(), "a".into()])];
    let error = with_step_limit(3).call(&sort, &invalid).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.message, "execution step limit exceeded");
    let error = with_step_limit(4).call(&sort, &invalid).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert!(
        error.message.contains("list.sort cannot compare"),
        "{error}"
    );

    // 调用 2 步、遍历 2 步、排序 4 步。
    let valid = [Value::list([2.into(), 1.into()])];
    assert_eq!(
        with_step_limit(7).call(&sort, &valid).unwrap_err().kind,
        ErrorKind::Limit
    );
    assert_eq!(
        with_step_limit(8).call(&sort, &valid).unwrap(),
        Value::list([1.into(), 2.into()])
    );
}

#[test]
fn sort_by_numeric_or_string_field() {
    let output = Engine::new()
        .eval(
            r#"
import list;
user_list = [
  {name: 'B', score: 80},
  {name: 'A', score: 95},
  {name: 'C', score: 80},
  {name: 'D', score: 70.5},
];
name_list_by_score = user_list |> list.sort_by($, (user) => user.score) |> list.map($, (user) => user.name);
name_list_by_name = user_list |> list.sort_by($, (user) => user.name) |> list.map($, (user) => user.name);
return [name_list_by_score, name_list_by_name];
"#,
        )
        .unwrap();
    let part_list = output.as_list().unwrap();
    assert_eq!(
        part_list[0],
        Value::list(["D".into(), "B".into(), "C".into(), "A".into()]),
        "name_list_by_score"
    );
    assert_eq!(
        part_list[1],
        Value::list(["A".into(), "B".into(), "C".into(), "D".into()]),
        "name_list_by_name"
    );
}

#[test]
fn preserve_input_order_for_equal_sort_key() {
    let engine = Engine::new();
    let target: Vec<Value> = (0..7)
        .flat_map(|key| (0..=256).rev().filter(move |number| number % 7 == key))
        .map(Value::from)
        .collect();
    for key_function in [
        "(x) => x % 7",
        "(x) => {
            k = 9007199254740992 + x % 7;
            if (x % 2 == 0 && k % 2 == 0) { return k + 0.0; }
            return k;
        }",
        "(x) => to_string(x % 7)",
    ] {
        let source =
            format!("import list; return list.sort_by(list.from(256..=0), {key_function});");
        let sort_result = engine.eval(&source).unwrap();
        assert_eq!(sort_result.as_list().unwrap(), target.as_slice());
    }
}

#[test]
fn evaluate_sort_key_once_per_item_in_order() {
    use std::sync::Mutex;

    let mut engine = Engine::new();
    let visit_log = Arc::new(Mutex::new(Vec::new()));
    let callback_log = Arc::clone(&visit_log);
    engine.register_fn("key", 1, move |argument_list| {
        let number = argument_list[0].as_i64().unwrap();
        callback_log.lock().unwrap().push(number);
        Ok((number % 3).into())
    });
    let sort = engine
        .eval("import list; return (item_list) => list.sort_by(item_list, key);")
        .unwrap();
    for number_list in [&[][..], &[9][..], &[8, 1, 4, 3, 5, 2, 6][..]] {
        visit_log.lock().unwrap().clear();
        let item_list = Value::list(number_list.iter().copied().map(Value::from));
        engine.call(&sort, &[item_list]).unwrap();
        assert_eq!(visit_log.lock().unwrap().as_slice(), number_list);
    }
}

#[test]
fn use_value_equality_and_keep_zero_index_in_membership_search() {
    let output = Engine::new()
        .eval(
            r#"
import list;
first_index = list.index(['a', 'b'], 'a');
first_index_truthy = false;
if (first_index) { first_index_truthy = true; }
missing_index = list.index(['a', 'b'], 'z');

return [
  1.0 in [1, 2, [3]],
  [3] in [1, 2, [3]],
  '1' in [1, 2],
  first_index,
  first_index_truthy,
  missing_index,
  list.index([1, 2, 2], 2.0),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            true.into(),
            true.into(),
            false.into(),
            0.into(),
            true.into(),
            Value::NULL,
            1.into(),
        ])
    );
}

#[test]
fn enumerate_each_index_value_pair() {
    let output = Engine::new()
        .eval(
            r#"
import list;
return [list.enumerate(['x', 'y']), list.enumerate([])];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            Value::list([
                Value::list([0.into(), "x".into()]),
                Value::list([1.into(), "y".into()]),
            ]),
            Value::list([]),
        ])
    );
}

#[test]
fn apply_argument_list_to_script_builtin_or_variadic_host_function() {
    let mut engine = Engine::new();
    engine.register_fn_with_arity("sum_all", Arity::AtLeast(1), |argument_list| {
        let mut total = 0_i64;
        for argument in argument_list {
            total += argument.as_i64().ok_or("expected int")?;
        }
        Ok(total.into())
    });
    let output = engine
        .eval(
            r#"
import list;
fn subtract(a, b) { return a - b; }
return [
  [10, 3] |> list.apply($, subtract),
  ['abc'] |> list.apply($, length),
  [1, 2, 3, 4] |> list.apply($, sum_all),
];
"#,
        )
        .unwrap();
    assert_eq!(output, Value::list([7.into(), 3.into(), 10.into()]));
}

#[test]
fn filter_sort_and_join_range() {
    let output = Engine::new()
        .eval(
            r#"
import list;
return 1..=10
  |> list.from($)
  |> list.filter($, (n) => n % 2 == 0)
  |> list.sort($)
  |> list.reverse($)
  |> list.take($, 3)
  |> list.map($, (n) => '#' + to_string(n))
  |> list.join($, ', ');
"#,
        )
        .unwrap();
    assert_eq!(output, "#10, #8, #6".into());
}

#[test]
fn short_circuit_predicate_and_call_sort_key_once_per_item() {
    let mut engine = Engine::new();
    let probe_count = Arc::new(AtomicUsize::new(0));
    let callback_probe_count = probe_count.clone();
    engine.register_fn("probe", 1, move |argument_list| {
        callback_probe_count.fetch_add(1, Ordering::Relaxed);
        Ok(argument_list[0].clone())
    });
    assert_eq!(
        engine
            .eval("import list; return list.find([1, 2, 3, 4], (x) => probe(x) == 2);")
            .unwrap(),
        2.into()
    );
    assert_eq!(probe_count.load(Ordering::Relaxed), 2);

    probe_count.store(0, Ordering::Relaxed);
    assert_eq!(
        engine
            .eval("import list; return list.find([1, 2, 3], (x) => probe(x) > 3);")
            .unwrap(),
        Value::NULL
    );
    assert_eq!(probe_count.load(Ordering::Relaxed), 3);

    probe_count.store(0, Ordering::Relaxed);
    assert_eq!(
        engine
            .eval("import list; return [list.any([1, 2, 3], (x) => probe(x) == 1), list.any([], probe)];")
            .unwrap(),
        Value::list([true.into(), false.into()])
    );
    assert_eq!(probe_count.load(Ordering::Relaxed), 1);

    probe_count.store(0, Ordering::Relaxed);
    assert_eq!(
        engine
            .eval("import list; return [list.all([2, 3, 4], (x) => probe(x) < 3), list.all([], probe)];")
            .unwrap(),
        Value::list([false.into(), true.into()])
    );
    assert_eq!(probe_count.load(Ordering::Relaxed), 2);

    probe_count.store(0, Ordering::Relaxed);
    assert_eq!(
        engine
            .eval("import list; return list.sort_by([3, 1, 4, 2, 5], probe);")
            .unwrap(),
        Value::list([1.into(), 2.into(), 3.into(), 4.into(), 5.into()])
    );
    assert_eq!(probe_count.load(Ordering::Relaxed), 5);
}

#[test]
fn retain_script_location_on_map_callback_error() {
    let engine = Engine::new();
    let trace_error = engine
        .run(
            &engine
                .compile_with_name(
                    "import list;\nfn run() {\n  return list.map([2, 0], (x) => 10 / x);\n}\nreturn run();",
                    "list_trace.ime",
                )
                .unwrap(),
        )
        .unwrap_err();
    assert_eq!(trace_error.kind, ErrorKind::Runtime);
    assert!(trace_error.message.contains("division by zero"));
    assert_eq!(trace_error.source_name.as_ref(), "list_trace.ime");
    assert_eq!(trace_error.location.line, 3);
    assert_eq!(trace_error.trace.len(), 2);
    assert_eq!(trace_error.trace[0].function.as_ref(), "run");
    assert_eq!(trace_error.trace[0].location.line, 3);
    assert_eq!(trace_error.trace[1].function.as_ref(), "<module>");
    assert_eq!(trace_error.trace[1].location.line, 5);
}

#[test]
fn call_map_with_script_closure_from_host() {
    let engine = Engine::new();
    let map_function = engine.eval("import list; return list.map;").unwrap();
    let double_function = engine.eval("return (x) => x * 2;").unwrap();
    assert_eq!(
        engine
            .call(
                &map_function,
                &[Value::list([3.into(), 4.into()]), double_function]
            )
            .unwrap(),
        Value::list([6.into(), 8.into()])
    );
}

#[test]
fn report_runtime_error_for_invalid_argument() {
    let engine = Engine::new();
    for bad in [
        "import list; list.from(123);",
        "import list; list.join(123, ',');",
        "import list; list.join(['a'], 1);",
        "import list; list.join([1], ',');",
        "import list; list.map(123, to_string);",
        "import list; list.map([], 123);",
        "import list; list.filter([], 123);",
        "import list; list.reduce([], 0, 123);",
        "import list; list.flat_map([], 123);",
        "import list; list.flat_map([1], (x) => x);",
        "import list; list.find([], 123);",
        "import list; list.any([], 123);",
        "import list; list.all([], 123);",
        "import list; list.push(123, 1);",
        "import list; list.slice(123, 0);",
        "import list; list.slice([1], '0');",
        "import list; list.slice([1], 0, '1');",
        "import list; list.slice([1]);",
        "import list; list.slice([1], 0, 1, 2);",
        "import list; list.take([1], -1);",
        "import list; list.take([1], '1');",
        "import list; list.drop([1], -1);",
        "import list; list.drop([1], '1');",
        "import list; list.reverse(123);",
        "import list; list.flatten([1]);",
        "import list; list.sort([null]);",
        "import list; list.sort([{}]);",
        "import list; list.sort([1, 'a']);",
        "import list; list.sort_by([], 123);",
        "import list; list.sort_by([1, 2], (x) => { if (x == 1) { return 1; } return 'a'; });",
        "import list; list.index(123, 1);",
        "import list; list.enumerate(123);",
        "import list; list.apply([], 123);",
        "import list; list.apply([1], (a, b) => a + b);",
    ] {
        assert_eq!(
            engine.eval(bad).expect_err(bad).kind,
            ErrorKind::Runtime,
            "{bad}"
        );
    }
}
