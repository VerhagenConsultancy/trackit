//! The `trackit` command line: `serve`, `build` and `check`. Everything but
//! served pages goes to stderr.

use crate::input;
use crate::model::Model;
use crate::server::watch::watch;
use crate::server::{AppState, SiteConfig, router, static_site};
use crate::web::SiteMode;
use anyhow::Context;
use chrono::NaiveDate;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(clap::Parser)]
#[command(name = "trackit", version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(clap::Subcommand)]
pub enum Command {
    Serve {
        #[arg(long, default_value_t = 3000)]
        port: u16,
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    Build {
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "/")]
        base_path: String,
        #[arg(long)]
        customer: Option<String>,
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    Check {
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
}

/// Runs one command and returns its exit code: `0` success, `1` diagnostics
/// found by `check`, `2` when the command could not do its job.
pub fn run(cli: Cli) -> ExitCode {
    let dir = match &cli.command {
        Command::Serve { dir, .. } | Command::Build { dir, .. } | Command::Check { dir } => {
            dir.clone()
        }
    };
    if !dir.is_dir() {
        eprintln!("{}: not a directory", dir.display());
        return ExitCode::from(2);
    }
    if let Err(e) = std::fs::read_dir(&dir) {
        eprintln!("{}: {e}", dir.display());
        return ExitCode::from(2);
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("cannot start the runtime: {e}");
            return ExitCode::from(2);
        }
    };
    let model = load(&dir);
    match cli.command {
        Command::Check { .. } => {
            if model.all_diagnostics().is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Command::Serve { port, .. } => match runtime.block_on(serve(model, &dir, port)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e:#}");
                ExitCode::from(2)
            }
        },
        Command::Build {
            out,
            base_path,
            customer,
            ..
        } => {
            let base = normalise_base(&base_path);
            let (model, mode) = match customer {
                None => (model, SiteMode::Full),
                Some(id) => match model.customer_view(&id) {
                    Some(view) => (view, SiteMode::Customer),
                    None => {
                        eprintln!("unknown project {id}");
                        return ExitCode::from(2);
                    }
                },
            };
            let config = SiteConfig {
                base,
                mode,
                reload: false,
            };
            match runtime.block_on(static_site::build(model, config, &out)) {
                Ok(n) => {
                    eprintln!("Wrote {n} files to {}", out.display());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e:#}");
                    ExitCode::from(2)
                }
            }
        }
    }
}

/// Parses `dir` as of today and prints its diagnostics.
fn load(dir: &Path) -> Model {
    let model = input::load(dir, today());
    print_diagnostics(&model);
    model
}

/// Serves the full site on `127.0.0.1:<port>` until Ctrl-C, reloading open
/// pages whenever the tree under `dir` changes.
async fn serve(model: Model, dir: &Path, port: u16) -> anyhow::Result<()> {
    let state = AppState::new(
        model,
        SiteConfig {
            base: String::new(),
            mode: SiteMode::Full,
            reload: true,
        },
    );
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .with_context(|| format!("cannot bind 127.0.0.1:{port}"))?;
    let root = dir
        .canonicalize()
        .with_context(|| format!("cannot read {}", dir.display()))?;
    let _watcher = watch(root, state.clone(), tokio::runtime::Handle::current())
        .with_context(|| format!("cannot watch {}", dir.display()))?;
    eprintln!("Serving http://127.0.0.1:{port}/");
    axum::serve(listener, router(state.clone()))
        .with_graceful_shutdown(async move {
            tokio::signal::ctrl_c().await.ok();
            state.shut_down();
        })
        .await
        .context("server failed")
}

/// Prints every diagnostic to stderr, one `<file>:<line>: <message>` per line,
/// root diagnostics first.
pub fn print_diagnostics(model: &Model) {
    for d in model.all_diagnostics() {
        eprintln!("{d}");
    }
}

/// The local calendar date.
pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// The base path as the site uses it: `""` for the root, otherwise one
/// leading slash and no trailing slash.
pub fn normalise_base(s: &str) -> String {
    let trimmed = s.trim_matches('/');
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("/{trimmed}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_normalisation() {
        assert_eq!(normalise_base("/"), "");
        assert_eq!(normalise_base(""), "");
        assert_eq!(normalise_base("trackit"), "/trackit");
        assert_eq!(normalise_base("/trackit/"), "/trackit");
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_dir_exits_2() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("locked");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        let enforced = std::fs::read_dir(&dir).is_err();
        let code = enforced.then(|| {
            run(Cli {
                command: Command::Check { dir: dir.clone() },
            })
        });
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        if let Some(code) = code {
            assert_eq!(code, ExitCode::from(2));
        }
    }
}
