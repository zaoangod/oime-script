use oime_script::{Engine, ErrorKind, Limit, Value};

#[test]
fn verify_module_export() {
    super::assert_module_member_list(
        "string",
        &[
            "char_list",
            "has_prefix",
            "has_suffix",
            "index",
            "last_index",
            "line_list",
            "lower",
            "pad_end",
            "pad_start",
            "repeat",
            "replace",
            "reverse",
            "slice",
            "split",
            "strip_prefix",
            "strip_suffix",
            "to_float",
            "to_int",
            "trim",
            "trim_end",
            "trim_start",
            "upper",
        ],
    );
}

#[test]
fn trim_unicode_whitespace() {
    let output = Engine::new()
        .eval(
            r#"
import string;
return [
  string.trim(" \t\r\n\u{3000}hello 世界\u{3000}\n "),
  string.trim_start(" \t\u{3000}hi "),
  string.trim_end(" hi\t\u{3000} "),
  string.trim('plain'),
  string.trim_start('x '),
  string.trim_end(' x'),
  string.trim('   '),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            "hello 世界".into(),
            "hi ".into(),
            " hi".into(),
            "plain".into(),
            "x ".into(),
            " x".into(),
            "".into(),
        ])
    );
}

#[test]
fn handle_unicode_case_expansion_and_final_sigma() {
    let output = Engine::new()
        .eval(
            r#"
import string;
return [
  string.upper('abC ß 界'),
  string.lower('ABc Σ ΟΔΥΣΣΕΥΣ 界'),
  string.upper('\u{0390}'),
  string.lower('\u{0130}'),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            "ABC SS 界".into(),
            "abc σ οδυσσευς 界".into(),
            "\u{0390}".to_uppercase().into(),
            "\u{0130}".to_lowercase().into(),
        ])
    );
}

#[test]
fn uppercase_ascii_with_exact_byte_and_step_limit() {
    let upper = Engine::new()
        .eval("import string; return string.upper;")
        .unwrap();
    let call = |max_step, max_string_byte, text| {
        Engine::with_limit(Limit {
            max_step,
            max_string_byte,
            ..Limit::default()
        })
        .call(&upper, &[Value::from(text)])
    };
    assert_eq!(call(4, 5, "aZ\0~z").unwrap(), "AZ\0~Z".into());
    assert_eq!(call(4, 5, "").unwrap(), "".into());
    assert_eq!(
        call(3, 5, "aZ\0~z").unwrap_err().message,
        "execution step limit exceeded"
    );
    assert_eq!(
        call(4, 4, "aZ\0~z").unwrap_err().message,
        "string byte limit exceeded"
    );
}

#[test]
fn check_byte_limit_on_transition_to_ascii() {
    let upper = Engine::new()
        .eval("import string; return string.upper;")
        .unwrap();
    let call = |max_string_byte, max_step, text| {
        Engine::with_limit(Limit {
            max_string_byte,
            max_step,
            ..Limit::default()
        })
        .call(&upper, &[Value::from(text)])
    };
    let input = "abΐz";
    assert_eq!(call(9, 4, input).unwrap(), input.to_uppercase().into());
    assert_eq!(
        call(8, 4, input).unwrap_err().message,
        "string byte limit exceeded"
    );
    assert_eq!(
        call(9, 3, input).unwrap_err().message,
        "execution step limit exceeded"
    );
    let dotless_i_input = "aı\0z";
    assert_eq!(call(5, 4, dotless_i_input).unwrap(), "AI\0Z".into());
}

#[test]
fn return_scalar_index_and_handle_empty_pattern() {
    let output = Engine::new()
        .eval(
            r#"
import string;
has_zero_index = false;
if (string.index('a🦀界', 'a')) {
  has_zero_index = true;
}

return [
  '🦀' in 'a🦀界',
  'x' in 'a🦀界',
  '' in 'abc',
  string.has_prefix('oime-script', 'oime'),
  string.has_prefix('oime-script', 'script'),
  string.has_suffix('oime-script', 'script'),
  string.has_suffix('oime-script', 'oime'),
  string.index('a🦀界🦀', '🦀'),
  string.last_index('a🦀界🦀', '🦀'),
  string.index('a🦀界', 'a'),
  has_zero_index,
  string.index('a🦀界', 'z'),
  string.last_index('a🦀界', 'z'),
  string.index('abc', ''),
  string.last_index('a🦀界', ''),
  string.index('', ''),
  string.last_index('', ''),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            true.into(),
            false.into(),
            true.into(),
            true.into(),
            false.into(),
            true.into(),
            false.into(),
            1.into(),
            3.into(),
            0.into(),
            true.into(),
            Value::NULL,
            Value::NULL,
            0.into(),
            3.into(),
            0.into(),
            0.into(),
        ])
    );
}

