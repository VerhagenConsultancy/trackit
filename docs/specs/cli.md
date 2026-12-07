# Command line

```
trackit serve [--port <n>] [DIR]
trackit build --out <OUT> [--base-path <path>] [--customer <id>] [DIR]
trackit check [DIR]
```

`DIR` is the root of the tracked tree and defaults to the current directory. Paths in
diagnostics are shown relative to it.

## serve

Parses `DIR`, serves the site on `http://127.0.0.1:<port>` (default `3000`) and watches
`DIR` recursively for changes to `.md` files and for files and directories created,
removed or renamed, outside hidden directories, re-parsing and notifying open pages on each change.
Diagnostics are printed to stderr at start-up and after every re-parse, one per line as
`<file>:<line>: <message>`. Runs until interrupted. Exit code `2` when the port cannot be
bound or `DIR` cannot be read.

## build

Parses `DIR` once and writes every route of the full site into `OUT`, creating it when
missing and overwriting files it writes without deleting anything else. `--base-path`
prefixes all links and asset URLs, for hosting under a sub-path such as `/trackit`;
it defaults to `/`. `--customer <id>` writes the customer build of that one project
instead. Diagnostics are printed to stderr. Exit code `0` even with diagnostics, `2` when
`DIR` cannot be read, `OUT` cannot be written or `--customer` names an unknown project.

## check

Parses `DIR` and prints diagnostics to stderr. Exit code `0` when there are none, `1`
when there are any, `2` when `DIR` cannot be read. This is the gate before publishing:
`trackit check && trackit build --out public`.

## Common behaviour

- `--help` and `--version` on every command.
- All output except the served pages goes to stderr; stdout stays empty so the binary
  composes in scripts.
