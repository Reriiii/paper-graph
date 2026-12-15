//! Prepare copies of saved benchmark outputs for scoring.

use serde_json::Value;
use std::{
    env,
    error::Error,
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, BufWriter, Write},
};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [mode, input, output] = args.as_slice() else {
        return Err(
            "Usage: benchmark_prepare <qasper|scholar> <input.jsonl> <new-output.jsonl>".into(),
        );
    };
    let field = if mode == "qasper" {
        "/predicted_answer"
    } else if mode == "scholar" {
        "/input/output"
    } else {
        return Err("Expected qasper or scholar".into());
    };
    // create_new protects the original predictions and any earlier normalized run.
    let mut writer = BufWriter::new(
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(output)?,
    );
    let mut changed = 0;
    for line in BufReader::new(File::open(input)?).lines() {
        let mut row: Value = serde_json::from_str(&line?)?;
        let answer = row.pointer_mut(field).ok_or("Missing answer field")?;
        let text = answer.as_str().ok_or("Expected a string answer")?;
        let normalized = if mode == "qasper" {
            direct_boolean(text).map(str::to_owned)
        } else {
            Some(align_citations(text))
        };
        if let Some(value) = normalized.filter(|value| value != text) {
            *answer = Value::String(value);
            changed += 1;
        }
        if mode == "scholar" {
            // Previous attribution decisions refer to the original sentence boundaries.
            let object = row.as_object_mut().ok_or("Expected a JSON object")?;
            object.remove("metrics");
            object.remove("decisions");
        }
        serde_json::to_writer(&mut writer, &row)?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    println!("Changed {changed} answers.");
    Ok(())
}

fn direct_boolean(text: &str) -> Option<&'static str> {
    let text = text.trim_start();
    let lead = text.strip_prefix("**").unwrap_or(text);
    for (word, output) in [("yes", "Yes"), ("no", "No")] {
        let Some(prefix) = lead.get(..word.len()) else {
            continue;
        };
        let rest = lead.get(word.len()..)?;
        if prefix.eq_ignore_ascii_case(word)
            && (rest.is_empty()
                || rest.starts_with(['.', ',', '!', ';', ':', '–', '—'])
                || (lead != text
                    && rest.strip_prefix("**").is_some_and(|tail| {
                        tail.is_empty()
                            || tail.starts_with(char::is_whitespace)
                            || tail.starts_with(['.', ',', '!', ';', ':'])
                    })))
        {
            return Some(output);
        }
    }
    None
}

fn align_citations(mut input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    while let Some(index) = input.find(['.', '!', '?']) {
        let Some((before, after)) = input.split_at_checked(index) else {
            break;
        };
        let Some((punctuation, remainder)) = after.split_at_checked(1) else {
            break;
        };
        output.push_str(before);
        let mut tail = remainder.trim_start_matches([' ', '\t']);
        if tail.len() == remainder.len() {
            // The export only rewrites citations separated by horizontal space.
            output.push_str(punctuation);
            input = remainder;
            continue;
        }
        let mut markers = Vec::new();
        while let Some((group, rest)) = tail.strip_prefix('[').and_then(|s| s.split_once(']')) {
            if rest.starts_with('(')
                || !group
                    .split(',')
                    .map(str::trim)
                    .all(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
            {
                break;
            }
            markers.extend(group.split(',').map(str::trim));
            tail = rest.trim_start_matches([' ', '\t']);
            input = rest;
        }
        if markers.is_empty() {
            output.push_str(punctuation);
            input = remainder;
        } else {
            for marker in markers {
                output.push_str(" [");
                output.push_str(marker);
                output.push(']');
            }
            output.push_str(punctuation);
        }
    }
    output.push_str(input);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_answer_keeps_explanations_out_of_qasper_export() {
        assert_eq!(direct_boolean("Yes. Explanation."), Some("Yes"));
        assert_eq!(direct_boolean(" **No** [S1]."), Some("No"));
        assert_eq!(direct_boolean("No studies used the dataset."), None);
        assert_eq!(direct_boolean("Nobody did."), None);
    }

    #[test]
    fn citation_stays_with_the_preceding_claim() {
        let raw = "α improved. [0, 1] β fell! [2] [3]\n\nThird [4].";
        let normalized = "α improved [0] [1]. β fell [2] [3]!\n\nThird [4].";
        assert_eq!(align_citations(raw), normalized);
        assert_eq!(align_citations(normalized), normalized);
        assert_eq!(
            align_citations("See Figure 2. [3](link)"),
            "See Figure 2. [3](link)"
        );
        assert_eq!(align_citations("A line.\n[2] Next"), "A line.\n[2] Next");
    }
}
