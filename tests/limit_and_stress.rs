use oime_script::{Engine, ErrorKind, Limit, Value};

#[path = "limit_and_stress/size.rs"]
mod size;
#[path = "limit_and_stress/structure.rs"]
mod structure;
#[path = "limit_and_stress/value_bound.rs"]
mod value_bound;

#[test]
fn check_local_name_within_slot_budget() {
    let run = |max_step| {
        let mut engine = Engine::with_limit(Limit {
            max_step,
            ..Limit::default()
        });
        engine.set_global("input", 10);
        engine.eval("copy = input; return copy;")
    };
    // 顶层调用、一个局部槽位、Global、Store、Local 和 Return。
    assert_eq!(run(6).unwrap(), 10.into());
    assert_eq!(run(5).unwrap_err().kind, ErrorKind::Limit);
}

#[test]
fn preserve_step_boundary_on_pipe_cleanup() {
    let run = |max_step| {
        Engine::with_limit(Limit {
            max_step,
            ..Limit::default()
        })
        .eval("return 1 |> $;")
    };
    assert_eq!(run(6).unwrap(), 1.into());
    for (step_count, column) in [(3, 10), (4, 13), (5, 1)] {
        let error = run(step_count).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Limit);
        assert_eq!(error.location.column, column);
    }
}

#[test]
fn charge_full_result_length_on_each_push() {
    let engine = Engine::new();
    let program = engine
        .compile(
            "import list;
             export fn build(n) {
                 item_list = [];
                 for (i in 0..n) { item_list = list.push(item_list, i); }
                 return item_list;
             }",
        )
        .unwrap();
    let module = engine.run(&program).unwrap();
    let error = module.call("build", &[434.into()]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.message, "execution step limit exceeded");
    assert_eq!(
        module.call("build", &[433.into()]).unwrap(),
        Value::list((0..433).map(Value::from))
    );
}

#[test]
fn charge_only_active_coalescing_path() {
    // 顶层调用、加载左值、复制、跳转和返回共五步。左值为 null 时再弹出左值并加载右值。
    for (source, step_count, target) in [
        ("return false ?? 7;", 5, false.into()),
        ("return null ?? 7;", 7, Value::from(7)),
        // ??= 包含顶层调用、一个槽位、初始化、读取、跳转和返回。仅 null 分支加载并写回右值。
        ("x = false; x ??= 7; return x;", 8, false.into()),
        ("x = null; x ??= 7; return x;", 10, 7.into()),
    ] {
        let run = |max_step| {
            Engine::with_limit(Limit {
                max_step,
                ..Limit::default()
            })
            .eval(source)
        };
        assert_eq!(run(step_count).unwrap(), target);
        assert_eq!(run(step_count - 1).unwrap_err().kind, ErrorKind::Limit);
    }
}

#[test]
fn charge_only_active_conditional_branch() {
    let engine = Engine::with_limit(Limit {
        max_step: 10,
        ..Limit::default()
    });
    let expensive = "1 + ".repeat(100) + "0";
    for (condition, then_value, else_value) in [(true, "7", expensive.as_str()), (false, expensive.as_str(), "7")] {
        let run = |flag: bool| engine.eval(&format!("return {flag} ? {then_value} : {else_value};"));
        assert_eq!(run(condition).unwrap(), 7.into());
        assert_eq!(run(!condition).unwrap_err().kind, ErrorKind::Limit);
    }
}

#[test]
fn charge_per_item_for_full_list_range() {
    let engine = Engine::new();
    let list = engine.eval("import list; return list;").unwrap();
    let member_map = list.as_module().unwrap();
    let input = Value::list([1.into(), 2.into(), 3.into()]);
    for (name, bound) in [("slice", 0), ("drop", 0), ("take", 3)] {
        let argument_list = [input.clone(), bound.into()];
        let run = |max_step| {
            Engine::with_limit(Limit {
                max_step,
                ..Limit::default()
            })
            .call(&member_map[name], &argument_list)
        };
        // Three steps for a two-argument call, then one per selected item.
        assert_eq!(run(6).unwrap(), input);
        assert_eq!(run(5).unwrap_err().kind, ErrorKind::Limit);
    }
}

