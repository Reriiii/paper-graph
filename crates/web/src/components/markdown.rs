//! Safe Markdown rendering with `[S#]` citation chips.

use std::collections::BTreeMap;

use leptos::prelude::*;
use pulldown_cmark::{
    Alignment, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd, TextMergeStream,
};

/// Renders untrusted Markdown as HTML with buttons for citation markers.
/// Citation IDs are syntactic here and must be validated against retrieved sources upstream.
pub fn render_markdown(text: &str) -> String {
    render_with_markers(text, |_| Some(""))
}

fn render_with_markers<'a>(text: &str, label: impl Fn(&str) -> Option<&'a str>) -> String {
    let parser = Parser::new_ext(text, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH);
    let mut events = TextMergeStream::new(parser);
    let mut html = String::new();
    let mut in_code_block = false;
    let mut in_link = false;
    let mut in_table_head = false;
    let mut alignments = Vec::new();
    let mut column = 0;

    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::Image { .. }) => write_plain_label(&mut html, &mut events),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            }) => {
                let url = dest_url.trim_matches(|ch: char| ch.is_whitespace() || ch.is_control());
                let email_autolink = link_type == LinkType::Email;
                if email_autolink || allowed_link(url) {
                    write_link_start(&mut html, url, &title, email_autolink);
                    in_link = true;
                } else {
                    write_plain_label(&mut html, &mut events);
                }
            }
            Event::End(TagEnd::Link) => {
                html.push_str("</a>");
                in_link = false;
            }
            Event::Start(Tag::CodeBlock(_)) => {
                html.push_str("<pre><code>");
                in_code_block = true;
            }
            Event::End(TagEnd::CodeBlock) => {
                html.push_str("</code></pre>\n");
                in_code_block = false;
            }
            Event::Start(Tag::List(Some(first))) if first != 1 => {
                html.push_str("<ol start=\"");
                html.push_str(&first.to_string());
                html.push_str("\">");
            }
            Event::Start(Tag::Table(table_alignments)) => {
                alignments = table_alignments;
                html.push_str("<table>");
            }
            Event::Start(Tag::TableHead) => {
                html.push_str("<thead><tr>");
                column = 0;
                in_table_head = true;
            }
            Event::End(TagEnd::TableHead) => {
                html.push_str("</tr></thead><tbody>");
                in_table_head = false;
            }
            Event::Start(Tag::TableRow) => {
                html.push_str("<tr>");
                column = 0;
            }
            Event::Start(Tag::TableCell) => {
                html.push_str(if in_table_head { "<th" } else { "<td" });
                match alignments.get(column) {
                    Some(Alignment::Left) => html.push_str(" style=\"text-align: left\""),
                    Some(Alignment::Center) => html.push_str(" style=\"text-align: center\""),
                    Some(Alignment::Right) => html.push_str(" style=\"text-align: right\""),
                    _ => {}
                }
                html.push('>');
                column += 1;
            }
            Event::End(TagEnd::TableCell) => {
                html.push_str(if in_table_head { "</th>" } else { "</td>" });
            }
            Event::End(TagEnd::Table) => html.push_str("</tbody></table>\n"),
            Event::Start(tag) => write_tag(&mut html, tag.to_end(), false),
            Event::End(tag) => write_tag(&mut html, tag, true),
            // A chip is a button, so keep markers literal inside existing links.
            Event::Text(text) if !in_code_block && !in_link => {
                write_citations(&mut html, &text, &label);
            }
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                write_escaped(&mut html, &text);
            }
            Event::Code(text) => {
                html.push_str("<code>");
                write_escaped(&mut html, &text);
                html.push_str("</code>");
            }
            Event::SoftBreak => html.push('\n'),
            Event::HardBreak => html.push_str("<br />\n"),
            Event::Rule => html.push_str("<hr />\n"),
            _ => {}
        }
    }
    html
}

/// Only validated markers can become buttons after Markdown entity decoding.
#[component]
pub fn Markdown(
    text: String,
    #[prop(optional)] marker_labels: BTreeMap<String, String>,
) -> impl IntoView {
    let html = render_with_markers(&text, |id| marker_labels.get(id).map(String::as_str));
    view! { <div class="markdown" inner_html=html></div> }
}

