pub mod charts;

#[cfg(feature = "ssr")]
pub mod cli;

#[cfg(feature = "ssr")]
pub mod input;

#[cfg(feature = "ssr")]
pub mod model;

#[cfg(feature = "ssr")]
pub mod format;

#[cfg(feature = "ssr")]
pub mod server;

#[cfg(feature = "ssr")]
pub mod web;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_islands();
}
