//! Workspace pane and tool route contracts.
#![cfg(feature = "ssr")]

mod support;

use domain::{
    enums::{MetadataSource, PaperStatus},
    values::TopicName,
};
use store::{
    papers::{NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    topics::TopicRepo,
};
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

#[tokio::test]
async fn chat_pair_bookmarks_show_the_requested_papers_without_creating_a_thread() -> TestResult {
    let app = TestApp::builder().build()?;
    let db = &app.state.db;
    let topics = TopicRepo::new(db.clone());
    let topic = topics.create(TopicName::new("Bookmarks")?, None).await?;
    let repo = PaperRepo::new(db.clone());
    let mut ids = Vec::new();
    for (title, status) in [
        ("Forest trial", PaperStatus::Ready),
        ("Field trial", PaperStatus::Ready),
        ("Archived trial", PaperStatus::Failed),
    ] {
        let id = repo
            .insert(NewPaper::new(
                title,
                PaperStatus::Processing,
                MetadataSource::Pdf,
            ))
            .await?;
        topics.add_paper(topic, id).await?;
        if status == PaperStatus::Ready {
            PassageRepo::new(db.clone())
                .replace_for_paper(
                    id,
                    vec![NewPassage {
                        ordinal: 0,
                        page_start: 1,
                        page_end: 1,
                        char_start: 0,
                        char_end: 11,
                        section: None,
                        text: "Trial notes".into(),
                        is_reference: false,
                    }],
                )
                .await?;
        }
        let failure = (status == PaperStatus::Failed).then(|| "Archived fixture".to_owned());
        repo.set_status(id, status, failure).await?;
        ids.push(id);
    }
    let [first, second, unavailable]: [_; 3] =
        ids.try_into().map_err(|_| "expected three papers")?;
    let valid = format!("/topics/{topic}/ask?paper={first}&paper={second}");
    for _ in 0..2 {
        let page = app.get(&valid).await?;
        assert!(page.text()?.contains("Forest trial · Field trial"));
    }
    let unavailable = app
        .get(&format!(
            "/topics/{topic}/ask?paper={first}&paper={unavailable}"
        ))
        .await?;
    assert!(
        unavailable
            .text()?
            .contains("Archived trial is unavailable")
    );
    let single = app
        .get(&format!("/topics/{topic}/ask?paper={first}"))
        .await?;
    assert!(!single.text()?.contains("graph-chat-sources"));
    assert!(
        store::conversations::ConversationRepo::new(db.clone())
            .list(topic)
            .await?
            .is_empty()
    );
    Ok(())
}
