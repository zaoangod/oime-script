use oime_script::{Engine, ErrorKind, Value};

fn eval(source: &str) -> Value {
    Engine::new()
        .eval(source)
        .unwrap_or_else(|error| panic!("unexpected error: {error}\nsource:\n{source}"))
}

#[test]
fn handle_empty_input_comment_whitespace_and_crlf() {
    assert!(eval("").is_null());
    assert!(eval("   \t\r\n  # comment only\r\n;;;").is_null());
    assert_eq!(
        eval("x = 1\r\n  + 2;\r\n# inline # comment\r\nreturn x;"),
        3.into()
    );
    assert_eq!(eval("return '# not a comment';"), "# not a comment".into());
    assert_eq!(eval("return \"# also text\";"), "# also text".into());
}

#[test]
fn accept_unicode_identifier_and_trailing_comma() {
    let source = r#"
base = 10;
_cache2 = 5;
总分 = base + _cache2;
fn 累加(
  甲,
  乙,
) {
  return 甲 + 乙;
}
m = {
  键: 累加(
    总分,
    1,
  ),
  'as': 2,
  "k-1": [1, 2, 3,],
};
return [m.键, m['as'], m['k-1'][-1], ((n) => n * 2)(3)];
"#;
    assert_eq!(
        eval(source),
        Value::list([16.into(), 2.into(), 3.into(), 6.into()])
    );
}

#[test]
fn parse_logical_operator_next_to_identifier() {
    assert_eq!(eval("and = 7; or = 2; return and||or&&3;"), 7.into());
    assert_eq!(eval("m = {and: 2, or: 3}; return m.and&&m.or;"), 3.into());
    assert_eq!(
        eval("not = null; return [!not, !!not, not!=false];"),
        Value::list([true.into(), false.into(), true.into()])
    );
    assert_eq!(eval("fn not(x) { return x; } return not(7);"), 7.into());
}

#[test]
fn require_coalescing_operand_pair_and_validate_inactive_side() {
    let engine = Engine::new();
    for source in [
        "return ?? 1;",
        "return 1 ??;",
        "return 1 ? ? 2;",
        "return 1 ??? 2;",
        "return x ??= 2;",
        "return 1 ?? $;",
        "return 1 ?? (2 |> 3);",
        "return 1 ?? 2 == 3 == 4;",
    ] {
        let error = engine.compile(source).expect_err(source);
        assert_eq!(error.kind, ErrorKind::Syntax, "{source}: {error}");
    }
    assert_eq!(eval("return '??'??'other';"), "??".into());
}

#[test]
fn restrict_coalescing_assignment_to_a_single_variable() {
    let engine = Engine::new();
    assert_eq!(eval("值=null;值??=2;return 值;"), 2.into());
    for source in [
        "x ?? = 1;",
        "x ? ?= 1;",
        "x ??= ;",
        "x ??= y ??= 1;",
        "(x) ??= 1;",
        "f() ??= 1;",
        "import list; list ??= 1;",
        "x = 1; x ??= $;",
        "x = 1; x ??= (2 |> 3);",
    ] {
        let error = engine.compile(source).expect_err(source);
        assert_eq!(error.kind, ErrorKind::Syntax, "{source}: {error}");
    }
    for place in ["m.key", "m['key']", "item_list[0]", "m.list[0].item"] {
        let error = engine.compile(&format!("\n  {place} ??= 1;")).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Syntax);
        assert_eq!((error.location.line, error.location.column), (2, 3));
        assert!(error.message.contains("??="));
    }
}

#[test]
fn require_and_validate_each_conditional_branch() {
    let engine = Engine::new();
    for source in [
        "return ? 1 : 2;",
        "return true ? : 2;",
        "return true ? 1 : ;",
        "return true ? 1 : 2 : 3;",
        "return false ? $ : 2;",
        "return true ? 1 : (2 |> 3);",
        "true ? f() : g();",
        "true ? a : b = 1;",
        "(true ? a : b).x = 1;",
    ] {
        let error = engine.compile(source).expect_err(source);
        assert_eq!(error.kind, ErrorKind::Syntax, "{source}: {error}");
    }

    let error = engine.compile("return true ? '好'\n  2;").unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    assert_eq!((error.location.line, error.location.column), (2, 3));
    assert!(error.message.contains("':'"), "{error}");

    let error = engine
        .compile("return true ? '好'\n  |> length($) : 0;")
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    assert_eq!((error.location.line, error.location.column), (2, 3));
    assert!(
        error.message.contains("|>") && error.message.contains("parentheses"),
        "{error}"
    );
}

