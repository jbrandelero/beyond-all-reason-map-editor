//! Terrain generation, erosion and brushes.

use crate::doc::*;
use crate::noise::*;
use crate::sym::Sym;
use glam::{vec2, Vec2};
use rayon::prelude::*;

pub const STYLES: [&str; 6] = ["valleys", "islands", "canyons", "plateau", "craters", "flat"];

#[derive(Clone, Debug)]
pub struct GenParams {
    pub style: usize,
    pub seed: u32,
    pub scale: f32,
    /// Height difference between the lowest ground and the highest plateau, in elmos.
    pub relief: f32,
    /// Share of the relief that lies under water, 0..1.
    pub water: f32,
    /// How much of the ground is level, 0..1.
    pub flat: f32,
    pub drops: u32,
    pub talus: f32,
    /// Also place starts, metal, vents, features and grass.
    pub populate: bool,
    pub players: usize,
}

impl Default for GenParams {
    fn default() -> Self {
        GenParams { style: 0, seed: 7, scale: 1.0, relief: 420.0, water: 0.22, flat: 0.55, drops: 120_000, talus: 55.0, populate: true, players: 4 }
    }
}

pub fn generate(doc: &mut Doc, g: &GenParams) {
    let (mx, mz) = (doc.mx(), doc.mz());
    let off = vec2((g.seed % 977) as f32 * 13.7, (g.seed / 977 % 997) as f32 * 7.3 + (g.seed % 31) as f32 * 41.0);
    let relief = g.relief;
    let mut rng = Rng::new(g.seed as u64 + 1);
    let size = doc.size();
    let craters: Vec<(Vec2, f32)> = (0..(size.x * size.y / 2.2e6) as usize).map(|_| (vec2(rng.f() * size.x, rng.f() * size.y), rng.range(280.0, 820.0) / g.scale)).collect();
    let soft = 0.03 + (1.0 - g.flat) * 0.16;
    let f = |p: Vec2| -> f32 {
        let q = p / 2600.0 * g.scale + off;
        // a slow warp makes the shapes less round
        let w = q + vec2(fbm(q.x * 1.7 + 40.0, q.y * 1.7, 2) - 0.5, fbm(q.x * 1.7, q.y * 1.7 + 80.0, 2) - 0.5) * 0.9;
        let n = fbm(w.x * 1.5, w.y * 1.5, 4);
        // in places the steps between levels widen into ramps
        let ramp = soft + 0.20 * smooth(0.45, 0.72, fbm(q.x * 2.3 + 9.0, q.y * 2.3 + 31.0, 2));
        let step = |at: f32| smooth(at - ramp * 0.5, at + ramp * 0.5, n);
        let rough = (fbm(p.x / 420.0 + off.x, p.y / 420.0, 3) - 0.5) * (0.05 + (1.0 - g.flat) * 0.16);
        let h = match g.style {
            1 => {
                let edge = ((p.min(size - p)).min_element() / 900.0).clamp(0.0, 1.0);
                let land = n * (0.55 + 0.45 * edge);
                smooth(0.30, 0.44, land) * 0.42 + smooth(0.56 - ramp * 0.5, 0.56 + ramp * 0.5, land) * 0.38
            }
            2 => {
                let r = 1.0 - (2.0 * fbm(w.x * 1.25, w.y * 1.25, 3) - 1.0).abs() * 2.6;
                let cut = smooth(0.52 - ramp, 0.52 + ramp, r);
                let second = smooth(0.74, 0.86, r);
                0.86 - cut * 0.5 - second * 0.24 + step(0.60) * 0.14
            }
            3 => {
                let c = (p - size * 0.5) / size;
                let d = (c.length() * 2.0 + (n - 0.5) * 0.9).max(0.0);
                let a = c.y.atan2(c.x);
                let r = ramp + 0.28 * smooth(0.55, 0.95, (a * 2.0).cos().abs());
                0.26 + (1.0 - smooth(0.55 - r, 0.55 + r, d)) * 0.5 + step(0.62) * 0.16 - smooth(0.42, 0.34, n) * 0.18
            }
            4 => {
                let mut h = 0.36 + (n - 0.5) * 0.3;
                for (c, r) in &craters {
                    let d = p.distance(*c) / r;
                    if d < 1.6 {
                        let gap = smooth(0.35, 0.62, vnoise(c.x + (p.x - c.x).atan2(p.y - c.y) * 1.3, c.y));
                        h += (-(d - 1.0).powi(2) * 16.0).exp() * 0.30 * gap - (1.0 - smooth(0.55, 1.0, d)) * 0.16;
                    }
                }
                h
            }
            5 => 0.34,
            _ => {
                let river = (p.y / size.y - 0.5 + 0.11 * (p.x / size.x * 7.0 + off.x).sin()).abs() * size.y;
                let bank = smooth(120.0, 620.0, river);
                (0.28 + step(0.46) * 0.30 + step(0.60) * 0.34) * bank + 0.03
            }
        };
        (h + rough * if g.style == 5 { 0.35 } else { 1.0 } - g.water) * relief
    };
    doc.h.par_chunks_mut(mx + 1).enumerate().for_each(|(z, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            *o = f(vec2(x as f32, z as f32) * SQ);
        }
    });
    if g.drops > 0 {
        erode_rain(&mut doc.h, mx + 1, mz + 1, g.drops as usize, g.seed as u64, None);
    }
    talus(&mut doc.h, mx + 1, mz + 1, g.talus, 24);
    let sym = doc.meta.sym;
    doc.symmetrize_terrain(sym);
    doc.paint.fill([0; 4]);
    types_by_slope(doc);
    if g.populate {
        populate(doc, g);
    }
}

