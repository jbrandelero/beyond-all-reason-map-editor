//! Who can go where, and the checklist that the BAR team applies to maps.

use crate::doc::*;
use glam::Vec2;
use rayon::prelude::*;

/// Steepest slope each kind of unit climbs, from the game's movedefs.lua.
pub const VEHICLE: f32 = 27.0;
pub const BOT: f32 = 54.0;
pub const ALL_TERRAIN: f32 = 90.0;
/// Deepest water that vehicles still wade through.
const WADE: f32 = 22.0;

/// Connected ground, on the half-resolution grid (16 elmos per cell).
pub struct Region {
    pub w: usize,
    pub cells: Vec<bool>,
    pub count: usize,
}
impl Region {
    pub fn at(&self, p: Vec2) -> bool {
        let (x, z) = ((p.x / 16.0) as usize, (p.y / 16.0) as usize);
        x < self.w && self.cells.get(z * self.w + x).copied().unwrap_or(false)
    }
}

pub fn passable(doc: &Doc, max_slope: f32) -> Vec<bool> {
    let s = doc.engine_slopes();
    let w = doc.mx() / 2;
    let wet = if !doc.has_liquid() || max_slope > VEHICLE { f32::MIN } else { doc.liquid_level() - if doc.meta.env.lava { 0.0 } else { WADE } };
    (0..s.len()).into_par_iter().map(|i| s[i] <= max_slope && doc.h[(i / w * 2 + 1) * (doc.mx() + 1) + i % w * 2 + 1] >= wet).collect()
}

fn flood(ok: &[bool], w: usize, seeds: impl Iterator<Item = usize>) -> Region {
    let mut cells = vec![false; ok.len()];
    let mut stack: Vec<usize> = seeds.filter(|i| ok.get(*i) == Some(&true)).collect();
    let mut count = 0;
    while let Some(i) = stack.pop() {
        if cells[i] {
            continue;
        }
        cells[i] = true;
        count += 1;
        let x = i % w;
        if x > 0 && ok[i - 1] { stack.push(i - 1) }
        if x + 1 < w && ok[i + 1] { stack.push(i + 1) }
        if i >= w && ok[i - w] { stack.push(i - w) }
        if i + w < ok.len() && ok[i + w] { stack.push(i + w) }
    }
    Region { w, cells, count }
}

/// Everything reachable from the first team's start positions (or the largest region).
pub fn reach(doc: &Doc, max_slope: f32) -> Region {
    let w = doc.mx() / 2;
    let Some(s) = doc.meta.starts.first() else { return largest_region(doc, max_slope) };
    flood(&passable(doc, max_slope), w, std::iter::once((s.p.y / 16.0) as usize * w + (s.p.x / 16.0) as usize))
}

/// The largest connected area, counting only the part that symmetry copies from.
pub fn largest_region(doc: &Doc, max_slope: f32) -> Region {
    let w = doc.mx() / 2;
    largest_outside(doc, max_slope, &Region { w, cells: vec![], count: 0 })
}

/// The same, ignoring everything inside `known`.
pub fn largest_outside(doc: &Doc, max_slope: f32, known: &Region) -> Region {
    let (sym, size) = (doc.meta.sym, doc.size());
    let w = doc.mx() / 2;
    let mut ok = passable(doc, max_slope);
    ok.iter_mut().zip(&known.cells).for_each(|(o, k)| *o &= !k);
    let mut label = vec![0u32; ok.len()];
    let (mut best, mut next, mut stack) = ((0, 0u32), 0u32, vec![]);
    for start in 0..ok.len() {
        if !ok[start] || label[start] != 0 {
            continue;
        }
        next += 1;
        label[start] = next;
        stack.push(start);
        let mut count = 0;
        while let Some(i) = stack.pop() {
            let x = i % w;
            count += sym.is_master((glam::vec2(x as f32, (i / w) as f32) + 0.5) * 16.0, size) as usize;
            let mut go = |j: usize| {
                if ok[j] && label[j] == 0 {
                    label[j] = next;
                    stack.push(j);
                }
            };
            if x > 0 { go(i - 1) }
            if x + 1 < w { go(i + 1) }
            if i >= w { go(i - w) }
            if i + w < ok.len() { go(i + w) }
        }
        best = best.max((count, next));
    }
    Region { w, cells: label.iter().map(|l| *l == best.1 && best.0 > 0).collect(), count: best.0 }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Level {
    Ok,
    Warn,
    Bad,
}

pub struct Item {
    pub level: Level,
    /// Translation key.
    pub key: &'static str,
    pub value: String,
}

#[derive(Default, Clone)]
pub struct Stats {
    pub metal: Vec<f32>,
    pub geos: Vec<usize>,
    pub vehicle: f32,
    pub bot: f32,
    pub all: f32,
}

pub fn allies(doc: &Doc) -> usize {
    doc.meta.starts.iter().map(|s| s.ally + 1).max().unwrap_or(0)
}

/// The team whose nearest start is closest, or None when two teams tie.
pub fn owner(doc: &Doc, p: Vec2) -> Option<usize> {
    let mut d = vec![f32::MAX; allies(doc)];
    for s in &doc.meta.starts {
        d[s.ally] = d[s.ally].min(s.p.distance(p));
    }
    let best = d.iter().cloned().fold(f32::MAX, f32::min);
    let mut near = (0..d.len()).filter(|i| d[*i] < best + 24.0);
    match (near.next(), near.next()) {
        (Some(a), None) => Some(a),
        _ => None,
    }
}

pub fn stats(doc: &Doc) -> Stats {
    let n = allies(doc);
    let mut s = Stats { metal: vec![0.0; n], geos: vec![0; n], ..Default::default() };
    for m in &doc.meta.spots {
        if let Some(o) = owner(doc, m.p) {
            s.metal[o] += m.value;
        }
    }
    for g in &doc.meta.geos {
        if let Some(o) = owner(doc, *g) {
            s.geos[o] += 1;
        }
    }
    let t = (doc.types.len()) as f32;
    s.vehicle = reach(doc, VEHICLE).count as f32 / t;
    s.bot = reach(doc, BOT).count as f32 / t;
    s.all = reach(doc, ALL_TERRAIN).count as f32 / t;
    s
}

pub fn joined<T: ToString>(v: &[T]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" : ")
}

