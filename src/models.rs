//! Feature models: reads .s3o, .obj and .glb, writes .s3o with BAR-style textures.

use crate::doc::Pack;
use crate::lua::{parse, Val};
use crate::smf::{DDS_MARK, DDS_MARK_AT};
use crate::tab;
use glam::{vec2, vec3, Mat4, Vec2, Vec3};
use image::{imageops::FilterType, RgbaImage};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

type Res<T> = Result<T, String>;

#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Vertex {
    pub p: [f32; 3],
    pub n: [f32; 3],
    pub uv: [f32; 2],
}

#[derive(Clone, Default, Debug)]
pub struct Mesh {
    pub v: Vec<Vertex>,
    pub i: Vec<u32>,
}

impl Mesh {
    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.v.iter().fold((Vec3::MAX, Vec3::MIN), |a, v| (a.0.min(v.p.into()), a.1.max(v.p.into())))
    }
    /// Stands the model on the ground, centred, `height` elmos tall.
    pub fn fit(&mut self, height: f32) {
        let (lo, hi) = self.bounds();
        let k = height / (hi.y - lo.y).max(1e-6);
        let mid = (lo + hi) / 2.0;
        for v in &mut self.v {
            v.p = ((Vec3::from(v.p) - vec3(mid.x, lo.y, mid.z)) * k).into();
        }
    }
    fn fix_normals(&mut self) {
        if self.v.iter().all(|v| Vec3::from(v.n).length_squared() > 1e-6) {
            return;
        }
        let mut n = vec![Vec3::ZERO; self.v.len()];
        for t in self.i.as_chunks::<3>().0 {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(self.v[i as usize].p));
            let f = (b - a).cross(c - a);
            t.iter().for_each(|i| n[*i as usize] += f);
        }
        for (v, n) in self.v.iter_mut().zip(n) {
            v.n = n.normalize_or(Vec3::Y).into();
        }
    }
}

/// A model with its colour picture (alpha is opacity).
#[derive(Clone, Default)]
pub struct Model {
    pub mesh: Mesh,
    pub skin: Option<RgbaImage>,
}

// ---------------------------------------------------------------- s3o

pub struct S3o {
    pub mesh: Mesh,
    pub tex: [String; 2],
}

pub fn read_s3o(b: &[u8]) -> Res<S3o> {
    let bad = || "the .s3o file is damaged".to_string();
    let int = |at: usize| b.get(at..at + 4).map(|v| i32::from_le_bytes(v.try_into().unwrap())).ok_or_else(bad);
    let flt = |at: usize| int(at).map(|v| f32::from_bits(v as u32));
    let pos = |at: usize| int(at).and_then(|v| usize::try_from(v).map_err(|_| bad()));
    if !b.starts_with(b"Spring unit\0") {
        return Err("this is not an .s3o model".into());
    }
    let text = |at: usize| -> Res<String> {
        let p = pos(at)?;
        if p == 0 {
            return Ok(String::new());
        }
        let s = b.get(p..).ok_or_else(bad)?;
        Ok(String::from_utf8_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(0)]).into_owned())
    };
    let mut mesh = Mesh::default();
    let mut stack = vec![(pos(36)?, Vec3::ZERO)];
    let mut pieces = 0;
    while let Some((at, parent)) = stack.pop() {
        pieces += 1;
        if pieces > 512 {
            return Err(bad());
        }
        let off = parent + vec3(flt(at + 40)?, flt(at + 44)?, flt(at + 48)?);
        let (kids, table) = (pos(at + 4)?.min(512), pos(at + 8)?);
        for k in 0..kids {
            stack.push((pos(table + k * 4)?, off));
        }
        let base = mesh.v.len() as u32;
        let (n, verts) = (pos(at + 12)?, pos(at + 16)?);
        for k in 0..n {
            let q = verts + k * 32;
            let f: Vec<f32> = (0..8).map(|j| flt(q + j * 4)).collect::<Res<_>>()?;
            mesh.v.push(Vertex { p: (vec3(f[0], f[1], f[2]) + off).into(), n: vec3(f[3], f[4], f[5]).normalize_or(Vec3::Y).into(), uv: [f[6], f[7]] });
        }
        let (kind, m, idx) = (int(at + 24)?, pos(at + 28)?, pos(at + 32)?);
        let list: Vec<u32> = (0..m).map(|k| int(idx + k * 4).map(|v| v as u32)).collect::<Res<_>>()?;
        let mut tri = |a: u32, b: u32, c: u32| {
            if a < n as u32 && b < n as u32 && c < n as u32 {
                mesh.i.extend([base + a, base + b, base + c]);
            }
        };
        match kind {
            0 => list.as_chunks::<3>().0.iter().for_each(|t| tri(t[0], t[1], t[2])),
            1 => list.windows(3).for_each(|t| tri(t[0], t[1], t[2])),
            _ => list.as_chunks::<4>().0.iter().for_each(|q| {
                tri(q[0], q[1], q[2]);
                tri(q[0], q[2], q[3]);
            }),
        }
    }
    Ok(S3o { mesh, tex: [text(44)?, text(48)?] })
}