/// Droplet erosion. With `within` only drops that start inside that circle fall.
pub fn erode_rain(h: &mut [f32], w: usize, d: usize, drops: usize, seed: u64, within: Option<(Vec2, f32)>) {
    let mut rng = Rng::new(seed ^ 0xE0);
    let grad = |h: &[f32], x: f32, y: f32| {
        let (i, j) = (x as usize, y as usize);
        let (u, v) = (x - i as f32, y - j as f32);
        let k = j * w + i;
        let (a, b, c, e) = (h[k], h[k + 1], h[k + w], h[k + w + 1]);
        (vec2((b - a) * (1.0 - v) + (e - c) * v, (c - a) * (1.0 - u) + (e - b) * u), a * (1.0 - u) * (1.0 - v) + b * u * (1.0 - v) + c * (1.0 - u) * v + e * u * v)
    };
    for _ in 0..drops {
        let mut p = match within {
            Some((c, r)) => c + Vec2::from_angle(rng.range(0.0, std::f32::consts::TAU)) * r * rng.f().sqrt(),
            None => vec2(rng.f() * (w - 2) as f32, rng.f() * (d - 2) as f32),
        };
        let (mut dir, mut vel, mut water, mut dirt) = (Vec2::ZERO, 1.0f32, 1.0f32, 0.0f32);
        for _ in 0..42 {
            if p.x < 1.0 || p.y < 1.0 || p.x >= (w - 2) as f32 || p.y >= (d - 2) as f32 {
                break;
            }
            let (g, y) = grad(h, p.x, p.y);
            dir = dir * 0.08 - g * 0.92;
            if dir.length_squared() < 1e-9 {
                break;
            }
            dir = dir.normalize();
            let q = p + dir;
            let (_, y2) = grad(h, q.x.clamp(0.0, (w - 2) as f32), q.y.clamp(0.0, (d - 2) as f32));
            let dy = y2 - y;
            let cap = (-dy).max(0.06) * vel * water * 1.1;
            let (i, j) = (p.x as usize, p.y as usize);
            let (u, v) = (p.x - i as f32, p.y - j as f32);
            let k = j * w + i;
            let mut put = |s: f32| {
                h[k] += s * (1.0 - u) * (1.0 - v);
                h[k + 1] += s * u * (1.0 - v);
                h[k + w] += s * (1.0 - u) * v;
                h[k + w + 1] += s * u * v;
            };
            if dirt > cap || dy > 0.0 {
                let s = if dy > 0.0 { dy.min(dirt) } else { (dirt - cap) * 0.3 };
                dirt -= s;
                put(s);
            } else {
                let s = ((cap - dirt) * 0.25).min(-dy).min(2.0);
                dirt += s;
                put(-s);
            }
            vel = (vel * vel - dy * 0.35).max(0.0).sqrt().min(6.0);
            water *= 0.97;
            p = q;
        }
    }
}

/// Lets material slide until no slope is steeper than `deg`.
pub fn talus(h: &mut Vec<f32>, w: usize, d: usize, deg: f32, steps: usize) {
    if deg >= 88.0 {
        return;
    }
    let max = deg.to_radians().tan() * SQ;
    for _ in 0..steps {
        let old = h.clone();
        h.par_chunks_mut(w).enumerate().for_each(|(z, row)| {
            for (x, o) in row.iter_mut().enumerate() {
                let c = old[z * w + x];
                let mut s = 0.0;
                let mut ex = |v: f32| {
                    let k = v - c;
                    if k.abs() > max {
                        s += (k - max * k.signum()) * 0.2;
                    }
                };
                if x > 0 { ex(old[z * w + x - 1]) }
                if x + 1 < w { ex(old[z * w + x + 1]) }
                if z > 0 { ex(old[(z - 1) * w + x]) }
                if z + 1 < d { ex(old[(z + 1) * w + x]) }
                *o = c + s;
            }
        });
    }
}

pub fn types_by_slope(doc: &mut Doc) {
    let s = doc.engine_slopes();
    let n = doc.meta.types.len();
    let l = doc.meta.look.clone();
    let (mx, wet) = (doc.mx(), doc.liquid_level());
    let liquid = doc.has_liquid();
    for (i, t) in doc.types.iter_mut().enumerate() {
        let y = doc.h[(i / (mx / 2) * 2 + 1) * (mx + 1) + i % (mx / 2) * 2 + 1];
        let v = if s[i] > l.rock_from { 2 } else if liquid && y < wet + l.shore && y > wet { 1 } else { 0 };
        *t = if v < n { v as u8 } else { 0 };
    }
}