pub fn checklist(doc: &Doc, st: &Stats) -> Vec<Item> {
    let m = &doc.meta;
    let e = &m.env;
    let mut out = vec![];
    let mut add = |level, key, value: String| out.push(Item { level, key, value });
    let pick = |ok, or| if ok { Level::Ok } else { or };
    add(pick(m.sx <= 32 && m.sz <= 32, Level::Bad), "Size within the limit of 32", format!("{} × {}", m.sx, m.sz));
    add(pick(!m.name.trim().is_empty(), Level::Bad), "Map name and version", format!("{} {}", m.name.trim(), m.version.trim()));
    let n = m.starts.len();
    let teams = allies(doc);
    add(if n < 2 { Level::Bad } else { pick(teams >= 2, Level::Warn) }, "Start positions / teams", format!("{n} / {teams}"));
    let r = reach(doc, VEHICLE);
    let linked = m.starts.iter().filter(|s| r.at(s.p)).count();
    add(pick(n > 0 && linked == n, Level::Warn), "Bases connected for vehicles", format!("{linked} / {n}"));
    let flat = m.starts.iter().filter(|s| doc.buildable(s.p, 90.0)).count();
    add(pick(flat == n, Level::Warn), "Level ground at the starts", format!("{flat} / {n}"));
    add(if m.spots.is_empty() { Level::Bad } else { Level::Ok }, "Metal spots", m.spots.len().to_string());
    let (lo, hi) = st.metal.iter().fold((f32::MAX, 0.0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
    add(pick(st.metal.len() > 1 && hi - lo < 0.05 * hi.max(1.0), Level::Warn), "Metal balanced between teams", joined(&st.metal.iter().map(|v| (v * 10.0).round() / 10.0).collect::<Vec<_>>()));
    let good = m.geos.iter().filter(|g| doc.buildable(**g, 44.0)).count();
    add(pick(good == m.geos.len() && good > 0, Level::Warn), "Vents on buildable ground", format!("{good} / {}", m.geos.len()));
    add(pick(e.wind_min >= 0.0 && e.wind_max <= 30.0 && e.tidal <= 25.0, Level::Warn), "Wind 0–30 and tide 0–25", format!("{:.0}–{:.0} / {:.0}", e.wind_min, e.wind_max, e.tidal));
    let north = e.sun_dir().z < 0.0 && (30.0..=70.0).contains(&e.sun_height);
    add(pick(north, Level::Warn), "Sun in the north, neither low nor high", format!("{:.0}° / {:.0}°", e.sun_azimuth, e.sun_height));
    let g = doc.grass.iter().filter(|g| **g > 0).count() as f32 / doc.grass.len() as f32;
    add(pick(g > 0.0 || e.lava, Level::Warn), "Grass coverage", format!("{:.0}%", g * 100.0));
    out
}

/// Shortest way between two points for units that climb `max_slope`: points and length.
pub fn route(doc: &Doc, a: Vec2, b: Vec2, max_slope: f32) -> Option<(Vec<Vec2>, f32)> {
    use std::cmp::Reverse;
    let w = doc.mx() / 2;
    let ok = passable(doc, max_slope);
    let h = ok.len() / w;
    let cell = |p: Vec2| ((p.y / 16.0) as usize).min(h - 1) * w + ((p.x / 16.0) as usize).min(w - 1);
    let (from, to) = (cell(a), cell(b));
    if !ok[from] || !ok[to] {
        return None;
    }
    let (tx, tz) = ((to % w) as f32, (to / w) as f32);
    let guess = |i: usize| {
        let (dx, dz) = (((i % w) as f32 - tx).abs(), ((i / w) as f32 - tz).abs());
        dx.max(dz) + 0.4142 * dx.min(dz)
    };
    let mut cost = vec![f32::MAX; ok.len()];
    let mut prev = vec![u32::MAX; ok.len()];
    let mut heap = std::collections::BinaryHeap::new();
    cost[from] = 0.0;
    heap.push((Reverse((guess(from) * 64.0) as u64), from));
    while let Some((_, i)) = heap.pop() {
        if i == to {
            break;
        }
        let (x, z) = ((i % w) as i32, (i / w) as i32);
        let free = |x: i32, z: i32| x >= 0 && z >= 0 && (x as usize) < w && (z as usize) < h && ok[z as usize * w + x as usize];
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            if !free(x + dx, z + dz) || !free(x + dx, z) || !free(x, z + dz) {
                continue;
            }
            let j = (z + dz) as usize * w + (x + dx) as usize;
            let c = cost[i] + if dx != 0 && dz != 0 { std::f32::consts::SQRT_2 } else { 1.0 };
            if c < cost[j] {
                cost[j] = c;
                prev[j] = i as u32;
                heap.push((Reverse(((c + guess(j)) * 64.0) as u64), j));
            }
        }
    }
    if cost[to] == f32::MAX {
        return None;
    }
    let (mut i, mut path) = (to, vec![b]);
    while i != from {
        i = prev[i] as usize;
        path.push((glam::vec2((i % w) as f32, (i / w) as f32) + 0.5) * 16.0);
    }
    path.push(a);
    path.reverse();
    Some((path, cost[to] * 16.0))
}