pub fn write_s3o(m: &Mesh, tex1: &str, tex2: &str) -> Vec<u8> {
    let (lo, hi) = m.bounds();
    let mid = (lo + hi) / 2.0;
    const ROOT: usize = 52;
    let verts = ROOT + 52;
    let idx = verts + m.v.len() * 32;
    let name = idx + m.i.len() * 4;
    let t1 = name + 5;
    let t2 = t1 + tex1.len() + 1;
    let mut o = b"Spring unit\0".to_vec();
    o.extend(0i32.to_le_bytes());
    for f in [(hi - mid).length(), hi.y, mid.x, mid.y, mid.z] {
        o.extend(f.to_le_bytes());
    }
    for v in [ROOT, 0, t1, t2, name, 0, 0, m.v.len(), verts, 0, 0, m.i.len(), idx, 0, 0, 0, 0] {
        o.extend((v as i32).to_le_bytes());
    }
    o.extend(bytemuck::cast_slice(&m.v));
    o.extend(bytemuck::cast_slice(&m.i));
    o.extend(b"base\0");
    o.extend(tex1.as_bytes());
    o.push(0);
    o.extend(tex2.as_bytes());
    o.push(0);
    o
}

// ---------------------------------------------------------------- import

pub fn load(path: &Path) -> Res<Model> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mut m = match ext.as_str() {
        "s3o" => {
            let s = read_s3o(&b)?;
            let find = |n: &str| {
                let n = Path::new(n).file_name()?.to_owned();
                [dir.join(&n), dir.join("../unittextures").join(&n), dir.join("../../unittextures").join(&n)].into_iter().find_map(|p| std::fs::read(p).ok())
            };
            Model { skin: skin(find(&s.tex[0]).as_deref(), find(&s.tex[1]).as_deref()), mesh: s.mesh }
        }
        "obj" => read_obj(&String::from_utf8_lossy(&b), dir)?,
        "glb" | "gltf" => read_gltf(&b, dir)?,
        _ => return Err(format!(".{ext} models are not supported; use .glb, .gltf, .obj or .s3o")),
    };
    if m.mesh.i.len() < 3 {
        return Err("the model has no faces".into());
    }
    if m.mesh.v.iter().any(|v| v.p.iter().chain(&v.uv).any(|f| !f.is_finite())) {
        return Err("the model has invalid coordinates".into());
    }
    m.mesh.fix_normals();
    Ok(m)
}

/// A model texture as the engine sees it: it flips .dds files, and only those.
pub fn texture(b: &[u8]) -> Option<image::DynamicImage> {
    if b.starts_with(b"DDS ") {
        return crate::smf::read_dds(b).map(Into::into).or_else(|| Some(image::load_from_memory(b).ok()?.flipv()));
    }
    // a .tga has no signature to go by
    image::load_from_memory(b).or_else(|_| image::load_from_memory_with_format(b, image::ImageFormat::Tga)).ok()
}

/// BAR stores opacity in the second texture's alpha.
fn skin(t1: Option<&[u8]>, t2: Option<&[u8]>) -> Option<RgbaImage> {
    let mut a = texture(t1?)?.to_rgba8();
    let b = t2.and_then(texture).map(|b| b.resize_exact(a.width(), a.height(), FilterType::Triangle).to_rgba8());
    for (i, p) in a.pixels_mut().enumerate() {
        p[3] = b.as_ref().map_or(255, |b| b.as_raw()[i * 4 + 3]);
    }
    Some(a)
}