fn write_tag(html: &mut String, tag: TagEnd, closing: bool) {
    let name = match tag {
        TagEnd::Paragraph => "p",
        TagEnd::Heading(HeadingLevel::H1) => "h1",
        TagEnd::Heading(HeadingLevel::H2) => "h2",
        TagEnd::Heading(HeadingLevel::H3) => "h3",
        TagEnd::Heading(HeadingLevel::H4) => "h4",
        TagEnd::Heading(HeadingLevel::H5) => "h5",
        TagEnd::Heading(HeadingLevel::H6) => "h6",
        TagEnd::BlockQuote(_) => "blockquote",
        TagEnd::List(true) => "ol",
        TagEnd::List(false) => "ul",
        TagEnd::Item => "li",
        TagEnd::TableRow => "tr",
        TagEnd::Emphasis => "em",
        TagEnd::Strong => "strong",
        TagEnd::Strikethrough => "del",
        _ => return,
    };
    html.push_str(if closing { "</" } else { "<" });
    html.push_str(name);
    html.push('>');
}

fn allowed_link(url: &str) -> bool {
    url.split_once(':').is_some_and(|(scheme, _)| {
        ["http", "https", "mailto"]
            .iter()
            .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
    })
}

fn write_link_start(html: &mut String, url: &str, title: &str, email_autolink: bool) {
    html.push_str("<a href=\"");
    if email_autolink {
        html.push_str("mailto:");
    }
    write_escaped(html, url);
    html.push('"');
    if !title.is_empty() {
        html.push_str(" title=\"");
        write_escaped(html, title);
        html.push('"');
    }
    html.push_str(" rel=\"noopener noreferrer nofollow\" target=\"_blank\">");
}

fn write_plain_label<'a>(html: &mut String, events: &mut impl Iterator<Item = Event<'a>>) {
    let mut depth = 0;
    for event in events {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) if depth == 0 => break,
            Event::End(_) => depth -= 1,
            Event::Text(text) | Event::Code(text) | Event::Html(text) | Event::InlineHtml(text) => {
                write_escaped(html, &text);
            }
            Event::SoftBreak | Event::HardBreak => html.push(' '),
            _ => {}
        }
    }
}

fn write_citations<'a>(html: &mut String, text: &str, label: &impl Fn(&str) -> Option<&'a str>) {
    let mut chunks = text.split('[');
    if let Some(prefix) = chunks.next() {
        write_escaped(html, prefix);
    }
    for chunk in chunks {
        if let Some((marker, rest)) = chunk.split_once(']')
            && citation_ids(marker).all(|id| is_source_id(id) && label(id).is_some())
        {
            for (index, id) in citation_ids(marker).enumerate() {
                if index > 0 {
                    html.push(' ');
                }
                html.push_str("<button type=\"button\" class=\"cite-chip\" data-marker=\"");
                html.push_str(id);
                html.push('"');
                if let Some(name) = label(id).filter(|name| !name.is_empty()) {
                    html.push_str(" aria-label=\"");
                    write_escaped(html, name);
                    html.push('"');
                }
                html.push('>');
                html.push_str(id.strip_prefix('S').unwrap_or(id));
                html.push_str("</button>");
            }
            write_escaped(html, rest);
        } else {
            html.push('[');
            write_escaped(html, chunk);
        }
    }
}

fn citation_ids(marker: &str) -> impl Iterator<Item = &str> {
    let mut ids = marker.split(',');
    ids.next().into_iter().chain(ids.map(str::trim_start))
}

fn is_source_id(id: &str) -> bool {
    matches!(
        id.as_bytes(),
        [b'S', b'1'..=b'9'] | [b'S', b'1'..=b'9', b'0'..=b'9']
    )
}

