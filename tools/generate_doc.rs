//! 从仓库根目录运行 `sh tools/doc.sh [--check]`。只用 rustdoc 解析 Markdown，
//! 在生成阶段套用离线布局，浏览器通过 file:// 打开时无需再读取模板或 Markdown。
#![forbid(unsafe_code)]

use std::{collections::HashSet, env, error::Error, fs, path::Path, process::Command};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const SYNTAX: &str = "docs/syntax.html";
const STANDARD: &str = "docs/standard/index.html";
const MODULE_LIST: [&str; 4] = ["list", "map", "string", "math"];

fn read(path: &str) -> Result<String> {
    Ok(fs::read_to_string(path)
        .map_err(|error| format!("{path}: {error}"))?
        .replace("\r\n", "\n"))
}

// 合并标准库时将模块标题降一级。代码围栏中的标题、注释和链接示例始终原样传递。
fn markdown(path: &str, module: bool) -> Result<String> {
    let mut output = String::new();
    let mut skip = false;
    let mut fence = false;
    for line in read(path)?.lines() {
        if line.starts_with("```") {
            fence = !fence;
        }
        if !fence {
            match line {
                "<!-- markdown-only -->" if !skip => {
                    skip = true;
                    continue;
                }
                "<!-- /markdown-only -->" if skip => {
                    skip = false;
                    continue;
                }
                "<!-- markdown-only -->" | "<!-- /markdown-only -->" => {
                    return Err(format!("{path}: Markdown 专用区段标记不匹配").into());
                }
                "---" => continue,
                _ => {}
            }
        }
        if skip {
            continue;
        }
        if !fence && module && (line.starts_with("# ") || line.starts_with("## ")) {
            output.push('#');
        }
        output.push_str(line);
        output.push('\n');
    }
    if skip || fence {
        return Err(format!("{path}: Markdown 专用区段或代码块未闭合").into());
    }
    output.push('\n');
    Ok(output)
}

// rustdoc 的页面框架不进入成品。固定的入口和结构检查可以及时发现工具链输出变化。
fn render(folder: &Path, name: &str, source: &str) -> Result<String> {
    let input = folder.join(format!("{name}.md"));
    fs::write(&input, source)?;
    let status = Command::new("rustdoc")
        .arg("--markdown-no-toc")
        .arg("-o")
        .arg(folder)
        .arg(&input)
        .status()?;
    if !status.success() {
        return Err(format!("rustdoc 生成 {name} 失败").into());
    }
    let page = fs::read_to_string(input.with_extension("html"))?;
    let body = page
        .split_once("<h1 class=\"title\">")
        .and_then(|(_, body)| body.split_once("</body>"))
        .ok_or("无法识别 rustdoc 页面结构")?
        .0;
    let result = body
        .replace("<div class=\"table\">", "<div class=\"table-wrap\">")
        .replace(
            "<div class=\"example-wrap\"><pre class=\"language-text\"><code>",
            "<div class=\"code-block\"><pre><code class=\"lang-oime\">",
        )
        .replace(
            "<div class=\"example-wrap\"><pre class=\"language-ebnf\"><code>",
            "<div class=\"code-block\"><pre><code class=\"lang-ebnf\">",
        )
        .replace("<hr />", "");
    if result.matches("class=\"code-block\"").count()
        != source
            .lines()
            .filter(|line| line.starts_with("```"))
            .count()
            / 2
        || result.matches("class=\"table-wrap\"").count() != result.matches("<table>").count()
    {
        return Err(format!("{name}: 无法识别代码块或表格").into());
    }
    Ok(result)
}

fn split<'a>(text: &'a str, marker: &str) -> Result<(&'a str, &'a str)> {
    text.split_once(marker)
        .ok_or_else(|| format!("文档中缺少 {marker}").into())
}

// rustdoc 的标题带有指向自动生成 ID 的 § 链接，离线页使用原有的稳定锚点。
fn heading<'a>(part: &'a str, end: &str) -> Result<(&'a str, &'a str)> {
    let (header, content) = split(part, end)?;
    Ok((split(header, "</a>")?.1, content))
}

fn label(title: &str) -> String {
    title.replace("<code>", "").replace("</code>", "")
}

