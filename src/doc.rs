//! The map document: raster layers, placed items and settings.

use crate::noise::smooth;
use glam::{vec2, vec3, Vec2, Vec3};
use image::RgbImage;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Elmos (world units) per heightmap square.
pub const SQ: f32 = 8.0;

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Spot {
    pub p: Vec2,
    /// Metal per second that a tier 1 extractor earns here.
    pub value: f32,
    /// Came with a map whose texture already shows it, so nothing is painted under it.
    #[serde(default)]
    pub drawn: bool,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Feature {
    pub name: String,
    pub p: Vec2,
    /// Radians: 0 faces south (+z), growing towards east (+x).
    pub rot: f32,
    pub scale: f32,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Start {
    pub p: Vec2,
    pub ally: usize,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct StartBox {
    /// What the box covers; a polygon keeps its bounds here.
    pub min: Vec2,
    pub max: Vec2,
    pub ally: usize,
    /// Only for games with this many teams; 0 is the default arrangement.
    #[serde(default)]
    pub teams: usize,
    /// Corners of a polygon; empty for a rectangle.
    #[serde(default)]
    pub poly: Vec<Vec2>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct TerrainType {
    pub name: String,
    pub color: [u8; 3],
    pub tank: f32,
    pub bot: f32,
    pub hover: f32,
    pub ship: f32,
    pub hardness: f32,
    pub tracks: bool,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Layer {
    pub color: [u8; 3],
    pub alt: [u8; 3],
    /// Strength of this layer's detail normal texture in the game.
    pub detail: f32,
    /// Repeats of the detail texture per elmo.
    pub scale: f32,
    /// Elmos covered by one repeat of an imported layer picture.
    #[serde(default = "tile_size")]
    pub tile: f32,
}

fn tile_size() -> f32 {
    512.0
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Look {
    pub layers: [Layer; 4],
    pub variation: f32,
    pub topolines: f32,
    pub topo_step: f32,
    pub shade: f32,
    pub gravel_from: f32,
    pub rock_from: f32,
    pub shore: f32,
    /// How strongly metal spots and vents stain the ground.
    #[serde(default = "one")]
    pub marks: f32,
    /// How clearly the exposed metal shows under metal spots. Negative in projects from before
    /// it existed, until they are opened.
    #[serde(default = "unset")]
    pub veins: f32,
}

fn unset() -> f32 {
    -1.0
}

fn one() -> f32 {
    1.0
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Env {
    /// Degrees: 0 is north, growing eastwards.
    pub sun_azimuth: f32,
    pub sun_height: f32,
    pub sun_color: [f32; 3],
    pub ambient: [f32; 3],
    pub shadow: f32,
    pub unit_light: f32,
    pub wind_min: f32,
    pub wind_max: f32,
    pub tidal: f32,
    pub gravity: f32,
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_color: [f32; 3],
    pub sky_color: [f32; 3],
    /// File copied into the map as the sky cube map.
    pub skybox: Option<String>,
    pub water: bool,
    pub water_color: [f32; 3],
    pub water_alpha: f32,
    pub water_damage: f32,
    pub lava: bool,
    pub lava_level: f32,
    pub lava_damage: f32,
    pub lava_tide: f32,
}

impl Default for Env {
    fn default() -> Self {
        Env {
            sun_azimuth: 330.0,
            sun_height: 48.0,
            sun_color: [1.0, 0.95, 0.86],
            ambient: [0.42, 0.45, 0.50],
            shadow: 0.8,
            unit_light: 1.0,
            wind_min: 5.0,
            wind_max: 18.0,
            tidal: 13.0,
            gravity: 130.0,
            fog_start: 0.75,
            fog_end: 1.0,
            fog_color: [0.62, 0.70, 0.78],
            sky_color: [0.32, 0.45, 0.60],
            skybox: None,
            water: true,
            water_color: [0.20, 0.42, 0.52],
            water_alpha: 0.5,
            water_damage: 0.0,
            lava: false,
            lava_level: 0.0,
            lava_damage: 100.0,
            lava_tide: 2.0,
        }
    }
}

impl Env {
    /// Unit vector from the ground to the sun.
    pub fn sun_dir(&self) -> Vec3 {
        let (a, h) = (self.sun_azimuth.to_radians(), self.sun_height.to_radians());
        vec3(a.sin() * h.cos(), h.sin(), -a.cos() * h.cos())
    }
}

/// Ready-made looks, in the order of the environment buttons.
pub fn look_preset(i: usize) -> (Look, Env) {
    let c: [[[u8; 3]; 2]; 4] = match i {
        1 => [[[98, 118, 62], [126, 134, 78]], [[142, 128, 92], [120, 108, 80]], [[104, 102, 98], [82, 82, 84]], [[206, 190, 146], [184, 166, 122]]],
        2 => [[[66, 58, 54], [84, 70, 62]], [[88, 70, 58], [66, 54, 48]], [[50, 46, 46], [70, 60, 56]], [[106, 74, 52], [84, 56, 42]]],
        3 => [[[184, 152, 104], [200, 168, 118]], [[164, 124, 84], [146, 108, 74]], [[142, 92, 64], [118, 76, 56]], [[214, 186, 138], [198, 168, 120]]],
        4 => [[[206, 214, 220], [186, 198, 208]], [[156, 166, 174], [136, 146, 156]], [[96, 104, 114], [76, 84, 96]], [[176, 192, 202], [158, 176, 190]]],
        5 => [[[92, 74, 108], [112, 92, 120]], [[120, 96, 112], [98, 78, 98]], [[62, 62, 82], [80, 76, 98]], [[98, 138, 126], [82, 118, 112]]],
        _ => [[[92, 102, 58], [122, 122, 72]], [[144, 124, 88], [122, 104, 74]], [[110, 104, 98], [84, 80, 78]], [[196, 180, 138], [174, 156, 114]]],
    };
    let detail = [0.5, 0.65, 0.85, 0.4];
    let scale = [0.006, 0.005, 0.0035, 0.006];
    let look = Look {
        layers: std::array::from_fn(|k| Layer { color: c[k][0], alt: c[k][1], detail: detail[k], scale: scale[k], tile: tile_size() }),
        variation: 0.5,
        topolines: 0.15,
        topo_step: 24.0,
        shade: 0.25,
        gravel_from: 27.0,
        rock_from: 48.0,
        shore: 14.0,
        marks: 1.0,
        veins: 1.0,
    };
    let d = Env::default();
    let env = match i {
        1 => Env { water_color: [0.10, 0.38, 0.52], tidal: 18.0, wind_max: 20.0, sky_color: [0.30, 0.52, 0.72], ..d },
        2 => Env { water: false, lava: true, sun_color: [1.0, 0.80, 0.62], ambient: [0.42, 0.34, 0.32], fog_color: [0.34, 0.20, 0.15], sky_color: [0.26, 0.15, 0.12], tidal: 0.0, wind_min: 2.0, wind_max: 12.0, ..d },
        3 => Env { sun_color: [1.0, 0.92, 0.76], ambient: [0.46, 0.42, 0.38], fog_color: [0.80, 0.70, 0.55], sky_color: [0.55, 0.60, 0.66], sun_height: 56.0, wind_max: 22.0, tidal: 8.0, ..d },
        4 => Env { sun_color: [0.92, 0.95, 1.0], ambient: [0.46, 0.50, 0.58], fog_color: [0.78, 0.84, 0.90], sky_color: [0.52, 0.64, 0.76], sun_height: 40.0, water_color: [0.24, 0.44, 0.56], ..d },
        5 => Env { sun_color: [0.95, 0.86, 1.0], ambient: [0.44, 0.40, 0.52], fog_color: [0.38, 0.32, 0.50], sky_color: [0.22, 0.18, 0.34], water_color: [0.16, 0.50, 0.44], ..d },
        _ => d,
    };
    (look, env)
}

/// Everything except the raster layers.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Meta {
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    /// Map size in Spring map units of 512 elmos, always even.
    pub sx: usize,
    pub sz: usize,
    pub sym: crate::sym::Sym,
    pub spots: Vec<Spot>,
    pub geos: Vec<Vec2>,
    pub features: Vec<Feature>,
    pub starts: Vec<Start>,
    pub boxes: Vec<StartBox>,
    pub types: Vec<TerrainType>,
    pub look: Look,
    pub env: Env,
    pub extractor_radius: f32,
    /// The map this one was opened from, until its texture is replaced.
    #[serde(default)]
    pub origin: Option<Box<Origin>>,
}

/// What an opened .sd7 said, so that a copy of it stays true to everything that was not edited.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Origin {
    /// Its mapinfo.lua.
    pub info: String,
    /// The settings as they were read, without the placed items.
    pub meta: Meta,
    /// Fingerprint of the grass as it was read.
    pub grass: u64,
}

pub fn fingerprint(v: &[u8]) -> u64 {
    v.iter().fold(0xcbf29ce484222325, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3))
}

#[derive(Clone)]
pub struct Doc {
    pub meta: Meta,
    /// (mapx+1) * (mapz+1) heights in elmos. Water is always at 0.
    pub h: Vec<f32>,
    /// mapx * mapz hand-painted layer weights; what is left up to 255 stays automatic.
    pub paint: Vec<[u8; 4]>,
    /// (mapx/2) * (mapz/2) terrain type indexes.
    pub types: Vec<u8>,
    /// (mapx/4) * (mapz/4) grass density.
    pub grass: Vec<u8>,
    /// (mapx/2) * (mapz/2) painted shine: 128 is the ground's own, 0 is dull, 255 is wet.
    pub gloss: Vec<u8>,
    pub assets: Assets,
}

/// Imported pictures and models. Shared, so copies of the document stay cheap.
#[derive(Clone, Default)]
pub struct Assets {
    /// Finished map texture of any size, stretched over the map.
    pub diffuse: Option<Arc<RgbImage>>,
    /// Picture that shows the map in lists and as its minimap, instead of the one made from it.
    pub preview: Option<Arc<RgbImage>>,
    /// The compressed tiles that `diffuse` was read from, to write them back untouched.
    pub tiles: Option<Arc<Tiles>>,
    /// Tiling pictures that replace the built-in material of a layer.
    pub layers: [Option<Arc<RgbImage>>; 4],
    pub pack: Arc<Pack>,
}

/// The ground texture of an opened map, as its .smt files hold it.
pub struct Tiles {
    pub data: Vec<u8>,
    /// Tile of every 4x4 square block.
    pub index: Vec<i32>,
}

/// Files that travel inside the map: models, textures and definitions.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Pack {
    pub files: Vec<(String, Arc<Vec<u8>>)>,
    /// Feature names that these files define.
    pub names: Vec<String>,
}

impl Assets {
    pub fn same(&self, o: &Assets) -> bool {
        let eq = |a: &Option<Arc<RgbImage>>, b: &Option<Arc<RgbImage>>| match (a, b) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        eq(&self.diffuse, &o.diffuse) && (0..4).all(|i| eq(&self.layers[i], &o.layers[i])) && Arc::ptr_eq(&self.pack, &o.pack)
    }
}

impl Doc {
    pub fn new(name: &str, sx: usize, sz: usize) -> Doc {
        let (sx, sz) = (sx.clamp(2, 64).div_ceil(2) * 2, sz.clamp(2, 64).div_ceil(2) * 2);
        let (mx, mz) = (sx * 64, sz * 64);
        let (look, env) = look_preset(0);
        let ty = |name: &str, color, v: f32| TerrainType { name: name.into(), color, tank: v, bot: v.max(0.8), hover: v, ship: 1.0, hardness: 1.0, tracks: true };
        Doc {
            meta: Meta {
                name: name.into(),
                version: "1.0".into(),
                author: String::new(),
                description: String::new(),
                sx,
                sz,
                sym: crate::sym::Sym::Rot180,
                spots: vec![],
                geos: vec![],
                features: vec![],
                starts: vec![],
                boxes: vec![],
                types: vec![ty("Ground", [63, 167, 150], 1.0), ty("Sand", [240, 192, 74], 0.8), ty("Rock", [184, 53, 44], 0.6)],
                look,
                env,
                extractor_radius: 90.0,
                origin: None,
            },
            h: vec![60.0; (mx + 1) * (mz + 1)],
            paint: vec![[0; 4]; mx * mz],
            types: vec![0; mx * mz / 4],
            grass: vec![0; mx * mz / 16],
            gloss: vec![128; mx * mz / 4],
            assets: Assets::default(),
        }
    }
    pub fn mx(&self) -> usize {
        self.meta.sx * 64
    }
    pub fn mz(&self) -> usize {
        self.meta.sz * 64
    }
    /// Map size in elmos.
    pub fn size(&self) -> Vec2 {
        vec2(self.mx() as f32, self.mz() as f32) * SQ
    }
    pub fn inside(&self, p: Vec2) -> bool {
        let s = self.size();
        p.x >= 0.0 && p.y >= 0.0 && p.x <= s.x && p.y <= s.y
    }
    pub fn height(&self, p: Vec2) -> f32 {
        sample(&self.h, self.mx() + 1, self.mz() + 1, p.x / SQ, p.y / SQ)
    }
    pub fn normal(&self, p: Vec2) -> Vec3 {
        let s = self.size();
        let g = |d: Vec2| {
            let (a, b) = ((p - d).clamp(Vec2::ZERO, s), (p + d).clamp(Vec2::ZERO, s));
            (self.height(b) - self.height(a)) / (b - a).length().max(0.001)
        };
        vec3(-g(vec2(SQ, 0.0)), 1.0, -g(vec2(0.0, SQ))).normalize()
    }
    /// Slope in degrees.
    pub fn slope(&self, p: Vec2) -> f32 {
        self.normal(p).y.clamp(-1.0, 1.0).acos().to_degrees()
    }
    /// The engine's own half-resolution slope map, in degrees (as in ReadMap.cpp).
    pub fn engine_slopes(&self) -> Vec<f32> {
        let (mx, mz) = (self.mx(), self.mz());
        let w = mx + 1;
        let h = &self.h;
        let face = |x: usize, z: usize| {
            let (a, b, c, d) = (h[z * w + x], h[z * w + x + 1], h[(z + 1) * w + x], h[(z + 1) * w + x + 1]);
            let n = |dx: f32, dz: f32| SQ / (SQ * SQ + dx * dx + dz * dz).sqrt();
            [n(b - a, c - a), n(d - c, d - b)]
        };
        let mut out = vec![0.0; mx * mz / 4];
        out.par_chunks_mut(mx / 2).enumerate().for_each(|(z, row)| {
            for (x, o) in row.iter_mut().enumerate() {
                let (mut lo, mut avg) = (1.0f32, 0.0);
                for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    for n in face(x * 2 + i, z * 2 + j) {
                        lo = lo.min(n);
                        avg += n * 0.125;
                    }
                }
                *o = (lo + (avg - lo) * (lo / avg)).clamp(0.0, 1.0).acos().to_degrees();
            }
        });
        out
    }
    pub fn height_range(&self) -> (f32, f32) {
        self.h.iter().fold((f32::MAX, f32::MIN), |a, &v| (a.0.min(v), a.1.max(v)))
    }
    pub fn liquid_level(&self) -> f32 {
        if self.meta.env.lava { self.meta.env.lava_level } else { 0.0 }
    }
    pub fn has_liquid(&self) -> bool {
        self.meta.env.water || self.meta.env.lava
    }
    /// Full layer weights of a cell, automatic plus painted; they add up to 1.
    pub fn weights_at(&self, cx: usize, cz: usize) -> [f32; 4] {
        let (mx, l) = (self.mx(), &self.meta.look);
        let w = mx + 1;
        let (a, b, c, d) = (self.h[cz * w + cx], self.h[cz * w + cx + 1], self.h[(cz + 1) * w + cx], self.h[(cz + 1) * w + cx + 1]);
        let (gx, gz) = ((b + d - a - c) / (2.0 * SQ), (c + d - a - b) / (2.0 * SQ));
        let s = (gx * gx + gz * gz).sqrt().atan().to_degrees();
        let y = (a + b + c + d) * 0.25;
        let rock = smooth(l.rock_from - 5.0, l.rock_from + 5.0, s);
        let gravel = smooth(l.gravel_from - 5.0, l.gravel_from + 5.0, s) * (1.0 - rock);
        let wet = self.liquid_level();
        let sand = if self.has_liquid() { (1.0 - smooth(wet + l.shore * 0.4, wet + l.shore, y)) * (1.0 - rock) } else { 0.0 };
        let auto = [(1.0 - rock - gravel) * (1.0 - sand), gravel * (1.0 - sand), rock, sand];
        let p = self.paint[cz * mx + cx].map(|v| v as f32 / 255.0);
        let keep = (1.0 - p.iter().sum::<f32>()).max(0.0);
        let o: [f32; 4] = std::array::from_fn(|i| auto[i].max(0.0) * keep + p[i]);
        let t = o.iter().sum::<f32>().max(1e-4);
        o.map(|v| v / t)
    }
    /// Is this a place where buildings can stand?
    pub fn buildable(&self, p: Vec2, r: f32) -> bool {
        let y = self.height(p);
        (0..8).all(|i| {
            let q = p + Vec2::from_angle(i as f32 * 0.785) * r;
            self.inside(q) && (self.height(q) - y).abs() < r * 0.28
        })
    }
}

impl Doc {
    /// The same map at another size, either stretched or cropped and extended around the centre.
    pub fn resized(&self, sx: usize, sz: usize, stretch: bool) -> Doc {
        let mut d = Doc::new(&self.meta.name, sx, sz);
        let (sx, sz) = (d.meta.sx, d.meta.sz);
        let (from, to) = (self.size(), d.size());
        let back = |p: Vec2| if stretch { p * from / to } else { p - (to - from) / 2.0 };
        let fwd = |p: Vec2| if stretch { p * to / from } else { p + (to - from) / 2.0 };
        d.meta = Meta { sx, sz, ..self.meta.clone() };
        let w = d.mx() + 1;
        for (i, h) in d.h.iter_mut().enumerate() {
            *h = self.height(back(vec2((i % w) as f32, (i / w) as f32) * SQ).clamp(Vec2::ZERO, from));
        }
        fn near<T: Copy>(out: &mut [T], w: usize, src: &[T], sw: usize, cell: f32, back: &dyn Fn(Vec2) -> Vec2) {
            let sh = src.len() / sw;
            for (i, o) in out.iter_mut().enumerate() {
                let q = back((vec2((i % w) as f32, (i / w) as f32) + 0.5) * cell) / cell;
                *o = src[(q.y.max(0.0) as usize).min(sh - 1) * sw + (q.x.max(0.0) as usize).min(sw - 1)];
            }
        }
        let (mx, smx) = (d.mx(), self.mx());
        near(&mut d.paint, mx, &self.paint, smx, 8.0, &back);
        near(&mut d.types, mx / 2, &self.types, smx / 2, 16.0, &back);
        near(&mut d.gloss, mx / 2, &self.gloss, smx / 2, 16.0, &back);
        near(&mut d.grass, mx / 4, &self.grass, smx / 4, 32.0, &back);
        let m = &mut d.meta;
        m.spots.iter_mut().for_each(|s| s.p = fwd(s.p));
        m.geos.iter_mut().for_each(|s| *s = fwd(*s));
        m.features.iter_mut().for_each(|s| s.p = fwd(s.p));
        m.starts.iter_mut().for_each(|s| s.p = fwd(s.p));
        m.boxes.iter_mut().for_each(|b| *b = b.map(|p| fwd(p).clamp(Vec2::ZERO, to)));
        let ok = |p: Vec2| p.cmpge(Vec2::splat(8.0)).all() && p.cmple(to - 8.0).all();
        m.spots.retain(|s| ok(s.p));
        m.geos.retain(|s| ok(*s));
        m.features.retain(|s| ok(s.p));
        m.starts.retain(|s| ok(s.p));
        m.boxes.retain(|b| (b.max - b.min).min_element() > 64.0);
        d.assets = self.assets.clone();
        d.assets.tiles = None;
        if !stretch {
            // a finished texture no longer lines up once the map is cropped
            d.assets.diffuse = None;
            d.meta.origin = None;
        }
        d
    }
}

/// Bilinear sample of a row-major grid at grid coordinates.
#[inline]
pub fn sample(v: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let (x0, y0) = ((x as usize).min(w - 2), (y as usize).min(h - 2));
    let (u, t) = (x - x0 as f32, y - y0 as f32);
    let i = y0 * w + x0;
    let (a, b, c, d) = (v[i], v[i + 1], v[i + w], v[i + w + 1]);
    (a + (b - a) * u) * (1.0 - t) + (c + (d - c) * u) * t
}

/// Rectangle in heightmap squares, half open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rows {
    pub x0: usize,
    pub z0: usize,
    pub x1: usize,
    pub z1: usize,
}
impl Rows {
    pub fn union(self, o: Rows) -> Rows {
        Rows { x0: self.x0.min(o.x0), z0: self.z0.min(o.z0), x1: self.x1.max(o.x1), z1: self.z1.max(o.z1) }
    }
}
