//! Ensures `site/pkg/`, the folder the server embeds the client bundle from,
//! exists before `cargo leptos build` has filled it.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    std::fs::create_dir_all("site/pkg").expect("cannot create site/pkg");
}
