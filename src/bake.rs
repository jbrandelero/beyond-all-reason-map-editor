//! Turns layer weights into the final texture. `material` mirrors the preview shader.

use crate::doc::*;
use crate::noise::*;
use glam::{vec2, vec3, Vec2, Vec3};
use image::RgbImage;
use rayon::prelude::*;

pub struct Baker<'a> {
    doc: &'a Doc,
    weights: Vec<[f32; 4]>,
    sun: Vec3,
    layers: [[Vec3; 2]; 4],
    /// Squares close to a metal spot or vent, so that the others skip the search.
    /// Metal spots to paint.
    spots: Vec<Vec2>,
    near: Vec<bool>,
}

fn rgb(c: [u8; 3]) -> Vec3 {
    vec3(c[0] as f32, c[1] as f32, c[2] as f32) / 255.0
}

/// Relief of each layer's material at an elmo position, 0..1.
#[inline]
pub fn material_height(p: Vec2) -> [f32; 4] {
    let n2 = fbm(p.x / 14.0, p.y / 14.0, 2);
    let n3 = vnoise(p.x / 2.5, p.y / 2.5);
    let peb = vnoise(p.x / 5.0 + 7.0, p.y / 5.0);
    let rid = 1.0 - (2.0 * fbm(p.x / 30.0 + 50.0, p.y / 30.0, 3) - 1.0).abs() * 1.8;
    let dune = 0.5 + 0.5 * ((p.x * 0.10 + p.y * 0.16) + fbm(p.x / 60.0, p.y / 60.0, 2) * 9.0).sin();
    [0.55 * n2 + 0.45 * n3, 0.35 * n2 + 0.65 * peb, 0.75 * rid + 0.25 * n3, 0.35 * dune + 0.4 * n2 + 0.25 * n3]
}

/// The broad part of the relief. The normal map only carries this: anything finer than its
/// texels would turn into speckles.
#[inline]
fn coarse_height(p: Vec2) -> [f32; 4] {
    let n2 = fbm(p.x / 14.0, p.y / 14.0, 2);
    let rid = 1.0 - (2.0 * fbm(p.x / 30.0 + 50.0, p.y / 30.0, 3) - 1.0).abs() * 1.8;
    let dune = 0.5 + 0.5 * ((p.x * 0.10 + p.y * 0.16) + fbm(p.x / 60.0, p.y / 60.0, 2) * 9.0).sin();
    [n2, n2, rid, 0.35 * dune + 0.4 * n2]
}

/// Where a layer shows its second colour, 0..1. Changes slowly, so that the colours blend.
#[inline]
pub fn tone(p: Vec2, big: f32, variation: f32) -> f32 {
    smooth(0.25, 0.75, big + 0.25 * (fbm(p.x / 45.0, p.y / 45.0, 2) - 0.5)) * (variation * 1.5).min(1.0)
}

/// Soft, height-aware blend of the layer weights.
#[inline]
pub fn blend(w: [f32; 4], d: [f32; 4]) -> [f32; 4] {
    let b: [f32; 4] = std::array::from_fn(|i| if w[i] > 0.004 { w[i] + 0.16 * (d[i] - 0.5) * (w[i] * 4.0).min(1.0) } else { 0.0 });
    let m = b.iter().cloned().fold(0.0, f32::max) - 0.6;
    let c = b.map(|v| (v - m).max(0.0));
    let t = c.iter().sum::<f32>().max(1e-4);
    c.map(|v| v / t)
}

/// Metal spots that the ground texture does not show yet.
pub fn bare_spots(doc: &Doc) -> Vec<Vec2> {
    doc.meta.spots.iter().filter(|s| !s.drawn || doc.assets.diffuse.is_none()).map(|s| s.p).collect()
}

