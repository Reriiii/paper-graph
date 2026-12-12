//! The HTML shell and application routes.

use leptos::prelude::*;
use leptos_meta::{MetaTags, Stylesheet, Title, provide_meta_context};
use leptos_router::{
    ParamSegment, StaticSegment,
    components::{A, ParentRoute, Route, Router, Routes},
};

use crate::{
    components::banner::{BannerStatus, StatusBanner},
    pages::{
        AskPage, GraphPage, LibraryPage, NotFoundPage, NotesPage, PaperPage, SearchPage,
        SettingsPage, TopicPage, TopicsPage,
    },
};

/// Renders the HTML document around the application.
pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <AutoReload options=options.clone()/>
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

/// Renders the application layout and its routes.
#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    view! {
        <Title text="paper-graph"/>
        <Stylesheet id="leptos" href="/pkg/paper-graph.css"/>
        <Router>
            <header class="site-header">
                <nav class="site-nav" aria-label="Main navigation">
                    <A href="/" exact=true attr:class="site-name">"paper-graph"</A>
                    <A href="/settings" exact=true>"Settings"</A>
                </nav>
            </header>
            <main class="site-main">
                <StatusBanner status=BannerStatus::default()/>
                <Routes fallback=NotFoundPage>
                    <Route path=StaticSegment("") view=TopicsPage/>
                    <ParentRoute path=(StaticSegment("topics"), ParamSegment("id")) view=TopicPage>
                        <Route path=StaticSegment("") view=LibraryPage/>
                        <Route path=StaticSegment("library") view=LibraryPage/>
                        <Route path=StaticSegment("ask") view=AskPage/>
                        <Route path=StaticSegment("graph") view=GraphPage/>
                        <Route path=StaticSegment("search") view=SearchPage/>
                        <Route path=StaticSegment("notes") view=NotesPage/>
                    </ParentRoute>
                    <Route path=(StaticSegment("papers"), ParamSegment("id")) view=PaperPage/>
                    <Route path=StaticSegment("settings") view=SettingsPage/>
                </Routes>
            </main>
        </Router>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use leptos_router::location::RequestUrl;

    use super::*;

    fn render(path: &str) -> String {
        Owner::new().with(|| {
            provide_context(RequestUrl::new(path));
            view! { <App/> }.to_html()
        })
    }

    #[test]
    fn standalone_pages_render_in_the_shell() {
        for (path, heading) in [
            ("/", "Topics"),
            ("/papers/321?passage=987", "Paper "),
            ("/settings", "Settings &amp; Usage"),
        ] {
            let html = render(path);
            assert!(html.contains(&format!("<h1>{heading}")), "{path}: {html}");
            assert!(html.contains("aria-label=\"Main navigation\""), "{path}");
            assert!(!html.contains("class=\"status-banner\""), "{path}");
            if path.starts_with("/papers/") {
                assert!(html.contains("321"), "{path}: {html}");
            }
        }
    }

    #[test]
    fn topic_routes_render_one_navigation_with_the_selected_tab_current() {
        for (path, slug, title) in [
            ("/topics/42", "library", "Library"),
            ("/topics/42/library", "library", "Library"),
            ("/topics/42/ask", "ask", "Ask"),
            ("/topics/42/graph", "graph", "Graph"),
            ("/topics/42/search", "search", "Search"),
            ("/topics/42/notes", "notes", "Notes"),
        ] {
            let html = render(path);
            assert!(
                html.contains("<h1>Topic ") && html.contains("42"),
                "{path}: {html}"
            );
            assert!(
                html.contains(&format!("<h2>{title}</h2>")),
                "{path}: {html}"
            );
            assert_eq!(
                html.matches("aria-label=\"Topic navigation\"").count(),
                1,
                "{path}"
            );
            assert_eq!(html.matches("aria-current=\"page\"").count(), 1, "{path}");
            assert!(
                html.contains(&format!(
                    "href=\"/topics/42/{slug}\" aria-current=\"page\">{title}</a>"
                )),
                "{path}: {html}"
            );
        }
    }

    #[test]
    fn malformed_ids_and_unknown_paths_show_friendly_fallbacks() {
        for (path, heading) in [
            ("/topics/not-a-number/ask", "Topic not found"),
            ("/papers/9223372036854775808", "Paper not found"),
            ("/topics/42/unknown", "Page not found"),
        ] {
            let html = render(path);
            assert!(
                html.contains(&format!("<h1>{heading}</h1>")),
                "{path}: {html}"
            );
            assert!(html.contains("Back to topics"), "{path}: {html}");
            assert!(!html.contains("aria-label=\"Topic navigation\""), "{path}");
        }
    }
}
