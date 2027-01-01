use std::sync::Arc;

use oime_script::{Engine, ErrorKind, Limit, Value};

#[test]
fn verify_module_export() {
    super::assert_module_member_list(
        "map",
        &[
            "entry_list",
            "filter",
            "from",
            "get",
            "key_list",
            "merge",
            "omit",
            "pick",
            "remove",
            "set",
            "transform",
            "value_list",
        ],
    );
}

#[test]
fn accept_map_or_pair_list_and_keep_last_value() {
    let output = Engine::new()
        .eval(
            r#"
import map;
base = {b: 2, a: 1, nil: null};
from_map = map.from(base);
from_pair_list = map.from([['b', 1], ['a', 2], ['b', 9]]);
from_empty = map.from([]);
return [from_map == base, from_pair_list, from_empty];
"#,
        )
        .unwrap();
    let part_list = output.as_list().unwrap();
    assert_eq!(part_list[0], true.into(), "from_map == base");
    assert_eq!(
        part_list[1],
        Value::map([("a", 2.into()), ("b", 9.into())]),
        "from_pair_list"
    );
    assert_eq!(part_list[2], Value::map::<&str>([]), "from_empty");
}

#[test]
fn follow_key_order_in_key_value_and_entry_list() {
    let output = Engine::new()
        .eval(
            r#"
import map;
base = {b: 2, a: 1, nil: null};
return [
  map.key_list(base),
  map.value_list(base),
  map.entry_list(base),
  map.key_list({}),
  map.value_list({}),
  map.entry_list({}),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            Value::list(["a".into(), "b".into(), "nil".into()]),
            Value::list([1.into(), 2.into(), Value::NULL]),
            Value::list([
                Value::list(["a".into(), 1.into()]),
                Value::list(["b".into(), 2.into()]),
                Value::list(["nil".into(), Value::NULL]),
            ]),
            Value::list([]),
            Value::list([]),
            Value::list([]),
        ])
    );
}

#[test]
fn distinguish_null_from_missing_key_in_membership_and_get() {
    let output = Engine::new()
        .eval(
            r#"
import map;
base = {b: 2, a: 1, nil: null};
return [
  'a' in base,
  'nil' in base,
  'missing' in base,
  map.get(base, 'a'),
  map.get(base, 'nil', 'fallback'),
  map.get(base, 'missing'),
  map.get(base, 'missing', 'fallback'),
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
            1.into(),
            Value::NULL,
            Value::NULL,
            "fallback".into(),
        ])
    );
}

#[test]
fn preserve_input_on_set_remove_and_merge() {
    let output = Engine::new()
        .eval(
            r#"
import map;
base = {b: 2, a: 1, nil: null};
insert_result = map.set(base, 'c', 3);
replace_result = map.set(base, 'a', 99);
remove_result = map.remove(base, 'b');
missing_key_result = map.remove(base, 'nope');
merge_result = map.merge({a: 1, b: 2}, {b: 20, c: 30});
return [base, insert_result, replace_result, remove_result, missing_key_result == base, merge_result];
"#,
        )
        .unwrap();
    let part_list = output.as_list().unwrap();
    assert_eq!(
        part_list[0],
        Value::map([("a", 1.into()), ("b", 2.into()), ("nil", Value::NULL)]),
        "base"
    );
    assert_eq!(
        part_list[1],
        Value::map([
            ("a", 1.into()),
            ("b", 2.into()),
            ("c", 3.into()),
            ("nil", Value::NULL),
        ]),
        "insert_result"
    );
    assert_eq!(
        part_list[2],
        Value::map([("a", 99.into()), ("b", 2.into()), ("nil", Value::NULL)]),
        "replace_result"
    );
    assert_eq!(
        part_list[3],
        Value::map([("a", 1.into()), ("nil", Value::NULL)]),
        "remove_result"
    );
    assert_eq!(part_list[4], true.into(), "missing_key_result == base");
    assert_eq!(
        part_list[5],
        Value::map([("a", 1.into()), ("b", 20.into()), ("c", 30.into())]),
        "merge_result"
    );
}

