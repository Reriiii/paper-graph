//! Recover printed values from two-series stacked percentage charts.

use super::{BlockKind, TextBlock};

type Pixel = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bar {
    left: u32,
    right: u32,
}

impl Bar {
    fn center(self) -> u32 {
        self.left.midpoint(self.right)
    }

    fn width(self) -> u32 {
        self.right - self.left
    }
}

fn colored(rgb: Pixel) -> bool {
    let [r, g, b] = rgb;
    r.max(g).max(b).saturating_sub(r.min(g).min(b)) >= 65
}

fn similar(a: Pixel, b: Pixel) -> bool {
    a.into_iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 45)
}

fn bars_at(width: u32, y: u32, pixel: &impl Fn(u32, u32) -> Pixel) -> Vec<Bar> {
    let mut bars = Vec::new();
    let mut start = None;
    for x in 0..=width {
        if x < width && colored(pixel(x, y)) {
            start.get_or_insert(x);
        } else if let Some(left) = start.take()
            && (8..=width / 8).contains(&(x - left))
        {
            bars.push(Bar { left, right: x });
        }
    }
    bars
}

fn boxes(regions: &[TextBlock]) -> impl Iterator<Item = (&str, [u32; 4])> {
    regions.iter().filter_map(|block| match block.kind {
        BlockKind::OcrRegion { bounds, .. } => Some((block.text.as_str(), bounds)),
        _ => None,
    })
}

