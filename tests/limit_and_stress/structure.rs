use oime_script::{Engine, ErrorKind, Limit};

#[test]
fn enforce_nesting_and_flat_chain_limit() {
    let engine = Engine::new();

    // Delimiters, nested expressions, and assignment paths hit MAX_NESTING (48).
    for over in [
        format!("return {}1{};", "(".repeat(49), ")".repeat(49)),
        format!("return {}true;", "!".repeat(50)),
        format!("return {}1;", "-".repeat(50)),
        format!("return {}1;", "() => ".repeat(50)),
        format!("return {}0;", "true ? 1 : ".repeat(50)),
        format!("return {}0{};", "false ? ".repeat(50), " : 1".repeat(50)),
        format!(
            "return {}return 1;{};",
            "() => { ".repeat(50),
            " }".repeat(50)
        ),
        format!("{}break;{}", "while (true) { ".repeat(50), " }".repeat(50)),
        format!("a{} = 1;", ".b".repeat(49)),
        format!("return {}0{};", "1 |> ($ + ".repeat(49), ")".repeat(49)),
    ] {
        assert_eq!(
            engine.compile(&over).expect_err(&over).kind,
            ErrorKind::Limit
        );
    }

    // Flat chains compile iteratively up to MAX_CHAIN (512) and fail at 513.
    let sum_512 = format!("return {};", vec!["1"; 513].join(" + "));
    assert_eq!(engine.eval(&sum_512).unwrap(), 513.into());
    let sum_513 = format!("return {};", vec!["1"; 514].join(" + "));
    assert_eq!(engine.compile(&sum_513).unwrap_err().kind, ErrorKind::Limit);

    let or_100 = format!("return {} || 99;", vec!["false"; 100].join(" || "));
    assert_eq!(engine.eval(&or_100).unwrap(), 99.into());

    let coalesce_512 = format!("return {}99;", "null ?? ".repeat(512));
    assert_eq!(engine.eval(&coalesce_512).unwrap(), 99.into());

    let pipe_512 = format!("return 0{};", " |> $ + 1".repeat(512));
    assert_eq!(engine.eval(&pipe_512).unwrap(), 512.into());
    let pipe_513 = format!("return 0{};", " |> $ + 1".repeat(513));
    assert_eq!(
        engine.compile(&pipe_513).unwrap_err().kind,
        ErrorKind::Limit
    );

    let call_chain_80 = format!(
        "fn get_self() {{ return get_self; }}\nreturn get_self{} == get_self;",
        "()".repeat(80)
    );
    assert_eq!(engine.eval(&call_chain_80).unwrap(), true.into());
    let call_chain_513 = format!(
        "fn get_self() {{ return get_self; }}\nreturn get_self{} == get_self;",
        "()".repeat(513)
    );
    assert_eq!(
        engine.compile(&call_chain_513).unwrap_err().kind,
        ErrorKind::Limit
    );

    // Flat if/else-if chain: 512 branches ok, 513 fails with Limit.
    let make_if_chain = |count: usize, target: usize| {
        let mut code = format!("x = {target};\n");
        for index in 0..count {
            if index == 0 {
                code.push_str(&format!("if (x == {index}) {{ return {index}; }}"));
            } else {
                code.push_str(&format!(" else if (x == {index}) {{ return {index}; }}"));
            }
        }
        code.push_str(" else { return -1; }");
        code
    };
    assert_eq!(engine.eval(&make_if_chain(512, 511)).unwrap(), 511.into());
    assert_eq!(
        engine.compile(&make_if_chain(513, 0)).unwrap_err().kind,
        ErrorKind::Limit
    );
}

#[test]
fn report_chain_limit_at_first_excess_operation() {
    let engine = Engine::new();
    for (operation, count) in [
        ("|> $ + 1", 513),
        ("|> $ + 1", 514),
        ("+ 1", 4096),
        ("?? 1", 513),
        ("()", 514),
        ("[0]", 513),
        (".field", 515),
    ] {
        let source = format!("return x{};", format!("\n  {operation}").repeat(count));
        let error = engine.compile_with_name(&source, "chain.ime").unwrap_err();
        assert_eq!(error.kind, ErrorKind::Limit);
        assert_eq!(
            (error.location.line, error.location.column),
            (514, 3),
            "{error}"
        );
        assert!(error.message.contains("512"), "{error}");
    }

    // The grouped chain starts with 510 calls and indices, then one field and one addition.
    let hybrid_chain = format!(
        "return (f{}.n + 1\n    |> $ + 1 |> $) + 2;",
        "()[0]".repeat(255)
    );
    let error = engine.compile(&hybrid_chain).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert_eq!(
        (error.location.line, error.location.column),
        (2, 5),
        "{error}"
    );
}

#[test]
fn handle_invalid_and_boundary_input_without_panic() {
    let engine = Engine::with_limit(Limit {
        max_step: 2_000,
        max_call_depth: 16,
        ..Limit::default()
    });
    let token_list = [
        "fn", "if", "else", "while", "for", "in", "return", "break", "continue", "import",
        "export", "&&", "||", "!", "true", "false", "null", "as", "a", "0", "1.5", "'x'", "(", ")",
        "[", "]", "{", "}", ",", ";", ":", ".", "..", "..=", "=", "==", "!=", "=>", "+", "-", "*",
        "/", "%", "+=", "-=", "*=", "/=", "%=", "<", "<=", ">", ">=", "?", "??", "|>", "$", "#",
    ];
    // Test all single tokens and all 2-token combinations: compile/eval must return Ok or Err, never panic.
    for &first_token in &token_list {
        if let Ok(program) = engine.compile(first_token) {
            let _ = engine.run(&program);
        }
        for &second_token in &token_list {
            let pair = format!("{first_token} {second_token}");
            if let Ok(program) = engine.compile(&pair) {
                let _ = engine.run(&program);
            }
            let tight = format!("{first_token}{second_token}");
            if let Ok(program) = engine.compile(&tight) {
                let _ = engine.run(&program);
            }
        }
    }
    // Pseudo-random 3..=8 token sequences for deterministic fuzzing without external crates.
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next_u64 = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..1_500 {
        let token_count = (next_u64() % 6 + 3) as usize;
        let mut source = String::new();
        for _ in 0..token_count {
            let token = token_list[(next_u64() as usize) % token_list.len()];
            source.push_str(token);
            source.push(' ');
        }
        if let Ok(program) = engine.compile(&source) {
            let _ = engine.run(&program);
        }
    }
}