/// Puts several material pictures side by side so that one texture is enough.
fn atlas(parts: Vec<(Mesh, RgbaImage)>) -> Model {
    if parts.len() == 1 {
        let (mesh, skin) = parts.into_iter().next().unwrap();
        return Model { mesh, skin: Some(skin) };
    }
    let n = (parts.len() as f32).sqrt().ceil() as u32;
    let cell = parts.iter().map(|p| p.1.width().max(p.1.height())).max().unwrap_or(64).clamp(16, 1024);
    let mut sheet = RgbaImage::new(n * cell, n * cell);
    let mut mesh = Mesh::default();
    for (k, (m, img)) in parts.into_iter().enumerate() {
        let (cx, cy) = (k as u32 % n, k as u32 / n);
        image::imageops::replace(&mut sheet, &image::imageops::resize(&img, cell, cell, FilterType::Triangle), (cx * cell) as i64, (cy * cell) as i64);
        let base = mesh.v.len() as u32;
        mesh.v.extend(m.v.iter().map(|v| {
            let uv = Vec2::from(v.uv);
            // keep the cell's edge texels inside the cell
            let uv = (uv - (uv - 1e-4).floor().max(uv.floor().min(Vec2::ZERO))).clamp(Vec2::ZERO, Vec2::ONE) * (1.0 - 2.0 / cell as f32) + 1.0 / cell as f32;
            Vertex { uv: ((uv + vec2(cx as f32, cy as f32)) / n as f32).into(), ..*v }
        }));
        mesh.i.extend(m.i.iter().map(|i| i + base));
    }
    Model { mesh, skin: Some(sheet) }
}

fn flat(c: [f32; 4]) -> RgbaImage {
    RgbaImage::from_pixel(8, 8, image::Rgba(c.map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)))
}

fn read_obj(s: &str, dir: &Path) -> Res<Model> {
    let (mut p, mut n, mut t) = (vec![], vec![], vec![]);
    let mut mats: HashMap<String, RgbaImage> = HashMap::new();
    let mut parts: Vec<(String, Mesh, HashMap<[i32; 3], u32>)> = vec![];
    for line in s.lines() {
        let mut w = line.split_whitespace();
        let Some(k) = w.next() else { continue };
        let rest: Vec<&str> = w.collect();
        let num = |i: usize| rest.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        match k {
            "v" => p.push([num(0), num(1), num(2)]),
            "vn" => n.push([num(0), num(1), num(2)]),
            "vt" => t.push([num(0), 1.0 - num(1)]),
            "mtllib" => {
                let Ok(m) = std::fs::read_to_string(dir.join(rest.join(" "))) else { continue };
                let mut cur = String::new();
                for l in m.lines() {
                    let l = l.trim();
                    let (key, val) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
                    match key {
                        "newmtl" => cur = val.trim().into(),
                        "Kd" => {
                            let c: Vec<f32> = val.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                            if c.len() > 2 {
                                mats.entry(cur.clone()).or_insert_with(|| flat([c[0], c[1], c[2], 1.0]));
                            }
                        }
                        "map_Kd" => {
                            let f = val.trim().replace('\\', "/");
                            let f = Path::new(&f);
                            let near = f.file_name().map(|n| dir.join(n)).unwrap_or_default();
                            if let Ok(i) = image::open(dir.join(f)).or_else(|_| image::open(near)) {
                                mats.insert(cur.clone(), i.to_rgba8());
                            }
                        }
                        _ => {}
                    }
                }
            }
            "usemtl" => parts.push((rest.join(" "), Mesh::default(), HashMap::new())),
            "f" => {
                if parts.is_empty() {
                    parts.push((String::new(), Mesh::default(), HashMap::new()));
                }
                let (_, mesh, seen) = parts.last_mut().unwrap();
                let fix = |v: i32, len: usize| if v < 0 { len as i32 + v } else { v - 1 };
                let mut ids = vec![];
                for c in &rest {
                    let mut q = c.split('/').map(|v| v.parse::<i32>().unwrap_or(0));
                    let key = [fix(q.next().unwrap_or(0), p.len()), fix(q.next().unwrap_or(0), t.len()), fix(q.next().unwrap_or(0), n.len())];
                    let get = |k: i32| usize::try_from(k).ok();
                    let pos = *get(key[0]).and_then(|i| p.get(i)).ok_or("a face points to a missing vertex")?;
                    ids.push(*seen.entry(key).or_insert_with(|| {
                        mesh.v.push(Vertex { p: pos, n: get(key[2]).and_then(|i| n.get(i)).copied().unwrap_or([0.0; 3]), uv: get(key[1]).and_then(|i| t.get(i)).copied().unwrap_or([0.0; 2]) });
                        mesh.v.len() as u32 - 1
                    }));
                }
                for i in 2..ids.len() {
                    mesh.i.extend([ids[0], ids[i - 1], ids[i]]);
                }
            }
            _ => {}
        }
    }
    let mut by: Vec<(String, Mesh)> = vec![];
    for (k, m, _) in parts.into_iter().filter(|p| !p.1.i.is_empty()) {
        match by.iter_mut().find(|b| b.0 == k) {
            Some(b) => {
                let base = b.1.v.len() as u32;
                b.1.v.extend(m.v);
                b.1.i.extend(m.i.iter().map(|i| i + base));
            }
            None => by.push((k, m)),
        }
    }
    if by.is_empty() {
        return Err("the model has no faces".into());
    }
    Ok(atlas(by.into_iter().map(|(k, m)| (m, mats.get(&k).cloned().unwrap_or_else(|| flat([0.55, 0.55, 0.52, 1.0])))).collect()))
}

