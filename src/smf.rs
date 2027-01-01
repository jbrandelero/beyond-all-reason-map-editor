//! Reading and writing Spring map files (.smf), tile files (.smt) and DDS textures.
//! Layout as in the engine's rts/Map/SMF/SMFFormat.h.

use crate::bake::Baker;
use crate::doc::*;
use glam::{vec2, Vec2};
use image::RgbImage;
use rayon::prelude::*;
use std::collections::HashMap;
use std::io::{self, Write};
use texpresso::{Algorithm, Format, Params};

const HEADER: usize = 80;
const TILE_BYTES: usize = 680;
const MINIMAP_BYTES: usize = 699048;

fn params() -> Params {
    Params { algorithm: Algorithm::RangeFit, ..Default::default() }
}

fn half(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut o = vec![0; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            for k in 0..4 {
                let at = |x: usize, y: usize| rgba[(y.min(h - 1) * w + x.min(w - 1)) * 4 + k] as u32;
                o[(y * nw + x) * 4 + k] = ((at(x * 2, y * 2) + at(x * 2 + 1, y * 2) + at(x * 2, y * 2 + 1) + at(x * 2 + 1, y * 2 + 1) + 2) / 4) as u8;
            }
        }
    }
    o
}

fn compress(f: Format, rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let bw = w.div_ceil(4) * f.block_size();
    let mut out = vec![0; f.compressed_size(w, h)];
    out.par_chunks_mut(bw).enumerate().for_each(|(by, row)| {
        let y = by * 4;
        let rows = 4.min(h - y);
        f.compress(&rgba[y * w * 4..(y + rows) * w * 4], w, rows, params(), row);
    });
    out
}

fn mips(f: Format, mut rgba: Vec<u8>, mut w: usize, mut h: usize, n: usize) -> Vec<u8> {
    let mut out = vec![];
    for i in 0..n {
        out.extend(compress(f, &rgba, w, h));
        if i + 1 < n {
            rgba = half(&rgba, w, h);
            (w, h) = ((w / 2).max(1), (h / 2).max(1));
        }
    }
    out
}

/// Written into an unused header field of our .dds files. Files from before 1.2 lack it: they
/// were stored top row first, which the engine shows upside down.
pub const DDS_MARK: [u8; 4] = *b"CGR2";
pub const DDS_MARK_AT: usize = 32;

/// A DXT5 .dds with a full mipmap chain. The engine flips every .dds as it loads it
/// (nv_dds.cpp, flipImage), so the rows are stored bottom first.
pub fn dds(rgba: Vec<u8>, w: usize, h: usize) -> Vec<u8> {
    let rgba: Vec<u8> = rgba.chunks_exact(w * 4).rev().flatten().copied().collect();
    let n = w.max(h).ilog2() as usize + 1;
    let mut o = Vec::with_capacity(w * h * 4 / 3 + 128);
    let mut u = |v: u32| o.extend(v.to_le_bytes());
    u(0x20534444);
    u(124);
    u(0x000A1007); // caps, height, width, pixel format, mipmap count, linear size
    u(h as u32);
    u(w as u32);
    u(Format::Bc3.compressed_size(w, h) as u32);
    u(0);
    u(n as u32);
    u(u32::from_le_bytes(DDS_MARK));
    (0..10).for_each(|_| u(0));
    u(32);
    u(4);
    u(u32::from_le_bytes(*b"DXT5"));
    (0..5).for_each(|_| u(0));
    u(0x401008); // complex, texture, mipmap
    (0..4).for_each(|_| u(0));
    o.extend(mips(Format::Bc3, rgba, w, h, n));
    o
}

fn hash(b: &[u8]) -> u128 {
    b.iter().fold(0x6c62272e07bb014262b821756295c58d, |h, v| (h ^ *v as u128).wrapping_mul(0x0000000001000000000000000000013b))
}