#[test]
fn clamp_slice_by_unicode_scalar() {
    let output = Engine::new()
        .eval(
            r#"
import string;
return [
  string.slice('a🦀界x', 1, 3),
  string.slice('a🦀界x', 1),
  string.slice('a🦀界x', -2),
  string.slice('a🦀界x', 1, -1),
  string.slice('a🦀界x', -100, 100),
  string.slice('a🦀界x', 3, 1),
  string.slice('a🦀界x', 0, 4),
  string.slice('a🦀界x', -9223372036854775807 - 1, 9223372036854775807),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            "🦀界".into(),
            "🦀界x".into(),
            "界x".into(),
            "🦀界".into(),
            "a🦀界x".into(),
            "".into(),
            "a🦀界x".into(),
            "a🦀界x".into(),
        ])
    );
}

#[test]
fn match_slice_to_scalar_window_from_either_end() {
    let engine = Engine::new();
    let slice = engine.eval("import string; return string.slice;").unwrap();
    let index_list = [
        i64::MIN,
        -100,
        -9,
        -4,
        -2,
        -1,
        0,
        1,
        2,
        3,
        4,
        8,
        20,
        i64::MAX,
    ];
    for text in ["", "abcdefghij", "ab🦀e\u{301}界xyz", "🦀abcdef", "abcd界"] {
        let input = Value::from(text);
        let scalar_list: Vec<char> = text.chars().collect();
        let resolve = |index: i64| {
            let scalar_count = scalar_list.len() as i128;
            let index = i128::from(index);
            let offset = if index < 0 {
                scalar_count + index
            } else {
                index
            };
            offset.clamp(0, scalar_count) as usize
        };
        for start in index_list {
            for end in index_list.into_iter().map(Some).chain([None]) {
                let mut argument_list = vec![input.clone(), start.into()];
                if let Some(end) = end {
                    argument_list.push(end.into());
                }
                let start_index = resolve(start);
                let end_index = end.map_or(scalar_list.len(), resolve);
                let target: String = scalar_list[start_index..end_index.max(start_index)]
                    .iter()
                    .collect();
                let actual = engine.call(&slice, &argument_list).unwrap();
                assert_eq!(
                    actual.as_str(),
                    Some(target.as_str()),
                    "{text:?} {start} {end:?}"
                );
            }
        }
    }
}

#[test]
fn charge_input_byte_count_for_short_slice() {
    let slice = Engine::new()
        .eval("import string; return string.slice;")
        .unwrap();
    let call = |step_count, argument_list: &[Value]| {
        Engine::with_limit(Limit {
            max_step: step_count,
            ..Limit::default()
        })
        .call(&slice, argument_list)
    };
    for argument_list in [
        [Value::from("a".repeat(64)), 0.into(), 1.into()],
        [Value::from("🦀".repeat(16)), (-2).into(), (-1).into()],
    ] {
        assert_eq!(call(5, &argument_list).unwrap_err().kind, ErrorKind::Limit);
        assert_eq!(
            call(6, &argument_list)
                .unwrap()
                .as_str()
                .unwrap()
                .chars()
                .count(),
            1
        );
    }
}

