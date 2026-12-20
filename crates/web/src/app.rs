//! The HTML shell and application routes.

use leptos::prelude::*;
use leptos_meta::{MetaTags, Stylesheet, Title, provide_meta_context};
use leptos_router::{
    ParamSegment, StaticSegment,
    components::{A, ParentRoute, Route, Router, Routes},
};

use crate::{
    components::{
        banner::{BannerStatus, StatusBanner},
        icon::{BrandMark, Glyph, Icon},
    },
    pages::{
        GraphPage, LibraryPage, NotFoundPage, NotesPage, PaperPage, SearchPage, SettingsPage,
        TopicPage, TopicsPage, WorkspacePage,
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
                <meta name="color-scheme" content="dark"/>
                <meta name="theme-color" content="#121315"/>
                <link rel="icon" type="image/svg+xml" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Crect width='24' height='24' rx='5' fill='%23343639'/%3E%3Cpath d='M5 17 14 6l5 10' fill='none' stroke='%23f2f3f5' stroke-width='1.6'/%3E%3Cpath d='M5 17h.01M14 6h.01M19 16h.01' stroke='%23f2f3f5' stroke-linecap='round' stroke-width='3'/%3E%3C/svg%3E"/>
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
                        <BrandMark/>"Paper Graph"
                    </a>
                    <nav class="site-nav" aria-label="Main navigation">
                        <A href="/" exact=true attr:title="Topics">
                            <Icon glyph=Glyph::Folder/><span>"Topics"</span>
                        </A>
                        <A href="/settings" exact=true attr:title="Settings">
                            <Icon glyph=Glyph::Settings/><span>"Settings"</span>
                        </A>
                    </nav>
                    </div>
                </header>
                <main class="site-main" id="main-content" tabindex="-1">
                    <StatusBanner status=BannerStatus::default()/>
                    <Routes fallback=NotFoundPage>
                        <Route path=StaticSegment("") view=TopicsPage/>
                        <ParentRoute path=(StaticSegment("topics"), ParamSegment("id")) view=TopicPage>
                            <Route path=StaticSegment("") view=WorkspacePage/>
                            <Route path=StaticSegment("library") view=LibraryPage/>
                            <Route path=StaticSegment("ask") view=WorkspacePage/>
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

#[cfg(test)]
#[cfg(feature = "ssr")]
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
    fn topic_workspace_has_the_same_panes_at_both_entry_points() {
        for path in ["/topics/42", "/topics/42/ask?paper=7"] {
            let html = render(path);
            for pane in ["sources", "chat", "tools"] {
                assert!(
                    html.contains(&format!("id=\"workspace-{pane}\"")),
                    "{path}: {html}"
                );
            }
        }
    }

    fn current_link<'a>(html: &'a str, navigation: &str) -> &'a str {
        let label = format!("aria-label=\"{navigation}\"");
        assert_eq!(html.matches(&label).count(), 1, "{navigation}");
        let nav = html
            .split_once(&label)
            .and_then(|(_, rest)| rest.split_once("</nav>"))
            .map(|(nav, _)| nav)
            .unwrap_or_else(|| panic!("missing or unclosed {navigation}"));
        let mut current = nav
            .split("</a>")
            .filter(|link| link.contains("aria-current=\"page\""));
        let link = current
            .next()
            .unwrap_or_else(|| panic!("no current link in {navigation}"));
        assert!(
            current.next().is_none(),
            "multiple current links in {navigation}"
        );
        link
    }

    #[test]
    fn topic_routes_render_one_navigation_with_the_selected_tab_current() {
        for (path, slug, title) in [
            ("/topics/42/library", "library", "Library"),
            ("/topics/42/graph", "graph", "Graph"),
            ("/topics/42/graph?view=evidence", "graph", "Graph"),
            ("/topics/42/search", "search", "Search"),
            ("/topics/42/notes", "notes", "Notes"),
        ] {
            let html = render(path);
            assert!(
                html.contains("<h1>Topic ") && html.contains("42"),
                "{path}: {html}"
            );
            assert!(html.contains(&format!(">{title}</h2>")), "{path}: {html}");
            let current = current_link(&html, "Topic navigation");
            assert!(
                current.contains(&format!("href=\"/topics/42/{slug}\""))
                    && current.contains(&format!("aria-label=\"{title}\""))
                    && current.contains(&format!("<span>{title}</span>")),
                "{path}: {html}"
            );
        }
    }

    #[test]
    fn graph_navigation_marks_only_the_requested_view_current() {
        for (path, label) in [
            ("/topics/42/graph", "Paper connections"),
            ("/topics/42/graph?view=evidence", "Evidence"),
        ] {
            let html = render(path);
            let current = current_link(&html, "Graph views");
            assert!(current.contains(&format!("href=\"{path}\"")), "{current}");
            assert!(current.contains(&format!(">{label}")), "{current}");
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
