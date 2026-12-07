# Web

The same pages are served live by `trackit serve` and written to disk by `trackit build`.
Pages are server-rendered HTML that hydrate for interactivity; everything is readable
without WebAssembly.

## Routes

| Route | Page |
| --- | --- |
| `/` | Overview of all projects |
| `/projects/<id>` | Project page |
| `/projects/<id>/timesheet/<YYYY-MM>` | Monthly time sheet |
| `/projects/<id>/files/<path>` | The quote or a document of the project |
| `/timesheet/<YYYY>-W<WW>` | Weekly time sheet across all projects |

Time sheet routes exist only for months and weeks that hold time logs. The static build
writes each page route as `<route>/index.html` and prefixes every link with the
configured base path.

A file route exists only for the quote and the documents `project.md` declares; no other
file of the tracked tree is reachable. The file is read from disk on each request and
served with `Content-Type: application/pdf` for `.pdf`, otherwise
`application/octet-stream`. The static build copies each file to its route.

An unknown route renders a not-found page with status 404.

## Overview

A table with one row per project: name, billing (`Hourly` or `Fixed price`), budget,
spent, remaining, consumed with a bar repeating the share, out of scope, hours. On a fixed-price project the
out-of-scope amount is suffixed `extra`, as it is no part of spent. Each name links to the project page. Below the table, the weeks that hold
time logs, most recent first, each linking to its weekly time sheet. Root diagnostics are
shown in a panel at the bottom.

## Project page

The header comes first. Below it are three panes: budget on the left; scope, task
breakdown, the burn-downs and diagnostics in the middle; the quote, the documents, the
time sheets and invoicing on the right. On a narrow screen they follow each other in that order.

1. **Header**: name, billing (`Hourly` or `Fixed price`), the period (`start – end`,
   `from start` or `until end`) when set. Centred on the page.
2. **Budget**: budget, spent, remaining, consumed and estimated effort when present, with
   a bar repeating the consumed share, marked from 80% and again beyond 100%; then hours in scope, out of scope and in
   total, billable and non-billable.
   - Hourly: spent is also shown split in scope and out of scope.
   - Fixed price: the section carries the note `In-scope work only`, and the
     out-of-scope hours and amount form a block of their own, `Extra work (out of
     scope)`, styled as out-of-scope.
3. **Scope**: the body of `project.md` rendered as Markdown.
4. **Budget burn-down**: remaining budget per day with the ideal line when present,
   and on a fixed-price project with out-of-scope work a thinner, muted line
   `Incl. out of scope`.
   Hovering a point shows the date and the value. The legend sits below the chart.
5. **Work burn-down**: shown only when the project has estimates. On a fixed-price
   project both burn-downs carry the note `In-scope work only`.
6. **Quote** and **Documents**: a link to the quote and a link per document, each
   opening the file in a new tab. Either is absent when there is nothing to link.
7. **Time sheets**: the months that hold time logs, most recent first, each linking to
   its monthly time sheet.
8. **Invoicing**: invoiced and not yet invoiced, on a fixed-price project also what is
   still to invoice in total, then the invoices (number, date, period, amount).
9. **Task breakdown**: the feature and task tree. Each node shows hours, amount,
   estimate, a done mark, and an out-of-scope mark. Nodes expand to show their body and
   their time logs, and start collapsed. `Expand all` and `Collapse all` buttons act on
   the whole tree; each feature with tasks has an `Expand all` button of its own.
   Out-of-scope nodes are visually distinct from in-scope ones. On a fixed-price
   project amounts and rates appear for out-of-scope work only: a node shows its
   out-of-scope amount, when it has one, and a time log table has rate and amount
   columns only when it holds out-of-scope logs.
10. **Diagnostics**: the project's diagnostics, file and line and message, with a count in
   the header so an empty panel is not mistaken for a missing one.

## Time sheets

A monthly or weekly time sheet is a table grouped by day. Columns: date, project (weekly
only), feature and task path, person, time (start–end, range lines only), hours, rate,
amount, billable, scope, description. Rate and amount are blank on lines that are not
billed by the hour. A total row per day and for the whole sheet. Links
to the previous and next sheet that exist.

Above the table the same sheet is shown as a calendar, one row per week from Monday to
Sunday: the whole month, or the one week. A day with time logs shows its hours and each
log as its time (start–end, otherwise the hours) with the task, or with the project on a
weekly sheet, the logs with a start time first and in that order; out-of-scope logs are
styled as such. The day number links to that day's
rows in the table.

## Formatting

| Kind | Form |
| --- | --- |
| Dates | `2026-10-09` |
| Weeks | `2026-W41`, Monday to Sunday |
| Months | `2026-10` |
| Hours | `12h30`; zero minutes shown as `12h` |
| Money | `€ 1.234,56` |
| Percentages | `43%`, rounded to whole numbers; `—` when undefined |
| Negative remaining | Shown in red with a leading minus |

## Customer build

`trackit build --customer <id>` publishes one project at `/` with the routes:

| Route | Page |
| --- | --- |
| `/` | The project page |
| `/timesheet/<YYYY-MM>` | The project's monthly time sheets |
| `/files/<path>` | The project's quote and documents |

The project's `customer` flags apply:

- `hide_rates`: no rates and no per-line amounts anywhere. Totals in euros remain.
- `hide_amounts`: no euro figures at all. The budget section shows hours and consumed
  percentage, and there is no invoicing section; the budget burn-down shows percentage remaining; amount columns and totals
  are omitted.
- `hide_non_billable`: non-billable time logs are omitted from the breakdown, the time
  sheets and the hours figures.
- `hide_documents`: the documents are neither linked nor published. The quote always is.

The diagnostics panel and the overview are never part of a customer build.

## Live reload

While serving, the page holds a server-sent event stream, `GET <base>/__reload`
(`text/event-stream`). When the tracked directory changes, the server re-reads the whole
tree, replaces the model and sends one event with data `reload`; the browser reloads the
current page. Changes within 200 ms are coalesced into one reload. The stream ends when
the server shuts down; the browser reconnects by itself once it is back and then reloads
the page.
