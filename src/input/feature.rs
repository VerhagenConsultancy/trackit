//! Reading a feature file into its feature/task tree with time logs.

use std::ops::Range;
use std::path::Path;

use super::fields::{is_field_block, parse_fields};
use super::markdown::{Block, Item, LineIndex, blocks, render_html, render_inline_html};
use super::timelog::{TimeLogLine, TimeLogParse, parse_timelog};
use crate::model::{Diagnostic, Node, NodeKind, Project, TimeLog};

/// Parses the text of a feature file. `file` is the path relative to the data
/// root (`<dir>/features/<name>.md`) and is recorded on nodes, logs and diagnostics.
///
/// Problems are appended to `diags`; the returned tree holds everything that
/// could be read. `out_of_scope` on nodes and logs is effective: it is set when
/// the node or any ancestor has `scope: out`.
pub fn parse_feature(
    project: &Project,
    file: &Path,
    text: &str,
    diags: &mut Vec<Diagnostic>,
) -> Node {
    let blocks = blocks(text);
    let lines = LineIndex::new(text);
    let title_index = blocks
        .iter()
        .position(|b| matches!(b, Block::Heading { level: 1, .. }));
    let (title, line) = match title_index.map(|i| &blocks[i]) {
        Some(Block::Heading { text, range, .. }) => (text.clone(), lines.line_of(range.start)),
        _ => (
            file.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            1,
        ),
    };
    let feature = Open {
        level: 1,
        node: new_node(NodeKind::Feature, title, file, line, false),
        body: vec![],
        billable: true,
    };
    let mut walk = Walk {
        project,
        file,
        text,
        lines,
        diags,
        stack: vec![feature],
    };

    let mut after_heading = false;
    for (index, block) in blocks.iter().enumerate() {
        let follows_heading = std::mem::replace(&mut after_heading, false);
        match block {
            Block::Heading { range, .. } if Some(index) == title_index => {
                walk.close_from(2);
                walk.stack[0].node.line = walk.lines.line_of(range.start);
                after_heading = true;
            }
            Block::Heading { level, text, range } => {
                walk.open_task(usize::from(*level), text, range);
                after_heading = true;
            }
            Block::Paragraph { text, range } if follows_heading && is_field_block(text) => {
                walk.apply_fields(text, range);
            }
            Block::Paragraph { range, .. } | Block::Other { range } => walk.add_body(range),
            Block::List { items, .. } => walk.add_list(items),
        }
    }
    walk.close_from(1).expect("the feature node is always open")
}

/// A node still receiving content, with the source slices of its body.
struct Open {
    /// Source heading level; 1 for the feature, 2 for a second level-1 heading.
    level: usize,
    node: Node,
    body: Vec<String>,
    /// Whether a time log here is billable when its line does not say.
    billable: bool,
}

struct Walk<'a> {
    project: &'a Project,
    file: &'a Path,
    text: &'a str,
    lines: LineIndex,
    diags: &'a mut Vec<Diagnostic>,
    /// Open nodes from the feature down, source levels strictly increasing.
    stack: Vec<Open>,
}

impl<'a> Walk<'a> {
    fn diag(&mut self, line: usize, message: String) {
        self.diags.push(Diagnostic {
            file: self.file.to_path_buf(),
            line: Some(line),
            message,
        });
    }

    fn top(&mut self) -> &mut Open {
        self.stack
            .last_mut()
            .expect("the feature node is always open")
    }

    /// Closes every open node whose source level is `level` or higher,
    /// attaching each to its parent. Returns the feature node when `level` is 1.
    fn close_from(&mut self, level: usize) -> Option<Node> {
        while self.stack.last().is_some_and(|o| o.level >= level) {
            let open = self.stack.pop()?;
            let mut node = open.node;
            node.body_html = render_html(&open.body.join("\n\n"));
            match self.stack.last_mut() {
                Some(parent) => parent.node.children.push(node),
                None => return Some(node),
            }
        }
        None
    }

