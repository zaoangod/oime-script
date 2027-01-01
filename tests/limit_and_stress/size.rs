use oime_script::{Engine, ErrorKind, Limit, Value};

#[test]
fn enforce_collection_string_and_source_size_limit() {
    let mut engine = Engine::with_limit(Limit {
        max_string_byte: 4,
        max_collection_len: 3,
        max_source_byte: 64,
        ..Limit::default()
    });
    engine.register_fn("long", 0, |_| Ok("abcde".into()));

    assert_eq!(
        engine.compile(&" ".repeat(65)).unwrap_err().kind,
        ErrorKind::Limit
    );

    // Updating an existing map key at capacity succeeds; adding a 4th key fails.
    assert_eq!(
        engine
            .eval("m = {a: 1, b: 2, c: 3}; m.a = 9; return m.a;")
            .unwrap(),
        9.into()
    );
    assert_eq!(
        engine
            .eval("m = {a: 1, b: 2, c: 3}; m.d = 4;")
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );

    // 4-byte UTF-8 emoji fits in 4-byte string limit.
    assert_eq!(engine.eval("return length('🦀');").unwrap(), 1.into());

    for over in [
        "return 'abcde';",
        "return 'ab' + 'cde';",
        "return [1, 2, 3, 4];",
        "return [1, 2] + [3, 4];",
        "return {'abcde': 1};",
        "long();",
        "return to_string(12345);",
        "import list; list.join(['ab', 'cd'], '-');",
        "import map; map.set({}, 'abcde', 1);",
    ] {
        assert_eq!(
            engine.eval(over).expect_err(over).kind,
            ErrorKind::Limit,
            "{over}"
        );
    }

    // Member names count toward the four-byte string limit.
    assert_eq!(
        engine
            .eval("import list; return list.take([1], 1);")
            .unwrap(),
        Value::list([1.into()])
    );
    assert_eq!(
        engine
            .eval("import list; return list.slice([1], 0);")
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );

    let collection_only = Engine::with_limit(Limit {
        max_collection_len: 3,
        ..Limit::default()
    });
    // Collection length limits on standard list, map and string modules.
    assert_eq!(
        collection_only
            .eval("import map; return map.get(map.set({a: 1, b: 2, c: 3}, 'a', 9), 'a');")
            .unwrap(),
        9.into()
    );
    assert_eq!(
        collection_only
            .eval("import map; return length(map.merge({a: 1, b: 2}, {b: 9, c: 3}));")
            .unwrap(),
        3.into()
    );
    assert_eq!(
        collection_only
            .eval("import string; return [length(string.split('a,b,c', ',')), length(string.char_list('a🦀界')), length(string.line_list(\"a\\nb\\nc\\n\"))];")
            .unwrap(),
        Value::list([3.into(), 3.into(), 3.into()])
    );
    for over in [
        "import list; list.from(0..1000000000);",
        "import list; list.from('abcd');",
        "import list; list.push([1, 2, 3], 4);",
        "import list; list.flatten([[1, 2], [3, 4]]);",
        "import list; list.flat_map([1, 2], (x) => [x, x]);",
        "import map; map.from([['a', 1], ['b', 2], ['c', 3], ['d', 4]]);",
        "import map; map.set({a: 1, b: 2, c: 3}, 'd', 4);",
        "import map; map.merge({a: 1, b: 2}, {c: 3, d: 4});",
        "import string; string.split('a,b,c,d', ',');",
        "import string; string.split('abcd', '');",
        "import string; string.char_list('abcd');",
        "import string; string.line_list(\"a\\nb\\nc\\nd\");",
    ] {
        let error = collection_only.eval(over).expect_err(over);
        assert_eq!(error.kind, ErrorKind::Limit, "{over}: {error}");
        assert!(
            error.message.contains("collection length"),
            "{over}: unexpected limit message '{}'",
            error.message
        );
    }

    // String byte limits on standard string module (12 bytes allows every string.* member lookup).
    let string_twelve = Engine::with_limit(Limit {
        max_string_byte: 12,
        ..Limit::default()
    });
    assert_eq!(
        string_twelve
            .eval(
                "import string; return [string.repeat('ab', 6), string.pad_start('ab', 12, '0'), string.replace('aaa', 'a', '1234')];"
            )
            .unwrap(),
        Value::list([
            "abababababab".into(),
            "0000000000ab".into(),
            "123412341234".into(),
        ])
    );
    for over in [
        "import string; string.repeat('ab', 7);",
        "import string; string.repeat('a', 1000000000);",
        "import string; string.replace('aaaa', 'a', 'bbbb');",
        "import string; string.replace('a1234567890', 'a', 'bbb');",
        "import string; string.pad_start('a', 13, '0');",
        "import string; string.pad_start('a', 1000000000, '0');",
        "import string; string.pad_end('a', 4, '🦀');",
        "import string; string.upper('\\u{0390}\\u{0390}\\u{0390}');",
        "import string; string.lower('\\u{0130}\\u{0130}\\u{0130}\\u{0130}\\u{0130}');",
    ] {
        let error = string_twelve.eval(over).expect_err(over);
        assert_eq!(error.kind, ErrorKind::Limit, "{over}: {error}");
        assert!(
            error.message.contains("string byte"),
            "{over}: unexpected limit message '{}'",
            error.message
        );
    }
}

#[test]
fn report_limit_on_impossible_capacity() {
    let mut engine = Engine::with_limit(Limit {
        max_step: u64::MAX,
        max_collection_len: usize::MAX,
        max_string_byte: usize::MAX,
        ..Limit::default()
    });
    // Each element requires at least two bytes. The requested buffer cannot fit in isize.
    engine.set_global("n", isize::MAX as i64);
    for source in [
        "import list; return list.from(0..n);",
        "import string; return string.repeat('ab', n);",
        "import string; return string.pad_end('', n, 'é');",
    ] {
        let error = engine.eval(source).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Limit, "{source}");
        assert!(!error.message.contains("step"), "{error}");
    }
}
