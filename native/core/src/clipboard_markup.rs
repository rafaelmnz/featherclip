use scraper::{Html, Node, Selector};
use std::sync::LazyLock;

static BODY_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("body").expect("valid static selector"));

pub fn is_html_source(text: &str) -> bool {
    let text = text.trim_start();
    let Some(start) = text.strip_prefix('<') else {
        return false;
    };
    let start = start.strip_prefix('/').unwrap_or(start);
    let Some(end) = start.find(|c: char| c.is_ascii_whitespace() || matches!(c, '>' | '/')) else {
        return false;
    };
    if !start[end..].contains('>') {
        return false;
    }
    let tag = &start[..end];
    if tag.eq_ignore_ascii_case("!doctype") {
        return start[end..]
            .trim_start()
            .get(..4)
            .is_some_and(|name| name.eq_ignore_ascii_case("html"));
    }
    if text.starts_with("<!--") {
        return text.contains("-->");
    }
    // Recognize HTML elements without treating generic types such as <String> as markup.
    const ELEMENTS: &str = "a abbr address area article aside audio b base bdi bdo blockquote body br button canvas caption cite code col colgroup data datalist dd del details dfn dialog div dl dt em embed fieldset figcaption figure footer form h1 h2 h3 h4 h5 h6 head header hgroup hr html i iframe img input ins kbd label legend li link main map mark menu meta meter nav noscript object ol optgroup option output p picture pre progress q rp rt ruby s samp script search section select slot small source span strong style sub summary sup svg table tbody td template textarea tfoot th thead time title tr track u ul var video wbr";
    ELEMENTS
        .split_ascii_whitespace()
        .any(|name| tag.eq_ignore_ascii_case(name))
}

pub fn visible_text(markup: &str) -> Option<String> {
    let document = Html::parse_document(markup);
    let body = document.select(&BODY_SELECTOR).next()?;
    let mut text = String::new();
    // Depth-first, in document order, carrying whether a script/style/template is
    // above: no walk up the ancestors of every text node (quadratic when deeply nested).
    let mut stack = vec![(*body, false)];
    while let Some((node, hidden)) = stack.pop() {
        let mut hidden_below = hidden;
        match node.value() {
            Node::Element(element) => {
                let name = element.name();
                if matches!(name, "script" | "style" | "template") {
                    hidden_below = true;
                } else if matches!(name, "br" | "p" | "div" | "li" | "pre" | "tr" | "blockquote")
                    && !text.is_empty()
                    && !text.ends_with('\n')
                {
                    text.push('\n');
                }
            }
            Node::Text(value) if !hidden => text.push_str(value),
            _ => {}
        }
        let children: Vec<_> = node.children().collect();
        stack.extend(children.into_iter().rev().map(|child| (child, hidden_below)));
    }
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_text_skips_scripts_styles_and_templates_at_any_depth() {
        let html = "<html><head><style>h1{}</style></head><body><div>One<script>var x = 1;</script></div>\
                    <p>Two <b>bold</b></p><template><p>never</p></template><ul><li>Three</li></ul></body></html>";
        assert_eq!(visible_text(html).as_deref(), Some("One\nTwo bold\nThree"));
        let deep = format!("<body>{}deep{}</body>", "<span>".repeat(5000), "</span>".repeat(5000));
        assert_eq!(visible_text(&deep).as_deref(), Some("deep"));
        assert_eq!(visible_text("<body><script>only</script></body>"), None);
    }
}