    fn open_task(&mut self, level: usize, title: &str, range: &Range<usize>) {
        let line = self.lines.line_of(range.start);
        let mut level = level;
        if level == 1 {
            self.diag(line, "second level-1 heading; treated as a task".into());
            level = 2;
        }
        self.close_from(level);
        let parent = self.top();
        let (parent_level, out_of_scope) = (parent.level, parent.node.out_of_scope);
        let billable = parent.billable;
        if level > parent_level + 1 {
            self.diag(
                line,
                "heading is more than one level deeper than its parent".into(),
            );
        }
        let node = new_node(
            NodeKind::Task,
            title.to_owned(),
            self.file,
            line,
            out_of_scope,
        );
        self.stack.push(Open {
            level,
            node,
            body: vec![],
            billable,
        });
    }

    fn apply_fields(&mut self, text: &str, range: &Range<usize>) {
        let first_line = self.lines.line_of(range.start);
        let kind = self.top().node.kind;
        let fields = parse_fields(text, kind, self.file, first_line, self.diags);
        let open = self.top();
        open.billable = fields.billable.unwrap_or(open.billable);
        let node = &mut open.node;
        node.estimate = fields.estimate;
        node.done = fields.done;
        node.out_of_scope |= fields.scope_out;
    }

    fn add_body(&mut self, range: &Range<usize>) {
        let slice = self.slice(range).to_owned();
        self.top().body.push(slice);
    }

    /// Takes time logs out of the list; the remaining items stay in the body as a list.
    /// A time log is read from the item's first paragraph, its lines joined by
    /// a space; anything further inside the item is dropped with a diagnostic.
    fn add_list(&mut self, items: &[Item]) {
        let mut kept = Vec::new();
        for item in items {
            let slice = self.slice(&item.range);
            let line = self.lines.line_of(item.range.start);
            let lead = item.lead.clone().map_or_else(String::new, |r| {
                self.text[r]
                    .lines()
                    .map(str::trim)
                    .collect::<Vec<_>>()
                    .join(" ")
            });
            match parse_timelog(&lead) {
                TimeLogParse::Log(log) => {
                    self.add_log(log, line);
                    if item.more {
                        self.diag(line, "content under a time log is not rendered".into());
                    }
                }
                TimeLogParse::Invalid(message) => self.diag(line, message),
                TimeLogParse::NotATimeLog => kept.push(slice),
            }
        }
        if !kept.is_empty() {
            let body = kept.join("\n");
            self.top().body.push(body);
        }
    }

    fn add_log(&mut self, log: TimeLogLine, line: usize) {
        let people = &self.project.people;
        let person = match &log.person {
            Some(id) => people
                .iter()
                .find(|p| &p.id == id)
                .ok_or_else(|| format!("unknown person \"{id}\"")),
            None if people.len() == 1 => Ok(&people[0]),
            None => Err("time log needs @person: project declares several people".to_owned()),
        };
        let person = match person {
            Ok(p) => p.clone(),
            Err(message) => return self.diag(line, message),
        };
        for token in &log.unknown_tokens {
            self.diag(line, format!("unknown token \"{token}\""));
        }
        if let Some(start) = self.project.start.filter(|&s| log.date < s) {
            self.diag(
                line,
                format!("{} is before the project start {start}", log.date),
            );
        }
        if let Some(end) = self.project.end.filter(|&e| log.date > e) {
            self.diag(line, format!("{} is after the project end {end}", log.date));
        }
        let path = self.stack.iter().map(|o| o.node.title.clone()).collect();
        let file = self.file.to_path_buf();
        let open = self.top();
        let billable = log.billable.unwrap_or(open.billable);
        let node = &mut open.node;
        node.logs.push(TimeLog {
            date: log.date,
            minutes: log.minutes,
            range: log.range,
            person: person.id,
            rate: log.rate.unwrap_or(person.rate),
            billable,
            out_of_scope: node.out_of_scope,
            description_html: render_inline_html(&log.description),
            path,
            file,
            line,
        });
    }

