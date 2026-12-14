//! Workspace pane and tool route contracts.
#![cfg(feature = "ssr")]

mod support;

use domain::values::TopicName;
use store::topics::TopicRepo;
use support::{TestApp, TestResult};

#[tokio::test]
async fn topic_entries_publish_named_tools_and_each_tool_links_back_to_chat() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic = TopicRepo::new(app.state.db.clone())
        .create(TopicName::new("Workspace")?, None)
        .await?;
    let tools = [
        ("search", "Search passages"),
        ("graph", "Connection graph"),
        ("notes", "Notes"),
        ("notes?tool=summary", "Summarize paper"),
        ("notes?tool=compare", "Compare papers"),
        ("notes?tool=overview", "Topic overview"),
    ];
    for entry in [format!("/topics/{topic}"), format!("/topics/{topic}/ask")] {
        let response = app.get(&entry).await?;
        let html = response.text()?;
        assert!(html.contains("aria-label=\"Workspace panes\""));
        assert_eq!(html.matches("role=\"separator\"").count(), 2);
        for side in ["Sources", "Tools"] {
            assert!(html.contains(&format!("aria-label=\"Resize {side}\"")));
            assert!(html.contains(&format!("aria-label=\"Hide {side}\"")));
        }
        assert!(!html.contains("class=\"back-link\""));
        for pane in ["sources", "chat", "tools"] {
            assert!(html.contains(&format!("aria-controls=\"workspace-{pane}\"")));
            assert!(html.contains(&format!("aria-labelledby=\"workspace-{pane}-title\"")));
        }
        for (route, label) in tools {
            let href = format!("href=\"/topics/{topic}/{route}\"");
            let (_, link) = html.split_once(&href).ok_or("missing tool link")?;
            let (link, _) = link.split_once("</a>").ok_or("unclosed tool link")?;
            assert!(link.contains(label), "missing link label {label}");
        }
    }
    for route in tools
        .map(|(route, _)| route)
        .into_iter()
        .chain(["library", "search?mode=keyword"])
    {
        let response = app.get(&format!("/topics/{topic}/{route}")).await?;
        assert!(response.status.is_success(), "{route}");
        let html = response.text()?;
        let (_, nav) = html
            .split_once("aria-label=\"Topic navigation\"")
            .ok_or("missing topic navigation")?;
        let (nav, _) = nav.split_once("</nav>").ok_or("unclosed navigation")?;
        assert!(nav.contains("aria-label=\"Navigation labels\""));
        let (_, chat) = nav
            .split_once(&format!("href=\"/topics/{topic}\""))
            .ok_or("missing chat link")?;
        let (chat, _) = chat.split_once("</a>").ok_or("unclosed chat link")?;
        assert!(chat.contains("aria-label=\"Back to Chat\""));
        assert_eq!(nav.matches("aria-current=\"page\"").count(), 1);
    }
    assert!(app.stub_model.requests().is_empty());
    Ok(())
}
