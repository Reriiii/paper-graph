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
                <meta name="color-scheme" content="light"/>
                <meta name="theme-color" content="#1b1c1e"/>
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
        <Title text="Paper Graph"/>
        <Stylesheet id="leptos" href="/pkg/paper-graph.css"/>
        <Router>
            <a class="skip-link" href="#main-content" target="_self">"Skip to content"</a>
            <div class="site-layout">
                <header class="site-header">
                    <div class="site-header-inner">
                    <a href="/" class="site-name">
                        <span class="brand-mark" aria-hidden="true"></span>"Paper Graph"
                    </a>
                    <nav class="site-nav" aria-label="Main navigation">
                        <A href="/" exact=true>
                            <span class="nav-icon nav-topics" aria-hidden="true"></span>"Topics"
                        </A>
                        <A href="/settings" exact=true>
                            <span class="nav-icon nav-settings" aria-hidden="true"></span>"Settings"
                        </A>
                    </nav>
                    </div>
                </header>
                <main class="site-main" id="main-content" tabindex="-1">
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
            </div>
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
        let html = render("/settings");
        assert!(html.contains("<h1>Settings &amp; Usage"), "{html}");
        assert!(html.contains("aria-label=\"Main navigation\""));
        assert!(!html.contains("class=\"status-banner\""));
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
            assert!(html.contains(&format!(">{title}</h2>")), "{path}: {html}");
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