/// Writes the .smt and returns (number of tiles, tile index of every 4x4 square block).
pub fn write_smt(doc: &Doc, baker: &Baker, out: &mut (impl Write + io::Seek), progress: &(dyn Fn(f32) + Sync)) -> io::Result<(usize, Vec<i32>)> {
    let (tw, th) = (doc.mx() / 4, doc.mz() / 4);
    out.write_all(b"spring tilefile\0")?;
    for v in [1i32, 0, 32, 1] {
        out.write_all(&v.to_le_bytes())?;
    }
    let mut index = Vec::with_capacity(tw * th);
    let mut seen: HashMap<u128, i32> = HashMap::new();
    for ty in 0..th {
        let row: Vec<(u128, Vec<u8>)> = (0..tw)
            .into_par_iter()
            .map(|tx| {
                let old = doc.assets.tiles.as_ref();
                // compressing again would only lose detail where nothing changed
                if let Some(b) = old.filter(|_| baker.untouched(tx * 4, ty * 4)).and_then(|t| t.raw(ty * tw + tx)) {
                    return (hash(b), b.to_vec());
                }
                let old = old.and_then(|t| t.pixels(ty * tw + tx));
                let mut px = Vec::with_capacity(4096);
                for y in 0..32 {
                    for x in 0..32 {
                        let p = vec2((tx * 32 + x) as f32 + 0.5, (ty * 32 + y) as f32 + 0.5);
                        let base = old.as_ref().map(|t| { let k = (y * 32 + x) * 4; glam::vec3(t[k] as f32, t[k + 1] as f32, t[k + 2] as f32) / 255.0 });
                        let c = baker.color_on(p, base) * 255.0 + 0.5;
                        px.extend([c.x as u8, c.y as u8, c.z as u8, 255]);
                    }
                }
                let (mut b, mut w) = (Vec::with_capacity(TILE_BYTES), 32);
                for i in 0..4 {
                    let at = b.len();
                    b.resize(at + Format::Bc1.compressed_size(w, w), 0);
                    Format::Bc1.compress(&px, w, w, params(), &mut b[at..]);
                    if i < 3 {
                        px = half(&px, w, w);
                        w /= 2;
                    }
                }
                (hash(&b), b)
            })
            .collect();
        for (h, b) in row {
            let next = seen.len() as i32;
            let i = *seen.entry(h).or_insert(next);
            if i == next {
                out.write_all(&b)?;
            }
            index.push(i);
        }
        progress((ty + 1) as f32 / th as f32);
    }
    out.seek(io::SeekFrom::Start(20))?;
    out.write_all(&(seen.len() as i32).to_le_bytes())?;
    out.seek(io::SeekFrom::End(0))?;
    Ok((seen.len(), index))
}