fn write_escaped(html: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            _ => html.push(ch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::render_markdown;

    #[test]
    fn entity_decoding_cannot_create_a_chip_for_an_unretrieved_source() {
        let html = super::render_with_markers("[S1] and &#91;S99&#93;", |id| {
            (id == "S1").then_some("S1 · Notes on \"water & soil\" · p. <3>")
        });
        assert!(html.contains("data-marker=\"S1\""));
        assert!(html.contains(
            "aria-label=\"S1 · Notes on &quot;water &amp; soil&quot; · p. &lt;3&gt;\">1"
        ));
        assert!(!html.contains("data-marker=\"S99\""));
        assert!(html.contains("[S99]"));
        assert!(!super::render_with_markers("[S1]", |_| None).contains("<button"));
    }

    #[test]
    fn escapes_html_blocks_and_inline_tags() {
        let html =
            render_markdown("<script>alert(1)</script>\n\nInline <img src=x onerror=alert(1)>.");

        assert!(
            html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
            "{html}"
        );
        assert!(
            html.contains("&lt;img src=x onerror=alert(1)&gt;"),
            "{html}"
        );
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("<img"), "{html}");
    }

    #[test]
    fn unapproved_link_destinations_render_as_plain_labels() {
        for markdown in [
            "[x](javascript:alert(1))",
            "[x](  JaVaScRiPt:alert(1))",
            "[x](<&#9;JaVaScRiPt:alert(1)>)",
            "[*x*](data:text/html,x)",
            "[`x`](vbscript:x)",
            "[x](/relative)",
            "[x](//example.test)",
        ] {
            assert_eq!(render_markdown(markdown), "<p>x</p>", "{markdown}");
        }
    }

    #[test]
    fn reference_definition_cannot_turn_citation_into_unsafe_link() {
        let html = render_markdown("[S3]\n\n[S3]: javascript:alert(1)");

        assert_eq!(html, "<p>S3</p>");
    }

    #[test]
    fn approved_links_have_safe_attributes_and_escaped_values() {
        let html = render_markdown("[x](<hTtPs://example.test/?q=&quot;&amp;z> 'a &quot;b&quot;')");

        assert_eq!(
            html,
            "<p><a href=\"hTtPs://example.test/?q=&quot;&amp;z\" title=\"a &quot;b&quot;\" rel=\"noopener noreferrer nofollow\" target=\"_blank\">x</a></p>"
        );
        assert!(
            render_markdown("[x](<&#9;http://example.test>)")
                .contains("href=\"http://example.test\"")
        );
        assert!(
            render_markdown("[x](mailto:a@example.test)")
                .contains("href=\"mailto:a@example.test\"")
        );
        assert!(render_markdown("<a@example.test>").contains("href=\"mailto:a@example.test\""));
    }

    #[test]
    fn images_render_only_escaped_alt_text() {
        assert_eq!(render_markdown("![a](http://tracker/p.png)"), "<p>a</p>");
        assert_eq!(
            render_markdown("![*a* ![b](https://tracker/b) `<tag>`](https://tracker/a) end"),
            "<p>a b &lt;tag&gt; end</p>"
        );
    }

    #[test]
    fn renders_one_chip_per_source_id_in_order() {
        assert_eq!(
            render_markdown("[S3]"),
            "<p><button type=\"button\" class=\"cite-chip\" data-marker=\"S3\">3</button></p>"
        );
        let html = render_markdown("See [S1, S4] and [S99].");

        assert_eq!(html.matches("class=\"cite-chip\"").count(), 3);
        assert!(html.contains("data-marker=\"S1\">1</button> <button type=\"button\" class=\"cite-chip\" data-marker=\"S4\">4</button>"), "{html}");
        assert!(html.contains("data-marker=\"S99\">99</button>"), "{html}");
    }

    #[test]
    fn malformed_markers_stay_literal() {
        let markers = "é [S0] [S01] [S100] [S1, S0] [ S3] [S3 ] [S3,] [s3]";

        assert_eq!(render_markdown(markers), format!("<p>{markers}</p>"));
    }

    #[test]
    fn markers_in_code_and_link_labels_stay_literal() {
        let html = render_markdown(
            "`[S3]` [see [S4]](https://example.test)\n\n```\n[S5]\n```\n\n    [S6]",
        );

        assert!(html.contains("<code>[S3]</code>"), "{html}");
        assert!(html.contains("see [S4]</a>"), "{html}");
        assert!(html.contains("<pre><code>[S5]\n</code></pre>"), "{html}");
        assert!(
            html.contains("<pre><code>[S6]</code></pre>")
                || html.contains("<pre><code>[S6]\n</code></pre>"),
            "{html}"
        );
        assert!(!html.contains("cite-chip"), "{html}");
    }

    #[test]
    fn renders_tables_with_strikethrough_and_citations() {
        let html = render_markdown("| Paper | Source |\n| :--- | ---: |\n| ~~Draft~~ | [S1] |");

        assert!(
            html.contains("<table><thead><tr><th style=\"text-align: left\">Paper</th>"),
            "{html}"
        );
        assert!(
            html.contains(
                "</tr></thead><tbody><tr><td style=\"text-align: left\"><del>Draft</del></td>"
            ),
            "{html}"
        );
        assert!(
            html.contains("data-marker=\"S1\">1</button></td></tr></tbody></table>"),
            "{html}"
        );
    }
}
