//! Markdown helpers shared by the project and feature readers.

use pulldown_cmark::{Event, Options, Parser, Tag, html};
use std::ops::Range;

const OPTIONS: Options = Options::ENABLE_TABLES.union(Options::ENABLE_STRIKETHROUGH);

/// Maps byte offsets in a text to 1-based line numbers.
pub struct LineIndex(Vec<usize>);

impl LineIndex {
    pub fn new(text: &str) -> Self {
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        Self(starts)
    }

    /// The 1-based line containing byte offset `byte`.
    pub fn line_of(&self, byte: usize) -> usize {
        self.0.partition_point(|&start| start <= byte)
    }
}

/// Renders Markdown (with tables and strikethrough) to HTML.
pub fn render_html(markdown: &str) -> String {
    let mut out = String::new();
    html::push_html(&mut out, Parser::new_ext(markdown, OPTIONS));
    out
}

/// Renders a single-paragraph Markdown snippet without its wrapping `<p>`.
/// Multi-block input is returned as rendered.
pub fn render_inline_html(markdown: &str) -> String {
    let html = render_html(markdown);
    match html
        .strip_prefix("<p>")
        .and_then(|h| h.strip_suffix("</p>\n"))
    {
        Some(inner) if !inner.contains("<p>") => inner.to_owned(),
        _ => html,
    }
}

/// A top-level block of a Markdown text, with its byte range in that text.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// `text` is the heading's text and inline code, without markup, trimmed.
    Heading {
        level: u8,
        text: String,
        range: Range<usize>,
    },
    /// `text` is the paragraph's source, trimmed.
    Paragraph { text: String, range: Range<usize> },
    /// `items` are the list's own items, in order.
    List {
        items: Vec<Item>,
        range: Range<usize>,
    },
    /// Any other block: code, quote, table, HTML, rule.
    Other { range: Range<usize> },
}

/// One item of a top-level list.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// The whole item, starting at its marker.
    pub range: Range<usize>,
    /// The item's first paragraph, without the marker; `None` when the item
    /// does not start with one.
    pub lead: Option<Range<usize>>,
    /// The item holds blocks after its first paragraph: a nested list, a
    /// second paragraph, code and the like.
    pub more: bool,
}

/// What an event directly inside a list item is.
enum Part {
    Inline,
    Paragraph,
    Block,
}

impl Item {
    /// Adds an event at the item's own level. `lead_done` is set once the
    /// first paragraph has ended.
    fn add(&mut self, part: Part, range: Range<usize>, lead_done: &mut bool) {
        match part {
            Part::Inline if !*lead_done => match &mut self.lead {
                Some(lead) => lead.end = range.end,
                None => self.lead = Some(range),
            },
            Part::Paragraph if self.lead.is_none() && !*lead_done => {
                self.lead = Some(range);
                *lead_done = true;
            }
            _ => {
                self.more = true;
                *lead_done = true;
            }
        }
    }
}

/// What `event` is when it sits directly inside a list item; `None` for an end.
fn item_part(event: &Event) -> Option<Part> {
    Some(match event {
        Event::Start(Tag::Paragraph) => Part::Paragraph,
        Event::Start(
            Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::Superscript
            | Tag::Subscript
            | Tag::Link { .. }
            | Tag::Image { .. },
        ) => Part::Inline,
        Event::Start(_) | Event::Rule | Event::Html(_) | Event::DisplayMath(_) => Part::Block,
        Event::End(_) => return None,
        _ => Part::Inline,
    })
}

/// Splits Markdown into its top-level blocks, in document order.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut current: Option<Block> = None;
    let mut lead_done = false;
    for (event, range) in Parser::new_ext(text, OPTIONS).into_offset_iter() {
        if depth == 2
            && let Some(Block::List { items, .. }) = current.as_mut()
            && let Some(item) = items.last_mut()
            && let Some(part) = item_part(&event)
        {
            item.add(part, range.clone(), &mut lead_done);
        }
        match event {
            Event::Start(tag) => {
                match (depth, tag, current.as_mut()) {
                    (0, Tag::Heading { level, .. }, _) => {
                        current = Some(Block::Heading {
                            level: level as u8,
                            text: String::new(),
                            range,
                        })
                    }
                    (0, Tag::Paragraph, _) => {
                        current = Some(Block::Paragraph {
                            text: text[range.clone()].trim().to_owned(),
                            range,
                        })
                    }
                    (0, Tag::List(_), _) => {
                        current = Some(Block::List {
                            items: Vec::new(),
                            range,
                        })
                    }
                    (0, _, _) => current = Some(Block::Other { range }),
                    (1, Tag::Item, Some(Block::List { items, .. })) => {
                        lead_done = false;
                        items.push(Item {
                            range,
                            lead: None,
                            more: false,
                        });
                    }
                    _ => {}
                }
                depth += 1;
            }
            Event::End(_) => {
                depth -= 1;
                if depth == 0 {
                    out.extend(current.take());
                }
            }
            Event::Text(s) | Event::Code(s) => {
                if let Some(Block::Heading { text, .. }) = current.as_mut() {
                    text.push_str(&s);
                }
            }
            _ if depth == 0 => out.push(Block::Other { range }),
            _ => {}
        }
    }
    for block in &mut out {
        if let Block::Heading { text, .. } = block {
            *text = text.trim().to_owned();
        }
    }
    out
}