pub fn auto_grass(doc: &mut Doc, density: f32) {
    let (gx, mx) = (doc.mx() / 4, doc.mx());
    for i in 0..doc.grass.len() {
        let (x, z) = (i % gx, i / gx);
        let w = doc.weights_at(x * 4 + 2, z * 4 + 2);
        let n = fbm(x as f32 / 9.0, z as f32 / 9.0, 3);
        let y = doc.h[(z * 4 + 2) * (mx + 1) + x * 4 + 2];
        let v = w[0] * smooth(0.62 - density * 0.5, 0.75 - density * 0.3, n);
        doc.grass[i] = if doc.has_liquid() && y < doc.liquid_level() + 4.0 { 0 } else { (v * 254.0) as u8 };
    }
}

/// Spreads points at least `gap` apart over ground that passes `ok`.
fn spread(doc: &Doc, rng: &mut Rng, n: usize, gap: f32, margin: f32, taken: &[Vec2], ok: impl Fn(Vec2) -> bool) -> Vec<Vec2> {
    let size = doc.size();
    let sym = doc.meta.sym;
    let mut out: Vec<Vec2> = vec![];
    for _ in 0..n * 400 {
        if out.len() >= n {
            break;
        }
        let p = vec2(rng.range(margin, size.x - margin), rng.range(margin, size.y - margin));
        let clash = |q: &Vec2| sym.group().iter().any(|x| x.apply(*q, size).distance(p) < gap);
        let self_clash = sym.group()[1..].iter().any(|x| x.apply(p, size).distance(p) < gap);
        if sym.is_master(p, size) && !self_clash && !out.iter().any(clash) && !taken.iter().any(clash) && ok(p) {
            out.push(((p / 16.0).floor() + 0.5) * 16.0);
        }
    }
    out
}

pub fn distribute_metal(doc: &mut Doc, per_side: usize, value: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x3E7A);
    let size = doc.size();
    let sym = doc.meta.sym;
    let wet = if doc.has_liquid() { doc.liquid_level() + 6.0 } else { f32::MIN };
    let starts: Vec<Vec2> = doc.meta.starts.iter().map(|s| s.p).filter(|p| sym.is_master(*p, size)).collect();
    let mut pts: Vec<Vec2> = vec![];
    // three spots close to every start, as most maps have
    for s in &starts {
        let a = rng.range(0.0, std::f32::consts::TAU);
        for k in 0..3 {
            for t in 0..40 {
                let p = *s + Vec2::from_angle(a + k as f32 * 2.1 + t as f32 * 0.11) * rng.range(190.0, 330.0);
                let p = ((p / 16.0).floor() + 0.5) * 16.0;
                if doc.inside(p - 64.0) && doc.inside(p + 64.0) && doc.slope(p) < 16.0 && doc.height(p) > wet && pts.iter().all(|q| q.distance(p) > 150.0) {
                    pts.push(p);
                    break;
                }
            }
        }
    }
    let left = per_side.saturating_sub(pts.len());
    let mut gap = (size.x * size.y / (per_side.max(1) * sym.group().len()) as f32).sqrt() * 0.78;
    let geos = doc.meta.geos.clone();
    let mut add = vec![];
    while gap > 120.0 {
        let taken: Vec<Vec2> = pts.iter().chain(&geos).copied().collect();
        add = spread(doc, &mut rng, left, gap, 150.0, &taken, |p| doc.buildable(p, 36.0) && doc.height(p) > wet);
        if add.len() >= left {
            break;
        }
        gap *= 0.85;
    }
    pts.extend(add);
    doc.meta.spots = pts.into_iter().map(|p| Spot { p, value, drawn: false }).collect();
    let (geos, starts, feats, boxes) = (doc.meta.geos.clone(), doc.meta.starts.clone(), doc.meta.features.clone(), doc.meta.boxes.clone());
    doc.symmetrize_items(sym);
    (doc.meta.geos, doc.meta.starts, doc.meta.features, doc.meta.boxes) = (geos, starts, feats, boxes);
}

/// Opens a passage wherever vehicles cannot drive from one base to another, or to a
/// large piece of ground.
pub fn connect(doc: &mut Doc) {
    for round in 0..14 {
        let Some(first) = doc.meta.starts.first().map(|s| s.p) else { return };
        let r = crate::check::reach(doc, crate::check::VEHICLE);
        let Some(cut) = doc.meta.starts.iter().map(|s| s.p).find(|p| !r.at(*p)).or_else(|| {
            let o = crate::check::largest_outside(doc, crate::check::VEHICLE, &r);
            let master = doc.types.len() / doc.meta.sym.group().len();
            if o.count * 16 < master {
                return None;
            }
            // the point of the region closest to its middle
            let at = |i: usize| (vec2((i % o.w) as f32, (i / o.w) as f32) + 0.5) * 16.0;
            let inside = || (0..o.cells.len()).filter(|i| o.cells[*i]).map(at);
            let mid = inside().sum::<Vec2>() / inside().count() as f32;
            inside().min_by(|a, b| a.distance_squared(mid).total_cmp(&b.distance_squared(mid)))
        }) else { return };
        let path = easy_way(doc, first, cut);
        let size = doc.size();
        for x in doc.meta.sym.group() {
            let p: Vec<Vec2> = path.iter().map(|q| x.apply(*q, size)).collect();
            carve(doc, &p, 210.0, round < 3);
        }
        // overlapping passages near the axis would differ by a little
        let s = doc.meta.sym;
        doc.symmetrize_terrain(s);
    }
}