#[test]
fn charge_merge_traversal_before_union_length_check() {
    let merge = Engine::new().eval("import map; return map.merge;").unwrap();
    let call = |max_step, max_collection_len, argument_list: &[Value]| {
        Engine::with_limit(Limit {
            max_step,
            max_collection_len,
            ..Limit::default()
        })
        .call(&merge, argument_list)
    };
    let disjoint = [Value::map([("a", 1.into())]), Value::map([("b", 2.into())])];
    let error = call(3, 1, &disjoint).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.message, "execution step limit exceeded");
    let error = call(4, 1, &disjoint).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.message, "collection length limit exceeded");

    // 调用 3 步、遍历右侧 2 步、合并结果 3 步。
    let overlap = [
        Value::map([("a", 1.into()), ("b", 2.into())]),
        Value::map([("b", 20.into()), ("c", 3.into())]),
    ];
    let smaller_left = [disjoint[0].clone(), overlap[1].clone()];
    let target = Value::map([("a", 1.into()), ("b", 20.into()), ("c", 3.into())]);
    for argument_list in [overlap, smaller_left] {
        assert_eq!(
            call(7, 3, &argument_list).unwrap_err().kind,
            ErrorKind::Limit
        );
        assert_eq!(call(8, 3, &argument_list).unwrap(), target);
    }
}

#[test]
fn preserve_merge_and_comparison_cost_on_key_overlap() {
    let merge = Engine::new().eval("import map; return map.merge;").unwrap();
    let map = Value::map([("a", 1.into()), ("b", 2.into())]);
    let empty = Value::map::<&str>([]);
    for (argument_list, step_count) in [
        ([map.clone(), empty.clone()], 5),
        ([empty, map.clone()], 7),
        ([map.clone(), map.clone()], 7),
        (
            [
                Value::map([("a", 10.into()), ("b", 20.into())]),
                map.clone(),
            ],
            7,
        ),
        ([Value::map([("b", 99.into())]), map.clone()], 7),
    ] {
        let call = |max_step| {
            Engine::with_limit(Limit {
                max_step,
                ..Limit::default()
            })
            .call(&merge, &argument_list)
        };
        assert_eq!(call(step_count - 1).unwrap_err().kind, ErrorKind::Limit);
        assert_eq!(call(step_count).unwrap(), map);
    }

    // 即使合并结果等于原值，比较两份映射也要分别对其子值计费。
    let compare = |max_step| {
        Engine::with_limit(Limit {
            max_step,
            ..Limit::default()
        })
        .eval("import map; a={x:1}; b=map.merge(a,{}); return [a,b] == [a,a];")
    };
    assert_eq!(compare(39).unwrap_err().kind, ErrorKind::Limit);
    assert_eq!(compare(40).unwrap(), true.into());
}

#[test]
fn keep_left_key_and_right_value_on_large_merge() {
    let engine = Engine::new();
    let merge = engine.eval("import map; return map.merge;").unwrap();
    let left_key = Arc::<str>::from("shared");
    let right_key = Arc::<str>::from("shared");
    let left = Value::map([
        (left_key.clone(), Value::map([("old", 1.into())])),
        ("left_only".into(), 2.into()),
    ]);
    let right = Value::map(
        (0..16)
            .map(|index| (Arc::<str>::from(format!("key_{index:02}")), index.into()))
            .chain([(right_key.clone(), Value::map([("new", 3.into())]))]),
    );
    for (argument_list, step_count, winning_key, winning_value) in [
        (
            [left.clone(), right.clone()],
            3 + 17 + 18,
            &left_key,
            Value::map([("new", 3.into())]),
        ),
        (
            [right.clone(), left.clone()],
            3 + 2 + 18,
            &right_key,
            Value::map([("old", 1.into())]),
        ),
    ] {
        let call = |max_step| {
            Engine::with_limit(Limit {
                max_step,
                max_collection_len: 18,
                ..Limit::default()
            })
            .call(&merge, &argument_list)
        };
        assert_eq!(call(step_count - 1).unwrap_err().kind, ErrorKind::Limit);
        let actual = call(step_count).unwrap();
        let result = actual.as_map().unwrap();
        assert_eq!(result.len(), 18);
        assert_eq!(result["left_only"], 2.into());
        assert_eq!(result["key_15"], 15.into());
        let (key, value) = result.get_key_value("shared").unwrap();
        assert!(Arc::ptr_eq(key, winning_key));
        assert_eq!(value, &winning_value);
    }
    assert_eq!(
        left.as_map().unwrap()["shared"],
        Value::map([("old", 1.into())])
    );
    assert_eq!(
        right.as_map().unwrap()["shared"],
        Value::map([("new", 3.into())])
    );
}

