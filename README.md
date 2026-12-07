# trackit

trackit turns a directory of Markdown files into a time-tracking and budget dashboard.
One binary serves it live, builds it as a static site, or checks the files for mistakes.

## Markdown layout

```
<root>/
  acme-import/              one project: a directory with project.md
    project.md              front matter (budget, people, rates) and the scope
    features/
      parser.md             one feature: tasks as headings, time logs as list items
```

```markdown
# Parser
estimate: 4h

## Tokeniser
estimate: 8h
done: 2026-09-05

- 2026-09-03 09:00-12:30 @bart Tokeniser for the quoted-field dialect
- 2026-09-04 2h30 Edge cases around embedded newlines
```

The full grammar is in [docs/specs/data-format.md](docs/specs/data-format.md).

## Commands

`DIR` is the root of the tracked tree and defaults to the current directory.

```
trackit serve [--port <n>] [DIR]                                 # live dashboard, reloads on change
trackit build --out <OUT> [--base-path <path>] [--customer <id>] [DIR]   # static site
trackit check [DIR]                                              # print diagnostics, exit 1 if any
```

```
trackit serve --port 8080 examples
trackit build --out public --base-path /trackit examples
trackit build --out status --customer acme-import examples
trackit check examples
```

## Build

```
rustup target add wasm32-unknown-unknown
cargo install cargo-leptos
```

Development build and tests:

```
cargo leptos build
cargo test --features ssr
```

Build the binary with `cargo leptos`: a plain `cargo build` yields pages whose charts do
not hydrate.

The release binary embeds the client bundle:

```
cargo leptos build --release --frontend-only
cargo leptos build --release --server-only
```

The result is `target/release/trackit`. For a fully static binary, add the musl target
(`rustup target add x86_64-unknown-linux-musl`) and set the target for the second step:

```
cargo leptos build --release --frontend-only
LEPTOS_BIN_TARGET_TRIPLE=x86_64-unknown-linux-musl cargo leptos build --release --server-only
```

The result is `target/x86_64-unknown-linux-musl/release/trackit`.

## Examples

`examples/` holds a sample tree that exercises every construct of the format:
`trackit serve examples`.