/// The way between two points that needs the least digging.
fn easy_way(doc: &Doc, a: Vec2, b: Vec2) -> Vec<Vec2> {
    use std::cmp::Reverse;
    const C: f32 = 64.0;
    let (w, h) = ((doc.size().x / C) as usize, (doc.size().y / C) as usize);
    let at = |i: usize| (vec2((i % w) as f32, (i / w) as f32) + 0.5) * C;
    let cell = |p: Vec2| ((p.y / C) as usize).min(h - 1) * w + ((p.x / C) as usize).min(w - 1);
    let y: Vec<f32> = (0..w * h).map(|i| doc.height(at(i))).collect();
    let wet = if doc.has_liquid() { doc.liquid_level() } else { f32::MIN };
    let (from, to) = (cell(a), cell(b));
    let mut cost = vec![u32::MAX; w * h];
    let mut prev = vec![from; w * h];
    let mut heap = std::collections::BinaryHeap::from([(Reverse(0u32), from)]);
    cost[from] = 0;
    while let Some((Reverse(c), i)) = heap.pop() {
        if i == to {
            break;
        }
        if c > cost[i] {
            continue;
        }
        let (x, z) = ((i % w) as i32, (i / w) as i32);
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (u, v) = (x + dx, z + dz);
            // stay off the rim, where a passage would be cut in half
            if u < 2 || v < 2 || u as usize + 2 >= w || v as usize + 2 >= h {
                continue;
            }
            let j = v as usize * w + u as usize;
            let l = if dx != 0 && dz != 0 { std::f32::consts::SQRT_2 } else { 1.0 };
            let climb = ((y[j] - y[i]).abs() / (C * l) - 0.35).max(0.0) * 26.0;
            let deep = if y[j] < wet - 10.0 { 3.0 } else { 0.0 };
            let n = c + ((1.0 + climb + deep) * l * 100.0) as u32;
            if n < cost[j] {
                cost[j] = n;
                prev[j] = i;
                heap.push((Reverse(n), j));
            }
        }
    }
    let (mut i, mut out) = (to, vec![b]);
    while i != from && out.len() < w * h {
        out.push(at(i));
        i = prev[i];
    }
    out.push(a);
    out
}

/// Levels a strip along the path so that no part of it is steeper than vehicles climb.
/// A rough one has wavy edges; a plain one is certain to let vehicles through.
fn carve(doc: &mut Doc, path: &[Vec2], radius: f32, rough: bool) {
    let mut pts: Vec<Vec2> = vec![];
    for s in path.windows(2) {
        let n = (s[0].distance(s[1]) / 16.0).ceil().max(1.0) as usize;
        pts.extend((0..n).map(|k| s[0].lerp(s[1], k as f32 / n as f32)));
    }
    // round the corners off
    for _ in 0..12 {
        let o = pts.clone();
        for i in 1..pts.len().saturating_sub(1) {
            pts[i] = (o[i - 1] + o[i] * 2.0 + o[i + 1]) / 4.0;
        }
    }
    let wet = if doc.has_liquid() { doc.liquid_level() + if doc.meta.env.lava { 10.0 } else { -12.0 } } else { f32::MIN };
    let mut hi: Vec<f32> = pts.iter().map(|p| doc.height(*p).max(wet)).collect();
    let mut lo = hi.clone();
    let g = if rough { 17f32 } else { 12.0 }.to_radians().tan();
    let n = pts.len();
    for k in 0..2 * n {
        let (i, j) = if k < n { (k, k.wrapping_sub(1)) } else { (2 * n - 1 - k, 2 * n - k) };
        if j < n {
            let d = pts[i].distance(pts[j]) * g;
            hi[i] = hi[i].min(hi[j] + d);
            lo[i] = lo[i].max(lo[j] - d);
        }
    }
    let (w, d) = (doc.mx() + 1, doc.mz() + 1);
    let mut best = vec![(f32::MAX, 0.0f32); w * d];
    for (i, p) in pts.iter().enumerate() {
        let y = ((hi[i] + lo[i]) / 2.0).max(wet);
        let (x0, z0, x1, z1) = cells(*p, radius, SQ, w, d);
        for z in z0..z1 {
            for x in x0..x1 {
                let q = vec2(x as f32, z as f32) * SQ;
                let e = q.distance(*p) + if rough { (fbm(q.x / 90.0, q.y / 90.0, 3) - 0.5) * 90.0 } else { 0.0 };
                let b = &mut best[z * w + x];
                if e < b.0 {
                    *b = (e, y);
                }
            }
        }
    }
    for (h, (e, y)) in doc.h.iter_mut().zip(best) {
        if e < radius {
            *h += (y - *h) * (1.0 - smooth(0.55, 1.0, e / radius));
        }
    }
}