#[test]
fn short_circuit_membership_and_charge_for_search() {
    let mut engine = Engine::with_limit(Limit {
        max_step: 32,
        ..Limit::default()
    });
    engine.set_global("item_list", Value::list((0..512).map(Value::from)));
    engine.set_global("long", "a".repeat(4096));

    assert_eq!(engine.eval("return 0 in item_list;").unwrap(), true.into());
    for source in [
        "return -1 in item_list;",
        "return 'z' in long;",
        "return long in 'x';",
        "return long in {};",
    ] {
        let error = engine.eval(source).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Limit, "{source}");
        assert!(error.message.contains("step"), "{error}");
    }
}

#[test]
fn charge_list_index_only_through_first_match() {
    let index = Engine::new().eval("import list; return list.index;").unwrap();
    let list = Value::list([1.into(), 2.into(), 2.into()]);
    let run = |max_step, target: i64| {
        Engine::with_limit(Limit {
            max_step,
            ..Limit::default()
        })
        .call(&index, &[list.clone(), target.into()])
    };
    // 调用占三步，每次整数比较占一步。
    assert_eq!(run(5, 2).unwrap(), 1.into());
    assert_eq!(run(4, 2).unwrap_err().kind, ErrorKind::Limit);
    assert_eq!(run(6, 3).unwrap(), Value::NULL);
    assert_eq!(run(5, 3).unwrap_err().kind, ErrorKind::Limit);
}

#[test]
fn check_extreme_range_membership_without_expansion() {
    let mut engine = Engine::with_limit(Limit {
        max_step: 32,
        max_collection_len: 0,
        ..Limit::default()
    });
    engine.set_global("min", i64::MIN);
    engine.set_global("max", i64::MAX);
    for source in [
        "return 0 in min..=max && 0 in max..min;",
        "return max in min..=max && min in max..=min;",
        "return !(max in min..max) && !(min in max..min);",
    ] {
        assert_eq!(engine.eval(source).unwrap(), true.into(), "{source}");
    }
}

#[test]
fn charge_shorter_string_length_for_min_and_max() {
    let engine = Engine::with_limit(Limit {
        max_step: 64,
        ..Limit::default()
    });
    let math = engine.eval("import math; return math;").unwrap();
    let member_map = math.as_module().unwrap();
    let long = Value::from("a".repeat(4096));
    let short = Value::from("a");
    for (name, target) in [("min", &short), ("max", &long)] {
        let function = &member_map[name];
        for argument_list in [[short.clone(), long.clone()], [long.clone(), short.clone()]] {
            assert_eq!(&engine.call(function, &argument_list).unwrap(), target);
        }
        let error = engine.call(function, &[long.clone(), long.clone()]).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Limit);
        assert!(error.message.contains("step"), "{error}");
    }
}

#[test]
fn enforce_step_and_depth_limit_then_recover() {
    let engine = Engine::with_limit(Limit {
        max_step: 500,
        max_call_depth: 8,
        ..Limit::default()
    });
    assert_eq!(engine.limit().max_step, 500);

    let loop_error = engine.eval("while (true) { x = 1; }").unwrap_err();
    assert_eq!(loop_error.kind, ErrorKind::Limit);
    assert!(loop_error.message.contains("step"));

    let depth_error = engine.eval("fn f() { f(); } f();").unwrap_err();
    assert_eq!(depth_error.kind, ErrorKind::Limit);
    assert_eq!(depth_error.message, "script call depth limit exceeded");

    // Script callbacks use the same frame limit as direct script calls.
    let callback_depth_error = engine.eval("import list; fn f(x) { return list.map([x], f); } f(1);").unwrap_err();
    assert_eq!(callback_depth_error.kind, ErrorKind::Limit);
    assert_eq!(
        callback_depth_error.message,
        "script call depth limit exceeded"
    );

    let apply_depth_error = engine.eval("import list; fn f(x) { return list.apply([x], f); } f(1);").unwrap_err();
    assert_eq!(apply_depth_error.kind, ErrorKind::Limit);

    let map_depth_error = engine
        .eval("import map; fn f(k, v) { return map.transform({a: v}, f); } f('a', 1);")
        .unwrap_err();
    assert_eq!(map_depth_error.kind, ErrorKind::Limit);
    assert_eq!(map_depth_error.message, "script call depth limit exceeded");

    // Engine remains clean & reusable after Limit failures.
    assert_eq!(engine.eval("return 40 + 2;").unwrap(), 42.into());

    // Heap-backed VM frames handle deep recursion when max_call_depth is raised,
    // while reentrant builtin callbacks still hit the hard Rust-stack depth cap cleanly.
    let deep_engine = Engine::with_limit(Limit {
        max_step: 150_000,
        max_call_depth: 2400,
        ..Limit::default()
    });
    let program = deep_engine
        .compile("export fn down(n) { if (n == 0) { return 0; } return down(n - 1); }")
        .unwrap();
    let module = deep_engine.run(&program).unwrap();
    for _ in 0..2 {
        assert_eq!(module.call("down", &[2000.into()]).unwrap(), 0.into());
    }
    let reenter = deep_engine
        .eval(
            "import list;
             fn down(n) { if (n == 0) { return 0; } return list.apply([n - 1], down); }
             return down;",
        )
        .unwrap();
    assert_eq!(deep_engine.call(&reenter, &[64.into()]).unwrap(), 0.into());
    let hard_cap_error = deep_engine.call(&reenter, &[65.into()]).unwrap_err();
    assert_eq!(hard_cap_error.kind, ErrorKind::Limit);
    assert_eq!(hard_cap_error.message, "builtin call depth limit exceeded");

    // Native O(n) list pipeline processes 1000 items comfortably inside default max_step.
    let default_engine = Engine::new();
    assert_eq!(
        default_engine
            .eval("import list; return 1..=1000 |> list.from($) |> list.filter($, (x) => x % 2 == 0) |> list.map($, (x) => x * 2) |> length($);")
            .unwrap(),
        500.into()
    );
}