fn callout(html: &str) -> Result<String> {
    let mut part = html.split("<blockquote>");
    let mut output = part.next().unwrap().to_owned();
    for item in part {
        let (quote, tail) = split(item, "</blockquote>")?;
        let (title, body) = split(
            quote
                .trim_start()
                .strip_prefix("<p><strong>")
                .ok_or("引用块需要粗体标题")?,
            "</strong>",
        )?;
        let (flag, content) = split(body, "</p>")?;
        let class = match flag.trim() {
            "" => "callout",
            "<!-- warn -->" => "callout warn",
            _ => return Err(format!("未知提示框标记 {flag}").into()),
        };
        output.push_str(&format!(
            "<div class=\"{class}\"><div class=\"callout-title\">{title}</div>{content}</div>{tail}"
        ));
    }
    Ok(output)
}

// 保留字网格和优先级表沿用原有样式。统计数字来自对应的 Markdown 列表和表格。
fn decorate_syntax(body: &mut String) -> Result<()> {
    let (_, keyword) = split(body, "<!-- keyword -->\n<p>")?;
    let (word_list, _) = split(keyword, "</p>")?;
    let chip = word_list
        .replace("、", "")
        .replace("<code>", "<span class=\"chip\">")
        .replace("</code>", "</span>");
    *body = body.replace(
        &format!("<!-- keyword -->\n<p>{word_list}</p>"),
        &format!("<div class=\"chip-group\">{chip}</div>"),
    );

    let (_, table) = split(body, "<th>优先级</th>")?;
    let (row_list, _) = split(split(table, "<tbody>")?.1, "</tbody>")?;
    let mut output = String::new();
    for row in row_list.trim().split("<tr><td>").skip(1) {
        let (priority, rest) = split(row, "</td>")?;
        let class = if priority.starts_with("1 ") {
            " class=\"highlight-row\""
        } else {
            ""
        };
        output.push_str(&format!(
            "\n<tr{class}><td><span class=\"priority-pill\">{priority}</span></td>{}",
            rest.trim()
        ));
    }
    if output.is_empty() || !output.contains("highlight-row") {
        return Err("无法识别运算符优先级表".into());
    }
    *body = body.replacen(row_list, &(output + "\n"), 1);
    Ok(())
}

#[derive(Default)]
struct Page {
    hero: String,
    toc: String,
    content: String,
    meta: String,
    // rustdoc 已为中文标题编码，直接用它的 href 匹配正文里的 Markdown 链接。
    anchor_list: Vec<(String, String)>,
}

impl Page {
    fn anchor(&mut self, item: &str, id: &str, module: &str) -> Result<()> {
        let (header, _) = split(item, "</a>")?;
        let (href, _) = split(split(header, "href=\"")?.1, "\"")?;
        let source = if module.is_empty() {
            href.to_owned()
        } else {
            format!("standard/{module}.md{href}")
        };
        self.anchor_list.push((source, id.to_owned()));
        Ok(())
    }

    fn section(
        &mut self,
        number: usize,
        id: &str,
        title: &str,
        body: &str,
        standard: bool,
    ) -> Result<()> {
        let mut part = body.split("<h3 id=\"");
        let intro = part.next().unwrap().trim();
        self.content.push_str(&format!(
            r#"<section class="doc-section" id="{id}">
<h2><span class="sec-badge">{number:02}</span> <span>{title}</span></h2>
{intro}
"#
        ));
        self.toc.push_str(&format!(
            r##"<li><a class="toc-link" href="#{id}"><span class="toc-num">{number:02}</span><span>{}</span></a>
"##,
            label(title)
        ));
        let mut sub = String::new();
        for (index, item) in part.enumerate() {
            let (heading, text) = heading(item, "</h3>")?;
            let (name, anchor, display) =
                if let Some((name, suffix)) = heading.split_once("<!-- id:") {
                    let suffix = suffix.strip_suffix(" -->").ok_or("小节锚点缺少结束标记")?;
                    if suffix.is_empty()
                        || !suffix
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                    {
                        return Err(format!("无效的小节锚点 {suffix}").into());
                    }
                    if standard {
                        (
                            name,
                            format!("{id}-{suffix}"),
                            format!("{number}.{} {name}", index + 1),
                        )
                    } else {
                        (name, suffix.to_owned(), name.to_owned())
                    }
                } else if !standard
                    && let Some((prefix, name)) = heading.split_once(' ')
                    && let Some(suffix) = prefix.strip_prefix(&format!("{number}."))
                    && suffix.parse::<usize>().is_ok()
                {
                    (
                        name,
                        format!("sec-{}", prefix.replace('.', "-")),
                        heading.to_owned(),
                    )
                } else if !standard {
                    self.content.push_str(&format!("<h3>{heading}</h3>{text}"));
                    continue;
                } else {
                    return Err(format!("小节缺少编号或锚点 {heading}").into());
                };
            let module = if standard {
                id.trim_start_matches("sec-")
            } else {
                ""
            };
            self.anchor(item, &anchor, module)?;
            self.content
                .push_str(&format!("<h3 id=\"{anchor}\">{display}</h3>{text}"));
            // 语法页只在原有四章展开二级目录，其他小节仍可搜索和跳转。
            if standard || matches!(number, 1 | 2 | 3 | 5) {
                let short = match anchor.as_str() {
                    "sec-3-1" => "优先级总表".into(),
                    "sec-3-2" => "管道运算符 |&gt; 与 $".into(),
                    "sec-3-3" => "数值与逻辑规则".into(),
                    "sec-5-1" => "条件 if / else".into(),
                    _ => label(name),
                };
                sub.push_str(&format!(
                    "<li><a class=\"toc-link\" href=\"#{anchor}\">{short}</a></li>\n"
                ));
            }
        }
        if !sub.is_empty() {
            self.toc
                .push_str(&format!("<ul class=\"toc-sub\">\n{sub}</ul>\n"));
        }
        self.toc.push_str("</li>\n");
        self.content.push_str("</section>\n");
        if standard {
            let module = if number == 1 {
                "全局"
            } else {
                id.trim_start_matches("sec-")
            };
            // 每条 API 签名位于表格首列，排除表头和示例。
            let count = body.matches("<tr><td><code>").count();
            if count == 0 {
                return Err(format!("{id} 缺少函数表").into());
            }
            self.meta
                .push_str(&format!("<a href=\"#{id}\">{module} {count}</a>\n"));
        }
        Ok(())
    }