    /// The source of `range` without trailing whitespace, starting at the
    /// beginning of its line when only indentation precedes it there.
    fn slice(&self, range: &Range<usize>) -> &'a str {
        let line_start = self.text[..range.start].rfind('\n').map_or(0, |i| i + 1);
        let start = if self.text[line_start..range.start].trim().is_empty() {
            line_start
        } else {
            range.start
        };
        self.text[start..range.end].trim_end()
    }
}

fn new_node(kind: NodeKind, title: String, file: &Path, line: usize, out_of_scope: bool) -> Node {
    Node {
        kind,
        title,
        estimate: None,
        done: None,
        out_of_scope,
        body_html: String::new(),
        logs: vec![],
        children: vec![],
        file: file.to_path_buf(),
        line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::parse_project;
    use chrono::NaiveDate;

    const SPEC_EXAMPLE: &str = "# Parser
estimate: 4h

- 2026-09-02 1h Reading the customer's sample files

## Tokeniser
estimate: 8h
done: 2026-09-05

- 2026-09-03 09:00-12:30 @bart Tokeniser for the quoted-field dialect
- 2026-09-04 2h30 Edge cases around embedded newlines

### Encoding detection
estimate: 2h

- 2026-09-05 1h15 billable=false Spike, not charged

## Customer wants XML too
scope: out

- 2026-09-20 3h Analysis of the XML variant
";

    fn project() -> Project {
        parse_project(
            Path::new("acme"),
            "acme",
            "---\nbudget: 1000\nstart: 2026-09-01\nend: 2026-12-31\npeople:\n  bart:\n    rate: 95\n---\n",
        )
        .unwrap()
    }

    fn project_two() -> Project {
        parse_project(
            Path::new("acme"),
            "acme",
            "---\nbudget: 1000\nstart: 2026-09-01\nend: 2026-12-31\npeople:\n  bart:\n    rate: 95\n  ann:\n    rate: 80\n---\n",
        )
        .unwrap()
    }

    fn parse_with(project: &Project, text: &str) -> (Node, Vec<Diagnostic>) {
        let mut diags = Vec::new();
        let node = parse_feature(
            project,
            Path::new("acme/features/parser.md"),
            text,
            &mut diags,
        );
        (node, diags)
    }

    fn parse(text: &str) -> (Node, Vec<Diagnostic>) {
        parse_with(&project(), text)
    }

    fn date(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    #[test]
    fn spec_example_parses() {
        let (f, diags) = parse(SPEC_EXAMPLE);
        assert!(diags.is_empty(), "{diags:?}");
        assert_eq!(f.title, "Parser");
        assert_eq!(f.estimate, Some(240));
        assert_eq!(f.children.len(), 2);
        assert_eq!(f.logs.len(), 1);
        assert_eq!(f.logs[0].minutes, 60);
        assert_eq!(f.logs[0].path, ["Parser"]);
        assert!(!f.body_html.contains("2026-09-02"), "{}", f.body_html);

        let tok = &f.children[0];
        assert_eq!(tok.title, "Tokeniser");
        assert_eq!(tok.estimate, Some(480));
        assert_eq!(tok.done, Some(date(9, 5)));
        let minutes: Vec<_> = tok.logs.iter().map(|l| l.minutes).collect();
        assert_eq!(minutes, [210, 150]);
        assert_eq!(tok.logs[0].path, ["Parser", "Tokeniser"]);
        assert_eq!(tok.children.len(), 1);

        let enc = &tok.children[0];
        assert_eq!(enc.title, "Encoding detection");
        assert_eq!(enc.estimate, Some(120));
        assert_eq!(enc.logs.len(), 1);
        assert!(!enc.logs[0].billable);

        let xml = &f.children[1];
        assert_eq!(xml.title, "Customer wants XML too");
        assert!(xml.out_of_scope);
        assert!(xml.logs[0].out_of_scope);
    }

    #[test]
    fn billable_field_is_the_default_of_the_logs_below() {
        let (f, diags) = parse(
            "# Goodwill\nscope: out\nbillable: false\n\n- 2026-09-02 1h Own log\n\n\
             ## Task\n\n- 2026-09-03 1h Inherited\n- 2026-09-03 1h billable=true Charged\n\n\
             ### Charged again\nbillable: true\n\n- 2026-09-04 1h Sub-task\n\n\
             ## Odd\nbillable: maybe\n\n- 2026-09-04 1h Kept from the feature\n",
        );
        let messages: Vec<_> = diags.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            messages,
            ["invalid billable \"maybe\"; expected \"true\" or \"false\""]
        );
        let billable = |n: &Node| n.logs.iter().map(|l| l.billable).collect::<Vec<_>>();
        assert_eq!(billable(&f), [false]);
        assert_eq!(billable(&f.children[0]), [false, true]);
        assert_eq!(billable(&f.children[0].children[0]), [true]);
        assert_eq!(billable(&f.children[1]), [false]);
        assert!(f.logs_recursive().iter().all(|l| l.out_of_scope));
        let t = f.totals();
        assert_eq!((t.out_of_scope_minutes, t.billable_minutes), (300, 120));
    }

    #[test]
    fn no_level_one_heading_uses_stem() {
        let mut diags = Vec::new();
        let f = parse_feature(
            &project(),
            Path::new("acme/features/reporting.md"),
            "## A\n",
            &mut diags,
        );
        assert_eq!(f.title, "reporting");
        assert_eq!(f.children.len(), 1);
        assert!(diags.is_empty());
    }

    #[test]
    fn prose_list_items_stay_in_body() {
        let (f, _) = parse("- buy milk\n- 2026-09-02 1h work\n");
        assert_eq!(f.logs.len(), 1);
        assert!(f.body_html.contains("buy milk"), "{}", f.body_html);
        assert!(!f.body_html.contains("work"), "{}", f.body_html);
    }

    #[test]
    fn wrapped_description_is_joined() {
        let (f, diags) = parse("- 2026-09-02 1h Reading the\n  customer's *sample*\n  files\n");
        assert!(diags.is_empty(), "{diags:?}");
        assert_eq!(
            f.logs[0].description_html,
            "Reading the customer's <em>sample</em> files"
        );
    }

    #[test]
    fn content_under_a_time_log_is_a_diagnostic() {
        let (f, diags) = parse("# F\n\n- 2026-09-02 1h Work\n  - detail\n- 2026-09-03 1h More\n");
        assert_eq!(f.logs.len(), 2);
        assert_eq!(f.logs[0].description_html, "Work");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(diags[0].line, Some(3));
        assert_eq!(diags[0].message, "content under a time log is not rendered");
        assert!(!f.body_html.contains("detail"), "{}", f.body_html);
    }

    #[test]
    fn ordered_and_star_lists_hold_logs() {
        let (f, diags) = parse("1. 2026-09-02 1h a\n2. prose\n\n* 2026-09-03 2h b\n");
        assert!(diags.is_empty(), "{diags:?}");
        assert_eq!(f.logs.len(), 2);
        assert!(f.body_html.contains("prose"), "{}", f.body_html);
    }

    #[test]
    fn date_without_duration_is_diagnostic() {
        let (f, diags) = parse("# T\n\n- 2026-09-02 meeting with X\n");
        assert!(f.logs.is_empty());
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].line, Some(3));
        assert!(!f.body_html.contains("meeting"), "{}", f.body_html);
    }

    #[test]
    fn too_deep_heading() {
        let (f, diags) = parse("# F\n## A\n#### B\n");
        assert_eq!(f.children.len(), 1);
        assert_eq!(f.children[0].title, "A");
        assert_eq!(f.children[0].children[0].title, "B");
        assert_eq!(diags.len(), 1);
    }

    #[test]
    fn second_level_one_heading() {
        let (f, diags) = parse("# F\n# G\n");
        assert_eq!(f.title, "F");
        assert_eq!(f.children.len(), 1);
        assert_eq!(f.children[0].title, "G");
        assert_eq!(f.children[0].kind, NodeKind::Task);
        assert_eq!(diags.len(), 1);
    }

    #[test]
    fn done_on_feature_is_diagnostic() {
        let (f, diags) = parse("# F\ndone: 2026-01-01\n");
        assert_eq!(f.done, None);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].line, Some(2));
    }

    #[test]
    fn person_resolution() {
        let p = project_two();
        let (f, diags) = parse_with(&p, "- 2026-09-02 1h x\n");
        assert!(f.logs.is_empty());
        assert_eq!(diags.len(), 1);

        let (f, diags) = parse_with(&p, "- 2026-09-02 1h @ann x\n");
        assert!(diags.is_empty(), "{diags:?}");
        assert_eq!(f.logs[0].person, "ann");
        assert_eq!(f.logs[0].rate, 80.0);

        let (f, diags) = parse_with(&p, "- 2026-09-02 1h @nobody x\n");
        assert!(f.logs.is_empty());
        assert_eq!(diags.len(), 1);
    }

    #[test]
    fn unknown_token_is_kept_with_diagnostic() {
        let (f, diags) = parse("- 2026-09-02 1h color=red x\n");
        assert_eq!(f.logs.len(), 1);
        assert_eq!(diags.len(), 1);
    }

    #[test]
    fn out_of_range_date_is_kept_with_diagnostic() {
        let (f, diags) = parse("- 2026-08-31 1h x\n");
        assert_eq!(f.logs.len(), 1);
        assert_eq!(diags.len(), 1);
    }

    #[test]
    fn inline_markdown_in_description() {
        let (f, _) = parse("- 2026-09-02 1h Fixed **the** bug\n");
        assert_eq!(f.logs[0].description_html, "Fixed <strong>the</strong> bug");
    }

    #[test]
    fn line_numbers() {
        let (f, _) = parse(SPEC_EXAMPLE);
        let tok = &f.children[0];
        assert_eq!(tok.logs[0].line, 10);
        assert_eq!(tok.children[0].line, 13);
    }

    #[test]
    fn body_drops_fields_and_scope_is_inherited() {
        let (f, diags) = parse(
            "# F\nestimate: 1h\n\nSome prose.\n\nkey: later\n\n## A\nscope: out\n\n### B\n\n- 2026-09-02 1h x\n",
        );
        assert!(diags.is_empty(), "{diags:?}");
        assert!(f.body_html.contains("Some prose."), "{}", f.body_html);
        assert!(f.body_html.contains("key: later"), "{}", f.body_html);
        assert!(!f.body_html.contains("estimate"), "{}", f.body_html);
        let a = &f.children[0];
        assert_eq!(a.body_html, "");
        let b = &a.children[0];
        assert!(b.out_of_scope && b.logs[0].out_of_scope);
        assert_eq!(b.logs[0].path, ["F", "A", "B"]);
    }

    #[test]
    fn too_deep_siblings_under_feature() {
        let (f, diags) = parse("# F\n### A\n### B\n");
        let titles: Vec<_> = f.children.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["A", "B"]);
        assert!(f.children.iter().all(|c| c.children.is_empty()));
        let lines: Vec<_> = diags.iter().map(|d| d.line).collect();
        assert_eq!(lines, [Some(2), Some(3)]);
    }

    #[test]
    fn too_deep_siblings_under_task() {
        let (f, diags) = parse("# F\n## A\n#### B\n#### C\n");
        let a = &f.children[0];
        let titles: Vec<_> = a.children.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["B", "C"]);
        assert_eq!(diags.len(), 2);
    }
}
