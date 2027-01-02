//! Broadleaf trees, birches, palms, ferns, alien plants and boulders. The game ships none that a map may use, so these are
//! grown here and packed into the maps that use them.

use crate::lua::Val;
use crate::models::{write_s3o, Mesh, Model, Vertex};
use crate::noise::{fbm, hash};
use crate::tab;
use glam::{vec2, vec3, Quat, Vec2, Vec3};
use image::{Rgba, RgbaImage};
use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

/// Every name that belongs to this module starts with this.
pub const MARK: &str = "cg_";

/// One family: name, title, heights, metal and energy, and whether it stands in the way.
struct Kind(&'static str, &'static str, [f32; 3], [f32; 2], bool);
const KINDS: [Kind; 6] = [
    Kind("leafy", "Broadleaf tree", [66.0, 88.0, 112.0], [0.0, 250.0], true),
    Kind("birch", "Birch", [72.0, 96.0, 122.0], [0.0, 250.0], true),
    Kind("palm", "Palm tree", [66.0, 92.0, 120.0], [0.0, 250.0], true),
    Kind("fern", "Fern and stones", [16.0, 22.0, 30.0], [0.0, 100.0], false),
    Kind("alien_plant", "Alien plant", [26.0, 40.0, 58.0], [0.0, 200.0], true),
    Kind("boulder", "Boulder", [18.0, 32.0, 52.0], [20.0, 0.0], true),
];

/// Names for the palette: plants, or rocks.
pub fn names(rocks: bool) -> Vec<String> {
    KINDS.iter().filter(|k| (k.0 == "boulder") == rocks).flat_map(|k| (1..=3).map(move |i| format!("{MARK}{}_{i}", k.0))).collect()
}

fn split(name: &str) -> Option<(usize, usize)> {
    let (kind, i) = name.strip_prefix(MARK)?.rsplit_once('_')?;
    let i = i.parse::<usize>().ok().filter(|i| (1..=3).contains(i))?;
    Some((KINDS.iter().position(|k| k.0 == kind)?, i))
}

/// Metal and energy of one of these.
pub fn worth(name: &str) -> Option<[f32; 2]> {
    Some(KINDS[split(name)?.0].3)
}

/// The files that a map needs for these features.
pub fn files(used: &[&str]) -> Vec<(String, Vec<u8>)> {
    let mut defs = vec![];
    let mut out = vec![];
    for name in names(false).into_iter().chain(names(true)).filter(|n| used.contains(&n.as_str())) {
        let m = model(&name).unwrap();
        let (lo, hi) = m.mesh.bounds();
        let size = hi - lo;
        let (k, _) = split(&name).unwrap();
        let Kind(_, title, _, [metal, energy], solid) = KINDS[k];
        let wide = if k < 3 { size.y * 0.16 } else { size.x.max(size.z) * 0.8 };
        let foot = (wide / 16.0).round().clamp(1.0, 6.0);
        out.push((format!("objects3d/{name}.s3o"), write_s3o(&m.mesh, "cg_flora_1.dds", "cg_flora_2.dds")));
        let def = tab![
            description: title,
            object: format!("{name}.s3o").as_str(),
            blocking: solid,
            burnable: energy > 0.0,
            flammable: energy > 0.0,
            reclaimable: true,
            energy: energy,
            metal: metal,
            damage: (energy + metal * 10.0).max(200.0),
            mass: 20.0,
            upright: true,
            footprintx: foot,
            footprintz: foot,
            collisionvolumetype: "cylY",
            collisionvolumescales: format!("{:.0} {:.0} {:.0}", wide, size.y, wide).as_str(),
            customparams: tab![category: if energy > 0.0 { "Plants" } else { "Rocks" }, treeshader: if energy > 0.0 { "yes" } else { "no" }],
        ];
        defs.push((name, def));
    }
    if defs.is_empty() {
        return out;
    }
    out.push(("features/cg_flora.lua".into(), Val::Table(defs).file("Plants and rocks from Cartograph").into_bytes()));
    let (w, h) = (SHEET.width() as usize, SHEET.height() as usize);
    out.push(("unittextures/cg_flora_1.dds".into(), crate::smf::dds(SHEET.pixels().flat_map(|p| [p[0], p[1], p[2], 0]).collect(), w, h)));
    out.push(("unittextures/cg_flora_2.dds".into(), crate::smf::dds(SHEET.pixels().flat_map(|p| [0, 5, 215, p[3]]).collect(), w, h)));
    out
}