/// Everything a playable map needs besides the ground itself.
pub fn populate(doc: &mut Doc, g: &GenParams) {
    let mut rng = Rng::new(g.seed as u64 + 99);
    let size = doc.size();
    let sym = doc.meta.sym;
    let m = &mut doc.meta;
    m.spots.clear();
    m.geos.clear();
    m.features.retain(|f| crate::scale::is(&f.name));
    m.starts.clear();
    m.boxes.clear();
    let wet = if doc.has_liquid() { doc.liquid_level() + 12.0 } else { f32::MIN };
    // the base sits in a band at the far edge of the master part
    let (lo, hi) = match sym {
        Sym::MirrorX => (vec2(0.03, 0.05), vec2(0.24, 0.95)),
        Sym::Quad | Sym::Diagonal => (vec2(0.03, 0.03), vec2(0.34, 0.34)),
        _ => (vec2(0.05, 0.03), vec2(0.95, 0.24)),
    };
    let (lo, hi) = (lo * size, hi * size);
    let reach = crate::check::largest_region(doc, 27.0);
    let n = g.players.max(1);
    let long = (hi - lo).max_element();
    let mut gap = (long / n as f32).min(1100.0) * 0.95;
    let mut pts: Vec<Vec2> = vec![];
    while gap > 200.0 {
        pts.clear();
        for _ in 0..n * 300 {
            let p = lo + (hi - lo) * vec2(rng.f(), rng.f());
            if pts.iter().all(|q| q.distance(p) > gap) && doc.height(p) > wet && doc.buildable(p, 90.0) && reach.at(p) {
                pts.push(p.round());
                if pts.len() == n {
                    break;
                }
            }
        }
        if pts.len() == n {
            break;
        }
        gap *= 0.8;
    }
    pts.sort_by(|a, b| a.x.total_cmp(&b.x));
    doc.meta.starts = pts.into_iter().map(|p| Start { p, ally: 0 }).collect();
    doc.meta.boxes = vec![StartBox::rect((lo - 0.05 * size).max(Vec2::ZERO), hi, 0, 0)];
    doc.symmetrize_items(sym);

    connect(doc);
    types_by_slope(doc);
    let reach = crate::check::reach(doc, crate::check::VEHICLE);

    let per_side = ((size.x * size.y / 9.5e5) as usize / sym.group().len()).max(4);
    let taken: Vec<Vec2> = doc.meta.starts.iter().map(|s| s.p).collect();
    let mut geos = vec![];
    for gap in [900.0, 600.0, 350.0] {
        if geos.is_empty() {
            geos = spread(doc, &mut rng, (per_side / 9).max(1), gap, 200.0, &taken, |p| doc.buildable(p, 60.0) && doc.height(p) > wet && reach.at(p));
        }
    }
    doc.meta.geos = geos.iter().flat_map(|p| sym.group().iter().map(|x| x.apply(*p, size))).collect();
    distribute_metal(doc, per_side, 2.0, g.seed as u64);

    let set = if doc.meta.env.lava { &[1][..] } else { &[0, 1][..] };
    let mut items = vec![];
    for (k, kind) in set.iter().enumerate() {
        let n = (size.x * size.y / if *kind == 0 { 9.0e4 } else { 5.0e5 }) as usize / sym.group().len();
        let names: Vec<String> = feature_names(*kind).into_iter().filter(|n| !n.starts_with(crate::flora::MARK)).collect();
        for _ in 0..n * 3 {
            let p = vec2(rng.f() * size.x, rng.f() * size.y);
            let clump = fbm(p.x / 520.0 + k as f32 * 31.0, p.y / 520.0, 3);
            let busy = doc.meta.starts.iter().any(|s| s.p.distance(p) < 260.0) || doc.meta.spots.iter().any(|s| s.p.distance(p) < 90.0) || doc.meta.geos.iter().any(|s| s.distance(p) < 110.0);
            if sym.is_master(p, size) && clump > 0.54 && doc.height(p) > wet && doc.slope(p) < 30.0 && !busy {
                items.push(Feature { name: names[(rng.f() * names.len() as f32) as usize % names.len()].clone(), p: p.round(), rot: rng.range(0.0, std::f32::consts::TAU), scale: 1.0 });
            }
        }
    }
    let placed: Vec<Feature> = items.iter().flat_map(|f| sym.group().iter().map(|x| Feature { p: x.apply(f.p, size), rot: x.heading(f.rot), ..f.clone() })).collect();
    doc.meta.features.extend(placed);
    auto_grass(doc, 0.6);
}