#[test]
fn handle_empty_string_and_crlf_in_split_char_list_and_line_list() {
    let output = Engine::new()
        .eval(
            r#"
import string;
return [
  string.split('a,b,c', ','),
  string.split('a,b,', ','),
  string.split('', ','),
  string.split('a🦀界', ''),
  string.split('', ''),
  string.char_list('a🦀界'),
  string.char_list(''),
  string.line_list("a\nb\r\nc\n"),
  string.line_list("a\n\nb"),
  string.line_list("a\n\n"),
  string.line_list(''),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            Value::list(["a".into(), "b".into(), "c".into()]),
            Value::list(["a".into(), "b".into(), "".into()]),
            Value::list(["".into()]),
            Value::list(["a".into(), "🦀".into(), "界".into()]),
            Value::list([]),
            Value::list(["a".into(), "🦀".into(), "界".into()]),
            Value::list([]),
            Value::list(["a".into(), "b".into(), "c".into()]),
            Value::list(["a".into(), "".into(), "b".into()]),
            Value::list(["a".into(), "".into()]),
            Value::list([]),
        ])
    );
}

#[test]
fn reuse_whole_input_and_preserve_field_boundary_in_split_and_line_list() {
    let engine = Engine::new();
    let function_list = engine
        .eval("import string; return [string.split, string.line_list];")
        .unwrap();
    let function_list = function_list.as_list().unwrap();
    for (operation, text, separator, target) in [
        (0, "a🦀界", Some("::"), vec!["a🦀界"]),
        (0, "", Some(","), vec![""]),
        (0, "::a::::", Some("::"), vec!["", "a", "", ""]),
        (0, "a\r\n", Some(","), vec!["a\r\n"]),
        (1, "a🦀界", None, vec!["a🦀界"]),
        (1, "a\rb\r", None, vec!["a\rb\r"]),
        (1, "a\n", None, vec!["a"]),
        (1, "a\r\n", None, vec!["a"]),
        (1, "\r\n", None, vec![""]),
        (1, "a\r\n\r\nb\n", None, vec!["a", "", "b"]),
        (1, "", None, vec![]),
    ] {
        let input = Value::from(text);
        let mut argument_list = vec![input.clone()];
        argument_list.extend(separator.map(Value::from));
        let result = engine
            .call(&function_list[operation], &argument_list)
            .unwrap();
        assert_eq!(result, Value::list(target.iter().copied().map(Value::from)));
        if target == [text] {
            assert_eq!(
                result.as_list().unwrap()[0].as_str().unwrap().as_ptr(),
                input.as_str().unwrap().as_ptr(),
                "{text:?}"
            );
        }
    }
}

#[test]
fn charge_each_part_in_split_and_line_list() {
    let engine = Engine::new();
    let function_list = engine
        .eval("import string; return [string.split, string.line_list];")
        .unwrap();
    let function_list = function_list.as_list().unwrap();
    for (operation, argument_list, length, step_count) in [
        (0, vec!["abc".into(), ",".into()], 1, 6),
        (0, vec!["".into(), ",".into()], 1, 5),
        (0, vec!["a,".into(), ",".into()], 2, 7),
        (1, vec!["abc".into()], 1, 4),
        (1, vec!["abc\r\n".into()], 1, 4),
        (1, vec!["a\n\n".into()], 2, 5),
    ] {
        let call = |max_collection_len, max_step| {
            Engine::with_limit(Limit {
                max_collection_len,
                max_step,
                ..Limit::default()
            })
            .call(&function_list[operation], &argument_list)
        };
        assert_eq!(
            call(length, step_count).unwrap().as_list().unwrap().len(),
            length
        );
        assert_eq!(
            call(length, step_count - 1).unwrap_err().message,
            "execution step limit exceeded"
        );
        assert_eq!(
            call(length - 1, step_count).unwrap_err().message,
            "collection length limit exceeded"
        );
    }
    let empty = Engine::with_limit(Limit {
        max_collection_len: 0,
        max_step: 2,
        ..Limit::default()
    })
    .call(&function_list[1], &["".into()])
    .unwrap();
    assert_eq!(empty, Value::list([]));
}