pub fn model(name: &str) -> Option<Model> {
    let (k, i) = split(name)?;
    let mut g = Grow { m: Mesh::default(), seed: (k * 10 + i) as i32, n: 0 };
    let h = KINDS[k].2[i - 1];
    match k {
        0 => g.leafy(h),
        1 => g.birch(h),
        2 => g.palm(h),
        3 => g.fern(h),
        4 => g.alien(h),
        _ => g.stone(Vec3::ZERO, h, 3),
    }
    Some(Model { mesh: g.m, skin: Some(SHEET.clone()) })
}

// ---------------------------------------------------------------- shapes

/// Parts of the picture, in quarters of it: x, y, width, height.
const BARK: [[f32; 4]; 4] = [[0.0, 0.0, 0.16, 0.25], [0.17, 0.0, 0.16, 0.25], [0.34, 0.0, 0.16, 0.25], [0.25, 0.25, 0.25, 0.25]];
const ROCK: [f32; 4] = [0.0, 0.25, 0.25, 0.25];
const LEAVES: [[f32; 4]; 2] = [[0.5, 0.0, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]];
const FROND: [f32; 4] = [0.0, 0.5, 0.5, 0.5];

fn part(r: [f32; 4], u: f32, v: f32) -> [f32; 2] {
    let e = 0.006; // keeps the neighbours out of the smaller mipmaps
    [r[0] + e + (r[2] - 2.0 * e) * u, r[1] + e + (r[3] - 2.0 * e) * v]
}

struct Grow {
    m: Mesh,
    seed: i32,
    n: i32,
}

impl Grow {
    fn r(&mut self, lo: f32, hi: f32) -> f32 {
        self.n += 1;
        lo + (hi - lo) * hash(self.n * 17 + 3, self.seed * 101 + 11)
    }

    /// A bent, tapering trunk or branch along `line`.
    fn limb(&mut self, line: &[Vec3], r0: f32, r1: f32, sides: usize, bark: usize) {
        let base = self.m.v.len() as u32;
        let last = line.len() - 1;
        for (k, p) in line.iter().enumerate() {
            let t = k as f32 / last as f32;
            let dir = (line[(k + 1).min(last)] - line[k.saturating_sub(1)]).normalize_or(Vec3::Y);
            let x = dir.cross(Vec3::Z).normalize_or(Vec3::X);
            let z = x.cross(dir);
            for s in 0..=sides {
                let a = s as f32 / sides as f32 * TAU;
                let n = x * a.cos() + z * a.sin();
                self.m.v.push(Vertex { p: (*p + n * (r0 + (r1 - r0) * t)).into(), n: n.into(), uv: part(BARK[bark], s as f32 / sides as f32, 1.0 - t) });
            }
        }
        let w = sides as u32 + 1;
        for k in 0..last as u32 {
            for s in 0..sides as u32 {
                let a = base + k * w + s;
                self.m.i.extend([a, a + w, a + 1, a + 1, a + w, a + w + 1]);
            }
        }
    }

    /// Two triangles that show from both sides.
    fn card(&mut self, v: [(Vec3, Vec3, [f32; 2]); 4]) {
        let b = self.m.v.len() as u32;
        self.m.v.extend(v.map(|(p, n, uv)| Vertex { p: p.into(), n: n.into(), uv }));
        self.m.i.extend([b, b + 1, b + 2, b, b + 2, b + 3, b + 2, b + 1, b, b + 3, b + 2, b]);
    }

