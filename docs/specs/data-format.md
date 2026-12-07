# Data format

All input is Markdown with optional YAML front matter, in a directory tree the user edits
by hand and keeps in git. trackit never writes to these files.

## Directory layout

```
<root>/
  acme-import/              one project
    project.md              project definition and scope
    quote.pdf               a file project.md attaches
    features/
      parser.md             one feature
      reporting.md
    notes/                  anything else is ignored
  other-client/
    project.md
    features/
  docs/                     Markdown outside a project is ignored
```

- A **project** is any directory under the root that contains `project.md`. Projects are
  found by walking the whole tree except hidden directories (name starting with `.`); a
  project directory is not searched for nested projects. The root itself may be a project.
- A project's **features** are the `.md` files directly inside its `features/`
  subdirectory, in filename order. Files in deeper subdirectories are not features.
- Every other file is ignored, unless `project.md` attaches it as the quote or a document.
- The project **id** is the project directory's name. Two projects with the same id are
  a diagnostic and only the first in path order is loaded.

## project.md

Front matter between `---` lines, then the scope as free-form Markdown.

```markdown
---
name: Acme import module
budget: 12000
billing: hourly
start: 2026-09-01
end: 2026-12-31
quote: quote.pdf
documents:
  Planning: docs/planning.pdf
invoices:
  - number: 2026-031
    date: 2026-09-16
    through: 2026-09-15
people:
  bart:
    name: Bart Verhagen
    rate: 95
customer:
  hide_rates: true
  hide_amounts: false
  hide_non_billable: false
  hide_documents: true
---

The customer buys an import module for their legacy CSV exports, including
validation, error reporting and documentation for their operators.
```

| Key | Required | Meaning |
| --- | --- | --- |
| `name` | no | Display name; defaults to the id |
| `budget` | yes | Budget in euros, a non-negative number |
| `billing` | no, default `hourly` | `hourly` or `fixed`, see below |
| `start` | no | First day of the project, ISO date |
| `end` | no | Last day of the project, ISO date, not before `start` |
| `quote` | no | The quote file the budget comes from, labelled by its file name without the extension |
| `documents` | no | Map of label to file, for any other attached file; shown in label order |
| `invoices` | no | List of invoices sent, see below |
| `people` | yes, at least one | Map of person id to `name` (optional) and `rate` in euros per hour |
| `customer.hide_rates` | no, default `true` | Customer build hides person rates and per-line amounts |
| `customer.hide_amounts` | no, default `false`, `true` when `billing: fixed` | Customer build hides every euro figure, including the budget |
| `customer.hide_non_billable` | no, default `false` | Customer build drops non-billable time logs |
| `customer.hide_documents` | no, default `true` | Customer build leaves out `documents`. The quote is always included |

`billing` states how the customer pays:

- `hourly`: every billable hour is invoiced, and all of it counts against the budget.
- `fixed`: the budget is the price. Only in-scope work counts against it; out-of-scope
  work is invoiced on top.

An invoice has a `number` (text), the `date` it was sent and exactly one of:

- `amount`: what it bills, in euros.
- `through`: the last day of the period it bills, ISO date. Hourly projects only.

An invoice with neither or both, or with `through` on a fixed-price project, is left
out with a diagnostic.

A project has one quote, because a quote defines one budget: work under another quote is
another project. A superseded version of the quote is a document.

The quote or a document is a path relative to the project directory, to a file of any type
inside it. A path that is absolute, contains `..` or `\`, or names no file is a
diagnostic and the entry is dropped.

A `project.md` whose front matter fails to parse, including one with an unknown key,
makes the project unavailable; the diagnostic is attached to the root. A misspelled
`customer` flag must never silently fall back to showing more.

## Feature files

```markdown
# Parser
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
```

- The feature's **title** is the first level-1 heading; without one, the file stem.
  Content before the first heading of any level belongs to the feature. A second level-1
  heading is a diagnostic and is treated as level 2.
- **Tasks** are level-2 headings. Deeper headings are sub-tasks of the nearest shallower
  heading above them; there is no depth limit. A heading more than one level deeper than
  its parent is a diagnostic and is treated as one level deeper.
- The **field block** is the paragraph immediately following a heading when every line
  of it has the form `key: value`; keys are lowercase. It is not rendered as prose.

| Field | Valid on | Meaning |
| --- | --- | --- |
| `estimate` | features, tasks | Estimated effort, a duration as below |
| `done` | tasks | ISO date the task was completed. Its presence means the task is done |
| `scope` | features, tasks | `in` (default) or `out`. `out` marks the node and everything below it as out-of-scope work |
| `billable` | features, tasks | `true` (default) or `false`: whether the time logs of the node and everything below it are billable when their line does not say. A node below may set it again |

`scope: out` with `billable: false` is out-of-scope work that is not charged: it counts
as out-of-scope hours and adds no amount.

An unknown field key, a field on a node it is not valid on, or an unparsable value is a
diagnostic; the field is ignored.

Everything else under a heading is the task's **body**, rendered as Markdown on the
project page.

## Time log lines

A **time log** is a list item whose first token is an ISO date and whose second token is
a duration or a time range. It may appear in any list under any heading, including the
feature level. Nested list items are not time logs.

```
- <date> <duration|range> [@<person>] [<key>=<value>]... [description]
```

| Part | Form |
| --- | --- |
| date | `YYYY-MM-DD` |
| duration | `2h`, `2h30`, `2h30m`, `45m`, `1.5h`. Greater than zero; minutes after `h` below 60 |
| range | `HH:MM-HH:MM`, 24-hour clock. An end at or before the start crossed midnight |
| person | `@` followed by a person id declared in the project |
| `rate=<number>` | Overrides the person's rate for this line, euros per hour, may be `0` |
| `billable=<true\|false>` | Default: the node's `billable`. Non-billable time counts as hours worked but not as budget spent |
| description | The rest of the item's first paragraph, Markdown inline formatting preserved |

Rules:

- When the line has no `@person`, the person is the project's only declared person. If
  the project declares several, the line is a diagnostic and is skipped.
- A list item that starts with a date but whose second token is neither a duration nor a
  range is a diagnostic. It is not treated as prose: a mistyped duration must not make
  time disappear silently.
- A list item whose first token has the shape of a date (four digits, a dash, one or two
  digits, a dash, one or two digits) but is not a valid `YYYY-MM-DD` date is a
  diagnostic for the same reason.
- A description may wrap onto further lines of the same paragraph; they are joined by a
  single space.
- Any further block inside a time-log item (a nested list, a second paragraph, code) is a
  diagnostic and is not rendered; the time log is still counted.
- An unknown `key=value` token is a diagnostic; the line is still counted.
- A time log inherits `scope: out` from any ancestor node.
- A time log dated before the project `start` or after its `end` is counted and produces
  a diagnostic.