fn read_gltf(b: &[u8], dir: &Path) -> Res<Model> {
    let g = gltf::Gltf::from_slice_without_validation(b).map_err(|e| e.to_string())?;
    let side = |uri: &str| -> Option<Vec<u8>> {
        if let Some(d) = uri.strip_prefix("data:") {
            return base64(d.split_once(',')?.1);
        }
        std::fs::read(dir.join(uri.replace("%20", " "))).ok()
    };
    let buffers: Vec<Vec<u8>> = g
        .buffers()
        .map(|b| match b.source() {
            gltf::buffer::Source::Bin => g.blob.clone(),
            gltf::buffer::Source::Uri(u) => side(u),
        })
        .collect::<Option<_>>()
        .ok_or("a file that belongs to the .gltf is missing")?;
    let picture = |t: gltf::Texture| -> Option<RgbaImage> {
        let d = match t.source().source() {
            gltf::image::Source::View { view, .. } => buffers.get(view.buffer().index())?.get(view.offset()..view.offset() + view.length())?.to_vec(),
            gltf::image::Source::Uri { uri, .. } => side(uri)?,
        };
        image::load_from_memory(&d).ok().map(|i| i.to_rgba8())
    };
    let mut parts: Vec<(Option<usize>, Mesh, Option<RgbaImage>)> = vec![];
    let scene = g.default_scene().or_else(|| g.scenes().next()).ok_or("the file has no scene")?;
    let mut stack: Vec<(gltf::Node, Mat4)> = scene.nodes().map(|n| (n, Mat4::IDENTITY)).collect();
    while let Some((node, parent)) = stack.pop() {
        let m = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        stack.extend(node.children().map(|c| (c, m)));
        let Some(mesh) = node.mesh() else { continue };
        let nm = m.inverse().transpose();
        for prim in mesh.primitives().filter(|p| p.mode() == gltf::mesh::Mode::Triangles) {
            let r = prim.reader(|b| buffers.get(b.index()).map(|v| v.as_slice()));
            let Some(pos) = r.read_positions() else { continue };
            let pos: Vec<[f32; 3]> = pos.collect();
            let mut nor = r.read_normals();
            let mat = prim.material();
            let pbr = mat.pbr_metallic_roughness();
            let set = pbr.base_color_texture().map_or(0, |t| t.tex_coord());
            let mut uv = r.read_tex_coords(set).map(|u| u.into_f32());
            let at = match parts.iter().position(|p| p.0 == mat.index()) {
                Some(i) => i,
                None => {
                    let c = pbr.base_color_factor();
                    let mut img = pbr.base_color_texture().and_then(|t| picture(t.texture())).unwrap_or_else(|| flat([1.0; 4]));
                    let opaque = mat.alpha_mode() == gltf::material::AlphaMode::Opaque;
                    let c = [c[0].powf(1.0 / 2.2), c[1].powf(1.0 / 2.2), c[2].powf(1.0 / 2.2), c[3]];
                    for p in img.pixels_mut() {
                        for k in 0..4 {
                            p[k] = (p[k] as f32 * c[k]).min(255.0) as u8;
                        }
                        if opaque {
                            p[3] = 255;
                        }
                    }
                    parts.push((mat.index(), Mesh::default(), Some(img)));
                    parts.len() - 1
                }
            };
            let out = &mut parts[at].1;
            let base = out.v.len() as u32;
            let n = pos.len() as u32;
            for p in &pos {
                let no = nor.as_mut().and_then(|n| n.next()).map_or(Vec3::ZERO, |v| nm.transform_vector3(v.into()).normalize_or_zero());
                out.v.push(Vertex { p: m.transform_point3((*p).into()).into(), n: no.into(), uv: uv.as_mut().and_then(|u| u.next()).unwrap_or([0.0; 2]) });
            }
            let idx: Vec<u32> = r.read_indices().map_or_else(|| (0..n).collect(), |i| i.into_u32().collect());
            let mirrored = m.determinant() < 0.0;
            for t in idx.as_chunks::<3>().0.iter().filter(|t| t.iter().all(|i| *i < n)) {
                out.i.extend(if mirrored { [base + t[0], base + t[2], base + t[1]] } else { [base + t[0], base + t[1], base + t[2]] });
            }
        }
    }
    if parts.is_empty() {
        return Err("the model has no triangles".into());
    }
    Ok(atlas(parts.into_iter().map(|p| (p.1, p.2.unwrap())).collect()))
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let (mut o, mut acc, mut bits) = (vec![], 0u32, 0);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            o.push((acc >> bits) as u8);
        }
    }
    Some(o)
}