    fn build(html: &str, standard: bool) -> Result<Self> {
        let mut page = Self::default();
        let (title, body) = split(html, "</h1>")?;
        let mut body = callout(body)?;
        if !standard {
            decorate_syntax(&mut body)?;
        }
        // 四级标题不参与目录和搜索分组。
        let mut part = body.split("<h4 id=\"");
        let mut content = part.next().unwrap().to_owned();
        for item in part {
            content.push_str("<h4>");
            content.push_str(split(item, "</a>")?.1);
        }
        let mut section = content.split("<h2 id=\"");
        let intro = section.next().unwrap().trim().replace(
            "<code># =&gt;</code>",
            "<code class=\"nowrap\"># =&gt;</code>",
        );
        let title = title.replace("全局函数", "<span class=\"nowrap\">全局函数</span>");
        page.hero = format!("<h1>{title}</h1>\n{intro}\n");
        for (index, item) in section.enumerate() {
            let (title, body) = heading(item, "</h2>")?;
            let number = index + 1;
            if standard {
                let module = if index == 0 {
                    "global"
                } else {
                    *MODULE_LIST.get(index - 1).ok_or("标准库章节过多")?
                };
                page.section(number, &format!("sec-{module}"), title, body, true)?;
            } else {
                let title = title
                    .strip_prefix(&format!("{number}. "))
                    .ok_or_else(|| format!("语法章节编号不连续 {title}"))?;
                let id = format!("sec-{number}");
                page.anchor(item, &id, "")?;
                page.section(number, &id, title, body, false)?;
            }
        }
        if standard {
            if page.meta.lines().count() != MODULE_LIST.len() + 1 {
                return Err("标准库章节不完整".into());
            }
            page.hero.push_str(&format!(
                "<nav aria-label=\"模块速览\" class=\"meta-strip\">\n{}</nav>",
                page.meta
            ));
        } else {
            let (_, type_section) = split(&page.content, "id=\"sec-2\"")?;
            let type_count = split(type_section, "</tbody>")?
                .0
                .matches("<tr><td>")
                .count();
            let keyword_count = page.content.matches("class=\"chip\"").count();
            let priority_count = page.content.matches("class=\"priority-pill\"").count();
            page.hero.push_str(&format!(
                "<div class=\"meta-strip\"><span>.ime 源文件</span>\
                 <span>{type_count} 种值类型</span><span>{keyword_count} 个保留字</span>\
                 <span>{priority_count} 级优先级</span></div>"
            ));
        }
        Ok(page)
    }

