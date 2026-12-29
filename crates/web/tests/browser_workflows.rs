//! Offline data for testing citation reading, history, and upload recovery in a browser.

#![cfg(feature = "ssr")]

mod support;

use domain::{
    chat::ConversationView,
    enums::{MessageRole, MetadataSource, Outcome, PaperStatus, ReferenceSource},
    error::ENCRYPTED_PDF_MESSAGE,
    ids::{ConversationId, TopicId},
    values::{ConnectionLabel, TopicName},
};
use extract::pdf::{BlockKind, ExtractedDocument, ExtractedPage, TextBlock};
use llm::stub::StubLanguageModel;
use store::{
    connections::ConnectionRepo,
    conversations::{CitationParent, ConversationRepo, NewCitation},
    papers::{NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    references::{NewReference, ReferenceRepo},
    topics::TopicRepo,
};
use support::{TestApp, TestResult, fixtures_dir};
use tokio::{fs, net::TcpListener};

const CLAIM: &str = "Shaded sampling plots retained more soil moisture.";
const QUOTE: &str = "The shaded plots retained 18 percent more soil moisture.";
const REMOVED_CLAIM: &str = "Earlier sampling used a different sensor.";
const REMOVED_QUOTE: &str = "The pilot survey used a handheld sensor.";

async fn seed(app: &TestApp, graph_fixture: bool) -> TestResult<(TopicId, ConversationId)> {
    let db = &app.state.db;
    let topics = TopicRepo::new(db.clone());
    let topic = topics
        .create(TopicName::new("Soil moisture study")?, None)
        .await?;
    let papers = PaperRepo::new(db.clone());
    let title = "Field measurements of soil moisture across shaded and open sampling plots";
    let paper = papers
        .insert(NewPaper::new(
            title,
            PaperStatus::Processing,
            MetadataSource::Pdf,
        ))
        .await?;
    topics.add_paper(topic, paper).await?;
    papers.set_status(paper, PaperStatus::Ready, None).await?;

    let pages: Vec<_> = (1..=16)
        .map(|number| ExtractedPage {
            number,
            blocks: vec![TextBlock {
                text: if number == 1 {
                    QUOTE.to_owned()
                } else if number == 2 {
                    "We reuse the open plot protocol [1] for moisture readings.".into()
                } else {
                    format!("Soil moisture was recorded at sampling station {number}.")
                },
                kind: BlockKind::Body,
            }],
        })
        .collect();
    let mut offset = 0;
    let passages = pages
        .iter()
        .map(|page| {
            let text = page
                .blocks
                .iter()
                .map(|block| block.text.as_str())
                .collect::<String>();
            let start = offset;
            let end = start + i64::try_from(text.chars().count())?;
            offset = end + 2;
            Ok(NewPassage {
                ordinal: i64::from(page.number) - 1,
                page_start: i64::from(page.number),
                page_end: i64::from(page.number),
                char_start: start,
                char_end: end,
                section: None,
                text,
                is_reference: false,
            })
        })
        .collect::<Result<Vec<_>, std::num::TryFromIntError>>()?;
    let document = ExtractedDocument {
        info: Default::default(),
        page_count: pages.len() as u32,
        pages,
        reference_start: None,
    };
    let extracted = app.state.data_dir.join("extracted");
    fs::create_dir_all(&extracted).await?;
    fs::write(
        extracted.join(format!("{paper}.json")),
        serde_json::to_vec(&document)?,
    )
    .await?;
    let ids = PassageRepo::new(db.clone())
        .replace_for_paper(paper, passages)
        .await?;
    let passage = ids
        .first()
        .copied()
        .ok_or("missing citation fixture passage")?;

    let mut open_work = NewPaper::new(
        "Open plot moisture survey",
        PaperStatus::Processing,
        MetadataSource::Pdf,
    );
    open_work.openalex_id = Some("W123".into());
    let open_plots = papers.insert(open_work).await?;
    topics.add_paper(topic, open_plots).await?;
    let open_plot_quote = "Open plots dried sooner after the afternoon rainfall.";
    let open_passages = PassageRepo::new(db.clone())
        .replace_for_paper(
            open_plots,
            vec![NewPassage {
                ordinal: 0,
                page_start: 1,
                page_end: 1,
                char_start: 0,
                char_end: i64::try_from(open_plot_quote.len())?,
                section: None,
                text: open_plot_quote.into(),
                is_reference: false,
            }],
        )
        .await?;
    fs::write(
        extracted.join(format!("{open_plots}.json")),
        serde_json::to_vec(&ExtractedDocument {
            info: Default::default(),
            page_count: 1,
            pages: vec![ExtractedPage {
                number: 1,
                blocks: vec![TextBlock {
                    text: open_plot_quote.into(),
                    kind: BlockKind::Body,
                }],
            }],
            reference_start: None,
        })?,
    )
    .await?;
    papers
        .set_status(open_plots, PaperStatus::Ready, None)
        .await?;

    let ref_entry = |ordinal, id: &str, text: &str| NewReference {
        ordinal,
        raw_text: text.to_owned(),
        doi: None,
        arxiv_id: None,
        openalex_id: Some(id.to_owned()),
        title_guess: None,
        first_author_guess: None,
        year_guess: None,
        source: ReferenceSource::Parsed,
    };
    let references = ReferenceRepo::new(db.clone());
    references
        .replace_for_paper(
            paper,
            vec![
                ref_entry(1, "W123", "Open plot moisture survey"),
                ref_entry(2, "W456", "Field measurement protocol"),
            ],
        )
        .await?;

    if graph_fixture {
        let open_passage = *open_passages.first().ok_or("missing open plot passage")?;
        PassageRepo::new(db.clone())
            .set_embeddings(&[(passage, vec![0.1; 512]), (open_passage, vec![0.1; 512])])
            .await?;
        ConnectionRepo::new(db.clone())
            .add(
                topic,
                paper,
                open_plots,
                ConnectionLabel::new("Method comparison")?,
                Some("Compare shading across both plots.".into()),
                false,
            )
            .await?;
    }
    references
        .replace_for_paper(
            open_plots,
            vec![ref_entry(1, "W456", "Protocol for field measurement")],
        )
        .await?;

    let isolated = papers
        .insert(NewPaper::new(
            "Hillside wind measurements",
            PaperStatus::Processing,
            MetadataSource::Pdf,
        ))
        .await?;
    topics.add_paper(topic, isolated).await?;
    let hillside = "The hillside wind experiment used portable weather stations.";
    PassageRepo::new(db.clone())
        .replace_for_paper(
            isolated,
            vec![NewPassage {
                ordinal: 0,
                page_start: 1,
                page_end: 1,
                char_start: 0,
                char_end: i64::try_from(hillside.len())?,
                section: None,
                text: hillside.into(),
                is_reference: false,
            }],
        )
        .await?;
    papers
        .set_status(isolated, PaperStatus::Ready, None)
        .await?;

    for (title, reason) in [
        ("Password-protected field notes", ENCRYPTED_PDF_MESSAGE),
        ("Interrupted survey upload", "Processing was interrupted."),
    ] {
        let failed = papers
            .insert(NewPaper::new(
                title,
                PaperStatus::Processing,
                MetadataSource::Pdf,
            ))
            .await?;
        topics.add_paper(topic, failed).await?;
        papers
            .set_status(failed, PaperStatus::Failed, Some(reason.to_owned()))
            .await?;
    }

    let conversations = ConversationRepo::new(db.clone());
    let first = conversations
        .create(topic, vec![paper], "Compare shaded plots".into())
        .await?;
    conversations
        .append_message(
            first,
            MessageRole::User,
            "What did the plots show?".into(),
            None,
            vec![],
        )
        .await?;
    let message = conversations
        .append_message(
            first,
            MessageRole::Assistant,
            format!("{CLAIM} [S1]\n\n{REMOVED_CLAIM} [S2]"),
            Some(Outcome::Answered),
            vec![],
        )
        .await?;
    conversations
        .add_citations(
            CitationParent::Message(message),
            vec![
                NewCitation {
                    marker: "S1".into(),
                    passage_id: Some(passage),
                    snapshot_paper_title: title.into(),
                    snapshot_page: "1".into(),
                    snapshot_quote: QUOTE.into(),
                },
                NewCitation {
                    marker: "S2".into(),
                    passage_id: None,
                    snapshot_paper_title: "Pilot field survey".into(),
                    snapshot_page: "3".into(),
                    snapshot_quote: REMOVED_QUOTE.into(),
                },
            ],
        )
        .await?;
    conversations
        .create(topic, vec![], "Review measurement methods".into())
        .await?;
    Ok((topic, first))
}

#[tokio::test]
async fn fixture_exposes_saved_and_live_citations_and_distinct_pdf_recovery() -> TestResult {
    let app = TestApp::builder().build()?;
    let (topic, conversation) = seed(&app, false).await?;
    let ask = app.get(&format!("/topics/{topic}/ask")).await?;
    let html = ask.text()?;
    assert!(html.contains("Compare shaded plots"));
    assert!(html.contains("Review measurement methods"));
    let saved = app
        .post_json(
            "/api/get_conversation",
            &serde_json::json!({"conversation_id": conversation}),
        )
        .await?
        .json::<ConversationView>()?;
    let answer = saved.messages.last().ok_or("missing fixture answer")?;
    assert!(answer.content.contains(CLAIM));
    let [live, removed] = answer.citations.as_slice() else {
        return Err("expected a live citation and a removed source".into());
    };
    assert_eq!(live.quote, QUOTE);
    assert_eq!(removed.quote, REMOVED_QUOTE);
    assert!(live.passage_id.is_some());
    assert!(removed.passage_id.is_none());
    let paper = live.paper_id.ok_or("missing fixture paper")?;
    let passage = live.passage_id.ok_or("missing fixture passage")?;
    let preview = app
        .get(&format!("/files/preview/{paper}/{passage}"))
        .await?;
    assert_eq!(preview.status, axum::http::StatusCode::SEE_OTHER);
    assert_eq!(
        preview.headers[axum::http::header::LOCATION],
        format!("/papers/{paper}?passage={passage}&view=passage&pdf=unavailable")
    );
    let wrong_paper = app.get(&format!("/files/preview/9999/{passage}")).await?;
    assert_eq!(wrong_paper.status, axum::http::StatusCode::NOT_FOUND);
    let page = app
        .get(&format!("/papers/{paper}?passage={passage}"))
        .await?;
    assert!(page.text()?.contains("id=\"selected-passage\""));
    assert!(page.text()?.contains("On this paper"));
    let embedded = app
        .get(&format!("/papers/{paper}?passage={passage}&view=passage"))
        .await?;
    let html = embedded.text()?;
    assert!(html.contains("class=\"paper-embedded\""));
    assert!(html.contains("aria-label=\"Extracted paper text\""));
    assert!(html.contains("id=\"selected-passage\""));
    assert!(!html.contains("On this paper"));
    let fallback = app
        .get(&format!(
            "/papers/{paper}?passage={passage}&view=passage&pdf=unavailable"
        ))
        .await?;
    let html = fallback.text()?;
    assert!(html.contains("The original PDF is unavailable."));
    assert!(html.contains("id=\"selected-passage\""));
    let library = app.get(&format!("/topics/{topic}/library")).await?;
    let html = library.text()?;
    let (_, encrypted) = html
        .split_once("Password-protected field notes")
        .ok_or("missing encrypted paper")?;
    let (encrypted, other) = encrypted
        .split_once("Interrupted survey upload")
        .ok_or("missing interrupted paper")?;
    assert!(encrypted.contains("Add unlocked PDF"));
    assert!(!encrypted.contains(">Retry</button>"));
    assert!(other.contains(">Retry</button>"));
    Ok(())
}

/// Run with the current cargo-leptos build and stop the server after browser verification.
#[tokio::test]
#[ignore = "serves an isolated workspace for interactive browser checks"]
async fn serve_browser_fixture() -> TestResult {
    let site_root = fixtures_dir().join("../target/site").canonicalize()?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let allow_chat = std::env::var("PAPER_GRAPH_BROWSER_CHAT").as_deref() == Ok("1");
    let graph_fixture = std::env::var("PAPER_GRAPH_BROWSER_GRAPH").as_deref() == Ok("1");
    let model = if graph_fixture {
        use serde_json::json;
        let row = |paper_id, text, source| {
            json!({
                "paper_id":paper_id, "cells":{
                    "Method": {"text":text,"sources":[source]},
                    "Dataset or study population":"NOT_REPORTED",
                    "Evaluation measure":"NOT_REPORTED",
                    "Findings":"NOT_REPORTED",
                    "Evaluation conditions":"NOT_REPORTED"
                }
            })
        };
        StubLanguageModel::new()
            .with_json(json!({"rows":[row(1, "The study measures soil moisture.", "S1"), row(2,"The study surveys open plots.","S2")]}))
            .with_stream(["The topic contains measurements from the selected papers [S1]."]).with_json(support::review(&[("The topic contains measurements from the selected papers", "moisture")]))
    } else {
        StubLanguageModel::new()
            .with_stream([
                "The papers report soil moisture ",
                "at sampling stations [S1].",
            ])
            .with_json(support::review(&[(
                "The papers report soil moisture at sampling stations",
                "moisture",
            )]))
            .with_stream([
                "The study includes measurements ",
                "from shaded plots [S1].",
            ])
            .with_json(support::review(&[(
                "The study includes measurements from shaded plots",
                "moisture",
            )]))
            .with_stream(["The saved follow-up reports soil moisture [S1]."])
            .with_json(support::review(&[(
                "The saved follow-up reports soil moisture",
                "moisture",
            )]))
    };
    let app = TestApp::builder()
        .settings(|settings| settings.server.port = i64::from(address.port()))
        .site_root(site_root)
        .openai_key_configured(allow_chat)
        .stub_model(model)
        .build()?
        .with_runner()
        .await?;
    let (topic, _) = seed(&app, graph_fixture).await?;
    if std::env::var("PAPER_GRAPH_BROWSER_METADATA").as_deref() == Ok("1") {
        let papers = PaperRepo::new(app.state.db.clone());
        let topics = TopicRepo::new(app.state.db.clone());
        for (number, title) in [(1, "Metadata-only survey"), (2, "Metadata-only follow-up")] {
            let mut paper =
                NewPaper::new(title, PaperStatus::MetadataOnly, MetadataSource::Identifier);
            paper.doi = Some(format!("10.1234/browser-fixture-{number}").parse()?);
            topics.add_paper(topic, papers.insert(paper).await?).await?;
        }
    }
    println!("Browser fixture http://{address}/topics/{topic} (scripted chat: {allow_chat})");
    axum::serve(listener, app.router.clone())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