#[test]
fn report_split_pipe_at_vertical_bar() {
    let engine = Engine::new();
    for gap in [" ", "\t", " \t "] {
        let source = format!("return 1\n  |{gap}> $;");
        let error = engine.compile(&source).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Syntax);
        assert_eq!((error.location.line, error.location.column), (2, 3));
        assert!(error.message.contains("'|>' without spaces"), "{error}");
    }
    let error = engine.compile("f = |x| x;").unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    assert!(error.message.contains("define a function"), "{error}");
}

#[test]
fn reject_comparison_chain_without_grouping() {
    let engine = Engine::new();
    let operator_list = ["==", "!=", "<", "<=", ">", ">=", "in"];
    for first in operator_list {
        for second in operator_list {
            let source = format!("return (0 {first}\n  数值 + 1 {second} 10);");
            let error = engine.compile(&source).expect_err(&source);
            assert_eq!(error.kind, ErrorKind::Syntax, "{source}");
            assert!(
                error.message.contains("comparisons cannot be chained"),
                "{error}"
            );
            assert_eq!(
                (error.location.line, error.location.column),
                (2, 10),
                "{source}"
            );
        }
    }

    let error = engine.compile("return 0 <= n < 10;").unwrap_err();
    assert!(error.message.contains("0 <= n && n < 10"), "{error}");
}

#[test]
fn allow_comparison_with_grouping_or_logical_operator() {
    assert_eq!(eval("n = 4; return 0 <= n && n < 10;"), true.into());
    assert_eq!(eval("return (0 < 1) == (3 > 2);"), true.into());
    assert_eq!(eval("return (0 < 1) in [true];"), true.into());
    assert_eq!(eval("return (1 in [2]) in [false];"), true.into());
    assert_eq!(eval("return (1 == 1) != false;"), true.into());
    assert_eq!(eval("return true == (1 != 2);"), true.into());
    assert_eq!(eval("return 1 == 1 && 1 != 2;"), true.into());
    assert_eq!(eval("return 1 == 2 || 3 in 2..4;"), true.into());
    Engine::new()
        .compile("return [(0 < 1) < 2, 0 < (1 < 2)];")
        .unwrap();
}

#[test]
fn reject_range_chain_without_grouping() {
    let engine = Engine::new();
    for (source, column) in [
        ("return 1..3..5;", 12),
        ("return 1..3..=5;", 12),
        ("return 1..=3..5;", 13),
        ("return 1..=3..=5;", 13),
    ] {
        let error = engine.compile(source).expect_err(source);
        assert_eq!(error.kind, ErrorKind::Syntax, "{source}");
        assert_eq!(
            (error.location.line, error.location.column),
            (1, column),
            "{source}"
        );
        assert!(error.message.contains("range"), "{error}");
    }

    assert_eq!(eval("return 1 + 2..=2 * 3 == 3..=6;"), true.into());
}

#[test]
fn validate_number_literal_syntax() {
    assert_eq!(eval("return 0;"), 0.into());
    assert_eq!(eval("return 9223372036854775807;"), i64::MAX.into());
    assert_eq!(eval("return -9223372036854775808;"), i64::MIN.into());
    assert_eq!(eval("return - 9223372036854775808;"), i64::MIN.into());
    assert_eq!(eval("return 0.0;"), 0.0.into());
    assert_eq!(eval("return -0.0;"), (-0.0).into());
    assert_eq!(eval("return 0.5;"), 0.5.into());
    assert_eq!(eval("return -3.25;"), (-3.25).into());

    let engine = Engine::new();
    for bad in [
        "return 9223372036854775808;",
        "return -(9223372036854775808);",
        "return 0 - 9223372036854775808;",
        "return 999999999999999999999999999999;",
        "return 00;",
        "return 07;",
        "return -07;",
        "return 00.5;",
        "return 01.4;",
        "return -01.4;",
        "return 1_000;",
        "return 1_000.5;",
        "return 1.2_3;",
        "return 1__2;",
        "return 0.5_1;",
        "return .5;",
        "return -.5;",
        "return 0.;",
        "return 1.;",
        "return 1.4.;",
        "return 1.2.3;",
        "return 1.foo;",
        "return 1.2.foo;",
        "return 1._5;",
        "return +1;",
        "return +1.4;",
        "return 0x10;",
        "return 0b10;",
        "return 0o77;",
        "return 2e3;",
        "return 1.2E-2;",
        "return 1.4f;",
        "return 1.4d;",
        "return 1or 2;",
        "return 0and 5;",
        "return 1.5or 2.5;",
    ] {
        let error = engine.compile(bad).expect_err(bad);
        assert_eq!(error.kind, ErrorKind::Syntax, "{bad}: {error}");
    }

    let huge_float = format!("return 1{}.0;", "0".repeat(310));
    assert_eq!(
        engine.compile(&huge_float).unwrap_err().kind,
        ErrorKind::Syntax
    );
}

