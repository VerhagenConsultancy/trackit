//! The HTML document around every page.

use super::{Site, SiteMode};
use crate::format::date;
use leptos::prelude::*;
use leptos_meta::MetaTags;

/// The complete document: head with stylesheet and hydration scripts, a
/// header, `body` in `<main>`, a footer and, when live reload is on, the
/// reload client.
pub fn shell(site: Site, options: LeptosOptions, title: String, body: AnyView) -> impl IntoView {
    let header = match site.mode {
        SiteMode::Full => view! { <a href=site.href("/")>trackit</a> }.into_any(),
        SiteMode::Customer => site
            .model
            .projects
            .first()
            .map(|p| p.name.clone())
            .unwrap_or_default()
            .into_any(),
    };
    let built = (!site.reload).then(|| format!("Built {}", date(site.today)));
    let reload = site
        .reload
        .then(|| view! { <script inner_html=reload_script(&site.base)></script> });
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <title>{title}</title>
                <link rel="stylesheet" href=site.href("/pkg/app.css")/>
                <HydrationScripts options islands=true root=site.base.clone()/>
                <MetaTags/>
            </head>
            <body>
                <header>{header}</header>
                <main>{body}</main>
                <footer>{built}</footer>
                {reload}
            </body>
        </html>
    }
}

/// Reloads the page on any message from the event stream at
/// `<base>/__reload`, and when the stream comes back after dropping: a
/// restarted server may serve different pages. The browser reconnects by
/// itself.
fn reload_script(base: &str) -> String {
    // A Rust string literal is a valid JS string literal; `<` is escaped so
    // the base cannot close the script element.
    let base = format!("{base:?}").replace('<', "\\u003c");
    format!(
        "(function () {{\n\
         const events = new EventSource({base} + '/__reload');\n\
         let dropped = false;\n\
         events.onmessage = () => location.reload();\n\
         events.onerror = () => {{ dropped = true; }};\n\
         events.onopen = () => {{ if (dropped) location.reload(); }};\n\
         }})();"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::SiteMode;
    use crate::web::tests::{examples, render, site};
    use leptos::config::Env;

    fn options() -> LeptosOptions {
        LeptosOptions::builder()
            .output_name("app")
            .site_root("site")
            .site_pkg_dir("pkg")
            .env(Env::PROD)
            .build()
    }

    fn document(s: Site) -> String {
        render(|| {
            shell(
                s,
                options(),
                "Overview".into(),
                view! { <p>body</p> }.into_any(),
            )
            .into_any()
        })
    }

    #[test]
    fn full_static_document() {
        let html = document(site(examples(), SiteMode::Full, "/trackit"));
        assert!(html.starts_with("<!DOCTYPE html>"), "{html}");
        assert!(
            html.contains(r#"href="/trackit/pkg/app.css""#),
            "{html}"
        );
        assert!(
            html.contains(r#"<a href="/trackit/">trackit</a>"#),
            "{html}"
        );
        assert!(html.contains("<main><p>body</p></main>"), "{html}");
        assert!(html.contains("Built 2026-10-09"), "{html}");
        assert!(!html.contains("__reload"), "{html}");
    }

    #[test]
    fn customer_header_and_reload() {
        let model = examples().customer_view("acme-import").unwrap();
        let s = Site {
            reload: true,
            ..site(model, SiteMode::Customer, "")
        };
        let html = document(s);
        assert!(html.contains("Acme import module"), "{html}");
        assert!(!html.contains(">trackit</a>"), "{html}");
        assert!(html.contains("/__reload"), "{html}");
        assert!(!html.contains("Built "), "{html}");
    }
}