// ---------------------------------------------------------------- pack

#[derive(Clone, Debug)]
pub struct Props {
    pub name: String,
    pub height: f32,
    pub energy: f32,
    pub metal: f32,
    pub blocking: bool,
    pub sway: bool,
}

pub fn clean_name(s: &str) -> String {
    let n: String = s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let n = n.trim_matches('_').to_string();
    if n.is_empty() { "model".into() } else { n }
}

/// Adds a model to the pack: .s3o, two textures and a feature definition.
pub fn add_to_pack(pack: &Pack, m: &Model, p: &Props) -> Pack {
    let name = clean_name(&p.name);
    let mut mesh = m.mesh.clone();
    mesh.fit(p.height);
    let (lo, hi) = mesh.bounds();
    let img = m.skin.clone().unwrap_or_else(|| flat([0.55, 0.55, 0.52, 1.0]));
    let side = |v: u32| v.next_power_of_two().clamp(16, 1024);
    let img = image::imageops::resize(&img, side(img.width()), side(img.height()), FilterType::Triangle);
    let (w, h) = (img.width() as usize, img.height() as usize);
    // texture 1: colour, alpha = team colour (none); texture 2: glow, metal, rough, alpha = opacity
    let t1: Vec<u8> = img.pixels().flat_map(|p| [p[0], p[1], p[2], 0]).collect();
    let t2: Vec<u8> = img.pixels().flat_map(|p| [0, 10, 200, p[3]]).collect();
    let (f1, f2) = (format!("{name}_1.dds"), format!("{name}_2.dds"));
    let foot = |v: f32| (v / 16.0 * 0.4).round().clamp(1.0, 8.0);
    let mut custom = vec![("category".to_string(), Val::from("Custom"))];
    if p.sway {
        custom.push(("treeshader".into(), "yes".into()));
    }
    let size = hi - lo;
    let def = Val::Table(vec![(
        name.clone(),
        tab![
            description: p.name.as_str(),
            object: format!("{name}.s3o").as_str(),
            blocking: p.blocking,
            burnable: p.energy > 0.0,
            flammable: p.energy > 0.0,
            reclaimable: p.energy > 0.0 || p.metal > 0.0,
            energy: p.energy,
            metal: p.metal,
            damage: (p.energy + p.metal * 10.0).max(200.0),
            mass: 20.0,
            upright: true,
            footprintx: foot(size.x),
            footprintz: foot(size.z),
            collisionvolumetype: "cylY",
            collisionvolumescales: format!("{:.0} {:.0} {:.0}", (size.x * 0.5).max(8.0), size.y, (size.z * 0.5).max(8.0)).as_str(),
            customparams: Val::Table(custom),
        ],
    )]);
    let mut out = pack.clone();
    let files = [
        (format!("objects3d/{name}.s3o"), write_s3o(&mesh, &f1, &f2)),
        (format!("unittextures/{f1}"), crate::smf::dds(t1, w, h)),
        (format!("unittextures/{f2}"), crate::smf::dds(t2, w, h)),
        (format!("features/{name}.lua"), def.file(&p.name.replace('\n', " ")).into_bytes()),
    ];
    for (n, d) in files {
        out.files.retain(|f| !f.0.eq_ignore_ascii_case(&n));
        out.files.push((n, Arc::new(d)));
    }
    if !out.names.contains(&name) {
        out.names.push(name);
    }
    out
}