#[test]
fn count_only_script_frame_depth() {
    let top_level_only = Engine::with_limit(Limit {
        max_call_depth: 1,
        ..Limit::default()
    });
    assert_eq!(
        top_level_only.eval("import list; return list.map(['ab', ''], length);").unwrap(),
        Value::list([2.into(), 0.into()])
    );
    let error = top_level_only
        .eval("import list; return list.map(['ab'], (s) => length(s));")
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.message, "script call depth limit exceeded");

    let zero_depth_engine = Engine::with_limit(Limit {
        max_call_depth: 0,
        ..Limit::default()
    });
    let length = top_level_only.eval("return length;").unwrap();
    assert_eq!(
        zero_depth_engine.call(&length, &["ab".into()]).unwrap(),
        2.into()
    );
    let error = zero_depth_engine.eval("return 1;").unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(error.message, "script call depth limit exceeded");
}

#[test]
fn share_callback_budget_and_report_active_frame() {
    let engine = Engine::with_limit(Limit {
        max_step: 100,
        ..Limit::default()
    });
    let program = engine
        .compile_with_name(
            "import list;
fn visit(n) {
  for (i in 0..n) {}
  return n;
}
export fn batch(item_list) {
  return list.map(item_list, visit);
}",
            "batch.ime",
        )
        .unwrap();
    let module = engine.run(&program).unwrap();
    let pair = Value::list([25.into(), 25.into()]);
    let error = module.call("batch", &[pair]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert!(error.message.contains("step"));
    assert_eq!(error.source_name.as_ref(), "batch.ime");
    assert_eq!(error.location.line, 3);
    assert_eq!(error.trace.len(), 1);
    assert_eq!(error.trace[0].function.as_ref(), "batch");
    assert_eq!(error.trace[0].location.line, 7);

    let single = Value::list([25.into()]);
    assert_eq!(
        module.call("batch", std::slice::from_ref(&single)).unwrap(),
        single
    );
}

#[test]
fn count_idle_recursion_slot_in_call_budget() {
    let engine = Engine::new();
    let function = engine.eval("fn identity(value) { return value; } return identity;").unwrap();
    let run = |max_step| {
        Engine::with_limit(Limit {
            max_step,
            ..Limit::default()
        })
        .call(&function, &[42.into()])
    };
    // Call and argument, parameter and self slots, then Local and Return.
    assert_eq!(run(6).unwrap(), 42.into());
    let error = run(5).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert!(error.message.contains("step"), "{error}");
}

#[test]
fn preserve_index_and_write_cost_for_unique_container() {
    for (source, step_count, target) in [
        ("return s[0];", 7, Value::from("🦀")),
        ("return s[-1];", 8, "🦀".into()),
        (
            "a = [1, 2]; a[0] += 2; return a;",
            16,
            Value::list([3.into(), 2.into()]),
        ),
        (
            "m = {}; m.a = 2; return m;",
            12,
            Value::map([("a", 2.into())]),
        ),
    ] {
        let run = |max_step| {
            let mut engine = Engine::with_limit(Limit {
                max_step,
                ..Limit::default()
            });
            // Reading only one scalar still charges both 32-byte blocks of the input.
            engine.set_global("s", "🦀".repeat(9));
            engine.eval(source)
        };
        assert_eq!(run(step_count).unwrap(), target, "{source}");
        let error = run(step_count - 1).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Limit, "{source}");
        assert!(error.message.contains("step"), "{error}");
    }
}