    fn layout(self, standard: bool, version: &str) -> Result<String> {
        let mut html = read("docs/template/layout.html")?;
        for (name, value) in [
            ("page", if standard { "standard" } else { "syntax" }),
            (
                "title",
                if standard {
                    "标准库文档"
                } else {
                    "语法参考文档"
                },
            ),
            ("version", version),
            ("syntax_active", if standard { "" } else { " active" }),
            ("standard_active", if standard { " active" } else { "" }),
            (
                "syntax_link",
                if standard { "../syntax.html" } else { "#top" },
            ),
            (
                "standard_link",
                if standard {
                    "#top"
                } else {
                    "standard/index.html"
                },
            ),
            ("search", if standard { "函数" } else { "语法" }),
            ("style", read("docs/template/style.css")?.trim_end()),
            ("script", read("docs/template/script.js")?.trim_end()),
            ("toc", self.toc.trim_end()),
            ("hero", &self.hero),
            ("content", self.content.trim_end()),
        ] {
            let marker = format!("{{{{{name}}}}}");
            if !html.contains(&marker) {
                return Err(format!("模板缺少 {marker}").into());
            }
            html = html.replace(&marker, value);
        }
        Ok(html)
    }
}

// 两份成品必须独立加载，文档链接只能指向本页或另一份成品。
fn validate(page: &str, other: &str, cross_link: &str) -> Result<()> {
    let mut id_set = HashSet::new();
    let markup = split(page, "<script>")?.0;
    for id in markup.split(" id=\"").skip(1) {
        let id = split(id, "\"")?.0;
        if !id_set.insert(id) {
            return Err(format!("重复的锚点 {id}").into());
        }
    }
    for link in markup.split("<a ").skip(1) {
        let tag = split(link, ">")?.0;
        let href = split(split(tag, "href=\"")?.1, "\"")?.0;
        let (file, id) = href.split_once('#').unwrap_or((href, "top"));
        let valid = if file.is_empty() {
            id_set.contains(id)
        } else {
            file == cross_link && other.contains(&format!(" id=\"{id}\""))
        };
        if !valid {
            return Err(format!("无效的离线链接 {href}").into());
        }
    }
    if markup.contains("class=\"doc-anchor\"")
        || markup.contains("class=\"example-wrap\"")
        || page.contains("<script src=")
        || page.contains("<link ")
    {
        return Err("离线页包含未转换的 rustdoc 标记或外部资源".into());
    }
    Ok(())
}

fn generate(folder: &Path) -> Result<[String; 2]> {
    let manifest = read("Cargo.toml")?;
    let version = manifest
        .lines()
        .find_map(|line| {
            line.strip_prefix("version = \"")
                .and_then(|v| v.strip_suffix('"'))
        })
        .ok_or("Cargo.toml 中缺少版本号")?;
    let syntax = markdown("docs/syntax.md", false)?;
    let mut standard = markdown("docs/standard/README.md", false)?;
    for name in MODULE_LIST {
        standard.push_str(&markdown(&format!("docs/standard/{name}.md"), true)?);
    }
    let mut syntax = Page::build(&render(folder, "syntax", &syntax)?, false)?;
    let mut standard = Page::build(&render(folder, "standard", &standard)?, true)?;
    // 只改 rustdoc 生成的链接属性，示例和行内代码中的路径保留原文。
    for (href, id) in &syntax.anchor_list {
        syntax.content = syntax
            .content
            .replace(&format!("href=\"{href}\""), &format!("href=\"#{id}\""));
        standard.content = standard.content.replace(
            &format!("href=\"../syntax.md{href}\""),
            &format!("href=\"../syntax.html#{id}\""),
        );
    }
    syntax.content = syntax.content.replace(
        "href=\"standard/README.md\"",
        "href=\"standard/index.html\"",
    );
    for (href, id) in &standard.anchor_list {
        syntax.content = syntax.content.replace(
            &format!("href=\"{href}\""),
            &format!("href=\"standard/index.html#{id}\""),
        );
    }
    let syntax = syntax.layout(false, version)?;
    let standard = standard.layout(true, version)?;
    validate(&syntax, &standard, "standard/index.html")?;
    validate(&standard, &syntax, "../syntax.html")?;
    Ok([syntax, standard])
}

fn main() -> Result<()> {
    let check = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [arg] if arg == "--check" => true,
        _ => return Err("用法：sh tools/doc.sh [--check]".into()),
    };
    let folder = Path::new("target").join(format!("doc-{}", std::process::id()));
    fs::create_dir_all("target")?;
    fs::create_dir(&folder)?;
    let result = generate(&folder);
    fs::remove_dir_all(&folder)?;
    let mut stale = false;
    for (path, html) in [SYNTAX, STANDARD].into_iter().zip(result?) {
        if read(path).is_ok_and(|current| current == html) {
            continue;
        }
        if check {
            eprintln!("需要重新生成 {path}");
            stale = true;
        } else {
            fs::write(path, html)?;
            println!("已生成 {path}");
        }
    }
    if stale {
        return Err("请运行 sh tools/doc.sh 并提交生成结果".into());
    }
    Ok(())
}