#[test]
fn check_string_escape_and_unicode_scalar() {
    let source = r#"
return [
  'a\\b',
  'a\'b',
  "a\"b",
  '\n\r\t\0',
  '\u{0}',
  '\u{41}',
  '\u{1F980}',
  '\u{10FFFF}',
  length('e\u{301}'),
  'a🦀界'[-2],
];
"#;
    assert_eq!(
        eval(source),
        Value::list([
            "a\\b".into(),
            "a'b".into(),
            "a\"b".into(),
            "\n\r\t\0".into(),
            "\0".into(),
            "A".into(),
            "🦀".into(),
            "\u{10FFFF}".into(),
            2.into(),
            "🦀".into(),
        ])
    );

    let engine = Engine::new();
    for bad in [
        "return 'unterminated;",
        "return \"unterminated;",
        "return 'line1\nline2';",
        "return 'abc\\",
        "return 'abc\\'",
        "return 'bad\\q';",
        "return '\\u{}';",
        "return '\\u{1234567}';",
        "return '\\u{D800}';",
        "return '\\u{110000}';",
        "return '\\u{GGGG}';",
        "return '\\u1234';",
        "return '\\u{41';",
    ] {
        let error = engine.compile(bad).expect_err(bad);
        assert_eq!(error.kind, ErrorKind::Syntax, "{bad}: {error}");
    }
}