#[test]
fn ignore_missing_or_duplicate_key_in_pick_and_omit() {
    let output = Engine::new()
        .eval(
            r#"
import map;
pick_result = map.pick({a: 1, b: 2, c: 3}, ['c', 'a', 'missing', 'a']);
omit_result = map.omit({a: 1, b: 2, c: 3}, ['b', 'missing']);
return [pick_result, omit_result];
"#,
        )
        .unwrap();
    let part_list = output.as_list().unwrap();
    assert_eq!(
        part_list[0],
        Value::map([("a", 1.into()), ("c", 3.into())]),
        "pick_result"
    );
    assert_eq!(
        part_list[1],
        Value::map([("a", 1.into()), ("c", 3.into())]),
        "omit_result"
    );
}

#[test]
fn preserve_input_and_budget_on_sparse_omit() {
    let engine = Engine::new();
    let omit = engine.eval("import map; return map.omit;").unwrap();
    let pair_list: Vec<_> = (0..16)
        .map(|index| (format!("key_{index:02}"), Value::from(index)))
        .collect();
    let source = Value::map(pair_list.iter().cloned());
    let argument_list = [
        source.clone(),
        Value::list(["key_03".into(), "missing".into(), "key_03".into()]),
    ];
    let call = |max_step, argument_list: &[Value]| {
        Engine::with_limit(Limit {
            max_step,
            ..Limit::default()
        })
        .call(&omit, argument_list)
    };
    // 调用 3 步、请求键 3 步、键字节 3 步、原映射 16 步、结果 15 步。
    assert_eq!(call(39, &argument_list).unwrap_err().kind, ErrorKind::Limit);
    let target = Value::map(pair_list.iter().filter(|(key, _)| key != "key_03").cloned());
    assert_eq!(call(40, &argument_list).unwrap(), target);
    assert_eq!(source.as_map().unwrap()["key_03"], 3.into());

    let empty_omit_result = call(35, &[source.clone(), Value::list([])]).unwrap();
    assert_eq!(empty_omit_result, source);
    assert!(!std::ptr::eq(
        empty_omit_result.as_map().unwrap(),
        source.as_map().unwrap()
    ));
}

#[test]
fn pass_key_and_value_to_filter_and_transform_callback() {
    let mut engine = Engine::new();
    engine.register_fn("tag", 2, |argument_list| {
        Ok(format!("{}:{}", argument_list[0], argument_list[1]).into())
    });
    let output = engine
        .eval(
            r#"
import map;
filter_result = {a: 10, b: 0, c: 30, d: -5}
  |> map.filter($, (k, v) => k != 'c' && v > 0);
transform_result = {a: 1, b: 2}
  |> map.transform($, (k, v) => k + '=' + to_string(v * 10));
host_result = {x: 7} |> map.transform($, tag);
return [filter_result, transform_result, host_result];
"#,
        )
        .unwrap();
    let part_list = output.as_list().unwrap();
    assert_eq!(
        part_list[0],
        Value::map([("a", 10.into())]),
        "filter_result"
    );
    assert_eq!(
        part_list[1],
        Value::map([("a", "a=10".into()), ("b", "b=20".into())]),
        "transform_result"
    );
    assert_eq!(
        part_list[2],
        Value::map([("x", "x:7".into())]),
        "host_result"
    );
}