#[test]
fn reuse_ascii_storage_and_preserve_unicode_scalar_in_char_list() {
    let engine = Engine::new();
    let function_list = engine
        .eval("import string; import list; return [string.char_list, string.split, list.from];")
        .unwrap();
    let function_list = function_list.as_list().unwrap();
    let ascii: String = (0..=127).map(char::from).collect();
    for middle in ["", "e\u{301}👩\u{200d}💻界"] {
        let text = format!("{ascii}{middle}{ascii}");
        let input = Value::from(text.as_str());
        let character_list = engine
            .call(&function_list[0], std::slice::from_ref(&input))
            .unwrap();
        let split = engine
            .call(&function_list[1], &[input.clone(), "".into()])
            .unwrap();
        let from = engine.call(&function_list[2], &[input]).unwrap();
        let character_list = character_list.as_list().unwrap();
        let split = split.as_list().unwrap();
        let from = from.as_list().unwrap();
        assert_eq!(character_list.len(), 256 + middle.chars().count());
        assert_eq!(character_list, split);
        assert_eq!(character_list, from);
        for (value, target) in character_list.iter().zip(text.chars()) {
            assert!(value.as_str().unwrap().chars().eq([target]));
        }
        let final_ascii = character_list.len() - 128;
        for index in 0..128 {
            let character_pointer = character_list[index].as_str().unwrap().as_ptr();
            assert_eq!(
                character_list[final_ascii + index]
                    .as_str()
                    .unwrap()
                    .as_ptr(),
                character_pointer
            );
            assert_eq!(split[index].as_str().unwrap().as_ptr(), character_pointer);
            assert_eq!(from[index].as_str().unwrap().as_ptr(), character_pointer);
        }
    }
}

#[test]
fn enforce_char_list_length_and_step_limit() {
    let engine = Engine::new();
    let function_list = engine
        .eval("import string; return [string.char_list, string.split];")
        .unwrap();
    let function_list = function_list.as_list().unwrap();
    for input in ["aa", "a🦀"] {
        for (function, argument_list, step_count) in [
            (&function_list[0], vec![input.into()], 5),
            (&function_list[1], vec![input.into(), "".into()], 6),
        ] {
            let call = |max_collection_len, max_step| {
                Engine::with_limit(Limit {
                    max_collection_len,
                    max_step,
                    ..Limit::default()
                })
                .call(function, &argument_list)
            };
            assert_eq!(call(2, step_count).unwrap().as_list().unwrap().len(), 2);
            assert_eq!(
                call(2, step_count - 1).unwrap_err().message,
                "execution step limit exceeded"
            );
            assert_eq!(
                call(1, step_count).unwrap_err().message,
                "collection length limit exceeded"
            );
        }
    }
}

#[test]
fn strip_one_affix_and_reverse_by_scalar() {
    let output = Engine::new()
        .eval(
            r#"
import string;
return [
  string.strip_prefix('https://oime.dev', 'https://'),
  string.strip_prefix('abab', 'ab'),
  string.strip_prefix('oime.dev', 'https://'),
  string.strip_prefix('abc', ''),
  string.strip_suffix('script.ime', '.ime'),
  string.strip_suffix('abab', 'ab'),
  string.strip_suffix('script.txt', '.ime'),
  string.strip_suffix('abc', ''),
  string.reverse('a🦀界'),
  string.reverse(''),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            "oime.dev".into(),
            "ab".into(),
            "oime.dev".into(),
            "abc".into(),
            "script".into(),
            "ab".into(),
            "script.txt".into(),
            "abc".into(),
            "界🦀a".into(),
            "".into(),
        ])
    );
}

#[test]
fn preserve_scalar_boundary_and_charge_input_size_on_reverse() {
    let reverse = Engine::new()
        .eval("import string; return string.reverse;")
        .unwrap();
    for (input, step_count) in [("a\0B\r\n", 3), ("ae\u{301}🦀界", 3), ("", 2)] {
        let call = |max_step| {
            Engine::with_limit(Limit {
                max_step,
                ..Limit::default()
            })
            .call(&reverse, &[Value::from(input)])
        };
        assert_eq!(
            call(step_count).unwrap(),
            input.chars().rev().collect::<String>().into()
        );
        assert_eq!(call(step_count - 1).unwrap_err().kind, ErrorKind::Limit);
    }
}

