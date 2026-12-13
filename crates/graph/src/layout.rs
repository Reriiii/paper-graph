//! Deterministic Fruchterman–Reingold layout. Coordinates are in SVG user units.
use domain::{dto::GraphNode, ids::PaperId};
use std::collections::HashMap;

const DISTANCE: f64 = 128.;
#[derive(Default)]
struct Point {
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
}

impl Point {
    fn delta(&self, other: &Self) -> (f64, f64, f64) {
        let x = self.x - other.x;
        let y = self.y - other.y;
        let d2 = x * x + y * y;
        if d2 < 0.01 {
            (0.1, 0., 0.01)
        } else {
            (x, y, d2)
        }
    }
    fn force(&mut self, other: &mut Self, x: f64, y: f64, strength: f64) {
        self.dx += x * strength;
        self.dy += y * strength;
        other.dx -= x * strength;
        other.dy -= y * strength;
    }
}

/// Seed unplaced papers near a neighbor or on a spiral, then relax the graph.
/// Existing positions keep a small movement budget. Pins are never displaced.
pub fn layout(nodes: &mut [GraphNode], pairs: &[(PaperId, PaperId)]) {
    let placed = |n: &GraphNode| n.pinned || n.x != 0. || n.y != 0.;
    let index: HashMap<_, _> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.paper_id, i))
        .collect();
    let links: Vec<_> = pairs
        .iter()
        .filter_map(|(a, b)| Some((*index.get(a)?, *index.get(b)?)))
        .collect();
    let mut neighbors = HashMap::new();
    for &(a, b) in &links {
        for (i, j) in [(a, b), (b, a)] {
            if let Some(neighbor) = nodes.get(j).filter(|n| placed(n)) {
                neighbors.entry(i).or_insert((neighbor.x, neighbor.y));
            }
        }
    }
    let incremental = nodes.iter().any(placed);
    let mut points: Vec<_> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let (x, y) = if placed(n) {
                (n.x, n.y)
            } else {
                let angle = (n.paper_id.get() as f64) * 2.399963229728653;
                let (x, y, r) = neighbors
                    .get(&i)
                    .map_or((0., 0., DISTANCE * (i as f64 + 1.).sqrt()), |&(x, y)| {
                        (x, y, DISTANCE)
                    });
                (x + r * angle.cos(), y + r * angle.sin())
            };
            Point {
                x,
                y,
                ..Point::default()
            }
        })
        .collect();

    let steps = if incremental { 14 } else { 48 };
    for step in (1..=steps).rev() {
        for i in 1..points.len() {
            let (left, right) = points.split_at_mut(i);
            let Some(a) = right.first_mut() else { continue };
            for b in left {
                let (x, y, d2) = a.delta(b);
                a.force(b, x, y, DISTANCE * DISTANCE / d2);
            }
        }
        for &(i, j) in &links {
            if let Ok([a, b]) = points.get_disjoint_mut([i, j]) {
                let (x, y, d2) = a.delta(b);
                a.force(b, x, y, -d2.sqrt() / DISTANCE);
            }
        }
        for (p, n) in points.iter_mut().zip(nodes.iter()) {
            if !n.pinned {
                let max = if placed(n) { 2. } else { 32. };
                let temp = max * f64::from(step) / f64::from(steps);
                p.dx -= 0.35 * p.x;
                p.dy -= 0.35 * p.y;
                let ratio = temp / p.dx.hypot(p.dy).max(temp);
                p.x += ratio * p.dx;
                p.y += ratio * p.dy;
            }
            p.dx = 0.;
            p.dy = 0.;
        }
    }
    for (p, n) in points.into_iter().zip(nodes) {
        n.x = p.x;
        n.y = p.y;
    }
}