/// Splits a leading `---` delimited YAML block from the Markdown body.
/// Returns `(None, text)` when the text has no opening and closing delimiter.
pub fn split_front_matter(text: &str) -> (Option<&str>, &str) {
    let is_delimiter = |line: &str| line.trim_end_matches(['\r', '\n']) == "---";
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next().filter(|l| is_delimiter(l)) else {
        return (None, text);
    };
    let yaml_start = first.len();
    let mut offset = yaml_start;
    for line in lines {
        if is_delimiter(line) {
            return (
                Some(&text[yaml_start..offset]),
                &text[offset + line.len()..],
            );
        }
        offset += line.len();
    }
    (None, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_index() {
        let idx = LineIndex::new("a\nb\n");
        assert_eq!(idx.line_of(0), 1);
        assert_eq!(idx.line_of(2), 2);
    }

    #[test]
    fn inline() {
        assert_eq!(render_inline_html("**x** y"), "<strong>x</strong> y");
    }

    #[test]
    fn inline_multi_block_unchanged() {
        assert_eq!(render_inline_html("a\n\nb"), "<p>a</p>\n<p>b</p>\n");
    }

    #[test]
    fn tables_and_strikethrough() {
        assert!(render_html("|a|\n|-|\n|b|").contains("<table>"));
        assert!(render_html("~~x~~").contains("<del>x</del>"));
    }

    #[test]
    fn block_segmentation() {
        let text = "# Title `x`\nkey: v\n\n- a\n- b\n  - nested\n\n---\n\n```\ncode\n```\n";
        let b = blocks(text);
        assert_eq!(b.len(), 5, "{b:?}");
        assert!(matches!(&b[0], Block::Heading { level: 1, text, .. } if text == "Title x"));
        assert!(matches!(&b[1], Block::Paragraph { text, .. } if text == "key: v"));
        let Block::List { items, .. } = &b[2] else {
            panic!("{:?}", b[2])
        };
        assert_eq!(items.len(), 2);
        assert!(text[items[0].range.clone()].starts_with("- a"));
        assert!(text[items[1].range.clone()].contains("nested"));
        assert_eq!(text[items[0].lead.clone().unwrap()].trim(), "a");
        assert!(!items[0].more && items[1].more);
        assert!(matches!(b[3], Block::Other { .. }));
        assert!(matches!(b[4], Block::Other { .. }));
    }

    fn items(text: &str) -> Vec<(String, bool)> {
        let Some(Block::List { items, .. }) = blocks(text).into_iter().next() else {
            panic!("no list in {text:?}")
        };
        items
            .into_iter()
            .map(|i| {
                (
                    i.lead
                        .map(|r| text[r].trim().to_owned())
                        .unwrap_or_default(),
                    i.more,
                )
            })
            .collect()
    }

    #[test]
    fn item_lead_and_more() {
        assert_eq!(
            items("- one *two*\n  three\n- four\n"),
            [
                ("one *two*\n  three".to_owned(), false),
                ("four".to_owned(), false)
            ]
        );
        assert_eq!(items("- a\n\n  b\n"), [("a".to_owned(), true)]);
        assert_eq!(items("- a\n  - b\n"), [("a".to_owned(), true)]);
        assert_eq!(
            items("- a\n\n  ```\n  x\n  ```\n"),
            [("a".to_owned(), true)]
        );
        assert_eq!(items("1. a\n2. b\n").len(), 2);
    }

    #[test]
    fn front_matter() {
        assert_eq!(
            split_front_matter("---\na: 1\n---\nbody"),
            (Some("a: 1\n"), "body")
        );
        assert_eq!(
            split_front_matter("---\r\na: 1\r\n---\r\nbody"),
            (Some("a: 1\r\n"), "body")
        );
        assert_eq!(split_front_matter("no"), (None, "no"));
        assert_eq!(split_front_matter("---\na: 1\n"), (None, "---\na: 1\n"));
        assert_eq!(
            split_front_matter("\n---\na\n---\n"),
            (None, "\n---\na\n---\n")
        );
    }
}
