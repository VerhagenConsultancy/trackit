//! Field blocks: the `key: value` paragraph directly under a heading.

use chrono::NaiveDate;
use std::path::Path;

use super::duration::parse_duration;
use crate::model::{Diagnostic, Minutes, NodeKind};

/// The fields of one feature or task. Absent or invalid fields keep their default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fields {
    pub estimate: Option<Minutes>,
    pub done: Option<NaiveDate>,
    /// `scope: out` was given on this node itself.
    pub scope_out: bool,
    /// `billable` as given on this node itself.
    pub billable: Option<bool>,
}

/// True when every non-empty line has the form `key: value`, with a key of
/// lowercase letters and underscores and a non-empty value.
pub fn is_field_block(text: &str) -> bool {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .peekable();
    lines.peek().is_some() && lines.all(|line| split_field(line).is_some())
}

fn split_field(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once(':')?;
    let key_ok = !key.is_empty() && key.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    let value = value.trim();
    (key_ok && !value.is_empty()).then_some((key, value))
}

/// Parses a field block of a node of `kind`. `first_line` is the file line of
/// the block's first line. Each unknown key, key not valid on `kind`, or bad
/// value adds one diagnostic on its line and is otherwise ignored.
pub fn parse_fields(
    text: &str,
    kind: NodeKind,
    file: &Path,
    first_line: usize,
    diags: &mut Vec<Diagnostic>,
) -> Fields {
    let mut fields = Fields::default();
    for (index, line) in text.lines().enumerate() {
        let Some((key, value)) = split_field(line.trim()) else {
            continue;
        };
        let result = match (key, kind) {
            ("estimate", _) => parse_duration(value)
                .map(|m| fields.estimate = Some(m))
                .ok_or_else(|| format!("invalid estimate \"{value}\"")),
            ("done", NodeKind::Task) => NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .map(|d| fields.done = Some(d))
                .map_err(|_| format!("invalid date \"{value}\"")),
            ("done", NodeKind::Feature) => {
                Err("field \"done\" is not valid on a feature".to_owned())
            }
            ("scope", _) => match value {
                "in" | "out" => {
                    fields.scope_out = value == "out";
                    Ok(())
                }
                _ => Err(format!(
                    "invalid scope \"{value}\"; expected \"in\" or \"out\""
                )),
            },
            ("billable", _) => match value {
                "true" | "false" => {
                    fields.billable = Some(value == "true");
                    Ok(())
                }
                _ => Err(format!(
                    "invalid billable \"{value}\"; expected \"true\" or \"false\""
                )),
            },
            _ => Err(format!("unknown field \"{key}\"")),
        };
        if let Err(message) = result {
            diags.push(Diagnostic {
                file: file.to_path_buf(),
                line: Some(first_line + index),
                message,
            });
        }
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str, kind: NodeKind) -> (Fields, Vec<Diagnostic>) {
        let mut diags = Vec::new();
        let f = parse_fields(text, kind, Path::new("f.md"), 5, &mut diags);
        (f, diags)
    }

    #[test]
    fn field_block_detection() {
        assert!(is_field_block("estimate: 4h\ndone: 2026-09-05"));
        assert!(!is_field_block("estimate: 4h\nsome prose"));
        assert!(!is_field_block("Estimate: 4h"));
        assert!(!is_field_block("estimate:"));
        assert!(!is_field_block(""));
    }

    #[test]
    fn task_fields() {
        let (f, diags) = parse(
            "estimate: 2h30\ndone: 2026-09-05\nscope: out",
            NodeKind::Task,
        );
        assert!(diags.is_empty(), "{diags:?}");
        assert_eq!(f.estimate, Some(150));
        assert_eq!(f.done, NaiveDate::from_ymd_opt(2026, 9, 5));
        assert!(f.scope_out);
    }

    #[test]
    fn bad_fields_are_ignored_with_diagnostics() {
        let (f, diags) = parse(
            "estimate: 2hrs\nfoo: bar\nscope: maybe\ndone: 2026-09-05",
            NodeKind::Feature,
        );
        assert_eq!(f, Fields::default());
        let lines: Vec<_> = diags.iter().map(|d| d.line).collect();
        assert_eq!(lines, [Some(5), Some(6), Some(7), Some(8)]);
        assert_eq!(diags[0].message, "invalid estimate \"2hrs\"");
        assert_eq!(diags[1].message, "unknown field \"foo\"");
        assert_eq!(diags[3].message, "field \"done\" is not valid on a feature");
    }
}
