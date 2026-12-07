# Architecture

trackit is one Rust binary. It parses a directory tree of Markdown into an in-memory
model, renders that model as HTML pages, and either serves those pages live or writes
them to disk as a static site.

```
Markdown tree ──parse──▶ Model ──render──▶ pages ──▶ serve (live, watched)
                                                └──▶ build (static directory)
```

## Language and toolchain

- **Rust**, stable channel, edition 2024. The release binary is built for
  `x86_64-unknown-linux-musl` so it is fully static.
- **cargo-leptos** drives builds: it compiles the server binary and the client WebAssembly
  bundle in one step and provides the development loop.
  **Consequence:** the crate has `ssr` and `hydrate` cargo features; code that only exists
  on one side is gated on them. Nothing may be assumed to compile for both targets.

## Web framework

- **Leptos 0.8** in server-side-rendering mode with **islands**. Every page is rendered to
  HTML on the server. Only components marked as islands (the charts) ship to the browser
  and hydrate; everything else is plain HTML, and navigation is ordinary page loads.
  Pages are complete without WebAssembly.
  **Consequence:** an island receives everything it shows as serialisable props. The
  model never reaches the browser, and no component may rely on client-side routing or
  server functions, so the static site behaves exactly like the live one.
- **leptos_meta** for titles and head elements.
- **wasm-bindgen** exports the client entry point that hydrates the islands, and
  **console_error_panic_hook** routes client panics to the browser console. Both are
  compiled only with the `hydrate` feature.
- **Axum** owns routing and serves everything: each route is an Axum handler that renders
  a Leptos page, serves an embedded asset or a project's attached file, or streams the
  live-reload events. The `build` command enumerates every route from the model, sends each as an
  in-process request to that same router and writes the response to a file.
  **Consequence:** every route must be enumerable from the model without a request, and
  all links are generated through one helper that applies the base path.
- **tower** supplies `oneshot`, which sends the build command's in-process requests to the
  router.
- **percent-encoding** escapes ids in generated links and decodes them when mapping a
  route to a file path.
- **any_spawner**, Leptos' task executor, is set to tokio when the router is created.
  **Consequence:** the router is created and used inside a tokio runtime, in tests too.
- **rust-embed** embeds the compiled client bundle and stylesheet into the server binary.
  **Consequence:** `trackit serve` needs no files besides the binary and the tracked
  directory; the `site/` output of cargo-leptos is a build intermediate, not a runtime
  dependency, and the client bundle is built before the server binary.

## Charts

- **leptos-chartistry** renders the burn-down charts as SVG inside islands, so the chart
  is in the server HTML and gains hover tooltips once hydrated.
  **Consequence:** chart series are plain `Vec`s of per-day points computed in the model
  and passed as props; no chart-specific data shaping belongs in the model.

## Parsing

- **pulldown-cmark** parses Markdown. Task headings, field blocks and time-log list items
  are extracted from its event stream; scope and task prose are rendered to HTML with it.
  **Consequence:** the grammar in `data-format.md` is defined in terms of Markdown
  structure (headings, list items, paragraphs), never raw line matching.
- **serde-saphyr** deserialises YAML front matter through **serde**. Structured input
  (front matter) and island props go through serde derives.
- **chrono** for dates, durations, ISO weeks and the build-time "today".

## Watching and live reload

- **notify** with **notify-debouncer-full** watches the tracked directory recursively.
  A change re-parses the whole tree; the model is small enough that incremental parsing
  is not worth its complexity.
- Browsers hold a server-sent event stream to the server, built with **futures-util**; a
  new model triggers a page reload message. The reload script is only emitted while
  serving, never in a static build.
  **Consequence:** a graceful shutdown waits for open responses, so the server must end
  every stream when it stops.

## Command line

- **clap** (derive) for the `serve`, `build` and `check` subcommands.
- **anyhow** for error propagation in the command layer.

## Testing

- Unit tests sit next to the parsing and model code. Integration tests run the parser
  over `examples/` and assert totals, diagnostics and burn-down series.
- Rendering is tested by building `examples/` to a temporary directory and checking that
  expected routes exist and contain expected figures. Malformed input lives under
  `tests/fixtures/`, so `examples/` stays free of diagnostics.