/// Metal bytes, plus the maxMetal that turns them back into the amounts the game adds up.
pub fn metal_map(doc: &Doc) -> (Vec<u8>, f32) {
    let (w, h) = (doc.mx() / 2, doc.mz() / 2);
    // a T1 extractor earns 0.001 per unit of metal; the spot is a 5x5 square without corners
    let cell = |v: f32| v / 0.001 / 21.0;
    let max = doc.meta.spots.iter().map(|s| cell(s.value)).fold(0.0, f32::max);
    if max <= 0.0 {
        return (vec![0; w * h], 0.02);
    }
    let scale = max / 255.0;
    let mut m = vec![0u8; w * h];
    for s in &doc.meta.spots {
        let (cx, cz) = ((s.p.x / 16.0) as i32, (s.p.y / 16.0) as i32);
        for dz in -2i32..=2 {
            for dx in -2i32..=2 {
                let (x, z) = (cx + dx, cz + dz);
                if dx.abs() + dz.abs() < 4 && x >= 0 && z >= 0 && (x as usize) < w && (z as usize) < h {
                    m[z as usize * w + x as usize] = (cell(s.value) / scale).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    (m, scale)
}

/// Spring headings run from -32768 to 32767 for a full turn.
pub fn heading(rot: f32) -> f32 {
    let h = (rot / std::f32::consts::TAU * 65536.0).round().rem_euclid(65536.0);
    if h >= 32768.0 { h - 65536.0 } else { h }
}

/// Builds the .smf. Returns the bytes and the height range stored in the header.
pub fn write_smf(doc: &Doc, smt: &str, tiles: usize, index: &[i32], minimap: &RgbImage, features: &[(String, Vec2, f32)]) -> (Vec<u8>, (f32, f32)) {
    let (mx, mz) = (doc.mx(), doc.mz());
    let (lo, mut hi) = doc.height_range();
    if hi - lo < 1.0 {
        hi = lo + 1.0;
    }
    let (metal, _) = metal_map(doc);
    let veg = HEADER + 12;
    let heights = veg + mx * mz / 16;
    let types = heights + 2 * (mx + 1) * (mz + 1);
    let mini = types + mx * mz / 4;
    let metal_at = mini + MINIMAP_BYTES;
    let tile_at = metal_at + mx * mz / 4;
    let feat = tile_at + 12 + smt.len() + 1 + 4 * index.len();
    let mut o: Vec<u8> = Vec::with_capacity(feat + 1024);
    o.extend(b"spring map file\0");
    let id = doc.meta.name.bytes().fold(5381i32, |h, b| h.wrapping_mul(33) ^ b as i32) & 0x7fffffff;
    for v in [1, id, mx as i32, mz as i32, 8, 8, 32] {
        o.extend(v.to_le_bytes());
    }
    o.extend(lo.to_le_bytes());
    o.extend(hi.to_le_bytes());
    for v in [heights, types, tile_at, mini, metal_at, feat, 1, 12, 1, veg] {
        o.extend((v as i32).to_le_bytes());
    }
    o.extend(&doc.grass);
    for h in &doc.h {
        o.extend((((h - lo) / (hi - lo) * 65535.0).round() as u16).to_le_bytes());
    }
    o.extend(&doc.types);
    let rgba: Vec<u8> = minimap.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    o.extend(mips(Format::Bc1, rgba, 1024, 1024, 9));
    o.extend(&metal);
    for v in [1, tiles as i32, tiles as i32] {
        o.extend(v.to_le_bytes());
    }
    o.extend(smt.as_bytes());
    o.push(0);
    index.iter().for_each(|i| o.extend(i.to_le_bytes()));
    debug_assert_eq!(o.len(), feat);
    let mut names: Vec<&str> = features.iter().map(|f| f.0.as_str()).collect();
    names.sort();
    names.dedup();
    o.extend((names.len() as i32).to_le_bytes());
    o.extend((features.len() as i32).to_le_bytes());
    for n in &names {
        o.extend(n.as_bytes());
        o.push(0);
    }
    for (n, p, rot) in features {
        o.extend((names.binary_search(&n.as_str()).unwrap() as i32).to_le_bytes());
        for v in [p.x, doc.height(*p), p.y, heading(*rot), 1.0] {
            o.extend(v.to_le_bytes());
        }
    }
    (o, (lo, hi))
}

// ---------------------------------------------------------------- reading

struct Rd<'a>(&'a [u8]);
impl Rd<'_> {
    fn i(&self, at: usize) -> Result<i32, String> {
        self.0.get(at..at + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap())).ok_or_else(|| "the .smf file is cut short".into())
    }
    fn f(&self, at: usize) -> Result<f32, String> {
        self.i(at).map(|v| f32::from_bits(v as u32))
    }
    fn s(&self, at: usize, n: usize) -> Result<&[u8], String> {
        at.checked_add(n).and_then(|e| self.0.get(at..e)).ok_or_else(|| "the .smf file is cut short".into())
    }
    fn z(&self, at: &mut usize) -> Result<String, String> {
        let b = self.0.get(*at..).ok_or("the .smf file is cut short")?;
        let n = b.iter().position(|c| *c == 0).ok_or("the .smf file has an unfinished name")?;
        *at += n + 1;
        Ok(String::from_utf8_lossy(&b[..n]).into_owned())
    }
}

/// Reads a map. `smt` finds a tile file by name; maps without one load untextured.
/// `range` and `max_metal` come from mapinfo.lua and override the header.
pub fn read(smf: &[u8], smt: impl Fn(&str) -> Option<Vec<u8>>, range: (Option<f32>, Option<f32>), max_metal: f32) -> Result<Doc, String> {
    let r = Rd(smf);
    if r.s(0, 15)? != b"spring map file" {
        return Err("this is not a Spring map file".into());
    }
    let (mx, mz) = (r.i(24)? as usize, r.i(28)? as usize);
    if r.i(16)? != 1 || mx == 0 || mz == 0 || mx % 128 != 0 || mz % 128 != 0 || mx > 4096 || mz > 4096 {
        return Err(format!("unsupported map size or version ({mx} x {mz})"));
    }
    let lo = range.0.unwrap_or(r.f(44)?);
    let hi = range.1.unwrap_or(r.f(48)?);
    let ptr = |k: usize| r.i(52 + k * 4).map(|v| v.max(0) as usize);
    let mut doc = Doc::new("Imported map", mx / 64, mz / 64);
    for (o, b) in doc.h.iter_mut().zip(r.s(ptr(0)?, 2 * (mx + 1) * (mz + 1))?.chunks_exact(2)) {
        *o = lo + u16::from_le_bytes([b[0], b[1]]) as f32 / 65535.0 * (hi - lo);
    }
    doc.types.copy_from_slice(r.s(ptr(1)?, mx * mz / 4)?);
    let metal = r.s(ptr(4)?, mx * mz / 4)?;
    doc.meta.spots = find_spots(metal, mx / 2, max_metal);
    let mut at = HEADER;
    for _ in 0..r.i(76)?.clamp(0, 16) {
        let (size, kind) = (r.i(at)?, r.i(at + 4)?);
        if kind == 1
            && let Ok(g) = r.s(r.i(at + 8)?.max(0) as usize, mx * mz / 16) {
                doc.grass.copy_from_slice(g);
            }
        at += size.max(8) as usize;
    }
    // features
    let mut at = ptr(5)?;
    let (kinds, n) = (r.i(at)?, r.i(at + 4)?);
    at += 8;
    if !(0..=65536).contains(&kinds) || n < 0 {
        return Err("the feature list is damaged".into());
    }
    let names = (0..kinds).map(|_| r.z(&mut at)).collect::<Result<Vec<_>, _>>()?;
    for _ in 0..n {
        let (k, p, rot) = (r.i(at)? as usize, vec2(r.f(at + 4)?, r.f(at + 12)?), r.f(at + 16)?);
        at += 24;
        let Some(name) = names.get(k) else { continue };
        if name.to_lowercase().contains("geo") {
            doc.meta.geos.push(p);
        } else {
            doc.meta.features.push(Feature { name: name.clone(), p, rot: rot / 65536.0 * std::f32::consts::TAU, scale: 1.0 });
        }
    }
    // texture
    let mut at = ptr(2)?;
    let files = r.i(at)?;
    at += 8;
    let mut tiles: Vec<u8> = vec![];
    let mut complete = files > 0;
    for _ in 0..files.clamp(0, 64) {
        let count = r.i(at)?.max(0) as usize;
        at += 4;
        let name = r.z(&mut at)?;
        match smt(&name) {
            Some(d) if d.len() >= 32 + count * TILE_BYTES && d.starts_with(b"spring tilefile") => tiles.extend(&d[32..32 + count * TILE_BYTES]),
            _ => complete = false,
        }
    }
    if complete {
        let index = r.s(at, 4 * mx * mz / 16)?.as_chunks::<4>().0.iter().map(|b| i32::from_le_bytes(*b)).collect();
        doc.assets.set_tiles(Tiles { data: tiles, index }, mx, mz);
        let l = &mut doc.meta.look;
        (l.topolines, l.shade, l.marks) = (0.0, 0.0, 0.0);
        doc.meta.spots.iter_mut().for_each(|s| s.drawn = true);
    }
    Ok(doc)
}

impl Tiles {
    /// One tile of the texture as it is stored: compressed, with its mipmaps.
    fn raw(&self, i: usize) -> Option<&[u8]> {
        let at = usize::try_from(*self.index.get(i)?).ok()? * TILE_BYTES;
        self.data.get(at..at + TILE_BYTES)
    }
    /// The 32x32 pixels of tile `i`.
    fn pixels(&self, i: usize) -> Option<Vec<u8>> {
        let mut t = vec![0u8; 4096];
        Format::Bc1.decompress(&self.raw(i)?[..512], 32, 32, &mut t);
        Some(t)
    }
    fn picture(&self, mx: usize, mz: usize) -> Option<RgbImage> {
        // full size up to 16x16, the first mipmap above that, to keep memory in check
        let (px, off) = if mx.max(mz) <= 1024 { (32usize, 0usize) } else { (16, 512) };
        let tw = mx / 4;
        let (w, h) = (tw * px, mz / 4 * px);
        let mut buf = vec![0u8; w * h * 3];
        buf.par_chunks_mut(w * px * 3).enumerate().for_each(|(ty, band)| {
            let mut t = vec![0u8; px * px * 4];
            for tx in 0..tw {
                let Some(b) = self.raw(ty * tw + tx) else { continue };
                Format::Bc1.decompress(&b[off..off + Format::Bc1.compressed_size(px, px)], px, px, &mut t);
                for y in 0..px {
                    for x in 0..px {
                        let (o, s) = ((y * w + tx * px + x) * 3, (y * px + x) * 4);
                        band[o..o + 3].copy_from_slice(&t[s..s + 3]);
                    }
                }
            }
        });
        RgbImage::from_raw(w as u32, h as u32, buf)
    }
}

impl Assets {
    /// Uses the texture of another map, for a map of `mx` by `mz` squares.
    pub fn set_tiles(&mut self, t: Tiles, mx: usize, mz: usize) {
        self.diffuse = t.picture(mx, mz).map(std::sync::Arc::new);
        self.tiles = Some(std::sync::Arc::new(t));
    }
}

/// Reads a .dds as the engine does: turned upside down. Knows DXT1, 3 and 5 and plain colours.
pub fn read_dds(b: &[u8]) -> Option<image::RgbaImage> {
    let int = |at: usize| b.get(at..at + 4).map(|v| u32::from_le_bytes(v.try_into().unwrap()));
    if !b.starts_with(b"DDS ") {
        return None;
    }
    let (h, w, kind) = (int(12)? as usize, int(16)? as usize, int(80)?);
    if w == 0 || h == 0 || w > 16384 || h > 16384 {
        return None;
    }
    let body = b.get(128..)?;
    let mut o = vec![0u8; w * h * 4];
    if kind & 4 != 0 {
        let f = match &b[84..88] { b"DXT1" => Format::Bc1, b"DXT2" | b"DXT3" => Format::Bc2, b"DXT4" | b"DXT5" => Format::Bc3, _ => return None };
        let row = w.div_ceil(4) * f.block_size();
        let body = body.get(..f.compressed_size(w, h))?;
        o.par_chunks_mut(w * 16).zip(body.par_chunks(row)).for_each(|(o, b)| f.decompress(b, w, o.len() / 4 / w, o));
    } else {
        let n = int(88)? as usize / 8;
        let masks = [int(92)?, int(96)?, int(100)?, if kind & 1 != 0 { int(104)? } else { 0 }];
        if !(1..=4).contains(&n) || body.len() < w * h * n {
            return None;
        }
        for (o, p) in o.chunks_exact_mut(4).zip(body.chunks_exact(n)) {
            let v = p.iter().rev().fold(0u32, |v, b| v << 8 | *b as u32);
            for k in 0..4 {
                let m = masks[k];
                o[k] = match m {
                    0 if k == 3 => 255,
                    0 => o[0], // a single channel is a grey picture
                    _ => (((v & m) >> m.trailing_zeros()) as u64 * 255 / (m >> m.trailing_zeros()) as u64) as u8,
                };
            }
        }
    }
    image::RgbaImage::from_raw(w as u32, h as u32, o).map(|i| image::imageops::flip_vertical(&i))
}

/// Groups touching metal cells into spots.
pub fn find_spots(m: &[u8], w: usize, max_metal: f32) -> Vec<Spot> {
    let mut seen = vec![false; m.len()];
    let mut out = vec![];
    for i in 0..m.len() {
        if m[i] == 0 || seen[i] {
            continue;
        }
        let (mut stack, mut sum, mut at, mut n) = (vec![i], 0.0f32, Vec2::ZERO, 0);
        seen[i] = true;
        while let Some(k) = stack.pop() {
            let (x, z) = ((k % w) as i32, (k / w) as i32);
            sum += m[k] as f32;
            at += vec2(x as f32 + 0.5, z as f32 + 0.5) * m[k] as f32;
            n += 1;
            for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                let (a, b) = (x + dx, z + dz);
                if a >= 0 && b >= 0 && (a as usize) < w {
                    let j = b as usize * w + a as usize;
                    if j < m.len() && m[j] > 0 && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        // a whole-map metal field is not a list of spots
        if n < 400 {
            out.push(Spot { p: at / sum * 16.0, value: (sum * max_metal * 0.001 * 100.0).round() / 100.0, drawn: false });
        }
    }
    out
}
