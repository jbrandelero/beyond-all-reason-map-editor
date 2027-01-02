//! What features are worth to a builder, and the fields the game draws around them.
//! Follows BAR's features/*.lua and luaui/Widgets/gui_reclaim_field_highlight.lua.

use crate::doc::{Doc, Pack};
use crate::lua::{parse, Val};
use crate::noise::smooth;
use crate::terrain::cells;
use glam::{vec2, Vec2};
use std::collections::HashMap;

/// Features this close belong to the same field.
const NEAR: f32 = 300.0;
/// The game leaves out anything worth less than this.
const LEAST: f32 = 9.0;
/// Larger fields are cut into parts.
const LARGEST: f32 = 3000.0;

/// Metal and energy.
pub type Worth = [f32; 2];

/// A field of features that are worth reclaiming, for one resource.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub energy: bool,
    pub amount: f32,
    pub center: Vec2,
    pub outline: Vec<Vec2>,
}

/// Features that ship with the game.
fn builtin(name: &str) -> Worth {
    if let Some(w) = crate::flora::worth(name) {
        return w;
    }
    let end = |s: &str| s.chars().last().and_then(|c| c.to_digit(10)).unwrap_or(0);
    if let Some(n) = name.strip_prefix("treetype") {
        if n.parse::<u32>().is_ok_and(|n| n < 16) { [0.0, 250.0] } else { [0.0; 2] }
    } else if name.starts_with("rocks30_") {
        name.rsplit('_').next().and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=30).contains(n)).map_or([0.0; 2], |n| [9.0 + n as f32, 0.0])
    } else if name.starts_with("pilha_crystal") {
        match end(name) { 1 => [5.0, 100.0], 2 => [10.0, 200.0], 3 => [25.0, 500.0], _ => [0.0; 2] }
    } else {
        [0.0; 2]
    }
}

/// What one of each feature on the map gives. Definitions inside the map come first.
pub fn worths(pack: &Pack, names: impl Iterator<Item = String>) -> HashMap<String, Worth> {
    let mut own: HashMap<String, Worth> = HashMap::new();
    for (n, _, d) in crate::models::coded(pack) {
        // the script may change it later; its first value is the best guess
        let amount = |k: &str| {
            let line = d.lines().map(str::trim).find(|l| l.strip_prefix(k).is_some_and(|r| r.trim_start().starts_with('=')));
            line.and_then(|l| l.split_once('=')?.1.trim().trim_end_matches(',').trim().parse::<f32>().ok()).filter(|n| n.is_finite()).unwrap_or(0.0).max(0.0)
        };
        own.insert(n, [amount("metal"), amount("energy")]);
    }
    for (_, d) in pack.files.iter().filter(|f| { let n = f.0.to_lowercase(); n.starts_with("features/") && n.ends_with(".lua") }) {
        let t = parse(&String::from_utf8_lossy(d));
        let Val::Table(list) = &t else { continue };
        let mut add = |n: &str, v: &Val| {
            let amount = |k| if *v.get("reclaimable") == Val::Bool(false) { 0.0 } else { v.get(k).num().filter(|n| n.is_finite()).unwrap_or(0.0).max(0.0) };
            own.insert(n.to_lowercase(), [amount("metal"), amount("energy")]);
        };
        if let Some(n) = t.get("name").str() {
            add(n, &t);
        }
        list.iter().filter(|e| matches!(e.1, Val::Table(_))).for_each(|(n, v)| add(n, v));
    }
    names.map(|n| { let l = n.to_lowercase(); let w = own.get(&l).copied().unwrap_or_else(|| builtin(&l)); (n, w) }).collect()
}

/// Rough size of a feature, for the margin around it.
fn radius(name: &str, scale: f32) -> f32 {
    let r = match crate::terrain::feature_kind(name) { 0 => 30.0, 1 => 16.0, 2 => 20.0, _ => 24.0 };
    (r * scale).max(20.0)
}

/// Everything on the map: metal and energy in total, and the fields of both.
pub fn survey(doc: &Doc) -> (Worth, Vec<Field>) {
    let f = &doc.meta.features;
    let mut names: Vec<&String> = f.iter().map(|f| &f.name).collect();
    names.sort_unstable();
    names.dedup();
    let worth = worths(&doc.assets.pack, names.into_iter().cloned());
    let mut total = [0.0; 2];
    let mut fields = vec![];
    for k in 0..2 {
        let all: Vec<(Vec2, f32, f32)> = f.iter().map(|f| (f.p, worth[&f.name][k], radius(&f.name, f.scale))).collect();
        total[k] = all.iter().map(|p| p.1).sum();
        let pts: Vec<_> = all.into_iter().filter(|p| p.1 >= LEAST).collect();
        for c in clusters(&pts, doc.size()) {
            for part in split(c) {
                let (center, outline) = outline(&part);
                fields.push(Field { energy: k == 1, amount: part.iter().map(|p| p.1).sum(), center, outline });
            }
        }
    }
    (total, fields)
}

