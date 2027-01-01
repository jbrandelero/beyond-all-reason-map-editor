//! Start boxes: rectangles and polygons, for each number of teams, and the ones that BAR uses on
//! its own maps.

use crate::doc::*;
use crate::lua::{list, Val};
use crate::tab;
use glam::{vec2, Vec2};
use std::collections::HashMap;

/// Snapshot of `startboxesSet` in https://github.com/beyond-all-reason/maps-metadata (Apache 2.0):
/// map name -> arrangements -> boxes -> points on a 0-200 grid, with an optional curve strength.
const KNOWN: &str = include_str!("../assets/startboxes.json");
/// The widest grid of BAR's start boxes.
const GRID: f32 = 200.0;

impl StartBox {
    pub fn rect(a: Vec2, b: Vec2, ally: usize, teams: usize) -> StartBox {
        StartBox { min: a.min(b), max: a.max(b), ally, teams, poly: vec![] }
    }
    /// Two points make a rectangle, more make a polygon.
    pub fn new(pts: Vec<Vec2>, ally: usize, teams: usize) -> Option<StartBox> {
        let (lo, hi) = pts.iter().fold((Vec2::MAX, Vec2::MIN), |a, p| (a.0.min(*p), a.1.max(*p)));
        let flat = pts.len() < 2 || (hi - lo).min_element() < 1.0;
        (!flat).then(|| StartBox { min: lo, max: hi, ally, teams, poly: if pts.len() > 2 { pts } else { vec![] } })
    }
    /// The corners, in order.
    pub fn ring(&self) -> Vec<Vec2> {
        if self.poly.len() > 2 { self.poly.clone() } else { vec![self.min, vec2(self.max.x, self.min.y), self.max, vec2(self.min.x, self.max.y)] }
    }
    pub fn contains(&self, p: Vec2) -> bool {
        inside(&self.ring(), p)
    }
    pub fn map(&self, f: impl Fn(Vec2) -> Vec2) -> StartBox {
        let b = if self.poly.len() > 2 { StartBox::new(self.poly.iter().map(|p| f(*p)).collect(), self.ally, self.teams) } else { None };
        b.unwrap_or_else(|| StartBox::rect(f(self.min), f(self.max), self.ally, self.teams))
    }
}

pub fn inside(ring: &[Vec2], p: Vec2) -> bool {
    let mut on = false;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            on = !on;
        }
    }
    on
}

/// What `mapmetadata_startboxes_set` takes: arrangements by number of teams. Boxes for a given
/// number of teams go before the default ones.
pub fn write(doc: &Doc) -> Val {
    let s = doc.size() / GRID;
    let mut sets: Vec<usize> = doc.meta.boxes.iter().map(|b| b.teams).collect();
    sets.sort_unstable();
    sets.dedup();
    let mut out: Vec<(String, Val)> = vec![];
    for n in sets.into_iter().rev() {
        let mut b: Vec<&StartBox> = doc.meta.boxes.iter().filter(|b| b.teams == n).collect();
        b.sort_by_key(|b| b.ally);
        let key = if n == 0 { b.len() } else { n }.to_string();
        if out.iter().any(|o| o.0 == key) {
            continue;
        }
        let boxes = list(b.iter().map(|b| {
            let pt = |p: Vec2| tab![x: (p.x / s.x).round().clamp(0.0, GRID), y: (p.y / s.y).round().clamp(0.0, GRID)];
            if b.poly.len() > 2 { tab![poly: list(b.poly.iter().map(|p| pt(*p)))] } else { tab![poly: list([pt(b.min), pt(b.max)])] }
        }));
        out.push((key, tab![startboxes: boxes]));
    }
    out.reverse();
    Val::Table(out)
}

/// Reads `mapconfig/map_startboxes.lua`, as written here or as older maps carry it:
/// `[team] = { boxes = { { {x, z}, ... } } }` in elmos.
pub fn read(t: &Val, size: Vec2) -> Vec<StartBox> {
    let Val::Table(top) = t else { return vec![] };
    let mut sets = vec![];
    for (_, v) in top {
        let Val::Table(b) = v.get("startboxes") else { continue };
        sets.push(b.iter().map(|(_, b)| points(b.get("poly")).into_iter().map(|p| [p[0] * size.x / GRID, p[1] * size.y / GRID, p[2]]).collect()).collect::<Vec<_>>());
    }
    if sets.is_empty() {
        let mut old: Vec<(usize, Vec<[f32; 3]>)> = top.iter().filter_map(|(k, v)| Some((k.parse().ok()?, points(v.get("boxes").get("1"))))).collect();
        old.sort_by_key(|b| b.0);
        sets.push(old.into_iter().map(|b| b.1).filter(|p| p.len() > 2).collect());
    }
    arrange(sets, size)
}

fn points(t: &Val) -> Vec<[f32; 3]> {
    let Val::Table(t) = t else { return vec![] };
    t.iter()
        .filter_map(|(_, p)| {
            let n = |a: &str, b: &str| p.get(a).num().or_else(|| p.get(b).num());
            Some([n("x", "1")?, n("y", "2")?, n("strength", "3").unwrap_or(0.0)])
        })
        .filter(|p| p.iter().all(|v| v.is_finite()))
        .collect()
}

