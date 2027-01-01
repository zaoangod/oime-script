use oime_script::{Engine, Value};

// 脚本允许 Int 和 Float 按数值相等，示例还需要保证嵌套的返回类型一致。
fn check_value_type(actual: &Value, reference: &Value, at: &str) {
    assert_eq!(actual.type_name(), reference.type_name(), "{at}");
    if let Some(item_list) = reference.as_list() {
        for (value, item) in actual.as_list().unwrap().iter().zip(item_list) {
            check_value_type(value, item, at);
        }
    }
    if let Some(item_map) = reference.as_map() {
        for (key, item) in item_map {
            check_value_type(&actual.as_map().unwrap()[key], item, at);
        }
    }
}

fn check_example(path: &str, markdown: &str) {
    let engine = Engine::new();
    let mut line_iter = markdown.lines().enumerate();
    let mut example_count = 0;
    while let Some((line, fence)) = line_iter.next() {
        if fence != "```text" {
            continue;
        }
        let at = format!("{path}:{}", line + 1);
        let mut code = String::new();
        loop {
            let (_, line) = line_iter
                .next()
                .unwrap_or_else(|| panic!("{at} unclosed code block"));
            if line == "```" {
                break;
            }
            code.push_str(line);
            code.push('\n');
        }
        let eval = |source: &str| {
            engine
                .eval(source)
                .unwrap_or_else(|error| panic!("{at} {error}"))
        };
        let actual = eval(&code);
        if let Some((_, result)) = code.rsplit_once("# => ") {
            let reference = eval(&format!("return {};", result.trim()));
            assert_eq!(actual, reference, "{at}");
            check_value_type(&actual, &reference, &at);
        } else {
            panic!("{at} missing # => result");
        }
        example_count += 1;
    }
    assert!(example_count > 0, "{path} has no executable examples");
}

#[test]
fn verify_syntax_and_library_example_output() {
    macro_rules! check {
        ($path:literal) => {
            check_example($path, include_str!(concat!("../docs/", $path)));
        };
    }
    check!("syntax.md");
    check!("standard/README.md");
    check!("standard/list.md");
    check!("standard/map.md");
    check!("standard/math.md");
    check!("standard/string.md");
}