#[test]
fn replace_without_overlap_up_to_count() {
    let output = Engine::new()
        .eval(
            r#"
import string;
return [
  string.replace('a-b-c', '-', '_'),
  string.replace('aaaa', 'aa', 'X'),
  string.replace('a-b-c-d', '-', '_', 2),
  string.replace('a-b-c', '-', '_', 0),
  string.replace('a-b-c', '-', '_', 99),
  string.replace('abc', 'z', 'X'),
  string.replace('a🦀a', 'a', 'A'),
  string.replace('你好世界', '世界', '🦀'),
  string.replace('🦀🦀🦀🦀界', '🦀🦀', '', 1),
  string.replace('界界', '界', '界界', 9223372036854775807),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            "a_b_c".into(),
            "XX".into(),
            "a_b_c-d".into(),
            "a-b-c".into(),
            "a_b_c".into(),
            "abc".into(),
            "A🦀A".into(),
            "你好🦀".into(),
            "🦀🦀界".into(),
            "界界界界".into(),
        ])
    );
}

#[test]
fn reuse_input_storage_on_replace_without_match() {
    let engine = Engine::new();
    let replace = engine
        .eval("import string; return string.replace;")
        .unwrap();
    let original = Value::from("a🦀a".repeat(32));
    for argument_list in [
        vec![original.clone(), "界".into(), "更长".into()],
        vec![original.clone(), "a".into(), "扩容".into(), 0.into()],
    ] {
        let result = engine.call(&replace, &argument_list).unwrap();
        assert_eq!(result, original);
        assert_eq!(
            result.as_str().unwrap().as_ptr(),
            original.as_str().unwrap().as_ptr()
        );
    }
}

#[test]
fn check_replace_output_size_and_step_budget() {
    let replace = Engine::new()
        .eval("import string; return string.replace;")
        .unwrap();
    let call = |max_string_byte, max_step, argument_list: &[Value]| {
        Engine::with_limit(Limit {
            max_string_byte,
            max_step,
            ..Limit::default()
        })
        .call(&replace, argument_list)
    };

    let equal = ["a".repeat(32).into(), "a".into(), "b".into()];
    assert_eq!(call(32, 8, &equal).unwrap(), "b".repeat(32).into());
    assert_eq!(
        call(32, 7, &equal).unwrap_err().message,
        "execution step limit exceeded"
    );

    let replacement = "12345678901";
    let growth_case = ["aaaa".into(), "a".into(), replacement.into(), 3.into()];
    assert_eq!(
        call(34, 10, &growth_case).unwrap(),
        format!("{}a", replacement.repeat(3)).into()
    );
    assert_eq!(
        call(33, 10, &growth_case).unwrap_err().message,
        "string byte limit exceeded"
    );
    assert_eq!(
        call(34, 9, &growth_case).unwrap_err().message,
        "execution step limit exceeded"
    );
    let count_limit_case = ["aaaa".into(), "a".into(), replacement.into(), 2.into()];
    assert_eq!(
        call(24, 9, &count_limit_case).unwrap(),
        format!("{}aa", replacement.repeat(2)).into()
    );

    let unicode = ["🦀a🦀".into(), "🦀".into(), "界界".into(), 1.into()];
    assert_eq!(call(11, 9, &unicode).unwrap(), "界界a🦀".into());
    assert_eq!(
        call(10, 9, &unicode).unwrap_err().message,
        "string byte limit exceeded"
    );
    let unicode_all = ["🦀a🦀".into(), "🦀".into(), "界界".into()];
    assert_eq!(call(13, 8, &unicode_all).unwrap(), "界界a界界".into());
    assert_eq!(
        call(12, 8, &unicode_all).unwrap_err().message,
        "string byte limit exceeded"
    );
}

#[test]
fn replace_dense_ascii_pattern_across_utf8_and_block_boundary() {
    let engine = Engine::new();
    let replace = engine
        .eval("import string; return string.replace;")
        .unwrap();
    for needle in ["\0", "\u{7f}", "a"] {
        for tail in 0..8 {
            let text = format!(
                "界{}{}",
                format!("{needle}\u{1}\u{7e}🦀{needle}b").repeat(12),
                "x".repeat(tail)
            );
            for limit in [2, 13, usize::MAX] {
                let result = engine
                    .call(
                        &replace,
                        &[
                            text.as_str().into(),
                            needle.into(),
                            "中界".into(),
                            i64::try_from(limit).unwrap_or(i64::MAX).into(),
                        ],
                    )
                    .unwrap();
                assert_eq!(result, text.replacen(needle, "中界", limit).into());
            }
        }
    }
}

