#![forbid(unsafe_code)]
use std::{collections::BTreeMap, fs};
type R<T> = Result<T, Box<dyn std::error::Error>>;
#[derive(Copy, Clone)]
struct Points {
    gold: usize,
    one: usize,
    three: usize,
    five: usize,
    ten: usize,
    rr: f64,
}
fn main() -> R<()> {
    let mut all = BTreeMap::new();
    let scores = fs::read_to_string("metrics.csv")?;
    for line in scores.lines() {
        let parts = line.split(',').collect::<Vec<_>>();
        if let ["metric", paper, q, name, n, h1, h3, h5, h10, rr] = parts.as_slice() {
            let p = Points {
                gold: n.parse()?,
                one: h1.parse()?,
                three: h3.parse()?,
                five: h5.parse()?,
                ten: h10.parse()?,
                rr: rr.parse()?,
            };
            if p.gold == 0
                || p.one > 1
                || p.one > p.three
                || p.three > p.five
                || p.five > p.ten
                || p.ten > p.gold
            {
                return Err("invalid hits".into());
            }
            let m = all.entry(*name).or_insert_with(BTreeMap::new);
            if m.insert((*paper, *q), p).is_some() {
                return Err("duplicate ID".into());
            }
        }
    }
    let base = all.get("rrf").ok_or("missing baseline")?;
    println!(
        "model,n,top1,top3,top5,top10,gold_at5,gold_at10,total_gold,macro_recall5_pct,mrr10,all_gold5,gained5,lost5"
    );
    for name in [
        "cf", "co", "gg", "cf_co", "cf_gg", "co_gg", "rrf", "cfr", "cor", "single",
    ] {
        let m = all.get(name).ok_or("missing arm")?;
        let mut add = 0;
        let mut lost = 0;
        for (key, x) in m {
            let b = base.get(key).ok_or("unmatched")?;
            if name == "single"
                && all
                    .get("cf")
                    .and_then(|r| r.get(key))
                    .is_none_or(|p| p.ten != x.ten)
            {
                return Err("wrong Cloudflare candidates".into());
            }
            if b.gold != x.gold || (["cfr", "cor"].contains(&name) && b.ten != x.ten) {
                return Err("inconsistent candidate pool".into());
            }
            add += usize::from(x.five > 0 && b.five == 0);
            lost += usize::from(x.five == 0 && b.five > 0);
        }
        let sum = |f: fn(&Points) -> usize| m.values().map(f).sum::<usize>();
        let avg = |f: fn(&Points) -> f64| m.values().map(f).sum::<f64>() / m.len() as f64;
        println!(
            "{name},{},{},{},{},{},{},{},{},{:.2},{:.4},{},{add},{lost}",
            m.len(),
            sum(|x| x.one),
            sum(|x| usize::from(x.three > 0)),
            sum(|x| usize::from(x.five > 0)),
            sum(|x| usize::from(x.ten > 0)),
            sum(|x| x.five),
            sum(|x| x.ten),
            sum(|x| x.gold),
            100. * avg(|x| x.five as f64 / x.gold as f64),
            avg(|x| x.rr),
            sum(|x| usize::from(x.five == x.gold))
        );
    }
    Ok(())
}