type Point = (Vec2, f32, f32);

fn clusters(pts: &[Point], size: Vec2) -> Vec<Vec<Point>> {
    let (w, h) = ((size.x / NEAR) as usize + 1, (size.y / NEAR) as usize + 1);
    let mut grid: Vec<Vec<usize>> = vec![vec![]; w * h];
    for (i, p) in pts.iter().enumerate() {
        let c = (p.0 / NEAR).max(Vec2::ZERO);
        grid[(c.y as usize).min(h - 1) * w + (c.x as usize).min(w - 1)].push(i);
    }
    let mut seen = vec![false; pts.len()];
    let mut out = vec![];
    for i in 0..pts.len() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        let (mut c, mut stack) = (vec![], vec![i]);
        while let Some(k) = stack.pop() {
            c.push(pts[k]);
            let (x0, z0, x1, z1) = cells(pts[k].0, NEAR, NEAR, w, h);
            for z in z0..z1 {
                for x in x0..x1 {
                    // taken points leave the grid, so dense groups stay quick
                    grid[z * w + x].retain(|j| {
                        if !seen[*j] && pts[*j].0.distance_squared(pts[k].0) <= NEAR * NEAR {
                            seen[*j] = true;
                            stack.push(*j);
                        }
                        !seen[*j]
                    });
                }
            }
        }
        out.push(c);
    }
    out
}

fn bounds(p: &[Point]) -> (Vec2, Vec2) {
    p.iter().fold((Vec2::MAX, Vec2::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)))
}

/// Unlike the game, parts with one or two features are kept: here the amounts should add up.
fn split(c: Vec<Point>) -> Vec<Vec<Point>> {
    let (lo, hi) = bounds(&c);
    let n = ((hi - lo) / LARGEST).ceil().max(Vec2::ONE);
    if c.len() < 3 || n == Vec2::ONE {
        return vec![c];
    }
    let mut parts = vec![vec![]; (n.x * n.y) as usize];
    for p in c {
        let q = ((p.0 - lo) / (hi - lo).max(Vec2::ONE) * n).floor().min(n - 1.0);
        parts[(q.y * n.x + q.x) as usize].push(p);
    }
    parts.retain(|p| !p.is_empty());
    parts
}

/// Convex hull, counter-clockwise seen with y down.
fn hull(mut p: Vec<Vec2>) -> Vec<Vec2> {
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let half = |it: &mut dyn Iterator<Item = Vec2>| {
        let mut o: Vec<Vec2> = vec![];
        for q in it {
            while o.len() > 1 && (o[o.len() - 1] - o[o.len() - 2]).perp_dot(q - o[o.len() - 1]) <= 0.0 {
                o.pop();
            }
            o.push(q);
        }
        o.pop();
        o
    };
    let mut o = half(&mut p.iter().copied());
    o.extend(half(&mut p.iter().rev().copied()));
    o
}

fn area(p: &[Vec2]) -> f32 {
    (0..p.len()).map(|i| p[i].perp_dot(p[(i + 1) % p.len()])).sum::<f32>().abs() / 2.0
}

