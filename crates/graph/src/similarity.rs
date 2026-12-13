//! Paper-level cosine similarity with a strict degree limit on both endpoints.
use domain::ids::PaperId;
use std::collections::HashMap;
use store::passages::Passage;

/// Normalize the sum (equivalently, normalize the mean) of eligible vectors.
pub fn paper_vector(passages: &[Passage]) -> Option<Vec<f64>> {
    let mut sum = Vec::new();
    for v in passages
        .iter()
        .filter(|p| !p.is_reference)
        .filter_map(|p| p.embedding.as_ref())
    {
        if sum.is_empty() {
            sum.resize(v.len(), 0.0)
        }
        if v.len() != sum.len() {
            return None;
        }
        for (s, x) in sum.iter_mut().zip(v) {
            *s += f64::from(*x)
        }
    }
    let norm = sum.iter().map(|x| x * x).sum::<f64>().sqrt();
    if norm <= 0. || !norm.is_finite() {
        return None;
    }
    for s in &mut sum {
        *s /= norm
    }
    Some(sum)
}

/// Keep mutual top-k pairs. Break ties by paper ID for stable rebuilds.
pub fn strongest(
    vectors: &[(PaperId, Vec<f64>)],
    threshold: f64,
    k: usize,
) -> Vec<(PaperId, PaperId, f64)> {
    let mut pairs = Vec::new();
    for (i, (a, u)) in vectors.iter().enumerate() {
        for (b, v) in vectors.iter().skip(i + 1) {
            if a == b || u.len() != v.len() {
                continue;
            }
            let score = u
                .iter()
                .zip(v)
                .map(|(x, y)| x * y)
                .sum::<f64>()
                .clamp(-1., 1.);
            if score >= threshold {
                pairs.push(((*a).min(*b), (*a).max(*b), score))
            }
        }
    }
    pairs.sort_unstable_by(|a, b| {
        b.2.total_cmp(&a.2)
            .then_with(|| (a.0, a.1).cmp(&(b.0, b.1)))
    });
    let mut ranks = HashMap::new();
    pairs.retain(|&(a, b, _)| {
        let mut keep = true;
        for id in [a, b] {
            let rank = ranks.entry(id).or_insert(0usize);
            *rank += 1;
            keep &= *rank <= k;
        }
        keep
    });
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_endpoints_must_rank_each_other() {
        let v = vec![
            (PaperId::new(2), vec![0.8, 0.6]),
            (PaperId::new(1), vec![1., 0.]),
            (PaperId::new(3), vec![0.6, -0.8]),
        ];
        assert_eq!(
            strongest(&v, 0.55, 1),
            vec![(PaperId::new(1), PaperId::new(2), 0.8)]
        );
        assert!(strongest(&v, 0.9, 5).is_empty());
    }
}