/// Models imported before 1.2 carry textures that the game shows upside down. Turning the
/// texture coordinates around fixes them without compressing the pictures again.
pub fn repair(pack: &mut Pack) {
    let old = |d: &[u8]| d.starts_with(b"DDS ") && d.get(DDS_MARK_AT..DDS_MARK_AT + 4) == Some(&[0; 4]);
    for k in 0..pack.files.len() {
        let Some(name) = pack.files[k].0.strip_prefix("objects3d/").and_then(|n| n.strip_suffix(".s3o")).map(str::to_string) else { continue };
        let Ok(s) = read_s3o(&pack.files[k].1) else { continue };
        let tex = [format!("{name}_1.dds"), format!("{name}_2.dds")];
        // only files that are exactly what this program writes
        if s.tex != tex || {
            let (new, own) = (write_s3o(&s.mesh, &tex[0], &tex[1]), &pack.files[k].1);
            new.len() != own.len() || new[..104] != own[..104]
        } {
            continue;
        }
        let at: Vec<usize> = (0..pack.files.len()).filter(|i| tex.iter().any(|t| pack.files[*i].0 == format!("unittextures/{t}"))).collect();
        if at.len() != 2 || !at.iter().all(|i| old(&pack.files[*i].1)) {
            continue;
        }
        let mut mesh = s.mesh;
        mesh.v.iter_mut().for_each(|v| v.uv[1] = 1.0 - v.uv[1]);
        pack.files[k].1 = Arc::new(write_s3o(&mesh, &tex[0], &tex[1]));
        for i in at {
            let mut d = pack.files[i].1.to_vec();
            d[DDS_MARK_AT..DDS_MARK_AT + 4].copy_from_slice(&DDS_MARK);
            pack.files[i].1 = Arc::new(d);
        }
    }
}

/// Takes the feature files of another map.
pub fn merge(pack: &mut Pack, files: Vec<(String, Vec<u8>)>, used: &[String]) {
    for (n, d) in files {
        pack.files.retain(|f| !f.0.eq_ignore_ascii_case(&n));
        pack.files.push((n, Arc::new(d)));
    }
    repair(pack);
    let mut names: Vec<String> = defs(pack).into_iter().map(|d| d.0).collect();
    let builtin: Vec<String> = (0..3).flat_map(crate::terrain::feature_names).collect();
    names.extend(used.iter().map(|n| n.to_lowercase()).filter(|n| !builtin.contains(n) && !n.starts_with("treetype") && !n.starts_with("rocks30_")));
    names.retain(|n| !n.contains("geo"));
    names.extend(pack.names.clone());
    names.sort();
    names.dedup();
    pack.names = names;
}

/// Feature definitions written as plain tables: (name, model file).
fn defs(pack: &Pack) -> Vec<(String, String)> {
    let mut out = vec![];
    for (_, d) in pack.files.iter().filter(|f| f.0.to_lowercase().starts_with("features/") && f.0.to_lowercase().ends_with(".lua")) {
        let t = parse(&String::from_utf8_lossy(d));
        let Val::Table(list) = &t else { continue };
        let obj = |v: &Val| v.get("object").str().map(|s| s.replace('\\', "/"));
        if let (Some(n), Some(o)) = (t.get("name").str(), obj(&t)) {
            out.push((n.to_lowercase(), o));
        }
        out.extend(list.iter().filter_map(|(k, v)| Some((k.to_lowercase(), obj(v)?))));
    }
    out.extend(coded(pack).into_iter().map(|c| (c.0, c.1)));
    out
}

