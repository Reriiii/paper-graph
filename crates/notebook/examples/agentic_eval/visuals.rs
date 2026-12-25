//! Public dev images, selected by the pinned dataset, never by a reference answer.
use super::{Article, Figure, RunError, Section};
use domain::ids::TopicId;
use llm::traits::LanguageModel;
use std::{fs, path::Path};

pub(super) const ROOT: &str = "data/benchmarks/qasper/train_dev_figures_and_tables/dev";

fn png(root: &Path, paper: &str, file: &str) -> Result<String, RunError> {
    if paper.starts_with('.')
        || paper.is_empty()
        || !paper.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        || !file.ends_with(".png")
        || file.starts_with('.')
        || !file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
    {
        return Err("invalid dev image path".into());
    }
    let dir = root.join(paper);
    for folder in [root, dir.as_path()] {
        if !fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink()) {
            return Err(format!("Missing or unsafe dev folder {}", folder.display()).into());
        }
    }
    let path = dir.join(file);
    let (image, _) = super::images::read_png(&path)
        .ok_or_else(|| format!("Invalid or missing dev PNG {}", path.display()))?;
    Ok(image)
}

pub(super) fn check(root: &Path, paper: &str, figures: &[Figure]) -> Result<usize, RunError> {
    for fig in figures {
        png(root, paper, &fig.file)?;
        if fig.caption.trim().is_empty() {
            return Err("missing image caption".into());
        }
    }
    Ok(figures.len())
}

fn section(fig: &Figure, text: &str) -> Section {
    let caption = fig.caption.trim();
    Section {
        section_name: Some(caption.into()),
        paragraphs: text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| format!("{caption}\n{line}"))
            .collect(),
    }
}

pub(super) async fn attach(
    model: &dyn LanguageModel,
    topic: TopicId,
    paper: &str,
    article: &mut Article,
    verified: &mut Vec<String>,
    mut progress: impl FnMut(usize, &str) -> Result<(), RunError>,
) -> Result<(), RunError> {
    for (i, fig) in article.figures_and_tables.iter().enumerate() {
        progress(i + 1, &fig.file)?;
        let image = png(Path::new(ROOT), paper, &fig.file)?;
        let prompt = "Read all visible table rows or figure labels. Use one line per row, repeating the column headings with each value, separated by |. Preserve units and group names. Omit interpretations.";
        if let Some(text) = notebook::visual::inspect_nvidia(model, topic, &image, prompt).await? {
            let source = section(fig, &text);
            if source.paragraphs.len() > 256
                || source.paragraphs.iter().map(String::len).sum::<usize>() > 128 * 1024
            {
                return Err("too many visual rows".into());
            }
            article.full_text.push(source);
            verified.push(fig.file.clone());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_paths_and_verified_rows() -> Result<(), RunError> {
        let dir = std::env::temp_dir().join(format!(
            "dev-png-{}",
            time::OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        fs::create_dir(&dir)?;
        fs::create_dir(dir.join("12"))?;
        let file = dir.join("12/test.png");
        assert!(png(&dir, "12", "test.png").is_err());
        assert!(png(&dir, "..", "test.png").is_err());
        assert!(png(&dir, "12", "../test.png").is_err());
        fs::write(&file, b"wrong")?;
        assert!(png(&dir, "12", "test.png").is_err());
        fs::write(&file, b"\x89PNG\r\n\x1a\nfixture")?;
        let fig = Figure {
            file: "test.png".into(),
            caption: "Table 1: Scores".into(),
        };
        let figs = [fig];
        assert_eq!(check(&dir, "12", &figs)?, 1);
        fs::remove_file(file)?;
        fs::remove_dir(dir.join("12"))?;
        fs::remove_dir(dir)?;
        let section = section(&figs[0], "A | F1 42\nB | F1 54");
        let (_, labels) = super::super::document("Intro".into(), vec![section], &figs)?;
        assert_eq!(
            labels
                .iter()
                .filter(|(_, _, s)| s == "FLOAT SELECTED: Table 1: Scores")
                .count(),
            2
        );
        Ok(())
    }
}
