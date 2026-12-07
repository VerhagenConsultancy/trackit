# Model

The model is what trackit computes from the files described in `data-format.md`. Every
figure on a page comes from here; pages do no arithmetic of their own.

## Today

Figures that depend on the current date use **today**: the wall-clock date while
serving, the moment of the build for a static site. The static site states its build
date in the footer.

## Time log

Each time log resolves to:

- **minutes**: from the duration, or the range length (plus 24 hours when it crossed
  midnight).
- **rate**: the line's `rate=` override, otherwise the person's rate.
- **amount**: `minutes / 60 × rate` in euros, or `0` when `billable=false`.
- **billable**, **out of scope** (inherited from ancestor tasks), **person**, **date**,
  **description**, and the path feature → task → sub-task it sits under.

## Node totals

Features and tasks form a tree per project. Each node carries, for itself and all
descendants:

| Figure | Definition |
| --- | --- |
| hours | Sum of minutes of all time logs, billable or not |
| billable hours | Sum of minutes of billable time logs |
| amount | Sum of amounts |
| estimate | Own `estimate` field when present, otherwise the sum of the children's estimates, otherwise none |
| done | A task with a `done` date. A feature is done when it has at least one task and all are done |

## Project totals

| Figure | Definition |
| --- | --- |
| budget | From `project.md`, euros |
| in scope / out of scope | Sum of amounts of the time logs, split on the out-of-scope flag |
| spent | Hourly: in scope plus out of scope. Fixed: in scope only |
| remaining | `budget − spent`; may be negative |
| consumed | `spent / budget` as a percentage; shown as `—` when the budget is `0` |
| extra work | Fixed only: the out-of-scope hours and amount |
| hours, billable hours | As for nodes, over the whole project |
| hours in scope / out of scope | Hours split on the out-of-scope flag |
| non-billable hours | `hours − billable hours` |
| estimated | Sum of the top-level features' estimates, when any node has one. Fixed: out-of-scope nodes are left out |

## Invoicing

| Figure | Definition |
| --- | --- |
| invoice amount | Its `amount`, or for a period the amounts of the time logs dated after the previous period's last day up to and including its own |
| invoiced | Sum of the invoice amounts |
| billable | Hourly: in scope plus out of scope. Fixed: in scope, at most the budget, plus out of scope |
| not yet invoiced | `billable − invoiced`; negative when invoiced ahead of the work |
| still to invoice in total | Fixed only: `budget + out of scope − invoiced` |

Of two invoices for the same last day the second amounts to `0`.

On a fixed-price project spent is the value of the in-scope work at the logged rates,
not what the customer pays, and a negative remaining means the price no longer covers
the work.

## Budget burn-down

- **Axis start**: project `start`, otherwise the date of the earliest time log.
- **Axis end**: the latest of project `end` (when set), today, and the latest time log.
- **Actual line**: one point per calendar day from the axis start to the later of today
  and the latest time log, with value `budget − cumulative spent through that day`,
  counting what spent counts for the project's billing.
- **Ideal line**: from `(start, budget)` to `(end, 0)`, only when both dates are set.
- **Including out of scope**: only on a fixed-price project with out-of-scope time
  logs: the actual line with the out-of-scope amounts subtracted too.

There is no burn-down when the axis start lies after the axis end.

When amounts are hidden in a customer build the same series is expressed as a
percentage of the budget remaining.

## Work burn-down

Exists when at least one node in the project has an estimate and the axis is not empty.
Same axis and actual-line range as the budget burn-down.

- **Actual line** value on a day: the project's estimated effort minus the estimates of
  the tasks done on or before that day. A task with children counts its own estimate
  when set, otherwise its children count individually.
  A feature with its own estimate counts it likewise, done on the latest `done` date of
  its tasks once all of them are done. On a fixed-price project out-of-scope nodes are
  left out.
- **Ideal line**: from `(start, estimated)` to `(end, 0)`, only when both dates are set.

## Time sheets

A **monthly time sheet** for a project lists that project's time logs within one
calendar month. A **weekly time sheet** lists all projects' time logs within one ISO week
(Monday to Sunday). Rows are ordered by date, then by position in the files. Each sheet
totals hours, billable hours and billed amount. A time log is billed by the hour on an
hourly project, and on a fixed-price project when it is out of scope. Both exist only for months and weeks that hold
at least one time log.

## Diagnostics

A diagnostic is `{ file, line, message }` with `line` absent when the problem is the
file or directory as a whole. Diagnostics are attached to the project they arise in, or
to the root when no project applies (duplicate ids, unreadable directories).

The model is always complete: whatever fails to parse is dropped with a diagnostic and
everything else is computed as normal.