/// Features whose definitions a script puts together in a loop: (name, model file, script).
/// Scripts are not run; the models that they can only mean are recognised by their names.
pub fn coded(pack: &Pack) -> Vec<(String, String, String)> {
    let low: Vec<String> = pack.files.iter().map(|f| f.0.to_lowercase()).collect();
    let mut out: Vec<(String, String, String)> = vec![];
    for (k, _) in low.iter().enumerate().filter(|n| n.1.starts_with("features/") && n.1.ends_with(".lua")) {
        let s = String::from_utf8_lossy(&pack.files[k].1).to_lowercase();
        if !s.contains("for ") {
            continue;
        }
        // every quoted text, with its line and whether something is joined to it
        let quoted: Vec<(&str, &str, bool)> = s.lines().flat_map(|l| {
            let parts: Vec<&str> = l.split(['"', '\'']).collect();
            (1..parts.len().saturating_sub(1)).step_by(2).map(|i| (l, parts[i], parts[i + 1].trim_start().starts_with(".."))).collect::<Vec<_>>()
        }).collect();
        for file in low.iter().filter_map(|n| n.strip_prefix("objects3d/")).filter(|n| n.ends_with(".s3o")) {
            let stem = file.rsplit('/').next().unwrap().trim_end_matches(".s3o");
            let sets = |l: &str, k: &str| l.split_once('=').is_some_and(|l| l.0.trim_end().ends_with(k));
            let name = if quoted.iter().any(|q| q.1 == stem && !q.2) {
                Some(stem.to_string())
            } else {
                let end = |p: &str| stem.strip_prefix(p).filter(|r| !p.is_empty() && !r.is_empty() && r.chars().all(|c| c.is_ascii_digit() || c == '_')).map(str::to_string);
                quoted.iter().filter(|q| q.2).find_map(|q| {
                    let end = end(q.1)?;
                    if sets(q.0, "object") { quoted.iter().find(|n| n.2 && sets(n.0, "name")).map(|n| format!("{}{end}", n.1)) } else { Some(stem.to_string()) }
                })
            };
            if let Some(n) = name.filter(|n| !out.iter().any(|o| o.0 == *n)) {
                out.push((n, file.to_string(), s.clone()));
            }
        }
    }
    out
}

