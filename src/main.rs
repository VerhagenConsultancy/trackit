#[cfg(feature = "ssr")]
fn main() -> std::process::ExitCode {
    use clap::Parser;
    trackit::cli::run(trackit::cli::Cli::parse())
}

#[cfg(not(feature = "ssr"))]
fn main() {}