#[test]
fn reject_keyword_as_identifier_and_invalid_syntax() {
    let engine = Engine::new();
    let keyword_list = [
        "null", "true", "false", "fn", "if", "else", "while", "for", "in", "break", "continue",
        "return", "export", "import", "as",
    ];
    for word in keyword_list {
        let variable_declaration = format!("{word} = 1;");
        assert_eq!(
            engine
                .compile(&variable_declaration)
                .expect_err(&variable_declaration)
                .kind,
            ErrorKind::Syntax,
            "{variable_declaration}"
        );
        let map_key = format!("return {{{word}: 1}};");
        assert_eq!(
            engine.compile(&map_key).expect_err(&map_key).kind,
            ErrorKind::Syntax,
            "{map_key}"
        );
        let parameter_source = format!("fn f({word}) {{}}");
        assert_eq!(
            engine
                .compile(&parameter_source)
                .expect_err(&parameter_source)
                .kind,
            ErrorKind::Syntax,
            "{parameter_source}"
        );
    }

    for invalid in [
        // Reserved import keyword in identifier positions
        "import as;",
        "import math as as;",
        "return {'as': 1}.as;",
        "return (as) => 1;",
        // Removed word forms of logical operators
        "return true and false;",
        "return false or true;",
        "return not false;",
        // Removed pipe operator
        "1 -> f;",
        "return 1 -> f;",
        "return 1 -> add(3);",
        // Removed anonymous fn(...)
        "x = fn(a) { return a; };",
        "return fn() { return 1; };",
        "fn(x) { return x; };",
        "export fn(x) { return x; }",
        // Removed |x| lambdas
        "f = |x| { return x; };",
        "|| {};",
        "fn f|x| { return x; }",
        // Disallowed unparenthesized single-arg arrow
        "return x => x * x;",
        "f = a => { return a; };",
        // Malformed arrow parameters / bodies
        "return (1) => 2;",
        "return (a, a) => a;",
        "return (a b) => a;",
        "return (, a) => a;",
        "return (a,,) => a;",
        "return (if) => 1;",
        "return (true) => 1;",
        "return () => ;",
        "return () => return 1;",
        "return () => if (true) { return 1; };",
        "return (x) => {key: x};",
        // Control flow headers & bodies
        "if true { return 1; }",
        "if (true) return 1;",
        "if (false) {} else return 1;",
        "if (false) {} else if true {}",
        "if (true) then { return 1; }",
        "while true { break; }",
        "while (true) break;",
        "for x in [1] {}",
        "for (x in [1]) break;",
        "for k, v in [1] {}",
        "for (k, v in [1]) break;",
        "for (k, k in [1]) {}",
        "for (k, in [1]) {}",
        "for (, v in [1]) {}",
        "for (a, b, c in [1]) {}",
        "for (k, v, in [1]) {}",
        "for (k, 1 in [1]) {}",
        "for (k, if in [1]) {}",
        "fn f {}",
        "fn f x {}",
        "fn f(x) x;",
        "fn f(x, x) {}",
        // `if` is a statement
        "x = if (true) { return 1; } else { return 2; };",
        "return if (true) { return 1; };",
        "return [if (true) { return 1; }];",
        // Unparenthesized calls
        "f 1;",
        "subtract 10, 3;",
        "f {};",
        // Bare expression statements & missing semicolons
        "1;",
        "-7;",
        "x = 1; x;",
        "1 + 2;",
        "[1, 2];",
        "{a: 1};",
        "(5);",
        "f() + 1;",
        "((f() + 1));",
        "(true ? f() : g());",
        "(x) => x;",
        "(x) => { return x; };",
        "if (true) { 1; }",
        "fn f() { 42; }",
        "x = 1",
        "return 1",
        "fn f() { return }",
        "while (true) { break }",
        "while (true) { continue }",
        "x = () => 1",
        // Invalid assignment targets & duplicate map keys
        "1 = 2;",
        "(x) = 1;",
        "(x).a = 1;",
        "((x) => x) = 1;",
        "(x) => x = 1;",
        "return {a: 1, a: 2};",
        "return {a: 1; b: 2};",
        // Unmatched delimiters & unexpected characters
        "x = (1];",
        "fn f() {\n  return 1;\n",
        "x = 1 & 2;",
        "x = 1 | 2;",
        "x = $a;",
        // Pipe operator & placeholder static validation
        "return $;",
        "x = $ + 1;",
        "$ = 1;",
        "$.a = 1;",
        "$[0] = 1;",
        "fn $() {}",
        "for ($ in [1]) {}",
        "return ($) => 1;",
        "export $ = 1;",
        "import math as $;",
        "return 1 |> 2;",
        "return [1] |> length;",
        "import list; return [1] |> list.take(1);",
        "return 1 |> (2 |> $ + 1);",
        "return 1 |> (() => $)();",
        "return 1 |> (() => { return $; })();",
        "return 1 |> ((v) => v + $)(2);",
        "return 1 |> ;",
        "return |> $;",
        "1 |> f($);",
        "(1 |> f($));",
        "1 |> (f($));",
        "1 |> $ + 1 |> f($);",
        "((1 |> f($) |> ((g($)))));",
        "1 |> $ + 1;",
        "1 |> $[0];",
        "((1 |> $ + 1));",
        "1 |> (f($) + 1);",
        "1 |> ($ |> f($));",
        "x = 1; x |> $ = 2;",
        "x = 1; x |> length($) = 2;",
        "x = 1; x |> length($) += 2;",
    ] {
        let error = engine.compile(invalid).expect_err(invalid);
        assert_eq!(error.kind, ErrorKind::Syntax, "{invalid}: {error}");
    }
}