#[test]
fn count_unicode_scalar_in_repeat_and_padding() {
    let output = Engine::new()
        .eval(
            r#"
import string;
return [
  string.repeat('ab', 3),
  string.repeat('🦀', 2),
  string.repeat('ab', 1),
  string.repeat('ab', 0),
  string.repeat('', 1000000000),
  string.pad_start('42', 5),
  string.pad_start('42', 5, '0'),
  string.pad_start('x', 4, 'ab'),
  string.pad_start('界', 4, '🦀·'),
  string.pad_start('hello', 3, '0'),
  string.pad_end('hi', 5),
  string.pad_end('hi', 5, '.'),
  string.pad_end('x', 4, 'ab'),
  string.pad_end('界', 4, '🦀·'),
  string.pad_end('hello', 5, '.'),
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            "ababab".into(),
            "🦀🦀".into(),
            "ab".into(),
            "".into(),
            "".into(),
            "   42".into(),
            "00042".into(),
            "abax".into(),
            "🦀·🦀界".into(),
            "hello".into(),
            "hi   ".into(),
            "hi...".into(),
            "xaba".into(),
            "界🦀·🦀".into(),
            "hello".into(),
        ])
    );
}

#[test]
fn check_radix_sign_and_overflow_in_to_int() {
    let output = Engine::new()
        .eval(
            r#"
import string;
return [
  string.to_int('42'),
  string.to_int('-42'),
  string.to_int('+42'),
  string.to_int('0'),
  string.to_int('ff', 16),
  string.to_int('-FF', 16),
  string.to_int('1010', 2),
  string.to_int('z', 36),
  string.to_int('9223372036854775807'),
  string.to_int('-9223372036854775808'),
  string.to_int('9223372036854775808'),
  string.to_int(''),
  string.to_int(' 42'),
  string.to_int('42 '),
  string.to_int('3.0'),
  string.to_int('0xff', 16),
  string.to_int('1_000'),
  string.to_int('abc'),
  '0' |> string.to_int($) |> $ || 8080,
  'bad' |> string.to_int($) |> $ || 8080,
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            42.into(),
            (-42).into(),
            42.into(),
            0.into(),
            255.into(),
            (-255).into(),
            10.into(),
            35.into(),
            i64::MAX.into(),
            i64::MIN.into(),
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            0.into(),
            8080.into(),
        ])
    );
}

#[test]
fn accept_finite_number_and_reject_invalid_float() {
    let output = Engine::new()
        .eval(
            r#"
import string;
return [
  string.to_float('3.25'),
  string.to_float('-0.5'),
  string.to_float('+2.5'),
  string.to_float('42'),
  type(string.to_float('42')),
  string.to_float('0'),
  string.to_float('1.5e2'),
  string.to_float(''),
  string.to_float(' 3.25'),
  string.to_float('3.25 '),
  string.to_float('NaN'),
  string.to_float('nan'),
  string.to_float('inf'),
  string.to_float('-inf'),
  string.to_float('Infinity'),
  string.to_float('1e400'),
  string.to_float('-1e400'),
  string.to_float('1_000.5'),
  string.to_float('abc'),
  '0.0' |> string.to_float($) |> $ || 9.5,
  'bad' |> string.to_float($) |> $ || 9.5,
];
"#,
        )
        .unwrap();
    assert_eq!(
        output,
        Value::list([
            3.25.into(),
            (-0.5).into(),
            2.5.into(),
            42.0.into(),
            "Float".into(),
            0.0.into(),
            150.0.into(),
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            Value::NULL,
            0.0.into(),
            9.5.into(),
        ])
    );
}

#[test]
fn normalize_and_join_nonempty_tag() {
    let output = Engine::new()
        .eval(
            r#"
import list;
import string;
return "  Rust,  oime-script , , RUST , 🦀  "
  |> string.split($, ',')
  |> list.map($, (tag) => tag |> string.trim($) |> string.lower($))
  |> list.filter($, (tag) => length(tag) > 0)
  |> list.join($, ' | ');
"#,
        )
        .unwrap();
    assert_eq!(output, "rust | oime-script | rust | 🦀".into());
}

