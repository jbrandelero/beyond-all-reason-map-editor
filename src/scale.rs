//! Plain stand-ins for units and buildings, to judge the size of a map. They are features
//! with reserved names that stay in the project and are never exported. The measures are
//! those of BAR's unit definitions (footprintx/z times 16, collisionvolumescales).

use crate::models::{Mesh, Model, Vertex};
use glam::{vec3, Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

/// No feature of a game or map can have this in its name.
const MARK: &str = "scale:";

/// Name and size in elmos: width, height, depth.
pub const KINDS: [(&str, [f32; 3]); 9] = [
    ("commander", [28.0, 52.0, 28.0]),
    ("tank", [44.0, 23.0, 52.0]),
    ("titan", [97.0, 160.0, 85.0]),
    ("mex", [64.0, 33.0, 64.0]),
    ("wind", [48.0, 87.0, 48.0]),
    ("fusion", [96.0, 57.0, 80.0]),
    ("lab1", [96.0, 24.0, 96.0]),
    ("lab2", [144.0, 75.0, 144.0]),
    ("lab3", [192.0, 120.0, 192.0]),
];

pub fn is(name: &str) -> bool {
    name.starts_with(MARK)
}

pub fn names() -> Vec<String> {
    KINDS.iter().map(|k| format!("{MARK}{}", k.0)).collect()
}

pub fn size(name: &str) -> Option<[f32; 3]> {
    let n = name.strip_prefix(MARK)?;
    KINDS.iter().find(|k| k.0 == n).map(|k| k.1)
}

const COLORS: [[u8; 3]; 4] = [[138, 150, 162], [86, 99, 112], [46, 54, 62], [206, 112, 40]];

struct Build {
    m: Mesh,
    size: Vec3,
}

impl Build {
    /// A box, in parts of the whole: x and z from -0.5 to 0.5, y from 0 to 1.
    fn block(&mut self, at: [f32; 3], size: [f32; 3], color: usize) {
        self.turned(at, size, Quat::IDENTITY, color);
    }
    fn turned(&mut self, at: [f32; 3], size: [f32; 3], turn: Quat, color: usize) {
        let (at, half) = (Vec3::from(at) * self.size, Vec3::from(size) * self.size * 0.5);
        for (n, u) in [(Vec3::X, Vec3::Y), (Vec3::NEG_X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::NEG_Y, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::NEG_Z, Vec3::Y)] {
            let v = n.cross(u);
            let b = self.m.v.len() as u32;
            for (a, c) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let p = at + turn * ((n + u * a + v * c) * half);
                self.m.v.push(Vertex { p: p.into(), n: (turn * n).into(), uv: [(color as f32 + 0.5) / COLORS.len() as f32, 0.5] });
            }
            self.m.i.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
        }
    }
}

pub fn model(name: &str) -> Option<Model> {
    let size = Vec3::from(size(name)?);
    let mut b = Build { m: Mesh::default(), size };
    let building = !matches!(name.strip_prefix(MARK)?, "commander" | "tank" | "titan");
    if building {
        // the squares that it takes up
        b.block([0.0, 0.5 / size.y, 0.0], [1.0, 2.0 / size.y, 1.0], 2);
    }
    match name.strip_prefix(MARK)? {
        "commander" | "titan" => {
            for x in [-0.24, 0.24] {
                b.block([x, 0.22, 0.0], [0.24, 0.44, 0.34], 1);
                b.block([x, 0.03, 0.10], [0.30, 0.06, 0.60], 2);
                b.block([x * 1.75, 0.62, 0.12], [0.16, 0.30, 0.44], 1);
                b.block([x * 1.75, 0.56, 0.38], [0.10, 0.10, 0.24], 2);
            }
            b.block([0.0, 0.64, 0.0], [0.62, 0.40, 0.48], 0);
            b.block([0.0, 0.66, 0.25], [0.26, 0.14, 0.06], 3);
            b.block([0.0, 0.92, 0.04], [0.26, 0.16, 0.30], 1);
        }
        "tank" => {
            for x in [-0.39, 0.39] {
                b.block([x, 0.22, 0.0], [0.22, 0.44, 1.0], 2);
            }
            b.block([0.0, 0.36, 0.0], [0.62, 0.38, 0.90], 0);
            b.block([0.0, 0.76, -0.08], [0.56, 0.44, 0.46], 1);
            b.block([0.0, 0.78, 0.32], [0.12, 0.16, 0.44], 2);
        }
        "mex" => {
            for k in 0..3 {
                let t = Quat::from_rotation_y(k as f32 / 3.0 * TAU);
                let p = t * vec3(0.25, 0.0, 0.0);
                b.turned([p.x, 0.30, p.z], [0.44, 0.30, 0.16], t, 0);
            }
            b.block([0.0, 0.40, 0.0], [0.36, 0.70, 0.36], 1);
            b.block([0.0, 0.88, 0.0], [0.20, 0.24, 0.20], 3);
        }
        "wind" => {
            b.block([0.0, 0.05, 0.0], [0.50, 0.10, 0.50], 1);
            b.block([0.0, 0.38, 0.0], [0.18, 0.70, 0.18], 0);
            b.block([0.0, 0.72, 0.06], [0.20, 0.10, 0.50], 1);
            // the blades turn in the plane of x and y
            let w = size.y / size.x;
            for k in 0..3 {
                let a = FRAC_PI_2 + k as f32 / 3.0 * TAU;
                b.turned([a.cos() * 0.14 * w, 0.72 + a.sin() * 0.14, 0.34], [0.28 * w, 0.045, 0.04], Quat::from_rotation_z(a), 3);
            }
        }
        "fusion" => {
            b.block([0.0, 0.25, 0.0], [0.90, 0.46, 0.80], 1);
            for x in [-0.24, 0.24] {
                b.block([x, 0.62, 0.0], [0.36, 0.70, 0.56], 0);
                b.block([x, 0.98, 0.0], [0.22, 0.05, 0.36], 3);
            }
        }
        // factories are open to the front, where the units come out
        _ => {
            b.block([0.0, 0.44, -0.34], [0.94, 0.84, 0.26], 0);
            for x in [-0.38, 0.38] {
                b.block([x, 0.34, 0.08], [0.18, 0.66, 0.74], 1);
                b.block([x, 0.70, 0.08], [0.08, 0.08, 0.60], 3);
            }
            b.block([0.0, 0.92, -0.30], [0.40, 0.16, 0.16], 1);
            b.block([0.0, 0.02, 0.12], [0.50, 0.04, 0.60], 3);
        }
    }
    let skin = image::RgbaImage::from_fn(32, 8, |x, _| { let c = COLORS[x as usize / 8]; image::Rgba([c[0], c[1], c[2], 255]) });
    Some(Model { mesh: b.m, skin: Some(skin) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stand_ins_have_their_real_size() {
        for n in names() {
            let (lo, hi) = model(&n).unwrap().mesh.bounds();
            let d = (hi - lo) / Vec3::from(size(&n).unwrap());
            assert!((0.85..1.15).contains(&d.y) && d.x < 1.15 && d.z < 1.25, "{n}: {d}");
            assert!(d.x.max(d.z) > 0.85, "{n}: {d}");
        }
    }
}
