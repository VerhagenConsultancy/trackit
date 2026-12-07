//! The page for unknown routes.

use super::Site;
use leptos::prelude::*;

/// A "Not found" heading and a link back to the start page.
pub fn page(site: &Site) -> AnyView {
    view! {
        <h1>Not found</h1>
        <p><a href=site.href("/")>Back to the start page</a></p>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::SiteMode;
    use crate::web::tests::{examples, render, site};

    #[test]
    fn links_home_through_base() {
        let s = site(examples(), SiteMode::Full, "/trackit");
        let html = render(|| page(&s));
        assert!(html.contains("<h1>Not found</h1>"), "{html}");
        assert!(html.contains(r#"href="/trackit/""#), "{html}");
    }
}
