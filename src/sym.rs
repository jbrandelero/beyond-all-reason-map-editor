//! Map symmetry: brushes repeat over it, and a finished half can be copied over the rest.

use crate::doc::*;
use crate::noise::smooth;
use glam::{vec2, Vec2};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Sym {
    None,
    MirrorX,
    MirrorZ,
    Rot180,
    Quad,
    Diagonal,
}

/// One member of a symmetry group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Xf {
    Id,
    FlipX,
    FlipZ,
    Rot,
    Diag,
}

impl Sym {
    pub const ALL: [Sym; 6] = [Sym::None, Sym::MirrorX, Sym::MirrorZ, Sym::Rot180, Sym::Quad, Sym::Diagonal];
    pub fn group(self) -> &'static [Xf] {
        match self {
            Sym::None => &[Xf::Id],
            Sym::MirrorX => &[Xf::Id, Xf::FlipX],
            Sym::MirrorZ => &[Xf::Id, Xf::FlipZ],
            Sym::Rot180 => &[Xf::Id, Xf::Rot],
            Sym::Quad => &[Xf::Id, Xf::FlipX, Xf::FlipZ, Xf::Rot],
            Sym::Diagonal => &[Xf::Id, Xf::Diag],
        }
    }
    /// Is this point in the part that the others are copied from?
    pub fn is_master(self, p: Vec2, size: Vec2) -> bool {
        let q = p / size;
        match self {
            Sym::None => true,
            Sym::MirrorX => q.x <= 0.5,
            Sym::MirrorZ => q.y <= 0.5,
            Sym::Rot180 => q.y < 0.5 || (q.y == 0.5 && q.x <= 0.5),
            Sym::Quad => q.x <= 0.5 && q.y <= 0.5,
            Sym::Diagonal => q.x + q.y <= 1.0,
        }
    }
    fn to_master(self, p: Vec2, size: Vec2) -> Vec2 {
        self.group().iter().map(|x| x.apply(p, size)).find(|q| self.is_master(*q, size)).unwrap_or(p)
    }
}

impl Xf {
    pub fn apply(self, p: Vec2, size: Vec2) -> Vec2 {
        match self {
            Xf::Id => p,
            Xf::FlipX => vec2(size.x - p.x, p.y),
            Xf::FlipZ => vec2(p.x, size.y - p.y),
            Xf::Rot => size - p,
            Xf::Diag => vec2((1.0 - p.y / size.y) * size.x, (1.0 - p.x / size.x) * size.y),
        }
    }
    /// The same for a direction. Applying it twice gives the direction back.
    pub fn turn(self, d: Vec2) -> Vec2 {
        match self {
            Xf::Id => d,
            Xf::FlipX => vec2(-d.x, d.y),
            Xf::FlipZ => vec2(d.x, -d.y),
            Xf::Rot => -d,
            Xf::Diag => vec2(-d.y, -d.x),
        }
    }
    pub fn heading(self, a: f32) -> f32 {
        use std::f32::consts::{FRAC_PI_2, PI};
        match self {
            Xf::Id => a,
            Xf::FlipX => -a,
            Xf::FlipZ => PI - a,
            Xf::Rot => a + PI,
            Xf::Diag => -a - FRAC_PI_2,
        }
    }
}

fn copies<T: Clone>(list: &mut Vec<T>, sym: Sym, size: Vec2, gap: f32, pos: impl Fn(&T) -> Vec2, f: impl Fn(Xf, &T) -> T) {
    list.retain(|s| sym.is_master(pos(s), size));
    let base = list.clone();
    for s in &base {
        let mut seen = vec![pos(s)];
        for xf in &sym.group()[1..] {
            let c = f(*xf, s);
            let p = pos(&c);
            // an item on the axis would land on itself
            if seen.iter().all(|q| q.distance(p) > gap) {
                seen.push(p);
                list.push(c);
            }
        }
    }
}

fn raster<T: Copy + Send + Sync>(v: &mut [T], w: usize, cell: f32, sym: Sym, size: Vec2) {
    let old = v.to_vec();
    let h = old.len() / w;
    v.par_chunks_mut(w).enumerate().for_each(|(z, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let q = sym.to_master((vec2(x as f32, z as f32) + 0.5) * cell, size) / cell;
            *o = old[(q.y as usize).min(h - 1) * w + (q.x as usize).min(w - 1)];
        }
    });
}

impl Doc {
    /// Copies the terrain of the master half (or quarter) over the rest of the map.
    pub fn symmetrize_terrain(&mut self, sym: Sym) {
        if sym == Sym::None {
            return;
        }
        let size = self.size();
        let (mx, mz) = (self.mx(), self.mz());
        let old = self.h.clone();
        self.h.par_chunks_mut(mx + 1).enumerate().for_each(|(z, row)| {
            for (x, o) in row.iter_mut().enumerate() {
                let p = vec2(x as f32, z as f32) * SQ;
                let at = |p: Vec2| sample(&old, mx + 1, mz + 1, p.x / SQ, p.y / SQ);
                *o = if sym == Sym::Rot180 {
                    // the halves do not meet at the seam by themselves: blend them there
                    let w = 1.0 - smooth(0.42, 0.58, p.y / size.y);
                    at(p) * w + at(size - p) * (1.0 - w)
                } else {
                    at(sym.to_master(p, size))
                };
            }
        });
        raster(&mut self.paint, mx, 8.0, sym, size);
        raster(&mut self.types, mx / 2, 16.0, sym, size);
        raster(&mut self.grass, mx / 4, 32.0, sym, size);
        raster(&mut self.gloss, mx / 2, 16.0, sym, size);
    }
    /// Copies metal, vents, features, starts and boxes the same way.
    pub fn symmetrize_items(&mut self, sym: Sym) {
        if sym == Sym::None {
            return;
        }
        let size = self.size();
        let m = &mut self.meta;
        copies(&mut m.spots, sym, size, 64.0, |s| s.p, |x, s| Spot { p: x.apply(s.p, size), value: s.value, drawn: false });
        copies(&mut m.geos, sym, size, 64.0, |s| *s, |x, s| x.apply(*s, size));
        copies(&mut m.features, sym, size, 8.0, |s| s.p, |x, s| Feature { p: x.apply(s.p, size), rot: x.heading(s.rot), ..s.clone() });
        let n = sym.group().len();
        m.starts.retain(|s| sym.is_master(s.p, size));
        m.boxes.retain(|b| sym.is_master((b.min + b.max) / 2.0, size));
        let allies: std::collections::BTreeSet<usize> = m.starts.iter().map(|s| s.ally).chain(m.boxes.iter().map(|b| b.ally)).collect();
        let rank = |a: usize| allies.iter().position(|v| *v == a).unwrap_or(0) * n;
        let (starts, boxes) = (std::mem::take(&mut m.starts), std::mem::take(&mut m.boxes));
        for (k, x) in sym.group().iter().enumerate() {
            m.starts.extend(starts.iter().map(|s| Start { p: x.apply(s.p, size), ally: rank(s.ally) + k }));
            m.boxes.extend(boxes.iter().map(|b| StartBox { ally: rank(b.ally) + k, ..b.map(|p| x.apply(p, size)) }));
        }
    }
}