#[test]
fn count_unicode_scalar_and_tab_in_error_location() {
    let engine = Engine::new();

    let error = engine
        .compile_with_name("名 = '🐈';\n答 = );", "bad.ime")
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    assert_eq!(error.source_name.as_ref(), "bad.ime");
    assert_eq!((error.location.line, error.location.column), (2, 5));
    assert!(error.to_string().contains("bad.ime:2:5"), "{error}");

    let tab_error = engine.compile_with_name("\t\t1;", "tab.ime").unwrap_err();
    assert_eq!(tab_error.kind, ErrorKind::Syntax);
    assert_eq!((tab_error.location.line, tab_error.location.column), (1, 3));

    let pipe = engine
        .compile("if (false) {\n\t\t1 |> f($);\n}")
        .unwrap_err();
    assert_eq!(pipe.kind, ErrorKind::Syntax);
    assert_eq!((pipe.location.line, pipe.location.column), (2, 3));

    let duplicate_parameter = engine
        .compile_with_name("f = (甲,\n  甲) => 甲;", "duplicate_parameter.ime")
        .unwrap_err();
    assert_eq!(duplicate_parameter.kind, ErrorKind::Syntax);
    assert_eq!(
        (
            duplicate_parameter.location.line,
            duplicate_parameter.location.column
        ),
        (2, 3)
    );
    assert!(
        duplicate_parameter
            .message
            .contains("duplicate function parameter")
    );

    let duplicate_loop_variable = engine
        .compile_with_name("for (甲,\n  甲 in [1]) {}", "duplicate_loop_variable.ime")
        .unwrap_err();
    assert_eq!(duplicate_loop_variable.kind, ErrorKind::Syntax);
    assert_eq!(
        (
            duplicate_loop_variable.location.line,
            duplicate_loop_variable.location.column
        ),
        (2, 3)
    );
    assert!(
        duplicate_loop_variable
            .message
            .contains("duplicate loop variable")
    );

    let delimiter_error = engine
        .compile_with_name("fn f() {\n  return 1;\n", "missing_brace.ime")
        .unwrap_err();
    assert_eq!(delimiter_error.kind, ErrorKind::Syntax);
    assert_eq!(
        (
            delimiter_error.location.line,
            delimiter_error.location.column
        ),
        (1, 8)
    );
}

#[test]
fn distinguish_missing_stray_and_outer_pipe_placeholder() {
    let engine = Engine::new();
    let missing_placeholder = engine
        .compile_with_name("return 1\n  |> 2\n  |> $ + 1;", "pipe.ime")
        .unwrap_err();
    assert_eq!(missing_placeholder.kind, ErrorKind::Syntax);
    assert_eq!(
        (
            missing_placeholder.location.line,
            missing_placeholder.location.column
        ),
        (2, 3)
    );
    assert!(
        missing_placeholder
            .message
            .contains("pipe right-hand side must reference '$'")
    );

    let group_error = engine.compile("return ('x' |> (length()));").unwrap_err();
    assert_eq!(group_error.kind, ErrorKind::Syntax);
    assert_eq!(
        (group_error.location.line, group_error.location.column),
        (1, 13)
    );
    assert_eq!(group_error.message, missing_placeholder.message);

    let stray_placeholder = engine
        .compile_with_name("x = 1;\nreturn $;", "stray.ime")
        .unwrap_err();
    assert_eq!(stray_placeholder.kind, ErrorKind::Syntax);
    assert_eq!(
        (
            stray_placeholder.location.line,
            stray_placeholder.location.column
        ),
        (2, 8)
    );
    assert!(
        stray_placeholder
            .message
            .contains("'$' can only be used on the right-hand side of '|>'")
    );

    let function_boundary_error = engine
        .compile_with_name("return 1 |> (\n  (v) => v + $\n)(2);", "cross.ime")
        .unwrap_err();
    assert_eq!(function_boundary_error.kind, ErrorKind::Syntax);
    assert_eq!(
        (
            function_boundary_error.location.line,
            function_boundary_error.location.column
        ),
        (2, 14)
    );
    assert!(
        function_boundary_error
            .message
            .contains("cannot capture an outer pipe placeholder '$'"),
        "{function_boundary_error}"
    );
    assert!(
        function_boundary_error.message.contains("variable"),
        "{function_boundary_error}"
    );

    let inner_pipe_error = engine
        .compile("return 1 |> [$, () => () => $];")
        .unwrap_err();
    assert_eq!(inner_pipe_error.kind, ErrorKind::Syntax);
    assert_eq!(inner_pipe_error.message, function_boundary_error.message);

    let function_placeholder_error = engine.compile("return () => $;").unwrap_err();
    assert_eq!(function_placeholder_error.kind, ErrorKind::Syntax);
    assert_eq!(
        function_placeholder_error.message,
        stray_placeholder.message
    );
}