#[test]
fn charge_key_size_and_result_length_for_map_write() {
    let engine = Engine::new();
    let set = engine.eval("import map; return map.set;").unwrap();
    let assign = engine.eval("return (m, k, v) => { m[k] = v; return m; };").unwrap();
    let key = "🦀".repeat(9);
    // 两种调用都需 4 步。脚本函数另有 3 个局部槽位和 6 条指令。
    for (function, overhead) in [(set, 4), (assign, 13)] {
        for (old_key, result_len) in [(key.as_str(), 1), ("other", 2)] {
            let original = Value::map([(old_key, 1.into())]);
            let argument_list = [original, key.as_str().into(), 2.into()];
            let run = |max_step| {
                Engine::with_limit(Limit {
                    max_step,
                    ..Limit::default()
                })
                .call(&function, &argument_list)
            };
            // 36 字节的键占两步。覆盖旧键时，写入后的长度仍为 1。
            let step_count = overhead + 2 + result_len;
            assert_eq!(
                run(step_count).unwrap(),
                Value::map([(old_key, 1.into()), (key.as_str(), 2.into())])
            );
            let error = run(step_count - 1).unwrap_err();
            assert_eq!(error.kind, ErrorKind::Limit);
            assert_eq!(error.message, "execution step limit exceeded");
        }
    }
}

#[test]
fn charge_path_write_after_leaf_operation() {
    // Both initializers cost the same. Only the second keeps the root shared.
    for alias in ["null", "x"] {
        let run = |max_step, divisor| {
            Engine::with_limit(Limit {
                max_step,
                ..Limit::default()
            })
            .eval(&format!(
                "x = {{a: [6]}}; old = {alias};\nx.a[0] /= {divisor};\nreturn x;"
            ))
        };
        // Reading the path takes us to step 18. Writing the list and map costs
        // three more steps, followed by Local and Return.
        assert_eq!(run(17, 0).unwrap_err().kind, ErrorKind::Limit);
        let error = run(18, 0).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Runtime);
        assert_eq!(error.message, "division by zero");
        assert_eq!(error.location.line, 2);
        assert_eq!(run(22, 2).unwrap_err().kind, ErrorKind::Limit);
        assert_eq!(
            run(23, 2).unwrap(),
            Value::map([("a", Value::list([3.0.into()]))])
        );
    }
}

#[test]
fn charge_each_input_pair_and_distinct_output_key_in_map_from() {
    let from = Engine::new().eval("import map; return map.from;").unwrap();
    let run = |last_key: &str, max_step, max_collection_len| {
        let pair_list = Value::list([
            Value::list(["键".into(), 1.into()]),
            Value::list(["b".into(), 2.into()]),
            Value::list([last_key.into(), 3.into()]),
        ]);
        Engine::with_limit(Limit {
            max_step,
            max_collection_len,
            ..Limit::default()
        })
        .call(&from, &[pair_list])
    };

    // Two call steps, three pairs, three short keys, then two or three output entries.
    assert_eq!(
        run("键", 10, 3).unwrap(),
        Value::map([("键", 3.into()), ("b", 2.into())])
    );
    assert_eq!(
        run("c", 11, 3).unwrap(),
        Value::map([("键", 1.into()), ("b", 2.into()), ("c", 3.into())])
    );
    for error in [run("键", 9, 3).unwrap_err(), run("c", 10, 3).unwrap_err()] {
        assert_eq!(error.kind, ErrorKind::Limit);
        assert!(error.message.contains("step"), "{error}");
    }
    // The input list itself must fit even when duplicate keys would make the output fit.
    let error = run("键", 10, 2).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert!(error.message.contains("collection length"), "{error}");
}

