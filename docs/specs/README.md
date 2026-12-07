# Specifications

trackit turns a directory of Markdown files into a time-tracking and budget dashboard.
A consultant writes projects, features, tasks and time logs in a text editor and commits
them to git. One binary serves a live web page from those files and builds a static site
that can be published, optionally as a customer-facing status page.

| Specification | Covers |
| --- | --- |
| [architecture.md](architecture.md) | Language, framework and library choices |
| [data-format.md](data-format.md) | The Markdown files: projects, features, tasks, time logs |
| [model.md](model.md) | What is computed from the files: totals, burn-downs, diagnostics |
| [web.md](web.md) | Pages, routes, formatting, customer builds, live reload |
| [cli.md](cli.md) | The `trackit` commands, options and exit codes |

The `examples/` directory at the repository root holds a sample tracking tree that
exercises every construct in [data-format.md](data-format.md). It is the fixture for the
tests and the demo for `trackit serve examples`.
