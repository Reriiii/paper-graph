//! Offline integrity checks for the Transformer grounding fixtures.

use std::{collections::HashSet, error::Error, fs, path::Path};

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureSet {
    case: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    question: String,
    #[serde(default)]
    expect_cited: Vec<Anchor>,
    top_k: Option<usize>,
    #[serde(default)]
    must_refuse: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Anchor {
    source: String,
    contains: String,
}

#[test]
fn transformer_cases_reference_verbatim_anchors_and_cover_refusals() -> Result<(), Box<dyn Error>> {
    let fixture_dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/grounding/transformers");
    let cases_file = fixture_dir.join("cases.toml");
    let source_dir = fixture_dir.join("sources");
    let manifest = fs::read_to_string(&cases_file)
        .map_err(|error| format!("reading {}: {error}", cases_file.display()))?;
    let fixtures: FixtureSet = toml::from_str(&manifest)?;

    let mut ids = HashSet::new();
    let mut cited = 0;
    let mut refusals = 0;
    for case in &fixtures.case {
        let id = &case.id;
        assert!(
            !id.trim().is_empty() && ids.insert(id),
            "invalid case id {id:?}"
        );
        assert!(!case.question.trim().is_empty(), "{id}: missing question");
        assert_ne!(case.top_k, Some(0), "{id}: top_k must be positive");
        if case.must_refuse {
            assert!(
                case.expect_cited.is_empty(),
                "{id}: a refusal has citation anchors"
            );
            refusals += 1;
            continue;
        }

        assert!(
            !case.expect_cited.is_empty(),
            "{id}: missing citation anchors"
        );
        cited += 1;
        for anchor in &case.expect_cited {
            let filename = Path::new(&anchor.source);
            assert_eq!(
                filename.file_name().and_then(|name| name.to_str()),
                Some(anchor.source.as_str()),
                "{id}: expected a filename within the sources directory",
            );
            let path = source_dir.join(filename);
            let source = fs::read_to_string(&path)
                .map_err(|error| format!("{id}: reading {}: {error}", path.display()))?;
            assert!(
                !anchor.contains.trim().is_empty() && source.contains(&anchor.contains),
                "{id}: anchor {:?} is missing from {}",
                anchor.contains,
                anchor.source,
            );
        }
    }

    assert!(
        cited >= 10,
        "expected at least 10 cited cases, found {cited}"
    );
    assert!(
        refusals >= 3,
        "expected at least 3 refusal cases, found {refusals}"
    );
    Ok(())
}