/// Middle and rounded outline of a group.
fn outline(c: &[Point]) -> (Vec2, Vec<Vec2>) {
    let r = c.iter().map(|p| p.2).fold(20.0, f32::max);
    let mut h = hull(c.iter().map(|p| p.0).collect());
    let mut grow = (r * 1.8 + 65.0) * 0.3;
    if h.len() < 3 || area(&h) < 3000.0 {
        // one, two or a row of them: a capsule around the line
        let (a, b) = (h[0], *h.iter().max_by(|a, b| a.distance(h[0]).total_cmp(&b.distance(h[0]))).unwrap());
        let along = (b - a).normalize_or(Vec2::X);
        let wide = r * 1.2 + 10.0;
        h = (0..=4).map(|i| (b, i)).chain((4..=8).map(|i| (a, i))).map(|(q, i)| q + along.rotate(Vec2::from_angle((i as f32 / 8.0 - 0.25) * std::f32::consts::TAU)) * wide).collect();
        h.dedup_by(|a, b| a.distance(*b) < 1.0);
        if h[0].distance(h[h.len() - 1]) < 1.0 {
            h.pop();
        }
        grow = (r * 1.5 + 40.0) * 0.3;
    }
    let (lo, hi) = bounds(c);
    let mid = (lo + hi) / 4.0 + h.iter().sum::<Vec2>() / h.len() as f32 / 2.0;
    // long edges get extra points, then every point moves out
    let step = (grow * 1.5).max(80.0);
    let fine: Vec<Vec2> = (0..h.len()).flat_map(|i| {
        let (a, b) = (h[i], h[(i + 1) % h.len()]);
        let n = (a.distance(b) / step).ceil().max(1.0) as usize;
        (0..n).map(move |k| a.lerp(b, k as f32 / n as f32))
    }).collect();
    let n = fine.len();
    let out: Vec<Vec2> = (0..n).map(|i| {
        let d = (fine[(i + 1) % n] - fine[(i + n - 1) % n]).normalize_or_zero();
        let away = (fine[i] - mid).normalize_or_zero() * 0.7 + vec2(d.y, -d.x) * 0.3;
        fine[i] + away.normalize_or_zero() * grow
    }).collect();
    let round = (0..n).flat_map(|i| {
        let (a, b, c, d) = (out[(i + n - 1) % n], out[i], out[(i + 1) % n], out[(i + 2) % n]);
        (0..4).map(move |k| {
            let t = k as f32 / 4.0;
            0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t)
        })
    }).collect();
    (mid, round)
}

/// 950, 1.2k, 34k.
pub fn short(v: f32) -> String {
    if v < 1000.0 { format!("{v:.0}") } else if v < 9950.0 { format!("{:.1}k", v / 1000.0) } else { format!("{:.0}k", v / 1000.0) }
}

/// Label size in points: larger fields get larger numbers, as in the game.
pub fn label_size(f: &Field) -> f32 {
    12.0 + 7.0 * smooth(0.0, 6.0e5, area(&f.outline))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Feature;
    use std::sync::Arc;

    fn map(items: &[(&str, f32, f32)]) -> Doc {
        let mut d = Doc::new("x", 16, 16);
        d.meta.features = items.iter().map(|i| Feature { name: i.0.into(), p: vec2(i.1, i.2), rot: 0.0, scale: 1.0 }).collect();
        d
    }

    #[test]
    fn amounts_and_groups() {
        let d = map(&[("treetype1", 500.0, 500.0), ("treetype2", 700.0, 500.0), ("rocks30_def_05", 600.0, 600.0), ("pilha_crystal_blue3", 3000.0, 3000.0), ("nobody_knows", 1.0, 1.0)]);
        let (t, f) = survey(&d);
        assert_eq!(t, [39.0, 1000.0]);
        let mut got: Vec<(bool, f32)> = f.iter().map(|f| (f.energy, f.amount)).collect();
        got.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(got, [(false, 14.0), (false, 25.0), (true, 500.0), (true, 500.0)]);
    }

    fn inside(o: &[Vec2], p: Vec2) -> bool {
        (0..o.len()).filter(|i| {
            let (a, b) = (o[*i], o[(i + 1) % o.len()]);
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
        }).count() % 2 == 1
    }

    #[test]
    fn outlines_hold_their_features() {
        let mut rng = crate::noise::Rng::new(5);
        let items: Vec<(&str, f32, f32)> = (0..3000).map(|_| ("treetype1", rng.range(0.0, 8192.0), rng.range(0.0, 8192.0))).collect();
        for (n, d) in [(1, map(&items[..1])), (2, map(&[("treetype1", 400.0, 400.0), ("treetype1", 600.0, 500.0)])), (40, map(&items[..40])), (3000, map(&items))] {
            let (t, f) = survey(&d);
            assert_eq!(f.iter().map(|f| f.amount).sum::<f32>(), t[1]);
            for p in &d.meta.features {
                let held = f.iter().any(|f| inside(&f.outline, p.p));
                assert!(held, "{n}: {} is outside", p.p);
            }
        }
    }

    #[test]
    fn own_definitions_win() {
        let mut d = map(&[("Tree_A", 10.0, 10.0), ("treetype1", 50.0, 50.0), ("fixed", 90.0, 90.0)]);
        let lua = "return { tree_a = { energy = 40, metal = 3 }, treetype1 = { energy = 99 }, fixed = { metal = 50, reclaimable = false } }";
        d.assets.pack = Arc::new(Pack { files: vec![("features/a.lua".into(), Arc::new(lua.as_bytes().to_vec()))], names: vec![] });
        let (t, f) = survey(&d);
        assert_eq!(t, [3.0, 139.0]);
        assert_eq!(f.len(), 1);
    }
}
