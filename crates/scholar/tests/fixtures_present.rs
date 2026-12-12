use std::{fs, path::Path};

use serde_json::Value;

const OPENALEX_ATTENTION: &str = "openalex-work-arxiv-1706.03762.json";
const CROSSREF_NOT_FOUND: &str = "crossref-not-found.json";

fn read_fixture(name: &str) -> Result<Vec<u8>, String> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/scholar");
    fs::read(directory.join(name)).map_err(|error| format!("could not read {name}: {error}"))
}

#[test]
fn recorded_fixtures_are_nonempty_and_json_bodies_parse() -> Result<(), String> {
    for name in [
        "arxiv-1706.03762.atom.xml",
        "arxiv-1810.04805.atom.xml",
        "arxiv-not-found.atom.xml",
        "openalex-work-N19-1423.json",
        OPENALEX_ATTENTION,
        "openalex-not-found.json",
        "crossref-work-N19-1423.json",
        CROSSREF_NOT_FOUND,
    ] {
        let body = read_fixture(name)?;
        assert!(!body.is_empty(), "{name} is empty");

        if name == CROSSREF_NOT_FOUND {
            assert_eq!(body, b"Resource not found.", "unexpected body in {name}");
        } else if name.ends_with(".json") {
            serde_json::from_slice::<Value>(&body)
                .map_err(|error| format!("could not parse {name}: {error}"))?;
        }
    }
    Ok(())
}

#[test]
fn openalex_attention_fixture_has_arxiv_pdf_in_another_oa_location() -> Result<(), String> {
    let body = read_fixture(OPENALEX_ATTENTION)?;
    let work: Value = serde_json::from_slice(&body)
        .map_err(|error| format!("could not parse {OPENALEX_ATTENTION}: {error}"))?;
    let locations = work
        .get("locations")
        .and_then(Value::as_array)
        .ok_or("OpenAlex Attention fixture is missing the locations array")?;

    assert_eq!(
        work.pointer("/best_oa_location/pdf_url"),
        Some(&Value::Null)
    );
    assert!(locations.iter().any(|location| {
        location.get("is_oa").and_then(Value::as_bool) == Some(true)
            && location.get("pdf_url").and_then(Value::as_str)
                == Some("https://arxiv.org/pdf/1706.03762")
    }));
    Ok(())
}