/// The model that a packed feature shows, for the preview.
pub fn from_pack(pack: &Pack, name: &str) -> Option<Model> {
    if let Some(m) = crate::flora::model(name).or_else(|| crate::scale::model(name)) {
        return Some(m);
    }
    let find = |n: &str| {
        let n = n.to_lowercase();
        pack.files.iter().find(|f| f.0.to_lowercase() == n).map(|f| f.1.as_slice())
    };
    let obj = defs(pack).into_iter().find(|d| d.0 == name.to_lowercase()).map(|d| d.1).unwrap_or_else(|| format!("{name}.s3o"));
    let obj = if obj.to_lowercase().ends_with(".s3o") { obj } else { format!("{obj}.s3o") };
    let s = read_s3o(find(&format!("objects3d/{obj}")).or_else(|| find(&obj))?).ok()?;
    // some maps name another kind of picture than they carry
    let tex = |n: &str| {
        let n = n.replace('\\', "/").to_lowercase();
        let file = n.rsplit('/').next().unwrap_or(&n).to_string();
        let stem = file.rsplit_once('.').map_or(file.clone(), |f| f.0.to_string());
        find(&format!("unittextures/{n}")).or_else(|| find(&n)).or_else(|| {
            let same = |f: &&(String, Arc<Vec<u8>>)| f.0.to_lowercase().rsplit('/').next().and_then(|f| f.rsplit_once('.')).is_some_and(|f| f.0 == stem && f.1 != "lua" && f.1 != "s3o");
            pack.files.iter().find(same).map(|f| f.1.as_slice())
        })
    };
    let skin = skin(tex(&s.tex[0]), tex(&s.tex[1])).or_else(|| (crate::terrain::feature_kind(name) == 0).then(|| flat([0.33, 0.42, 0.22, 1.0])));
    Some(Model { skin, mesh: s.mesh })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scripted_features_find_their_models() {
        let mut p = Pack::default();
        let mut add = |n: &str, d: &str| p.files.push((n.into(), Arc::new(d.as_bytes().to_vec())));
        for n in ["fern1", "fern12", "birds/oak_a", "euro_birch_01_2", "other"] {
            add(&format!("objects3d/{n}.s3o"), "");
        }
        add("features/ferns.lua", "local Base = {\n energy = 100,\n}\nfor i = 1, 12 do\n local name = \"cycas\" .. i\n def.object =  'fern' .. i .. \".s3o\"\nend\nreturn ferns");
        add("features/oak.lua", "local l = {\n\"oak_a\",\n}\nfor i,name in ipairs(l) do\n l[name].object = \"birds/\" .. name .. \".s3o\"\nend");
        add("features/birch.lua", "for i = 1, 4 do\n local name = \"euro_birch_0\" .. tostring(i) .. '_' .. tostring(j)\n def.object = name .. \".s3o\"\nend");
        let got: Vec<_> = coded(&p).into_iter().map(|c| (c.0, c.1)).collect();
        let want = [("cycas1", "fern1.s3o"), ("cycas12", "fern12.s3o"), ("oak_a", "birds/oak_a.s3o"), ("euro_birch_01_2", "euro_birch_01_2.s3o")];
        assert_eq!(got, want.map(|w| (w.0.to_string(), w.1.to_string())));
        assert_eq!(crate::reclaim::worths(&p, ["cycas1".to_string()].into_iter())["cycas1"], [0.0, 100.0]);
    }
    #[test]
    fn old_textures_are_turned_once() {
        let mut m = read_obj(OBJ, Path::new(".")).unwrap();
        m.mesh.fix_normals();
        let mut img = RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 255, 255]));
        (0..8).for_each(|y| (0..16).for_each(|x| img.put_pixel(x, y, image::Rgba([255, 0, 0, 255]))));
        m.skin = Some(img);
        let p = Props { name: "m".into(), height: 80.0, energy: 250.0, metal: 0.0, blocking: true, sway: true };
        let good = add_to_pack(&Pack::default(), &m, &p);
        let red_at = |p: &Pack| {
            let m = from_pack(p, "m").unwrap();
            let s = m.skin.unwrap();
            // colour next to the lowest vertex
            let v = m.mesh.v.iter().min_by(|a, b| a.p[1].total_cmp(&b.p[1])).unwrap();
            s.get_pixel(2, ((v.uv[1] * 16.0) as u32).min(15))[0] > 128
        };
        assert!(!red_at(&good));
        // the engine finds the last row of the picture first in the file
        let stored = image::load_from_memory(&good.files.iter().find(|f| f.0.ends_with("_1.dds")).unwrap().1).unwrap().to_rgba8();
        assert!(stored.get_pixel(0, 0)[2] > 128);
        let mut same = good.clone();
        repair(&mut same);
        assert!(same == good);
        // as version 1.1 wrote it: top row first and no mark
        let mut old = good.clone();
        for f in old.files.iter_mut().filter(|f| f.0.ends_with(".dds")) {
            let i = image::load_from_memory(&f.1).unwrap().to_rgba8();
            let mut d = crate::smf::dds(i.to_vec(), i.width() as usize, i.height() as usize);
            d[DDS_MARK_AT..DDS_MARK_AT + 4].fill(0);
            f.1 = Arc::new(d);
        }
        assert!(red_at(&old));
        repair(&mut old);
        assert!(!red_at(&old));
        let once = old.clone();
        repair(&mut old);
        assert!(old == once);
    }
    const OBJ: &str = "v 0 0 0\nv 1 0 0\nv 1 2 0\nv 0 2 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nf 1/1 2/2 3/3 4/4\n";
    #[test]
    fn model_goes_through_the_pack() {
        let mut m = read_obj(OBJ, Path::new(".")).unwrap();
        m.mesh.fix_normals();
        let p = Props { name: "Old Oak!".into(), height: 80.0, energy: 250.0, metal: 0.0, blocking: true, sway: true };
        let pack = add_to_pack(&Pack::default(), &m, &p);
        assert_eq!(pack.names, ["old_oak"]);
        let back = from_pack(&pack, "old_oak").unwrap();
        let (lo, hi) = back.mesh.bounds();
        assert!((hi.y - lo.y - 80.0).abs() < 0.01 && lo.y.abs() < 0.01);
        assert_eq!(back.mesh.i.len(), 6);
        assert_eq!(back.skin.unwrap().get_pixel(0, 0)[3], 255);
    }
}