#[test]
fn preserve_default_configuration_in_pipeline() {
    let output = Engine::new()
        .eval(
            r#"
import map;
default_config = {theme: 'light', lang: 'zh', debug: false};
config = default_config
  |> map.merge($, {theme: 'dark', extra: 1})
  |> map.omit($, ['extra'])
  |> map.set($, 'font_size', 16);
return [config, default_config];
"#,
        )
        .unwrap();
    let part_list = output.as_list().unwrap();
    assert_eq!(
        part_list[0],
        Value::map([
            ("debug", false.into()),
            ("font_size", 16.into()),
            ("lang", "zh".into()),
            ("theme", "dark".into()),
        ]),
        "config"
    );
    assert_eq!(
        part_list[1],
        Value::map([
            ("debug", false.into()),
            ("lang", "zh".into()),
            ("theme", "light".into()),
        ]),
        "default_config"
    );
}

#[test]
fn round_trip_entry_list_through_filter() {
    let output = Engine::new()
        .eval(
            r#"
import list;
import map;
return {c: 3, a: 1, b: 2}
  |> map.entry_list($)
  |> list.filter($, (entry) => entry[1] >= 2)
  |> map.from($);
"#,
        )
        .unwrap();
    assert_eq!(output, Value::map([("b", 2.into()), ("c", 3.into())]));
}

#[test]
fn retain_script_location_on_transform_callback_error() {
    let engine = Engine::new();
    let trace_error = engine
        .run(
            &engine
                .compile_with_name(
                    "import map;\nfn run() {\n  return map.transform({a: 0}, (k, v) => 10 / v);\n}\nreturn run();",
                    "map_trace.ime",
                )
                .unwrap(),
        )
        .unwrap_err();
    assert_eq!(trace_error.kind, ErrorKind::Runtime);
    assert!(trace_error.message.contains("division by zero"));
    assert_eq!(trace_error.source_name.as_ref(), "map_trace.ime");
    assert_eq!(trace_error.location.line, 3);
    assert_eq!(trace_error.trace.len(), 2);
    assert_eq!(trace_error.trace[0].function.as_ref(), "run");
    assert_eq!(trace_error.trace[1].function.as_ref(), "<module>");
}

#[test]
fn call_transform_with_script_closure_from_host() {
    let engine = Engine::new();
    let transform_function = engine.eval("import map; return map.transform;").unwrap();
    let callback = engine.eval("return (_, v) => v + 1;").unwrap();
    assert_eq!(
        engine
            .call(
                &transform_function,
                &[Value::map([("k", 5.into())]), callback]
            )
            .unwrap(),
        Value::map([("k", 6.into())])
    );
}

#[test]
fn report_runtime_error_for_invalid_argument() {
    let engine = Engine::new();
    for bad in [
        "import map; map.from(123);",
        "import map; map.from([1]);",
        "import map; map.from([['a']]);",
        "import map; map.from([['a', 1, 2]]);",
        "import map; map.from([[1, 'a']]);",
        "import map; map.key_list(123);",
        "import map; map.value_list(123);",
        "import map; map.entry_list(123);",
        "import map; map.get(123, 'a');",
        "import map; map.get({}, 1);",
        "import map; map.get({});",
        "import map; map.get({}, 'a', 1, 2);",
        "import map; map.set(123, 'a', 1);",
        "import map; map.set({}, 1, 1);",
        "import map; map.remove(123, 'a');",
        "import map; map.remove({}, 1);",
        "import map; map.merge(123, {});",
        "import map; map.merge({}, 123);",
        "import map; map.pick(123, []);",
        "import map; map.pick({}, 'a');",
        "import map; map.pick({}, [1]);",
        "import map; map.omit(123, []);",
        "import map; map.omit({}, 'a');",
        "import map; map.omit({}, [1]);",
        "import map; map.filter(123, (k, v) => true);",
        "import map; map.filter({}, 123);",
        "import map; map.transform(123, (k, v) => v);",
        "import map; map.transform({}, 123);",
    ] {
        assert_eq!(
            engine.eval(bad).expect_err(bad).kind,
            ErrorKind::Runtime,
            "{bad}"
        );
    }
}