#[test]
fn charge_input_byte_count_and_scalar_count_in_string_to_list() {
    let text = "e\u{301}界🦀🦀🦀🦀🦀🦀🦀🦀";
    let target = Value::list(text.chars().map(|character| Value::from(character.to_string())));
    for source in ["import list; return list.from;", "import string; return string.char_list;"] {
        let function = Engine::new().eval(source).unwrap();
        let run = |max_step, max_collection_len| {
            Engine::with_limit(Limit {
                max_step,
                max_collection_len,
                ..Limit::default()
            })
            .call(&function, &[text.into()])
        };
        // Two call steps, two 32-byte blocks, eleven scalars including the combining mark.
        assert_eq!(run(15, 11).unwrap(), target, "{source}");
        let error = run(14, 11).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Limit);
        assert!(error.message.contains("step"), "{source}: {error}");
        let error = run(15, 10).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Limit);
        assert!(
            error.message.contains("collection length"),
            "{source}: {error}"
        );
    }
}

#[test]
fn check_suffix_and_charge_output_on_replace_with_limit() {
    let replace = Engine::new().eval("import string; return string.replace;").unwrap();
    let run = |count: i64, max_step, max_string_byte| {
        Engine::with_limit(Limit {
            max_step,
            max_string_byte,
            ..Limit::default()
        })
        .call(
            &replace,
            &["a界a界".into(), "a".into(), "🦀".into(), count.into()],
        )
    };
    // Five call steps, three input strings, one output string only if a match is replaced.
    assert_eq!(run(0, 8, 8).unwrap(), "a界a界".into());
    assert_eq!(run(1, 9, 11).unwrap(), "🦀界a界".into());
    let error = run(1, 8, 11).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert!(error.message.contains("step"), "{error}");
    for error in [run(1, 9, 10).unwrap_err(), run(2, 9, 11).unwrap_err()] {
        assert_eq!(error.kind, ErrorKind::Limit);
        assert!(error.message.contains("string byte"), "{error}");
    }
}

#[test]
fn charge_only_for_each_predicate_call_until_short_circuit() {
    let mut engine = Engine::new();
    engine.register_fn("is_null", 1, |argument_list| {
        Ok(argument_list[0].is_null().into())
    });
    let function_list = engine.eval("import list; return [list.find, list.any, list.all, is_null];").unwrap();
    let [find, any, all, predicate] = function_list.as_list().unwrap() else {
        unreachable!()
    };
    // 外层调用三步，每项遍历一步、调用宿主谓词两步。匹配项本身可以是 null。
    for (function, first, target) in [
        (find, Value::NULL, Value::NULL),
        (any, Value::NULL, true.into()),
        (all, false.into(), false.into()),
    ] {
        let argument_list = [Value::list([first, 1.into()]), predicate.clone()];
        let run = |max_step| {
            Engine::with_limit(Limit {
                max_step,
                ..Limit::default()
            })
            .call(function, &argument_list)
        };
        assert_eq!(run(6).unwrap(), target);
        assert_eq!(run(5).unwrap_err().kind, ErrorKind::Limit);
    }
}

#[test]
fn charge_for_affix_comparison_and_actual_removal() {
    let module = Engine::new().eval("import string; return string;").unwrap();
    let member_map = module.as_module().unwrap();
    let text = "a".repeat(34);
    for side in ["prefix", "suffix"] {
        for (operation, pattern, step, target) in [
            ("has", "", 3, true.into()),
            ("has", "a", 4, true.into()),
            ("strip", "", 3, text.clone().into()),
            ("strip", "z", 4, text.clone().into()),
            ("strip", "a", 6, "a".repeat(33).into()),
        ] {
            let name = format!("{operation}_{side}");
            let function = &member_map[name.as_str()];
            let run = |max_step| {
                Engine::with_limit(Limit {
                    max_step,
                    ..Limit::default()
                })
                .call(function, &[text.clone().into(), pattern.into()])
            };
            assert_eq!(run(step).unwrap(), target, "{name}");
            assert_eq!(run(step - 1).unwrap_err().kind, ErrorKind::Limit, "{name}");
        }
    }
}