    /// Foliage: crossed cards, lit as one round crown around `heart`.
    fn puff(&mut self, at: Vec3, size: f32, heart: Vec3, leaves: usize) {
        let turn = Quat::from_rotation_y(self.r(0.0, TAU)) * Quat::from_rotation_x(self.r(-0.5, 0.5)) * Quat::from_rotation_z(self.r(-0.5, 0.5));
        for (x, y) in [(Vec3::X, Vec3::Y), (Vec3::Z, Vec3::Y), (Vec3::X, Vec3::Z)] {
            let (x, y) = (turn * x * size * 0.5, turn * y * size * 0.5);
            self.card([(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| {
                let p = at + x * a + y * b;
                let n = ((p - heart).normalize_or(Vec3::Y) + vec3(0.0, 0.35, 0.0)).normalize();
                (p, n, part(LEAVES[leaves], a * 0.5 + 0.5, 0.5 - b * 0.5))
            }));
        }
    }

    /// A crown filling an ellipsoid, denser towards its surface.
    fn crown(&mut self, heart: Vec3, half: Vec3, count: usize, size: f32, leaves: usize) {
        for k in 0..count {
            let y = 1.0 - 2.0 * (k as f32 + 0.5) / count as f32;
            let a = k as f32 * 2.399963 + self.r(-0.3, 0.3);
            let d = vec3(a.cos() * (1.0 - y * y).sqrt(), y, a.sin() * (1.0 - y * y).sqrt()) * self.r(0.45, 0.95);
            let s = size * self.r(0.8, 1.2);
            self.puff(heart + d * half, s, heart - vec3(0.0, half.y * 0.4, 0.0), leaves);
        }
    }

    fn trunk(&mut self, h: f32, bend: f32) -> Vec<Vec3> {
        let (a, b) = (self.r(0.0, TAU), self.r(0.6, 1.0) * bend);
        (0..=5).map(|k| { let t = k as f32 / 5.0; vec3(a.cos() * b * t * t, t, a.sin() * b * t * t) * h }).collect()
    }

    fn leafy(&mut self, h: f32) {
        let t = self.trunk(h * 0.62, 0.10);
        self.limb(&t, h * 0.045, h * 0.018, 8, 1);
        let top = *t.last().unwrap();
        for k in 0..6 {
            let a = k as f32 / 6.0 * TAU + self.r(-0.4, 0.4);
            let from = t[2 + k % 3];
            let to = vec3(top.x + a.cos() * h * 0.26, h * self.r(0.48, 0.74), top.z + a.sin() * h * 0.26);
            self.limb(&[from, from.lerp(to, 0.5) - vec3(0.0, h * 0.02, 0.0), to], h * 0.017, h * 0.006, 5, 1);
        }
        let half = vec3(h * self.r(0.29, 0.34), h * 0.25, h * self.r(0.29, 0.34));
        self.crown(vec3(top.x, h * 0.68, top.z), half, 34, h * 0.30, 0);
    }

    fn birch(&mut self, h: f32) {
        let t = self.trunk(h * 0.9, 0.06);
        self.limb(&t, h * 0.022, h * 0.006, 7, 0);
        for k in 0..7 {
            let a = k as f32 * 2.4 + self.r(-0.3, 0.3);
            let from = t[1 + k % 4].lerp(t[2 + k % 4], 0.5);
            let out = h * self.r(0.07, 0.11);
            self.limb(&[from, from + vec3(a.cos() * out, h * 0.09, a.sin() * out)], h * 0.007, h * 0.003, 4, 0);
        }
        let at = t[3];
        self.crown(vec3(at.x, h * 0.64, at.z), vec3(h * 0.16, h * 0.32, h * 0.16), 34, h * 0.19, 1);
    }

    fn palm(&mut self, h: f32) {
        let tall = h * 0.84;
        let (a, b) = (self.r(0.0, TAU), self.r(0.10, 0.24) * tall);
        let t: Vec<Vec3> = (0..=7).map(|k| { let t = k as f32 / 7.0; vec3(a.cos() * b * t * t, tall * t, a.sin() * b * t * t) }).collect();
        self.limb(&t[..2], h * 0.030, h * 0.019, 8, 2);
        self.limb(&t[1..], h * 0.019, h * 0.013, 8, 2);
        let top = t[7];
        self.fronds(top, 15, h * 0.38, h * 0.10, 0.36);
        for k in 0..5 {
            let a = k as f32 / 5.0 * TAU;
            let c = top + vec3(a.cos(), -0.7, a.sin()) * h * 0.022;
            self.limb(&[c + vec3(0.0, h * 0.014, 0.0), c, c - vec3(0.0, h * 0.014, 0.0)], h * 0.008, h * 0.010, 5, 2);
        }
    }

    fn fern(&mut self, h: f32) {
        self.fronds(vec3(0.0, h * 0.08, 0.0), 13, h * 1.15, h * 0.26, 0.24);
        for _ in 0..3 {
            let a = self.r(0.0, TAU);
            let (d, s) = (self.r(0.55, 0.85) * h, self.r(0.22, 0.42) * h);
            self.stone(vec3(a.cos() * d, 0.0, a.sin() * d), s, 2);
        }
    }

    /// Arms that curl up from one root.
    fn alien(&mut self, h: f32) {
        for k in 0..9 {
            let a = k as f32 * 2.399963 + self.r(-0.3, 0.3);
            let (mut tilt, curl) = (self.r(0.5, 1.2), self.r(-0.10, 0.24));
            let (mut p, step) = (vec3(a.cos(), 0.0, a.sin()) * h * 0.06, h * self.r(0.11, 0.155));
            let mut way = a;
            let line: Vec<Vec3> = (0..=8).map(|_| {
                let q = p;
                p += vec3(way.cos() * tilt.cos(), tilt.sin(), way.sin() * tilt.cos()) * step;
                tilt += curl;
                way += 0.16;
                q
            }).collect();
            self.limb(&line, h * 0.055, h * 0.006, 6, 3);
        }
        self.stone(Vec3::ZERO, h * 0.16, 2);
    }

    /// A rough boulder with flat sides, `h` tall, standing at `at`.
    fn stone(&mut self, at: Vec3, h: f32, detail: usize) {
        let (rows, cols) = (4 * detail, 6 * detail);
        let (shift, wide) = (self.r(0.0, 50.0), self.r(0.62, 0.8));
        let cuts: Vec<(Vec3, f32)> = (0..9).map(|_| (vec3(self.r(-1.0, 1.0), self.r(-0.5, 1.0), self.r(-1.0, 1.0)).normalize_or(Vec3::Y), self.r(0.62, 0.9))).collect();
        let point = |r: usize, c: usize| {
            let (v, u) = (r as f32 / rows as f32 * PI, c as f32 / cols as f32 * TAU);
            let d = vec3(v.sin() * u.cos(), v.cos(), v.sin() * u.sin());
            let flat = cuts.iter().map(|(n, k)| k / d.dot(*n).max(0.01)).fold(1.0, f32::min);
            d * flat * (0.90 + 0.2 * fbm(d.x * 2.0 + shift, d.z * 2.0 + d.y * 1.7, 3))
        };
        let top = (0..=rows).flat_map(|r| (0..cols).map(move |c| (r, c))).map(|(r, c)| point(r, c).y).fold(0.1, f32::max);
        // a quarter of it is in the ground
        let place = |p: Vec3| at + vec3(p.x * wide, (p.y / top * 0.75 + 0.25).max(-0.1), p.z * wide) * h;
        let base = self.m.v.len() as u32;
        for r in 0..=rows {
            for c in 0..=cols {
                let p = point(r, c % cols);
                let (a, b) = (point(r.max(1).min(rows - 1), (c + 1) % cols) - point(r.max(1).min(rows - 1), (c + cols - 1) % cols), point((r + 1).min(rows), c % cols) - point(r.saturating_sub(1), c % cols));
                let n = a.cross(b).normalize_or(p.normalize_or(Vec3::Y));
                let n = if n.dot(p) < 0.0 { -n } else { n };
                // the picture runs there and back, so that it has no seam
                let u = 1.0 - (2.0 * c as f32 / cols as f32 - 1.0).abs();
                self.m.v.push(Vertex { p: place(p).into(), n: n.into(), uv: part(ROCK, u, r as f32 / rows as f32) });
            }
        }
        let w = cols as u32 + 1;
        for r in 0..rows as u32 {
            for c in 0..cols as u32 {
                let a = base + r * w + c;
                self.m.i.extend([a, a + 1, a + w, a + 1, a + w + 1, a + w]);
            }
        }
    }

    /// A rosette of fronds, the young ones upright and the old ones hanging.
    fn fronds(&mut self, top: Vec3, n: usize, long: f32, wide: f32, sag: f32) {
        for k in 0..n {
            let rise = 1.15 - 1.5 * (k as f32 + 0.5) / n as f32 + self.r(-0.1, 0.1);
            let a = k as f32 * 2.399963 + self.r(-0.2, 0.2);
            let len = long * self.r(0.9, 1.1);
            let side = vec3(-a.sin(), 0.0, a.cos());
            let (mut p, mut tilt) = (top, rise);
            let mut rows = vec![];
            for s in 0..=5 {
                let dir = vec3(a.cos() * tilt.cos(), tilt.sin(), a.sin() * tilt.cos());
                rows.push((p, side.cross(dir).normalize(), s as f32 / 5.0));
                p += dir * len / 5.0;
                p.y = p.y.max(top.y * 0.3); // ferns rest on the ground
                tilt -= sag;
            }
            for w in rows.windows(2) {
                for s in [-1.0, 1.0] {
                    let at = |(p, up, t): (Vec3, Vec3, f32), e: f32| {
                        let up = if up.y < 0.0 { -up } else { up };
                        // the two halves of a frond fold down from its rib
                        let q = p + side * (e * s * wide) - up * (e * wide * 0.45);
                        (q, (up + side * (s * 0.45) + vec3(a.cos(), 0.6, a.sin()) * 0.3).normalize(), part(FROND, t, 0.5 + 0.5 * e * s))
                    };
                    self.card([at(w[0], 0.0), at(w[1], 0.0), at(w[1], 1.0), at(w[0], 1.0)]);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- picture

const SIDE: u32 = 1024;
static SHEET: LazyLock<RgbaImage> = LazyLock::new(sheet);

fn sheet() -> RgbaImage {
    let mut i = RgbaImage::new(SIDE, SIDE);
    let s = SIDE as f32;
    // the clear parts carry the colour of their leaves, so that edges do not turn dark
    for (x, y, p) in i.enumerate_pixels_mut() {
        let c = match (x < SIDE / 2, y < SIDE / 2) { (true, true) => [90, 80, 66], (false, true) => [70, 96, 38], (true, false) => [78, 108, 42], _ => [112, 134, 52] };
        *p = Rgba([c[0], c[1], c[2], if x < SIDE / 2 && y < SIDE / 2 { 255 } else { 0 }]);
    }
    for (k, b) in BARK.iter().enumerate() {
        let (x0, y0, w, h) = ((b[0] * s) as u32, (b[1] * s) as u32, (b[2] * s) as u32, (b[3] * s) as u32);
        for y in 0..h {
            for x in 0..w {
                let (a, v) = (x as f32 / w as f32 * TAU, y as f32 / h as f32);
                // round trip in noise space, so that the seam does not show
                let n = |f: f32, g: f32| fbm(a.cos() * f + 40.0 + k as f32 * 9.0, a.sin() * f + v * g, 4);
                let c = match k {
                    0 => {
                        let dash = fbm(a.cos() * 0.8 + 7.0, a.sin() * 0.8 + v * 46.0, 3);
                        let dark = ((dash - 0.60) * 14.0).clamp(0.0, 1.0).max(((v - 0.86) * 5.0 + n(2.0, 20.0) - 0.5).clamp(0.0, 1.0));
                        vec3(222.0, 219.0, 208.0).lerp(vec3(48.0, 44.0, 40.0), dark) * (0.82 + 0.32 * n(2.0, 12.0))
                    }
                    1 => vec3(104.0, 88.0, 68.0) * (0.35 + 1.25 * (1.0 - (2.0 * n(5.0, 9.0) - 1.0).abs() * 2.0).clamp(0.0, 1.0) * 0.7 + 0.3 * n(2.0, 5.0)),
                    3 => {
                        let spot = ((n(3.0, 9.0) - 0.56) * 12.0).clamp(0.0, 1.0);
                        let tip = ((0.22 - v) * 8.0).clamp(0.0, 1.0);
                        vec3(74.0, 46.0, 98.0).lerp(vec3(60.0, 120.0, 112.0), v).lerp(vec3(60.0, 214.0, 190.0), spot * 0.7).lerp(vec3(240.0, 130.0, 210.0), tip) * (0.7 + 0.5 * n(2.0, 16.0))
                    }
                    _ => vec3(150.0, 130.0, 102.0) * (0.55 + 0.35 * (v * 26.0 + 0.25 * a.sin()).fract() + 0.35 * n(3.0, 14.0)),
                };
                i.put_pixel(x0 + x, y0 + y, Rgba([c.x as u8, c.y as u8, c.z as u8, 255]));
            }
        }
    }
    let (x0, y0, w) = ((ROCK[0] * s) as u32, (ROCK[1] * s) as u32, (ROCK[2] * s) as u32);
    for y in 0..w {
        for x in 0..w {
            let p = vec2(x as f32, y as f32) / w as f32;
            let crack = (1.0 - (2.0 * fbm(p.x * 5.0 + 3.0, p.y * 5.0, 4) - 1.0).abs() * 9.0).clamp(0.0, 1.0);
            let c = vec3(128.0, 122.0, 112.0) * (0.55 + 0.8 * fbm(p.x * 9.0, p.y * 9.0 + 7.0, 5)) * (1.0 - 0.45 * crack);
            let c = c.lerp(vec3(96.0, 104.0, 70.0), ((fbm(p.x * 4.0 + 30.0, p.y * 4.0, 4) - 0.55) * 5.0).clamp(0.0, 0.6) * (1.0 - p.y));
            i.put_pixel(x0 + x, y0 + y, Rgba([c.x.min(255.0) as u8, c.y.min(255.0) as u8, c.z.min(255.0) as u8, 255]));
        }
    }
    bunch(&mut i, LEAVES[0], 230, 34.0, 0.62, [vec3(46.0, 68.0, 24.0), vec3(112.0, 142.0, 56.0)], 1);
    bunch(&mut i, LEAVES[1], 300, 25.0, 0.72, [vec3(62.0, 82.0, 32.0), vec3(140.0, 158.0, 74.0)], 2);
    frond(&mut i);
    i
}

/// Draws a pointed leaf from `a` along `dir`.
fn leaf(i: &mut RgbaImage, clip: [f32; 4], a: Vec2, dir: Vec2, len: f32, wide: f32, c: Vec3) {
    let s = SIDE as f32;
    let (lo, hi) = (vec2(clip[0], clip[1]) * s, vec2(clip[0] + clip[2], clip[1] + clip[3]) * s - 1.0);
    let b = a + dir * len;
    let (p, q) = ((a.min(b) - wide).max(lo), (a.max(b) + wide).min(hi));
    for y in p.y as u32..=q.y.max(p.y) as u32 {
        for x in p.x as u32..=q.x.max(p.x) as u32 {
            let d = vec2(x as f32, y as f32) - a;
            let (t, e) = (d.dot(dir) / len, d.perp_dot(dir));
            if !(0.0..=1.0).contains(&t) {
                continue;
            }
            let half = wide * (t.powf(0.6) * PI).sin().max(0.05);
            if e.abs() < half {
                // a light rib and one half in the shade
                let k = if e.abs() < 0.9 { 1.18 } else if e > 0.0 { 1.0 } else { 0.84 };
                let v = (c * k).min(Vec3::splat(255.0));
                i.put_pixel(x, y, Rgba([v.x as u8, v.y as u8, v.z as u8, 255]));
            }
        }
    }
}

/// A round bunch of leaves, dark ones behind and light ones in front.
fn bunch(i: &mut RgbaImage, r: [f32; 4], n: usize, len: f32, slim: f32, c: [Vec3; 2], seed: i32) {
    let s = SIDE as f32;
    let mid = vec2(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0) * s;
    let h = |k: usize, j: i32| hash(k as i32 * 7 + j, seed * 977);
    for k in 0..26 {
        let d = Vec2::from_angle(k as f32 * 2.4);
        leaf(i, r, mid, d, s * (0.12 + 0.10 * h(k, 5)), 3.0, vec3(84.0, 70.0, 48.0));
    }
    for k in 0..n {
        let t = k as f32 / n as f32;
        let d = Vec2::from_angle(h(k, 1) * TAU);
        let at = mid + d * (h(k, 2).powf(0.6) * s * 0.215);
        let way = (d + Vec2::from_angle(h(k, 3) * TAU) * 0.9).normalize_or(Vec2::Y);
        let c = c[0].lerp(c[1], (t * 0.75 + 0.25 * h(k, 4)).powf(1.3));
        leaf(i, r, at, way, len * (0.8 + 0.5 * h(k, 6)), len * 0.5 * slim, c);
    }
}

/// A palm frond from left to right with its leaflets.
fn frond(i: &mut RgbaImage) {
    let s = SIDE as f32;
    let (x0, y, w) = (FROND[0] * s, (FROND[1] + FROND[3] / 2.0) * s, FROND[2] * s);
    for k in 0..46 {
        let t = 0.10 + 0.88 * k as f32 / 46.0;
        let long = w * 0.40 * (1.15 - t) .min(0.55 + 2.0 * t).min(1.0);
        for side in [-1.0, 1.0] {
            let d = vec2(0.55 + 0.5 * t, side * (1.0 - 0.45 * t)).normalize();
            let c = vec3(58.0, 88.0, 30.0).lerp(vec3(138.0, 166.0, 64.0), hash(k, side as i32 + 5));
            leaf(i, FROND, vec2(x0 + t * w, y), d, long * 1.05, 8.5, c);
        }
    }
    leaf(i, FROND, vec2(x0 + 1.0, y), Vec2::X, w * 0.97, 5.0, vec3(150.0, 150.0, 84.0));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trees_are_complete() {
        for n in names(false).into_iter().chain(names(true)) {
            let m = model(&n).unwrap();
            let (lo, hi) = m.mesh.bounds();
            assert!(lo.y > -hi.y * 0.5 && (8.0..150.0).contains(&hi.y), "{n}: {lo} to {hi}");
            assert!(m.mesh.v.len() < 4000, "{n} is too heavy");
            assert!(m.mesh.v.iter().all(|v| (Vec3::from(v.n).length() - 1.0).abs() < 0.01 && v.uv.iter().all(|u| (0.0..=1.0).contains(u))), "{n}");
            assert!(m.mesh.i.iter().all(|i| (*i as usize) < m.mesh.v.len()));
            assert!(crate::terrain::feature_names(crate::terrain::feature_kind(&n)).contains(&n));
        }
        assert!(files(&["treetype0"]).is_empty());
        assert_eq!(files(&["cg_palm_1", "cg_birch_2"]).len(), 5);
    }
}