/// Exposed metal at `d` elmos from its spot: how much of it shows, and its relief, 0..1.
#[inline]
fn vein(p: Vec2, d: f32) -> (f32, f32) {
    if d > 64.0 {
        return (0.0, 0.0);
    }
    let edge = d + (fbm(p.x / 15.0 + 3.0, p.y / 15.0, 3) - 0.5) * 52.0;
    let r = 1.0 - (2.0 * fbm(p.x / 12.0 + 20.0, p.y / 7.0, 3) - 1.0).abs() * 1.9;
    (1.0 - smooth(27.0, 33.0, edge), r.clamp(0.0, 1.0))
}

/// Colour of exposed metal: bright ridges, dark cracks and a dark rim.
#[inline]
fn metal(k: f32, r: f32) -> Vec3 {
    vec3(0.25, 0.27, 0.31).lerp(vec3(0.74, 0.77, 0.83), smooth(0.05, 0.85, r)) * (0.45 + 0.55 * k)
}

/// Painted shine: 0 is dull, 1 leaves the ground as it is, 2 is wet.
#[inline]
fn shine(c: [f32; 4], g: f32) -> [f32; 4] {
    if g <= 1.0 {
        return [c[0] * g, c[1] * g, c[2] * g, c[3]];
    }
    let k = (g - 1.0).min(1.0);
    std::array::from_fn(|i| c[i] + ([0.8, 0.8, 0.8, 0.9][i] - c[i]).max(0.0) * k)
}

