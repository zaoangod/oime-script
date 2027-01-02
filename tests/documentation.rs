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

macro_rules! source {
    ($path:literal) => {
        ($path, include_str!(concat!("../docs/", $path)))
    };
}

const SYNTAX: &[(&str, &str)] = &[source!("syntax.md")];
const STANDARD: &[(&str, &str)] = &[
    source!("standard/README.md"),
    source!("standard/list.md"),
    source!("standard/map.md"),
    source!("standard/string.md"),
    source!("standard/math.md"),
];

#[test]
fn verify_syntax_and_library_example_output() {
    for &(path, markdown) in SYNTAX.iter().chain(STANDARD) {
        check_example(path, markdown);
    }
}

// 单独核对成品中的代码，避免 rustdoc 转义或模板替换改变可复制的脚本和 EBNF。
#[test]
fn offline_page_preserves_markdown_code() {
    for (html, source_list) in [
        (include_str!("../docs/syntax.html"), SYNTAX),
        (include_str!("../docs/standard/index.html"), STANDARD),
    ] {
        let mut block = html.split("<pre><code class=\"lang-").skip(1);
        for &(path, source) in source_list {
            for fence in source.split("```").skip(1).step_by(2) {
                let (language, code) = fence.split_once('\n').unwrap();
                let target_class = match language.trim() {
                    "text" => "oime",
                    "ebnf" => "ebnf",
                    _ => panic!("{path}: unknown code block {language}"),
                };
                let (class, body) = block
                    .next()
                    .expect("missing code block")
                    .split_once("\">")
                    .unwrap();
                assert_eq!(class, target_class, "{path}");
                let text = body
                    .split_once("</code></pre>")
                    .unwrap()
                    .0
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&#39;", "'")
                    .replace("&amp;", "&");
                assert_eq!(
                    text.replace("\r\n", "\n"),
                    code.replace("\r\n", "\n").strip_suffix('\n').unwrap(),
                    "{path}"
                );
            }
        }
        assert!(block.next().is_none(), "unexpected code block");
    }
}