/// Features that are always at hand: the game ships them, or [`crate::flora`] makes them.
pub fn feature_names(set: usize) -> Vec<String> {
    match set {
        // the game maps its 16 tree names to four models, so four are listed
        0 => (0..4).map(|i| format!("treetype{i}")).chain(crate::flora::names(false)).collect(),
        1 => (1..=30).map(|i| format!("rocks30_def_{i:02}")).chain(crate::flora::names(true)).collect(),
        _ => ["", "_violet", "_blue", "_green", "_lime", "_obsidian", "_quartz", "_orange", "_red", "_teal", "_team"].iter().flat_map(|c| (1..=3).map(move |i| format!("pilha_crystal{c}{i}"))).collect(),
    }
}

/// 0 tree, 1 rock, 2 crystal, 3 anything else.
pub fn feature_kind(name: &str) -> usize {
    let n = name.to_lowercase();
    if ["tree", "pine", "palm", "bush", "fir", "birch", "leafy", "fern", "plant", "cycas", "ad0_", "oak", "banyan"].iter().any(|t| n.contains(t)) { 0 } else if n.contains("rock") || n.contains("stone") || n.contains("boulder") { 1 } else if n.contains("crystal") { 2 } else { 3 }
}

// ---------------------------------------------------------------- brushes

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Raise,
    Lower,
    Smooth,
    Flatten,
    Ramp,
    Noise,
    Terrace,
    Erode,
    Stamp,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    Circle,
    Rectangle,
    Ellipse,
    Diamond,
    Jagged,
    Blob,
}

impl Form {
    pub const ALL: [Form; 6] = [Form::Circle, Form::Rectangle, Form::Ellipse, Form::Diamond, Form::Jagged, Form::Blob];
    /// Random outlines, drawn anew after every use.
    pub fn random(self) -> bool {
        matches!(self, Form::Jagged | Form::Blob)
    }
}

/// Corners of the random outlines.
const SPIKES: usize = 14;

#[derive(Clone)]
pub struct Brush {
    pub radius: f32,
    /// 0..1
    pub strength: f32,
    /// 0 is a hard edge, 1 falls off from the centre.
    pub falloff: f32,
    pub step: f32,
    pub form: Form,
    /// Width across the shape as a part of its length.
    pub ratio: f32,
    /// Degrees.
    pub turn: f32,
    pub seed: u32,
    /// The side of the symmetry that this copy of the brush works on.
    pub side: crate::sym::Xf,
}

impl Brush {
    pub fn new(radius: f32) -> Brush {
        Brush { radius, strength: 0.45, falloff: 0.7, step: 48.0, form: Form::Circle, ratio: 1.0, turn: 0.0, seed: 1, side: crate::sym::Xf::Id }
    }
    /// The same brush as it looks on another side of the map.
    pub fn on(&self, side: crate::sym::Xf) -> Brush {
        Brush { side, ..self.clone() }
    }
    /// How far the shape can reach from its centre.
    pub fn reach(&self) -> f32 {
        if matches!(self.form, Form::Rectangle) { self.radius * (1.0 + self.ratio * self.ratio).sqrt() } else { self.radius }
    }
    fn spike(&self, i: usize) -> f32 {
        let k = (i % SPIKES) as i32;
        0.5 + 0.5 * crate::noise::hash(k * 31 + 7, self.seed as i32)
    }
    /// Distance to the edge along the direction `a`, for a shape of radius 1.
    fn rim(&self, a: f32) -> f32 {
        let t = a.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * SPIKES as f32;
        let (i, f) = ((t as usize).min(SPIKES - 1), t.fract());
        let (r0, r1) = (self.spike(i), self.spike(i + 1));
        if self.form == Form::Blob {
            return r0 + (r1 - r0) * smooth(0.0, 1.0, f);
        }
        // the straight edge between two corners, met by the ray
        let w = std::f32::consts::TAU / SPIKES as f32;
        r0 * r1 * w.sin() / (r0 * (f * w).sin() + r1 * ((1.0 - f) * w).sin())
    }
    /// 0 at the centre, 1 on the edge of the shape.
    fn depth(&self, d: Vec2) -> f32 {
        if self.form == Form::Circle {
            return d.length() / self.radius;
        }
        let q = Vec2::from_angle(-self.turn.to_radians()).rotate(self.side.turn(d)) / self.radius;
        let q = vec2(q.x, q.y / self.ratio.max(0.05));
        match self.form {
            Form::Circle | Form::Ellipse => q.length(),
            Form::Rectangle => q.abs().max_element(),
            Form::Diamond => q.x.abs() + q.y.abs(),
            Form::Jagged | Form::Blob => q.length() / self.rim(q.y.atan2(q.x)),
        }
    }
    /// The edge, drawn `k` times as large, around the centre.
    pub fn outline(&self, k: f32) -> Vec<Vec2> {
        let n = if self.form == Form::Circle { 72 } else { SPIKES * 12 };
        (0..n)
            .map(|i| {
                let d = Vec2::from_angle(i as f32 / n as f32 * std::f32::consts::TAU);
                d / self.depth(d).max(1e-6) * k
            })
            .collect()
    }
    /// Strength at the offset `d` from the centre.
    #[inline]
    pub fn weight(&self, d: Vec2) -> f32 {
        self.fade(self.depth(d))
    }
    fn fade(&self, t: f32) -> f32 {
        if t >= 1.0 {
            return 0.0;
        }
        let inner = 1.0 - self.falloff.clamp(0.02, 1.0);
        1.0 - smooth(inner, 1.0, t)
    }
}

