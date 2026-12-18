//! Exact fields in a captioned, rectangular table with an explicit end.
use super::ResultSet;

pub(crate) struct TablePlan {
    label: String,
    operation: Operation,
}

enum Operation {
    Count,
    List(String),
    Value {
        column: String,
        key: String,
    },
    Total(String),
    Extreme {
        key: String,
        column: String,
        highest: bool,
    },
}

impl TablePlan {
    pub(super) fn parse(question: &str) -> Option<Self> {
        let (request, number) = question.rsplit_once(" in table ")?;
        if number.is_empty() || number.len() > 8 || !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let operation = if request == "how many rows are" {
            Operation::Count
        } else if let Some(field) = request.strip_prefix("list all ") {
            Operation::List(field.to_owned())
        } else if let Some(field) = request.strip_prefix("what is the total ") {
            Operation::Total(field.to_owned())
        } else if let Some(request) = request.strip_prefix("what is the ") {
            let (column, key) = request.split_once(" for ")?;
            Operation::Value {
                column: column.into(),
                key: key.into(),
            }
        } else {
            let (key, measure) = request.strip_prefix("which ")?.split_once(" has the ")?;
            let (direction, column) = measure.split_once(' ')?;
            let highest = match direction {
                "highest" => true,
                "lowest" => false,
                _ => return None,
            };
            Operation::Extreme {
                key: key.into(),
                column: column.into(),
                highest,
            }
        };
        Some(Self {
            label: format!("table {number}"),
            operation,
        })
    }

    pub(super) fn matches(&self, line: &str) -> bool {
        let line = line.trim().trim_start_matches('#').trim_start();
        line.split_once(':')
            .map_or(line, |(name, _)| name)
            .trim()
            .eq_ignore_ascii_case(&self.label)
    }

    // PDF extraction repeats the caption and column names on each row.
    // The missing rows of a partial grid are unknowable, so only direct
    // lookups can use this representation.
    fn labelled<'a>(&self, text: &'a str, caption: &str) -> Option<ResultSet<'a>> {
        let Operation::Value { column, key } = &self.operation else {
            return None;
        };
        let mut found = None;
        let mut lines = text.split_inclusive('\n');
        while let Some(line) = lines.next() {
            if !self.matches(line) {
                continue;
            }
            if line.trim() != caption {
                return None;
            }
            let row = lines.next()?.trim();
            if row.len() > 300 || !row.contains(" | ") {
                return None;
            }
            let mut fields = row.split(" | ");
            let (_, entity) = fields.next()?.split_once(": ")?;
            if !entity.eq_ignore_ascii_case(key) {
                continue;
            }
            let mut value = None;
            for field in fields {
                let (header, cell) = field.split_once(": ")?;
                if header.eq_ignore_ascii_case(column) && value.replace(cell).is_some() {
                    return None;
                }
            }
            let value = value?.trim();
            if found.is_some() || value.is_empty() {
                return None;
            }
            let needle = format!("{caption}\n{row}");
            let start = text.find(&needle)?;
            let quote = text.get(start..start.checked_add(needle.len())?)?;
            found = Some(ResultSet {
                value: value.to_owned(),
                proof: vec![quote],
            });
        }
        found
    }

    pub(super) fn read<'a>(&self, text: &'a str) -> Option<ResultSet<'a>> {
        let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        let caption = lines.find(|line| self.matches(line))?;
        let head = lines.next()?;
        if !head.starts_with('|') {
            return self.labelled(text, caption);
        }
        let headers = cells(head)?;
        let mut names = std::collections::HashSet::new();
        if headers
            .iter()
            .any(|name| !names.insert(name.to_ascii_lowercase()))
        {
            return None;
        }
        let separator = cells(lines.next()?)?;
        if separator.len() != headers.len()
            || separator.iter().any(|s| {
                let dashes = s.trim_matches(':');
                dashes.len() < 3 || !dashes.chars().all(|c| c == '-')
            })
        {
            return None;
        }
        let mut proof = vec![caption, head];
        let mut rows = Vec::new();
        let mut keys = std::collections::HashSet::new();
        loop {
            let line = lines.next()?;
            if line.eq_ignore_ascii_case("end table")
                || line
                    .strip_prefix('#')
                    .is_some_and(|s| s.trim_start_matches('#').starts_with(' '))
            {
                proof.push(line);
                break;
            }
            let row = cells(line)?;
            let key = row.first()?.to_ascii_lowercase();
            if rows.len() >= 64
                || row.len() != headers.len()
                || matches!(
                    key.as_str(),
                    "total" | "subtotal" | "average" | "mean" | "overall"
                )
                || !keys.insert(key)
            {
                return None;
            }
            proof.push(line);
            rows.push(row);
        }
        if rows.is_empty() || lines.any(|l| self.matches(l)) {
            return None;
        }
        let field = |name: &str| headers.iter().position(|h| h.eq_ignore_ascii_case(name));
        let value = match &self.operation {
            Operation::Count => rows.len().to_string(),
            Operation::List(name) => {
                let index = field(name).or_else(|| field(name.strip_suffix('s')?))?;
                rows.iter()
                    .map(|row| row.get(index).copied())
                    .collect::<Option<Vec<_>>>()?
                    .join("; ")
            }
            Operation::Value { column, key } => {
                let row = rows
                    .iter()
                    .find(|row| row.first().is_some_and(|s| s.eq_ignore_ascii_case(key)))?;
                row.get(field(column)?)?.to_string()
            }
            Operation::Total(name) => {
                let index = field(name)?;
                if index == 0 {
                    return None;
                }
                rows.iter()
                    .try_fold(0_u64, |sum, row| {
                        sum.checked_add(row.get(index)?.parse::<u64>().ok()?)
                    })?
                    .to_string()
            }
            Operation::Extreme {
                key,
                column,
                highest,
            } => {
                let index = field(column)?;
                if field(key)? != 0 || index == 0 {
                    return None;
                }
                let mut ranked = Vec::new();
                let mut percent = None;
                for row in &rows {
                    let raw = *row.get(index)?;
                    let has_percent = raw.ends_with('%');
                    if percent
                        .replace(has_percent)
                        .is_some_and(|old| old != has_percent)
                    {
                        return None;
                    }
                    let literal = raw.strip_suffix('%').unwrap_or(raw);
                    let number = crate::reasoning::Rate::read(literal)?;
                    ranked.push((number, *row.first()?));
                }
                ranked.sort_unstable();
                if *highest {
                    ranked.reverse();
                }
                let (best, key) = ranked.first()?;
                if ranked.get(1).is_some_and(|(next, _)| next == best) {
                    return None;
                }
                key.to_string()
            }
        };
        Some(ResultSet { value, proof })
    }
}

fn cells(line: &str) -> Option<Vec<&str>> {
    if line.len() > 1024 {
        return None;
    }
    let cells: Vec<_> = line
        .strip_prefix('|')?
        .strip_suffix('|')?
        .split('|')
        .map(str::trim)
        .collect();
    ((2..=16).contains(&cells.len())
        && cells
            .iter()
            .all(|cell| !cell.is_empty() && !cell.contains(['[', ']', '<', '>', '`', '\\'])))
    .then_some(cells)
}