#[test]
fn strip_hex_prefix_before_port_conversion() {
    let output = Engine::new()
        .eval(
            r#"
import string;
return "  0x1f90  "
  |> string.trim($)
  |> string.strip_prefix($, '0x')
  |> string.to_int($, 16);
"#,
        )
        .unwrap();
    assert_eq!(output, 8080.into());
}

#[test]
fn call_upper_from_host() {
    let engine = Engine::new();
    let upper_function = engine.eval("import string; return string.upper;").unwrap();
    assert_eq!(
        engine.call(&upper_function, &["oime".into()]).unwrap(),
        "OIME".into()
    );
}

#[test]
fn report_runtime_error_for_invalid_argument() {
    let engine = Engine::new();
    for bad in [
        "import string; string.trim(123);",
        "import string; string.trim_start(123);",
        "import string; string.trim_end(123);",
        "import string; string.upper(123);",
        "import string; string.lower(123);",
        "import string; string.has_prefix(123, 'a');",
        "import string; string.has_prefix('a', 1);",
        "import string; string.has_suffix(123, 'a');",
        "import string; string.has_suffix('a', 1);",
        "import string; string.index(123, 'a');",
        "import string; string.index('a', 1);",
        "import string; string.last_index(123, 'a');",
        "import string; string.last_index('a', 1);",
        "import string; string.slice(123, 0);",
        "import string; string.slice('a', '0');",
        "import string; string.slice('a', 0, '1');",
        "import string; string.slice('a');",
        "import string; string.slice('a', 0, 1, 2);",
        "import string; string.split(123, ',');",
        "import string; string.split('a', 1);",
        "import string; string.line_list(123);",
        "import string; string.char_list(123);",
        "import string; string.strip_prefix(123, 'a');",
        "import string; string.strip_prefix('a', 1);",
        "import string; string.strip_suffix(123, 'a');",
        "import string; string.strip_suffix('a', 1);",
        "import string; string.reverse(123);",
        "import string; string.replace(123, 'a', 'b');",
        "import string; string.replace('a', 1, 'b');",
        "import string; string.replace('a', 'a', 1);",
        "import string; string.replace('a', '', 'b');",
        "import string; string.replace('a', '', 'b', 0);",
        "import string; string.replace('a', 'a', 'b', -1);",
        "import string; string.replace('a', 'a', 'b', '1');",
        "import string; string.replace('a', 'a');",
        "import string; string.replace('a', 'a', 'b', 1, 2);",
        "import string; string.repeat(123, 2);",
        "import string; string.repeat('a', -1);",
        "import string; string.repeat('', -1);",
        "import string; string.repeat('a', '2');",
        "import string; string.pad_start(123, 4);",
        "import string; string.pad_start('a', -1);",
        "import string; string.pad_start('a', '4');",
        "import string; string.pad_start('a', 4, 0);",
        "import string; string.pad_start('a', 4, '');",
        "import string; string.pad_start('abc', 1, '');",
        "import string; string.pad_start('a');",
        "import string; string.pad_start('a', 4, '0', 'x');",
        "import string; string.pad_end(123, 4);",
        "import string; string.pad_end('a', -1);",
        "import string; string.pad_end('a', '4');",
        "import string; string.pad_end('a', 4, 0);",
        "import string; string.pad_end('a', 4, '');",
        "import string; string.pad_end('abc', 1, '');",
        "import string; string.pad_end('a');",
        "import string; string.pad_end('a', 4, '0', 'x');",
        "import string; string.to_int(123);",
        "import string; string.to_int('10', 1);",
        "import string; string.to_int('10', 37);",
        "import string; string.to_int('10', -10);",
        "import string; string.to_int('10', '10');",
        "import string; string.to_int('10', 10, 1);",
        "import string; string.to_float(123);",
        "import string; string.to_float('1.0', 10);",
    ] {
        assert_eq!(
            engine.eval(bad).expect_err(bad).kind,
            ErrorKind::Runtime,
            "{bad}"
        );
    }
}