/// Grid cells of a raster that a circle touches: (x0, z0, x1, z1), half open.
pub fn cells(c: Vec2, r: f32, cell: f32, w: usize, h: usize) -> (usize, usize, usize, usize) {
    let lo = ((c - r) / cell).floor().max(Vec2::ZERO);
    let hi = ((c + r) / cell).ceil() + 1.0;
    ((lo.x as usize).min(w), (lo.y as usize).min(h), (hi.x.max(0.0) as usize).min(w), (hi.y.max(0.0) as usize).min(h))
}

/// With symmetry several brushes run at once: each cell follows only the closest one,
/// so strokes near the axis do not add up.
#[inline]
fn mine(p: Vec2, all: &[Vec2], i: usize) -> bool {
    let d = p.distance_squared(all[i]);
    all.iter().enumerate().all(|(k, c)| k == i || if k < i { p.distance_squared(*c) > d } else { p.distance_squared(*c) >= d })
}

/// Applies a height brush once. `target` is the height that Flatten pulls to.
pub fn brush_height(doc: &mut Doc, op: Op, b: &Brush, all: &[Vec2], i: usize, target: f32, dt: f32) -> Rows {
    let c = all[i];
    let (w, d) = (doc.mx() + 1, doc.mz() + 1);
    let (x0, z0, x1, z1) = cells(c, b.reach(), SQ, w, d);
    let area = Rows { x0, z0, x1, z1 };
    if op == Op::Erode {
        let n = (b.radius * b.radius / 64.0 * 0.5 * b.strength * dt * 12.0) as usize;
        let seed = (c.x * 31.0 + c.y * 17.0) as u64 ^ doc.h[z0.min(d - 1) * w + x0.min(w - 1)].to_bits() as u64;
        let g = 42;
        let wide = Rows { x0: x0.saturating_sub(g), z0: z0.saturating_sub(g), x1: (x1 + g).min(w), z1: (z1 + g).min(d) };
        let old: Option<Vec<f32>> = (b.form != Form::Circle).then(|| (wide.z0..wide.z1).flat_map(|z| doc.h[z * w + wide.x0..z * w + wide.x1].to_vec()).collect());
        erode_rain(&mut doc.h, w, d, n.clamp(20, 6000), seed, Some((c / SQ, b.reach() / SQ)));
        // the rain falls in a circle: keep what it did inside the shape
        for (i, o) in old.iter().flatten().enumerate() {
            let (x, z) = (wide.x0 + i % (wide.x1 - wide.x0), wide.z0 + i / (wide.x1 - wide.x0));
            let h = &mut doc.h[z * w + x];
            *h = o + (*h - o) * b.weight(vec2(x as f32, z as f32) * SQ - c);
        }
        return wide;
    }
    let old: Option<Vec<f32>> = (op == Op::Smooth).then(|| {
        let (a, e) = (x0.saturating_sub(2), (x1 + 2).min(w));
        (z0.saturating_sub(2)..(z1 + 2).min(d)).flat_map(|z| doc.h[z * w + a..z * w + e].to_vec()).collect()
    });
    let (ox, oz) = (x0.saturating_sub(2), z0.saturating_sub(2));
    let (ow, od) = ((x1 + 2).min(w) - ox, (z1 + 2).min(d) - oz);
    for z in z0..z1 {
        for x in x0..x1 {
            let p = vec2(x as f32, z as f32) * SQ;
            let k = b.weight(p - c) * b.strength;
            if k <= 0.0 || !mine(p, all, i) {
                continue;
            }
            let h = &mut doc.h[z * w + x];
            match op {
                Op::Raise => *h += k * dt * 260.0,
                Op::Lower => *h -= k * dt * 260.0,
                Op::Flatten => *h += (target - *h) * (k * dt * 14.0).min(1.0),
                Op::Noise => *h += (fbm(p.x / 46.0, p.y / 46.0, 3) - 0.5) * k * dt * 260.0,
                Op::Terrace => {
                    let s = b.step.max(8.0);
                    let t = *h / s;
                    let (n, f) = (t.floor(), t - t.floor());
                    *h += ((n + smooth(0.38, 0.62, f)) * s - *h) * (k * dt * 8.0).min(1.0);
                }
                Op::Smooth => {
                    let o = old.as_ref().unwrap();
                    let (u, j) = (x - ox, z - oz);
                    let (mut s, mut n) = (0.0, 0.0);
                    for zz in j.saturating_sub(2)..(j + 3).min(od) {
                        for xx in u.saturating_sub(2)..(u + 3).min(ow) {
                            s += o[zz * ow + xx];
                            n += 1.0;
                        }
                    }
                    *h += (s / n - *h) * (k * dt * 20.0).min(1.0);
                }
                _ => {}
            }
        }
    }
    area
}