impl<'a> Baker<'a> {
    pub fn new(doc: &'a Doc) -> Self {
        let (mx, mz) = (doc.mx(), doc.mz());
        let weights = (0..mx * mz).into_par_iter().map(|i| doc.weights_at(i % mx, i / mx)).collect();
        let mut near = vec![false; mx * mz];
        let spots = bare_spots(doc);
        let stains = if doc.meta.look.marks > 0.0 { doc.meta.geos.clone() } else { vec![] };
        for p in spots.iter().copied().chain(stains) {
            let (x0, z0, x1, z1) = crate::terrain::cells(p, 80.0, SQ, mx, mz);
            (z0..z1).for_each(|z| near[z * mx + x0..z * mx + x1].fill(true));
        }
        Baker { spots, near, doc, weights, sun: doc.meta.env.sun_dir(), layers: std::array::from_fn(|i| [rgb(doc.meta.look.layers[i].color), rgb(doc.meta.look.layers[i].alt)]) }
    }
    pub fn weights(&self, p: Vec2) -> [f32; 4] {
        let (w, h) = (self.doc.mx(), self.doc.mz());
        let x = (p.x / SQ - 0.5).clamp(0.0, (w - 1) as f32);
        let y = (p.y / SQ - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = ((x as usize).min(w - 2), (y as usize).min(h - 2));
        let (u, v) = (x - x0 as f32, y - y0 as f32);
        let i = y0 * w + x0;
        let (a, b, c, d) = (self.weights[i], self.weights[i + 1], self.weights[i + w], self.weights[i + w + 1]);
        std::array::from_fn(|k| (a[k] + (b[k] - a[k]) * u) * (1.0 - v) + (c[k] + (d[k] - c[k]) * u) * v)
    }
    /// Colour of one texel, 0..1, at an elmo position.
    pub fn color(&self, p: Vec2) -> Vec3 {
        self.color_on(p, None)
    }
    /// Does the block of 4x4 squares at (x, z) look exactly like the imported texture?
    pub fn untouched(&self, x: usize, z: usize) -> bool {
        let (l, w) = (&self.doc.meta.look, self.doc.mx());
        l.topolines <= 0.0 && l.shade <= 0.0 && (z..z + 4).all(|z| (x..x + 4).all(|x| !self.near[z * w + x] && self.doc.paint[z * w + x] == [0; 4]))
    }
    /// How far the exposed metal covers this place, and its relief there.
    fn vein(&self, p: Vec2) -> (f32, f32) {
        let cell = (p / SQ).clamp(Vec2::ZERO, vec2(self.doc.mx() as f32 - 1.0, self.doc.mz() as f32 - 1.0));
        if !self.near[cell.y as usize * self.doc.mx() + cell.x as usize] {
            return (0.0, 0.0);
        }
        let d = self.spots.iter().map(|s| s.distance_squared(p)).fold(f32::MAX, f32::min).sqrt();
        let (m, r) = vein(p, d);
        (m * self.doc.meta.look.veins.clamp(0.0, 1.0), r)
    }
    /// The same over the pixel `base` of an imported texture, if it is known exactly.
    pub fn color_on(&self, p: Vec2, base: Option<Vec3>) -> Vec3 {
        let l = &self.doc.meta.look;
        let w = self.weights(p);
        let d = material_height(p);
        let b = blend(w, d);
        let big = fbm(p.x / 190.0, p.y / 190.0, 3);
        let t = tone(p, big, l.variation);
        let mut c = Vec3::ZERO;
        for i in 0..4 {
            if b[i] > 0.0 {
                c += b[i] * match &self.doc.assets.layers[i] {
                    Some(img) => image_tiled(img, p / l.layers[i].tile.max(8.0)) * (1.0 + (big - 0.5) * l.variation),
                    None => self.layers[i][0].lerp(self.layers[i][1], t) * (0.80 + 0.40 * d[i]),
                };
            }
        }
        if let Some(img) = &self.doc.assets.diffuse {
            // an imported texture replaces the automatic look; painted layers stay on top
            let s = self.doc.size();
            let cell = (p / SQ).min(vec2(self.doc.mx() as f32 - 1.0, self.doc.mz() as f32 - 1.0));
            let pt = self.doc.paint[cell.y as usize * self.doc.mx() + cell.x as usize];
            let k = pt.iter().map(|v| *v as f32).sum::<f32>() / 255.0;
            c = base.unwrap_or_else(|| image_at(img, p / s)).lerp(c, k.min(1.0));
        }
        let cell = (p / SQ).min(vec2(self.doc.mx() as f32 - 1.0, self.doc.mz() as f32 - 1.0)).max(Vec2::ZERO);
        if self.near[cell.y as usize * self.doc.mx() + cell.x as usize] {
            let m = &self.doc.meta;
            let wob = (fbm(p.x / 11.0, p.y / 11.0, 3) - 0.5) * 34.0;
            for s in &self.spots {
                let k = 1.0 - smooth(24.0, 58.0, s.distance(p) + wob);
                c = c.lerp(vec3(0.30, 0.24, 0.20) * (0.7 + 0.6 * d[1]), k * 0.6 * l.marks);
            }
            let (k, r) = self.vein(p);
            c = c.lerp(metal(k, r), k);
            for g in &m.geos {
                let k = 1.0 - smooth(14.0, 58.0, g.distance(p) + wob * 1.6);
                c = c.lerp(vec3(0.10, 0.08, 0.07), k * 0.85 * l.marks);
            }
        }
        let n = self.doc.normal(p);
        if l.topolines > 0.0 {
            let y = self.doc.height(p) + (big - 0.5) * 10.0;
            let g = (1.0 - n.y * n.y).max(0.0).sqrt() / n.y.max(0.05);
            let q = y / l.topo_step;
            let dist = (q - q.round()).abs() * l.topo_step / g.max(0.02);
            let on = smooth(0.06, 0.14, g) * (1.0 - smooth(0.45, 0.7, g));
            c *= 1.0 - l.topolines * on * (1.0 - smooth(0.8, 2.6, dist));
        }
        if l.shade > 0.0 {
            let lit = (n.dot(self.sun).max(0.0) / self.sun.y.max(0.2)).min(1.5);
            c *= 1.0 + (lit - 1.0) * l.shade;
        }
        c.clamp(Vec3::ZERO, Vec3::ONE)
    }
    /// Micro relief in elmos, used for the normal map.
    fn relief(&self, b: [f32; 4], p: Vec2) -> f32 {
        let d = coarse_height(p);
        let r = b[0] * d[0] * 1.2 + b[1] * d[1] * 2.2 + b[2] * d[2] * 3.0 + b[3] * d[3];
        let (k, v) = self.vein(p);
        r + (3.0 + 5.0 * v - r) * k
    }
    /// A full picture of the map at any resolution.
    pub fn picture(&self, w: usize, h: usize, lit: bool) -> RgbImage {
        let s = self.doc.size();
        let px = vec2(s.x / w as f32, s.y / h as f32);
        let mut buf = vec![0u8; w * h * 3];
        let env = &self.doc.meta.env;
        let wet = self.doc.liquid_level();
        buf.par_chunks_mut(w * 3).enumerate().for_each(|(y, row)| {
            for x in 0..w {
                let p = (vec2(x as f32, y as f32) + 0.5) * px;
                let mut c = (self.color(p - px * 0.25) + self.color(p + px * 0.25)) * 0.5;
                if lit {
                    c *= 0.55 + 0.62 * (self.doc.normal(p).dot(self.sun).max(0.0) / self.sun.y.max(0.2)).min(1.4);
                    let depth = wet - self.doc.height(p);
                    if depth > 0.0 && self.doc.has_liquid() {
                        let w = if env.lava { vec3(1.0, 0.42, 0.10) } else { Vec3::from_array(env.water_color) };
                        c = c.lerp(w, (0.45 + depth / 160.0).min(0.92));
                    }
                }
                let c = (c.clamp(Vec3::ZERO, Vec3::ONE) * 255.0 + 0.5).to_array();
                for k in 0..3 {
                    row[x * 3 + k] = c[k] as u8;
                }
            }
        });
        RgbImage::from_raw(w as u32, h as u32, buf).unwrap()
    }
    /// Tangent-space normal map; alpha says how much it replaces the vertex normal.
    pub fn normal_map(&self, w: usize, h: usize) -> Vec<u8> {
        let s = self.doc.size();
        let e = (s.x / w as f32).max(1.0);
        self.rgba(w, h, |p| {
            let w = self.weights(p);
            let (a, b, c) = (self.relief(w, p), self.relief(w, p + vec2(e, 0.0)), self.relief(w, p + vec2(0.0, e)));
            let n = vec3((a - b) / e, (a - c) / e, 1.0).normalize() * 0.5 + 0.5;
            [n.x, n.y, n.z, 0.85]
        })
    }
    /// Colour and sharpness of the shine. `old` is the map that an opened map came with.
    pub fn specular_map(&self, w: usize, h: usize, old: Option<&image::RgbaImage>) -> Vec<u8> {
        let size = self.doc.size();
        self.rgba(w, h, |p| {
            let (k, r) = self.vein(p);
            let c = if let Some(o) = old {
                let q = (p / size * vec2(o.width() as f32, o.height() as f32)).as_uvec2();
                o.get_pixel(q.x.min(o.width() - 1), q.y.min(o.height() - 1)).0.map(|v| v as f32 / 255.0)
            } else if self.doc.meta.origin.is_some() {
                [0.0, 0.0, 0.0, 0.5]
            } else {
                let d = material_height(p);
                let b = blend(self.weights(p), d);
                let s = 0.03 * b[0] + 0.05 * b[1] + 0.12 * b[2] + 0.05 * b[3];
                let c = self.color(p).lerp(Vec3::ONE, 0.5) * s * (0.6 + 0.8 * d[2]);
                // the engine takes alpha * 16 as the exponent; low ones cover whole slopes in white
                [c.x, c.y, c.z, 0.5 + 0.25 * b[2]]
            };
            shine(std::array::from_fn(|i| c[i] + ([0.55, 0.57, 0.62, 0.7][i] * (0.5 + 0.5 * r) - c[i]) * k), self.gloss(p))
        })
    }
    /// Painted shine, 1 where the ground keeps its own.
    fn gloss(&self, p: Vec2) -> f32 {
        let (w, h) = (self.doc.mx() / 2, self.doc.mz() / 2);
        let q = (p / 16.0 - 0.5).clamp(Vec2::ZERO, vec2(w as f32 - 1.0, h as f32 - 1.0));
        let (x, y) = ((q.x as usize).min(w - 2), (q.y as usize).min(h - 2));
        let (u, v) = (q.x - x as f32, q.y - y as f32);
        let at = |x: usize, y: usize| self.doc.gloss[y * w + x] as f32;
        ((at(x, y) * (1.0 - u) + at(x + 1, y) * u) * (1.0 - v) + (at(x, y + 1) * (1.0 - u) + at(x + 1, y + 1) * u) * v) / 128.0
    }
    pub fn splat_map(&self, w: usize, h: usize) -> Vec<u8> {
        self.rgba(w, h, |p| blend(self.weights(p), material_height(p)))
    }
    fn rgba(&self, w: usize, h: usize, f: impl Fn(Vec2) -> [f32; 4] + Sync) -> Vec<u8> {
        let s = self.doc.size();
        let px = vec2(s.x / w as f32, s.y / h as f32);
        let mut buf = vec![0u8; w * h * 4];
        buf.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
            for x in 0..w {
                let c = f((vec2(x as f32, y as f32) + 0.5) * px);
                for k in 0..4 {
                    row[x * 4 + k] = (c[k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
            }
        });
        buf
    }
}

/// Bilinear lookup with u, v in 0..1.
pub fn image_at(img: &RgbImage, uv: Vec2) -> Vec3 {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let x = (uv.x * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let y = (uv.y * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let raw = img.as_raw();
    let at = |x: usize, y: usize| {
        let i = (y * w + x) * 3;
        vec3(raw[i] as f32, raw[i + 1] as f32, raw[i + 2] as f32)
    };
    let (u, v) = (x - x0 as f32, y - y0 as f32);
    at(x0, y0).lerp(at(x1, y0), u).lerp(at(x0, y1).lerp(at(x1, y1), u), v) / 255.0
}

/// Nearest texel of a repeating picture; the baker is already at one texel per elmo.
fn image_tiled(img: &RgbImage, uv: Vec2) -> Vec3 {
    let (w, h) = (img.width(), img.height());
    let uv = uv - uv.floor();
    let p = img.get_pixel(((uv.x * w as f32) as u32).min(w - 1), ((uv.y * h as f32) as u32).min(h - 1));
    rgb(p.0)
}

/// A tiling detail normal texture for one layer; alpha carries brightness around 0.5.
pub fn detail_normal(layer: usize, n: usize) -> Vec<u8> {
    let s = layer as i32 + 1;
    let oct = |x: f32, y: f32, base: i32, o: u32| {
        let (mut a, mut f, mut v, mut t) = (0.5, base, 0.0, 0.0);
        for k in 0..o {
            v += a * tile_noise(x * f as f32, y * f as f32, f, s * 7 + k as i32);
            t += a;
            a *= 0.55;
            f *= 2;
        }
        v / t
    };
    let h: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|i| {
            let (x, y) = ((i % n) as f32 / n as f32, (i / n) as f32 / n as f32);
            match layer {
                0 => oct(x, y, 16, 4),
                1 => oct(x, y, 24, 3),
                2 => 1.0 - (2.0 * oct(x, y, 5, 5) - 1.0).abs() * 1.7,
                _ => 0.5 + 0.28 * ((x * 10.0 + y * 6.0) * std::f32::consts::TAU + oct(x, y, 4, 3) * 7.0).sin() + 0.3 * (oct(x, y, 32, 3) - 0.5),
            }
        })
        .collect();
    let gain = [5.0, 6.0, 6.0, 4.0][layer] * n as f32 / 512.0;
    // the game adds this brightness to the ground, so on average it has to add nothing
    let mean = h.iter().sum::<f32>() / h.len() as f32;
    let at = |x: usize, y: usize| h[(y % n) * n + x % n];
    (0..n * n)
        .flat_map(|i| {
            let (x, y) = (i % n, i / n);
            let v = vec3((at(x + n - 1, y) - at(x + 1, y)) * gain, (at(x, y + n - 1) - at(x, y + 1)) * gain, 1.0).normalize() * 0.5 + 0.5;
            let a = 0.5 + (at(x, y) - mean) * [0.35, 0.25, 0.12, 0.35][layer];
            [v.x, v.y, v.z, a].map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
        })
        .collect()
}