/// Coordinates use the original raster. Reading is injected so geometry can be unit-tested.
pub(super) fn recover(
    regions: &[TextBlock],
    width: u32,
    height: u32,
    pixel: impl Fn(u32, u32) -> Pixel,
    mut read: impl FnMut([u32; 4], bool) -> Option<String>,
) -> Vec<TextBlock> {
    let mut result = || -> Option<Vec<TextBlock>> {
        if !(320..=2400).contains(&width) || !(240..=2400).contains(&height) {
            return None;
        }
        let mut numeric: Vec<_> = boxes(regions)
            .filter(|(text, _)| text.trim().parse::<u8>().is_ok_and(|value| value <= 100))
            .map(|(_, [_, top, _, bottom])| top.midpoint(bottom))
            .collect();
        numeric.sort_unstable();
        let mut bands = Vec::new();
        while let Some((&first, rest)) = numeric.split_first() {
            let count = rest.partition_point(|y| y.saturating_sub(first) <= height / 45) + 1;
            if count >= 6 {
                bands.push(numeric[count / 2]);
            }
            numeric.drain(..count);
        }
        let [upper, lower] = bands.as_slice() else {
            return None;
        };
        if lower - upper < height / 10 {
            return None;
        }
        let sample_y = |y: u32| y.saturating_add(height / 34).min(height - 1);
        let bars = bars_at(width, sample_y(*upper), &pixel);
        let bottom_bars = bars_at(width, sample_y(*lower), &pixel);
        if !(6..=24).contains(&bars.len())
            || bars.len() != bottom_bars.len()
            || !bars
                .iter()
                .zip(&bottom_bars)
                .all(|(top, bottom)| top.center().abs_diff(bottom.center()) <= 4)
            || !bars.windows(3).all(|window| {
                let [a, b, c] = window else {
                    return false;
                };
                (b.center() - a.center()).abs_diff(c.center() - b.center()) <= 6
                    && a.width().abs_diff(b.width()) <= 5
            })
        {
            return None;
        }
        let first = bars.first()?.center();
        let upper_color = pixel(first, sample_y(*upper));
        let lower_color = pixel(first, sample_y(*lower));
        if similar(upper_color, lower_color)
            || !bars.iter().all(|bar| {
                similar(upper_color, pixel(bar.center(), sample_y(*upper)))
                    && similar(lower_color, pixel(bar.center(), sample_y(*lower)))
            })
        {
            return None;
        }
        let legend = |color: Pixel| -> Option<(&str, [u32; 4])> {
            let mut candidates = boxes(regions).filter(|(text, [left, top, _, bottom])| {
                text.chars().filter(|c| c.is_alphabetic()).take(12).count() == 12
                    && *bottom < *upper
                    && (left.saturating_sub(width / 24)..left.saturating_sub(2))
                        .any(|x| similar(color, pixel(x, top.midpoint(*bottom))))
            });
            let first = candidates.next()?;
            candidates.next().is_none().then_some(first)
        };
        let (upper_label, upper_box) = legend(upper_color)?;
        let (lower_label, lower_box) = legend(lower_color)?;
        if upper_box == lower_box || upper_box[1].abs_diff(lower_box[1]) > height / 35 {
            return None;
        }
        let title = boxes(regions)
            .filter(|(text, r)| {
                r[3] < upper_box[1]
                    && r[2] - r[0] >= width / 4
                    && text.chars().any(char::is_alphabetic)
            })
            .max_by_key(|(_, r)| r[1])?
            .0;
        // Find the common baseline from the bottom series' color at each bar center.
        let baseline = |x| (sample_y(*lower)..height).find(|y| !similar(lower_color, pixel(x, *y)));
        let bottom = baseline(first)?;
        if !bars
            .iter()
            .all(|bar| baseline(bar.center()).is_some_and(|y| y.abs_diff(bottom) <= 5))
        {
            return None;
        }
        let pitch = bars.get(1)?.center() - first;
        let label_width = pitch / 2;
        let number_pad = height / 51;
        let read_value =
            |read: &mut dyn FnMut([u32; 4], bool) -> Option<String>, bar: Bar, y: u32| {
                read(
                    [
                        bar.left + 1,
                        y.saturating_sub(number_pad),
                        bar.right - 1,
                        (y + number_pad).min(height),
                    ],
                    true,
                )?
                .trim()
                .trim_end_matches('%')
                .parse::<u8>()
                .ok()
                .filter(|value| *value <= 100)
            };
        let mut rows = Vec::new();
        let label_top = bottom + height / 200;
        let bottom_of_label = (bottom + height / 38).min(height);
        let next_bottom = (bottom + height / 23).min(height);
        let dark = |x, y| pixel(x, y).into_iter().all(|c| c < 150);
        let gutter = |mid: u32| {
            let margin = (pitch / 6).max(1);
            (mid.saturating_sub(margin)..=(mid + margin).min(width - 1))
                .min_by_key(|&x| {
                    (
                        (label_top..next_bottom).filter(|y| dark(x, *y)).count(),
                        x.abs_diff(mid),
                    )
                })
                .unwrap_or(mid)
        };
        let boundaries = std::iter::once(first.saturating_sub(label_width))
            .chain(bars.windows(2).filter_map(|pair| {
                let [a, b] = pair else {
                    return None;
                };
                Some(gutter(a.center().midpoint(b.center())))
            }))
            .chain(
                bars.last()
                    .map(|bar| (bar.center() + label_width).min(width)),
            )
            .collect::<Vec<_>>();
        for (bar, bounds) in bars.into_iter().zip(boundaries.windows(2)) {
            let &[left, right] = bounds else {
                return None;
            };
            let a = read_value(&mut read, bar, *upper);
            let b = read_value(&mut read, bar, *lower);
            let (Some(a), Some(b)) = (a, b) else {
                return None;
            };
            if u16::from(a) + u16::from(b) != 100 {
                return None;
            }
            let mut label = read([left, label_top, right, bottom_of_label], false)?;
            // A second line is only read when there is visible dark ink.
            if (bottom_of_label..next_bottom).any(|y| {
                (left + 3..right.saturating_sub(3))
                    .filter(|x| dark(*x, y))
                    .take(3)
                    .count()
                    == 3
            }) {
                label.push(' ');
                label.push_str(read([left, bottom_of_label, right, next_bottom], false)?.trim());
            }
            let label = label.trim();
            if !(2..=42).contains(&label.len())
                || !label
                    .chars()
                    .all(|ch| ch.is_alphabetic() || matches!(ch, ' ' | '-' | '\''))
                || rows
                    .iter()
                    .any(|(prior, _, _): &(String, u8, u8)| prior.eq_ignore_ascii_case(label))
            {
                return None;
            }
            rows.push((label.to_owned(), a, b));
        }
        let block = |label: &str, idx: usize| {
            let mut values: Vec<_> = rows
                .iter()
                .map(|(name, a, b)| (name, if idx == 0 { a } else { b }))
                .collect();
            values.sort_by_key(|(_, value)| std::cmp::Reverse(**value));
            let rows = values
                .into_iter()
                .map(|(name, value)| format!("{name}: {value}%"))
                .collect::<Vec<_>>();
            TextBlock {
                kind: BlockKind::ChartSeries,
                text: format!(
                    "Chart: {}\nSeries: {}\n{}",
                    title.trim(),
                    label.trim(),
                    rows.join(" | ")
                ),
            }
        };
        Some(vec![block(upper_label, 0), block(lower_label, 1)])
    };
    result().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_printed_values_with_aligned_bars_and_rejects_incomplete_series() {
        let red = [228, 10, 34];
        let orange = [240, 120, 15];
        let white = [255; 3];
        let span = |text: &str, bounds| TextBlock {
            kind: BlockKind::OcrRegion {
                paint_order: 0,
                bounds,
            },
            text: text.into(),
        };
        let mut spans = vec![
            span("Local opinions by country", [30, 35, 240, 50]),
            span("Local parks are important", [32, 62, 153, 72]),
            span("Other spaces are important", [198, 62, 344, 72]),
        ];
        for index in 0..6 {
            let x = 29 + 50 * index;
            spans.push(span("50", [x, 115, x + 9, 125]));
            spans.push(span("50", [x, 185, x + 9, 195]));
        }
        let pixel = |x, y| {
            if (62..=72).contains(&y) && (19..=26).contains(&x) {
                red
            } else if (62..=72).contains(&y) && (184..=192).contains(&x) {
                orange
            } else if (25..325).contains(&x) && (x - 25) % 50 < 20 {
                match y {
                    104..=156 => red,
                    157..=235 => orange,
                    _ => white,
                }
            } else {
                white
            }
        };
        let read = |[x, y, _, _]: [u32; 4], numeric| {
            let labels = ["Able", "Beta", "Charlie", "Delta", "Echo", "Foxtrot"];
            if numeric {
                Some(
                    if x < 50 {
                        if y < 140 { "60" } else { "40" }
                    } else {
                        "50"
                    }
                    .into(),
                )
            } else {
                labels.get(x as usize / 50).map(|label| (*label).to_owned())
            }
        };
        let charts = recover(&spans, 360, 300, pixel, read);
        assert_eq!(charts.len(), 2);
        assert!(
            charts
                .iter()
                .any(|chart| chart.text.contains("Able: 60% |"))
        );
        let bad = |bounds: [u32; 4], numeric| {
            if numeric && bounds[0] > 200 {
                Some("51".into())
            } else {
                read(bounds, numeric)
            }
        };
        assert!(recover(&spans, 360, 300, pixel, bad).is_empty());
    }
}