/// A straight slope from `a` to `c`, as wide as the brush.
pub fn ramp(doc: &mut Doc, a: Vec2, ya: f32, c: Vec2, yc: f32, b: &Brush) -> Rows {
    let (w, d) = (doc.mx() + 1, doc.mz() + 1);
    let mid = (a + c) / 2.0;
    let (x0, z0, x1, z1) = cells(mid, a.distance(c) / 2.0 + b.radius, SQ, w, d);
    let len2 = a.distance_squared(c).max(1.0);
    for z in z0..z1 {
        for x in x0..x1 {
            let p = vec2(x as f32, z as f32) * SQ;
            let t = (p - a).dot(c - a) / len2;
            // the ramp ends square, so a second one can start right where this one stops
            if !(0.0..=1.0).contains(&t) {
                continue;
            }
            let k = b.fade(p.distance(a + (c - a) * t) / b.radius);
            if k > 0.0 {
                let h = &mut doc.h[z * w + x];
                *h += (ya + (yc - ya) * t - *h) * k;
            }
        }
    }
    Rows { x0, z0, x1, z1 }
}

pub struct StampImage {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

pub fn stamp(doc: &mut Doc, kind: usize, c: Vec2, radius: f32, height: f32, rot: f32, img: Option<&StampImage>) -> Rows {
    let (w, d) = (doc.mx() + 1, doc.mz() + 1);
    let (x0, z0, x1, z1) = cells(c, radius * 1.42, SQ, w, d);
    for z in z0..z1 {
        for x in x0..x1 {
            // stamp space: u grows along the heading's right hand side
            let q = vec2(x as f32, z as f32) * SQ - c;
            let u = (q.x * rot.cos() - q.y * rot.sin()) / radius;
            let v = (q.x * rot.sin() + q.y * rot.cos()) / radius;
            let r = (u * u + v * v).sqrt();
            let s = match kind {
                0 => 1.0 - smooth(0.0, 1.0, r),
                1 => 1.0 - smooth(0.68, 0.94, r),
                2 => (-(r - 0.72) * (r - 0.72) * 42.0).exp() - (1.0 - smooth(0.4, 0.72, r)) * 0.45,
                3 => (1.0 - smooth(0.0, 0.42, u.abs())) * (1.0 - smooth(0.6, 1.0, v.abs())),
                4 => -(1.0 - smooth(0.55, 0.95, r)),
                _ => match img {
                    Some(i) if u.abs() < 1.0 && v.abs() < 1.0 => sample(&i.v, i.w, i.h, (u + 1.0) / 2.0 * (i.w - 1) as f32, (v + 1.0) / 2.0 * (i.h - 1) as f32),
                    _ => 0.0,
                },
            };
            doc.h[z * w + x] += s * height;
        }
    }
    Rows { x0, z0, x1, z1 }
}

/// Paints layer `layer` (or erases back to automatic with `None`).
pub fn paint_layer(doc: &mut Doc, layer: Option<usize>, b: &Brush, all: &[Vec2], n: usize, dt: f32) -> Rows {
    let c = all[n];
    let (w, d) = (doc.mx(), doc.mz());
    let (x0, z0, x1, z1) = cells(c, b.reach(), SQ, w, d);
    for z in z0..z1 {
        for x in x0..x1 {
            let at = (vec2(x as f32, z as f32) + 0.5) * SQ;
            let k = b.weight(at - c) * b.strength * (dt * 14.0).min(1.0);
            if k <= 0.0 || !mine(at, all, n) {
                continue;
            }
            let p = &mut doc.paint[z * w + x];
            for (i, v) in p.iter_mut().enumerate() {
                let to = if Some(i) == layer { 255.0 } else { 0.0 };
                let d = (to - *v as f32) * k;
                *v = (*v as f32 + if d > 0.0 { d.ceil() } else { d.floor() }).clamp(0.0, 255.0) as u8;
            }
            let t: u32 = p.iter().map(|v| *v as u32).sum();
            if t > 255 {
                let over = (t - 255) as u8;
                let i = (0..4).filter(|i| Some(*i) != layer).max_by_key(|i| p[*i]).unwrap();
                p[i] = p[i].saturating_sub(over);
            }
        }
    }
    Rows { x0, z0, x1, z1 }
}

/// Paints a byte raster whose cells are `cell` elmos wide. Returns the touched squares.
pub fn paint_bytes(v: &mut [u8], w: usize, cell: f32, c: Vec2, b: &Brush, f: impl Fn(f32, u8) -> u8) -> Rows {
    let d = v.len() / w;
    let (x0, z0, x1, z1) = cells(c, b.reach(), cell, w, d);
    for z in z0..z1 {
        for x in x0..x1 {
            let k = b.weight((vec2(x as f32, z as f32) + 0.5) * cell - c);
            if k > 0.0 {
                let o = &mut v[z * w + x];
                *o = f(k, *o);
            }
        }
    }
    let s = (cell / SQ) as usize;
    Rows { x0: x0 * s, z0: z0 * s, x1: x1 * s, z1: z1 * s }
}
