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
            let (_, line) = line_iter.next().unwrap_or_else(|| panic!("{at} unclosed code block"));
            if line == "```" {
                break;
            }
            code.push_str(line);
            code.push('\n');
        }
        let eval = |source: &str| engine.eval(source).unwrap_or_else(|error| panic!("{at} {error}"));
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
const ARCHITECTURE: &[(&str, &str)] = &[source!("architecture.md")];
const STANDARD: &[(&str, &str)] = &[
    source!("standard/README.md"),
    source!("standard/list.md"),
    source!("standard/map.md"),
    source!("standard/string.md"),
    source!("standard/math.md"),
];

#[test]
fn verify_script_example_output() {
    for &(path, markdown) in SYNTAX.iter().chain(STANDARD).chain(ARCHITECTURE) {
        check_example(path, markdown);
    }
}

const SYNTAX_HTML: &str = include_str!("../docs/syntax.html");
const STANDARD_HTML: &str = include_str!("../docs/standard/index.html");
const EMBEDDING_HTML: &str = include_str!("../docs/embedding.html");
const ARCHITECTURE_HTML: &str = include_str!("../docs/architecture.html");

#[test]
fn offline_navigation_connects_each_page() {
    let page_list = [
        ("syntax.html", SYNTAX_HTML),
        ("standard/index.html", STANDARD_HTML),
        ("embedding.html", EMBEDDING_HTML),
        ("architecture.html", ARCHITECTURE_HTML),
    ];
    for (path, html) in page_list {
        for class in ["top-nav", "mobile-doc-switch"] {
            let marker = format!("class=\"{class}\">");
            let nav = html.split_once(&marker).unwrap().1.split_once("</nav>").unwrap().0;
            assert_eq!(nav.matches("aria-current=\"page\"").count(), 1, "{path}");
            let mut link = nav.split("<a ").skip(1);
            for (target, _) in page_list {
                let item = link.next().unwrap().split_once("</a>").unwrap().0;
                assert_eq!(
                    item.contains("aria-current=\"page\""),
                    path == target,
                    "{path} {target}"
                );
                let href = if path == target {
                    "#top".to_owned()
                } else if path == "standard/index.html" {
                    format!("../{target}")
                } else {
                    target.to_owned()
                };
                assert!(item.contains(&format!("href=\"{href}\"")), "{path} {item}");
            }
            assert!(link.next().is_none());
        }
    }
    assert!(EMBEDDING_HTML.contains("href=\"syntax.html#sec-9\""));
}

// 单独核对成品中的代码，避免 rustdoc 转义或高亮标记改变可复制的内容。
#[test]
fn offline_page_preserves_markdown_code() {
    for (html, source_list) in [
        (SYNTAX_HTML, SYNTAX),
        (STANDARD_HTML, STANDARD),
        (EMBEDDING_HTML, &[source!("embedding.md")][..]),
        (ARCHITECTURE_HTML, ARCHITECTURE),
    ] {
        let mut block = html.split("<pre><code class=\"lang-").skip(1);
        for &(path, source) in source_list {
            for fence in source.split("```").skip(1).step_by(2) {
                let (language, code) = fence.split_once('\n').unwrap();
                let target_class = match language.trim() {
                    "text" => "oime",
                    "ebnf" => "ebnf",
                    "rust" => "rust",
                    _ => panic!("{path}: unknown code block {language}"),
                };
                let (class, body) = block.next().expect("missing code block").split_once("\">").unwrap();
                assert_eq!(class, target_class, "{path}");
                let text = body
                    .split_once("</code></pre>")
                    .unwrap()
                    .0
                    .split("<span ")
                    .map(|part| part.split_once('>').map_or(part, |(_, text)| text))
                    .collect::<String>()
                    .replace("</span>", "")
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