/// The boxes of a map that BAR lists, found by its name.
pub fn known(name: &str, size: Vec2) -> Vec<StartBox> {
    type Sets = Vec<Vec<Vec<Vec<f32>>>>;
    let all: HashMap<String, Sets> = serde_json::from_str(KNOWN).unwrap_or_default();
    let key = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    // another version of the same map has the same boxes
    let bare = |s: &str| key(s.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ' ' | '_' | '-')).trim_end_matches([' ', 'v', 'V', '_']));
    let hit = all.iter().find(|m| key(m.0) == key(name)).or_else(|| all.iter().filter(|m| bare(m.0) == bare(name)).max_by_key(|m| m.0.clone()));
    let Some((_, sets)) = hit else { return vec![] };
    let pt = |p: &Vec<f32>| [p[0] * size.x / GRID, p[1] * size.y / GRID, p.get(2).copied().unwrap_or(0.0)];
    arrange(sets.iter().map(|s| s.iter().map(|b| b.iter().map(pt).collect()).collect()).collect(), size)
}

/// The arrangement for the fewest teams becomes the default one.
fn arrange(mut sets: Vec<Vec<Vec<[f32; 3]>>>, size: Vec2) -> Vec<StartBox> {
    sets.retain(|s| !s.is_empty());
    sets.sort_by_key(|s| s.len());
    sets.dedup_by_key(|s| s.len());
    let mut out = vec![];
    for (i, s) in sets.into_iter().enumerate() {
        let n = if i == 0 { 0 } else { s.len() };
        out.extend(s.into_iter().enumerate().filter_map(|(k, b)| StartBox::new(curve(&b).into_iter().map(|p| p.clamp(Vec2::ZERO, size)).collect(), k, n)));
    }
    out
}

/// Turns the curved corners of a ring into points, as in the game's lib_spline.lua.
fn curve(a: &[[f32; 3]]) -> Vec<Vec2> {
    const STEPS: usize = 6;
    let n = a.len();
    let at = |i: usize| vec2(a[i % n][0], a[i % n][1]);
    let mut out = vec![];
    for i in 0..n {
        out.push(at(i));
        let pull = (a[i][2].clamp(0.0, 1.0) + a[(i + 1) % n][2].clamp(0.0, 1.0)) / 2.0;
        if pull <= 0.0 || n < 3 {
            continue;
        }
        let p = [at(i + n - 1), at(i), at(i + 1), at(i + 2)];
        let t1 = p[0].distance(p[1]).sqrt();
        let t2 = t1 + p[1].distance(p[2]).sqrt();
        let t3 = t2 + p[2].distance(p[3]).sqrt();
        if t1 < 1e-4 || t2 - t1 < 1e-4 || t3 - t2 < 1e-4 {
            continue;
        }
        for k in 1..STEPS {
            let f = k as f32 / STEPS as f32;
            let t = t1 + (t2 - t1) * f;
            let mix = |a: Vec2, b: Vec2, ta: f32, tb: f32| a.lerp(b, (t - ta) / (tb - ta));
            let (x, y, z) = (mix(p[0], p[1], 0.0, t1), mix(p[1], p[2], t1, t2), mix(p[2], p[3], t2, t3));
            let c = mix(mix(x, y, 0.0, t2), mix(y, z, t1, t3), t1, t2);
            out.push(p[1].lerp(p[2], f).lerp(c, pull));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_of_the_game_bring_their_boxes() {
        let s = vec2(12288.0, 12288.0);
        let b = known("Failed Negotiations 1.0", s);
        assert_eq!(b.len(), 2);
        assert!((b[0].max.y - 0.3 * s.y).abs() < 1.0 && (b[1].min.y - 0.7 * s.y).abs() < 1.0);
        assert_eq!(known("failed_negotiations v1.2", s).len(), 2);
        assert!(known("My own map", s).is_empty());
        // every listed map reads, polygons and curves included
        let all: HashMap<String, serde_json::Value> = serde_json::from_str(KNOWN).unwrap();
        let mut shapes = 0;
        for (n, v) in &all {
            let b = known(n, s);
            assert_eq!(b.len(), v.as_array().unwrap().iter().map(|s| s.as_array().unwrap().len()).sum::<usize>(), "{n}");
            shapes += b.iter().filter(|b| !b.poly.is_empty()).count();
        }
        assert!(shapes > 10);
    }
    #[test]
    fn boxes_round_trip() {
        let mut d = Doc::new("a", 8, 8);
        let s = d.size();
        let tri = vec![vec2(0.0, 0.0), vec2(2048.0, 0.0), vec2(0.0, 2048.0)];
        d.meta.boxes = vec![
            StartBox::new(tri, 0, 0).unwrap(),
            StartBox::rect(vec2(3072.0, 3072.0), s, 1, 0),
            StartBox::rect(vec2(0.0, 0.0), vec2(1024.0, 4096.0), 0, 3),
            StartBox::rect(vec2(1024.0, 0.0), vec2(2048.0, 4096.0), 1, 3),
            StartBox::rect(vec2(2048.0, 0.0), vec2(4096.0, 4096.0), 2, 3),
        ];
        let back = read(&crate::lua::parse(&write(&d).file("boxes")), s);
        assert_eq!(back.len(), 5);
        for (a, b) in d.meta.boxes.iter().zip(&back) {
            assert_eq!((a.ally, a.teams, a.ring().len()), (b.ally, b.teams, b.ring().len()));
            assert!(a.ring().iter().zip(b.ring()).all(|(p, q)| p.distance(q) < 16.0));
        }
        assert!(back[0].contains(vec2(500.0, 500.0)) && !back[0].contains(vec2(1500.0, 1500.0)));
    }
}
