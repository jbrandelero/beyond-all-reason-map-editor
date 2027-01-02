//! Projects, map archives and single images on disk.

use crate::bake::{detail_normal, Baker};
use crate::doc::*;
use crate::lua::{self, list, Val};
use crate::smf;
use crate::tab;
use glam::Vec2;
use image::{DynamicImage, GrayImage, ImageBuffer, Luma, RgbImage};
use sevenz_rust2::encoder_options::{EncoderOptions, Lzma2Options};
use sevenz_rust2::{ArchiveEntry, ArchiveReader, ArchiveWriter, EncoderConfiguration, EncoderMethod, Password};
use std::fs::File;
use std::io::{Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub type Res<T> = Result<T, String>;
fn e2s(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// A 7z where every file is its own block, so the engine can read them one by one.
struct Packer<W: Write + Seek>(ArchiveWriter<W>, pub Vec<String>);
impl<W: Write + Seek> Packer<W> {
    fn new(w: W) -> Res<Self> {
        let mut a = ArchiveWriter::new(w).map_err(e2s)?;
        a.set_encrypt_header(false);
        Ok(Packer(a, vec![]))
    }
    fn add(&mut self, name: &str, data: impl Read, level: u32, size: u64) -> Res<()> {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(16) as u32;
        let opt = if size > 8 << 20 { Lzma2Options::from_level_mt(level, threads, 8 << 20) } else { Lzma2Options::from_level(level) };
        self.0.set_content_methods(vec![EncoderConfiguration::new(EncoderMethod::LZMA2).with_options(EncoderOptions::Lzma2(opt))]);
        self.0.push_archive_entry(ArchiveEntry::new_file(name), Some(data)).map_err(e2s)?;
        self.1.push(name.into());
        Ok(())
    }
    fn bytes(&mut self, name: &str, data: &[u8]) -> Res<()> {
        self.add(name, data, 5, data.len() as u64)
    }
}

/// Writes next to the target first, so a failed save never damages the old file.
fn replace(path: &Path, f: impl FnOnce(File) -> Res<()>) -> Res<()> {
    let tmp = PathBuf::from(format!("{}.part", path.display()));
    let r = File::create(&tmp).map_err(e2s).and_then(f).and_then(|_| std::fs::rename(&tmp, path).map_err(e2s));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

// ---------------------------------------------------------------- project

pub fn save_project(doc: &Doc, path: &Path) -> Res<()> {
    replace(path, |f| {
        let mut p = Packer::new(f)?;
        let fast = |p: &mut Packer<File>, n: &str, d: &[u8]| p.add(n, d, 1, d.len() as u64);
        p.bytes("meta.json", &serde_json::to_vec_pretty(&doc.meta).map_err(e2s)?)?;
        fast(&mut p, "heights.f32", bytemuck::cast_slice(&doc.h))?;
        fast(&mut p, "paint.rgba", bytemuck::cast_slice(&doc.paint))?;
        fast(&mut p, "types.u8", &doc.types)?;
        fast(&mut p, "grass.u8", &doc.grass)?;
        fast(&mut p, "gloss.u8", &doc.gloss)?;
        let a = &doc.assets;
        if let Some(i) = &a.preview {
            fast(&mut p, "preview.png", &png(&DynamicImage::ImageRgb8(i.as_ref().clone()))?)?;
        }
        if let Some(t) = &a.tiles {
            fast(&mut p, "tiles.idx", bytemuck::cast_slice(&t.index))?;
            fast(&mut p, "tiles.bc1", &t.data)?;
        } else if let Some(d) = &a.diffuse {
            fast(&mut p, "diffuse.png", &png(&DynamicImage::ImageRgb8((**d).clone()))?)?;
        }
        for (i, l) in a.layers.iter().enumerate() {
            if let Some(l) = l {
                fast(&mut p, &format!("layer{i}.png"), &png(&DynamicImage::ImageRgb8((**l).clone()))?)?;
            }
        }
        if !a.pack.names.is_empty() {
            p.bytes("pack.json", &serde_json::to_vec(&a.pack.names).map_err(e2s)?)?;
        }
        for (n, d) in &a.pack.files {
            fast(&mut p, &format!("pack/{n}"), d)?;
        }
        p.0.finish().map_err(e2s)?;
        Ok(())
    })
}

pub fn load_project(path: &Path) -> Res<Doc> {
    let mut r = ArchiveReader::open(path, Password::empty()).map_err(e2s)?;
    let meta: Meta = serde_json::from_slice(&r.read_file("meta.json").map_err(e2s)?).map_err(e2s)?;
    if !(2..=64).contains(&meta.sx) || !(2..=64).contains(&meta.sz) {
        return Err(format!("map size {} x {} is out of range", meta.sx, meta.sz));
    }
    let mut d = Doc::new(&meta.name, meta.sx, meta.sz);
    d.meta = meta;
    fn fill<T: bytemuck::Pod>(r: &mut ArchiveReader<File>, n: &str, v: &mut [T]) -> Res<()> {
        let b = r.read_file(n).map_err(e2s)?;
        let t: &mut [u8] = bytemuck::cast_slice_mut(v);
        if b.len() != t.len() {
            return Err(format!("{n} has the wrong size"));
        }
        t.copy_from_slice(&b);
        Ok(())
    }
    fill(&mut r, "heights.f32", &mut d.h)?;
    fill(&mut r, "paint.rgba", &mut d.paint)?;
    fill(&mut r, "types.u8", &mut d.types)?;
    fill(&mut r, "grass.u8", &mut d.grass)?;
    let names: Vec<String> = r.archive().files.iter().map(|f| f.name().to_string()).collect();
    let has = |n: &str| names.iter().any(|m| m == n);
    if has("preview.png") {
        let b = r.read_file("preview.png").map_err(e2s)?;
        d.assets.preview = Some(Arc::new(image::load_from_memory(&b).map_err(e2s)?.to_rgb8()));
    }
    if has("gloss.u8") {
        fill(&mut r, "gloss.u8", &mut d.gloss)?;
    }
    if has("tiles.idx") {
        let (mx, mz) = (d.mx(), d.mz());
        let mut index = vec![0; mx * mz / 16];
        fill(&mut r, "tiles.idx", &mut index)?;
        d.assets.set_tiles(Tiles { data: r.read_file("tiles.bc1").map_err(e2s)?, index }, mx, mz);
    }
    let mut pack = Pack::default();
    for n in names {
        let get = |r: &mut ArchiveReader<File>| r.read_file(&n).map_err(e2s);
        if n == "diffuse.png" {
            d.assets.diffuse = Some(Arc::new(decode(&get(&mut r)?)?.to_rgb8()));
        } else if let Some(i) = n.strip_prefix("layer").and_then(|n| n.strip_suffix(".png")).and_then(|n| n.parse::<usize>().ok()).filter(|i| *i < 4) {
            d.assets.layers[i] = Some(Arc::new(decode(&get(&mut r)?)?.to_rgb8()));
        } else if n == "pack.json" {
            pack.names = serde_json::from_slice(&get(&mut r)?).map_err(e2s)?;
        } else if let Some(f) = n.strip_prefix("pack/") {
            pack.files.push((f.to_string(), Arc::new(get(&mut r)?)));
        }
    }
    if d.meta.look.veins < 0.0 {
        // a finished texture from before 1.3 most likely shows its metal already
        d.meta.look.veins = if d.assets.diffuse.is_some() { 0.0 } else { 1.0 };
    }
    crate::models::repair(&mut pack);
    pack.files.retain(|f| !(f.0.eq_ignore_ascii_case("features/geovent.lua") && f.1.starts_with(OLD_GEOVENT)));
    d.assets.pack = Arc::new(pack);
    if d.h.iter().any(|v| !v.is_finite()) {
        return Err("the heightmap is damaged".into());
    }
    Ok(d)
}

fn png(i: &DynamicImage) -> Res<Vec<u8>> {
    let mut b = Cursor::new(vec![]);
    i.write_to(&mut b, image::ImageFormat::Png).map_err(e2s)?;
    Ok(b.into_inner())
}

fn decode(b: &[u8]) -> Res<DynamicImage> {
    let mut r = image::ImageReader::new(Cursor::new(b)).with_guessed_format().map_err(e2s)?;
    r.no_limits();
    r.decode().map_err(e2s)
}

pub fn open_image(path: &Path) -> Res<DynamicImage> {
    let mut r = image::ImageReader::open(path).map_err(e2s)?.with_guessed_format().map_err(e2s)?;
    r.no_limits();
    r.decode().map_err(e2s)
}

// ---------------------------------------------------------------- export

pub struct ExportOpts {
    /// Longest side of the normal map: 2048, 4096 or 8192.
    pub detail: usize,
    pub normal: bool,
    pub specular: bool,
    pub dnts: bool,
}
impl Default for ExportOpts {
    fn default() -> Self {
        ExportOpts { detail: 4096, normal: true, specular: true, dnts: true }
    }
}

pub fn full_name(m: &Meta) -> String {
    format!("{} {}", m.name.trim(), m.version.trim()).trim().to_string()
}

/// Lower-case letters, digits and underscores, as the lobby expects.
pub fn base_name(m: &Meta) -> String {
    let mut s = String::new();
    for c in full_name(m).to_lowercase().chars() {
        if c.is_ascii_alphanumeric() || c == '.' {
            s.push(c);
        } else if !s.ends_with('_') {
            s.push('_');
        }
    }
    let s = s.trim_matches(['_', '.']).to_string();
    if s.is_empty() { "map".into() } else { s }
}

/// mapinfo.lua. A map that was opened keeps whatever its own file said and was not changed here.
pub fn mapinfo(doc: &Doc, base: &str, range: (f32, f32), sky: Option<&str>, o: &ExportOpts) -> Val {
    let max_metal = smf::metal_map(doc).1;
    let now = info_of(&doc.meta, max_metal, base, range, sky, o);
    let Some(from) = &doc.meta.origin else { return now };
    let then = info_of(&from.meta, max_metal, base, range, sky, o);
    let mut out = lua::parse(&from.info);
    overlay(&mut out, &then, &now);
    for k in ["name", "shortname", "description", "author", "version", "mapfile", "modtype", "maxmetal", "smf"] {
        out.set(k, now.get(k).clone());
    }
    if let Some(s) = sky {
        out.sub("atmosphere").set("skybox", s.into());
    }
    if gloss_changed(doc) {
        out.sub("resources").set("speculartex", format!("{base}_gloss.dds").as_str().into());
    }
    if grass_changed(doc) {
        let g = out.sub("custom").sub("grassconfig");
        g.set("grassdisttga", "mapconfig/grass_dist.tga".into());
        g.set("patchresolution", 32.0.into());
    }
    out
}

/// Copies what differs between `then` and `now` into `out`, and fills what could not be read.
fn overlay(out: &mut Val, then: &Val, now: &Val) {
    let Val::Table(t) = now else { return };
    for (k, v) in t.iter().filter(|e| e.0 != "resources") {
        let list = matches!(v, Val::Table(t) if t.iter().enumerate().all(|(i, e)| e.0 == (i + 1).to_string()));
        if matches!(v, Val::Table(_)) && !list && then.get(k) != v {
            overlay(out.sub(k), then.get(k), v);
        } else if then.get(k) != v || (out.has(k) && *out.get(k) == Val::Nil) {
            out.set(k, v.clone());
        }
    }
    // entries that were removed here, such as start positions
    if let (Val::Table(o), Val::Table(a)) = (out, then) {
        o.retain(|e| now.has(&e.0) || !a.iter().any(|t| t.0.eq_ignore_ascii_case(&e.0)));
    }
}

fn grass_changed(doc: &Doc) -> bool {
    doc.meta.origin.as_ref().is_none_or(|o| o.grass != fingerprint(&doc.grass))
}

fn gloss_changed(doc: &Doc) -> bool {
    doc.gloss.iter().any(|g| *g != 128) || (!crate::bake::bare_spots(doc).is_empty() && doc.meta.look.veins > 0.0)
}

/// Pictures of an opened map's ground travel in the pack under this folder.
const GROUND: &str = "origin/";

fn info_of(m: &Meta, max_metal: f32, base: &str, range: (f32, f32), sky: Option<&str>, o: &ExportOpts) -> Val {
    let (e, l) = (&m.env, &m.look);
    let sun = e.sun_dir();
    let mul = |c: [f32; 3], k: f32| c.map(|v| (v * k).clamp(0.0, 2.0));
    let mut teams: Vec<&Start> = m.starts.iter().collect();
    teams.sort_by_key(|s| s.ally);
    let teams = teams.iter().enumerate().map(|(i, s)| (i.to_string(), tab![startpos: tab![x: s.p.x.round(), z: s.p.y.round()], allyteam: s.ally as f32])).collect();
    let types = m.types.iter().enumerate().map(|(i, t)| {
        (i.to_string(), tab![name: t.name.as_str(), hardness: t.hardness, receivetracks: t.tracks, movespeeds: tab![tank: t.tank, kbot: t.bot, hover: t.hover, ship: t.ship]])
    });
    let mut atmo = tab![
        minwind: e.wind_min, maxwind: e.wind_max.max(e.wind_min), fogstart: e.fog_start, fogend: e.fog_end, fogcolor: e.fog_color,
        suncolor: e.sun_color, skycolor: e.sky_color, clouddensity: 0.3, cloudcolor: [0.9, 0.9, 0.9],
    ];
    if let (Val::Table(t), Some(s)) = (&mut atmo, sky) {
        t.push(("skybox".into(), s.into()));
    }
    let c = e.water_color;
    let mut res = vec![("splatdistrtex".to_string(), Val::Str(format!("{base}_splat.dds")))];
    if o.dnts {
        res.extend((0..4).map(|i| (format!("splatdetailnormaltex{}", i + 1), Val::Str(format!("{base}_detail{}.dds", i + 1)))));
        res.push(("splatdetailnormaldiffusealpha".into(), true.into()));
    }
    if o.normal {
        res.push(("detailnormaltex".into(), Val::Str(format!("{base}_normal.dds"))));
    }
    if o.specular {
        res.push(("speculartex".into(), Val::Str(format!("{base}_spec.dds"))));
    }
    tab![
        name: full_name(m).as_str(),
        shortname: base,
        description: m.description.as_str(),
        author: m.author.as_str(),
        version: m.version.as_str(),
        mapfile: format!("maps/{base}.smf").as_str(),
        modtype: 3.0,
        maphardness: 100.0,
        notdeformable: false,
        gravity: e.gravity,
        tidalstrength: e.tidal,
        maxmetal: max_metal,
        extractorradius: m.extractor_radius,
        voidwater: !e.water,
        voidground: false,
        autoshowmetal: true,
        smf: tab![minheight: range.0, maxheight: range.1],
        resources: Val::Table(res),
        splats: tab![texscales: std::array::from_fn::<f32, 4, _>(|i| l.layers[i].scale), texmults: std::array::from_fn::<f32, 4, _>(|i| l.layers[i].detail)],
        atmosphere: atmo,
        lighting: tab![
            sundir: [sun.x, sun.y, sun.z],
            groundambientcolor: e.ambient,
            grounddiffusecolor: mul(e.sun_color, 0.85),
            groundspecularcolor: mul(e.sun_color, 0.55),
            groundshadowdensity: e.shadow,
            unitambientcolor: mul(e.ambient, e.unit_light),
            unitdiffusecolor: mul(e.sun_color, 0.9 * e.unit_light),
            unitspecularcolor: mul(e.sun_color, 0.9 * e.unit_light),
            unitshadowdensity: e.shadow,
            specularexponent: 24.0,
        ],
        water: tab![
            damage: e.water_damage,
            repeatx: 0.0,
            repeaty: 0.0,
            // light that is lost per elmo of depth: what the water colour lacks goes first
            absorb: c.map(|v| (1.0 - v) * 0.011 * (0.4 + e.water_alpha)),
            basecolor: c.map(|v| (v * 1.5).min(1.0)),
            mincolor: c.map(|v| v * 0.35),
            surfacecolor: c.map(|v| (v * 1.3 + 0.1).min(1.0)),
            surfacealpha: (e.water_alpha * 0.4).clamp(0.02, 1.0),
            ambientfactor: 1.0,
            diffusefactor: 1.0,
            specularfactor: 0.6,
            specularpower: 40.0,
            fresnelmin: 0.1,
            fresnelmax: 0.6,
            fresnelpower: 4.0,
            shorewaves: true,
        ],
        teams: Val::Table(teams),
        terraintypes: Val::Table(types.collect()),
        custom: tab![grassconfig: tab![grassdisttga: "mapconfig/grass_dist.tga", patchresolution: 32.0]],
    ]
}

/// The crack decal is the vent: no model, as on BAR's own maps. The texture ships with the game
/// (features/geovent.lua there, by Moose).
const GEOVENT: &str = r#"-- Geothermal vent: a crack in the ground that ships with Beyond All Reason.
return {
	geovent = {
		description = "Geothermal Vent",
		alwaysvisible = true,
		blocking = false,
		burnable = false,
		flammable = false,
		geothermal = true,
		indestructible = true,
		noselect = true,
		reclaimable = false,
		autoreclaimable = false,
		energy = 0,
		metal = 0,
		damage = 40000,
		footprintx = 0,
		footprintz = 0,
		height = 8,
		upright = false,
		hitdensity = 0,
		usebuildinggrounddecal = true,
		buildinggrounddecaldecayspeed = 2.0,
		buildinggrounddecaltype = "editor_geovent_crack.dds",
		buildinggrounddecalsizex = 4,
		buildinggrounddecalsizey = 4,
		customparams = { category = "geo", randomrotate = "true" },
	},
}
"#;
/// Maps exported before 1.3 carry a vent with a rock on it.
const OLD_GEOVENT: &[u8] = b"-- Geothermal vent. Uses a rock model that ships with Beyond All Reason.";

/// Builds the .sd7. `progress` gets 0..1 and returns false to stop.
pub fn export_sd7(doc: &Doc, path: &Path, o: &ExportOpts, progress: &(dyn Fn(f32) + Sync)) -> Res<Vec<String>> {
    let base = base_name(&doc.meta);
    let baker = Baker::new(doc);
    let tmp = PathBuf::from(format!("{}.tiles", path.display()));
    let made = (|| {
        let mut w = std::io::BufWriter::with_capacity(1 << 20, File::create(&tmp).map_err(e2s)?);
        let (tiles, index) = smf::write_smt(doc, &baker, &mut w, &|f| progress(f * 0.55)).map_err(e2s)?;
        w.flush().map_err(e2s)?;
        drop(w);
        let minimap = match &doc.assets.preview {
            Some(p) => image::imageops::resize(p.as_ref(), 1024, 1024, image::imageops::FilterType::Triangle),
            None => baker.picture(1024, 1024, true),
        };
        progress(0.6);
        let (small, scaled): (Vec<&Feature>, Vec<&Feature>) = doc.meta.features.iter().filter(|f| !crate::scale::is(&f.name)).partition(|f| (f.scale - 1.0).abs() < 0.02);
        let mut items: Vec<(String, Vec2, f32)> = small.iter().map(|f| (f.name.clone(), f.p, f.rot)).collect();
        items.extend(doc.meta.geos.iter().map(|p| ("geovent".to_string(), *p, 0.0)));
        let (smf_bytes, range) = smf::write_smf(doc, &format!("{base}.smt"), tiles, &index, &minimap, &items);
        let mut names = vec![];
        replace(path, |f| {
            let mut p = Packer::new(f)?;
            let sky = match &doc.meta.env.skybox {
                Some(s) => {
                    let data = match doc.assets.pack.files.iter().find(|f| f.0 == *s) {
                        Some(f) => f.1.to_vec(),
                        None => std::fs::read(s).map_err(|e| format!("{s}: {e}"))?,
                    };
                    let ext = Path::new(s).extension().and_then(|e| e.to_str()).unwrap_or("dds").to_lowercase();
                    let n = format!("{base}_sky.{ext}");
                    p.bytes(&format!("maps/{n}"), &data)?;
                    Some(n)
                }
                None => None,
            };
            let info = mapinfo(doc, &base, range, sky.as_deref(), o);
            p.bytes("mapinfo.lua", info.file(&format!("{}, made with Cartograph", full_name(&doc.meta).replace(['\n', '\r'], " "))).as_bytes())?;
            p.bytes(&format!("maps/{base}.smf"), &smf_bytes)?;
            progress(0.64);
            let size = std::fs::metadata(&tmp).map_err(e2s)?.len();
            p.add(&format!("maps/{base}.smt"), File::open(&tmp).map_err(e2s)?, 4, size)?;
            progress(0.8);
            let (sx, sz) = (doc.meta.sx, doc.meta.sz);
            // power-of-two sides with the map's proportions, never above 1 texel per elmo
            let fit = |side: usize| {
                let f = |s: usize| ((side * s / sx.max(sz)).next_power_of_two()).min((s * 512).next_power_of_two()).max(64);
                (f(sx), f(sz))
            };
            let own = doc.meta.origin.is_none();
            if o.normal && own {
                let (w, h) = fit(o.detail);
                p.bytes(&format!("maps/{base}_normal.dds"), &smf::dds(baker.normal_map(w, h), w, h))?;
            }
            progress(0.9);
            if o.specular && own {
                let (w, h) = fit(o.detail / 2);
                p.bytes(&format!("maps/{base}_spec.dds"), &smf::dds(baker.specular_map(w, h, None), w, h))?;
            }
            if !own && gloss_changed(doc) {
                let was = lua::parse(&doc.meta.origin.as_ref().unwrap().info);
                let was = was.get("resources").get("speculartex").str().and_then(|n| ground(doc, n));
                let old = was.and_then(crate::models::texture).map(|i| i.to_rgba8());
                let (w, h) = fit(o.detail / 2);
                p.bytes(&format!("maps/{base}_gloss.dds"), &smf::dds(baker.specular_map(w, h, old.as_ref()), w, h))?;
            }
            if own {
                let (w, h) = fit(2048);
                p.bytes(&format!("maps/{base}_splat.dds"), &smf::dds(baker.splat_map(w, h), w, h))?;
            }
            if o.dnts && own {
                for i in 0..4 {
                    p.bytes(&format!("maps/{base}_detail{}.dds", i + 1), &smf::dds(detail_normal(i, 1024), 1024, 1024))?;
                }
            }
            if grass_changed(doc) {
                p.bytes("mapconfig/grass_dist.tga", &grass_tga(doc))?;
            }
            let used_sky = doc.meta.env.skybox.as_deref();
            for (n, d) in doc.assets.pack.files.iter().filter(|f| Some(f.0.as_str()) != used_sky && !f.0.contains("..")) {
                let n = match n.strip_prefix(GROUND) {
                    Some(_) if own => continue,
                    Some(n) => n,
                    None => n,
                };
                if !p.1.iter().any(|o| o.eq_ignore_ascii_case(n)) {
                    p.bytes(n, d)?;
                }
            }
            let mut used: Vec<&str> = doc.meta.features.iter().map(|f| f.name.as_str()).collect();
            used.sort_unstable();
            used.dedup();
            for (n, d) in crate::flora::files(&used) {
                p.bytes(&n, &d)?;
            }
            if !doc.meta.geos.is_empty() && !doc.assets.pack.files.iter().any(|f| f.0 == "features/geovent.lua") {
                p.bytes("features/geovent.lua", GEOVENT.as_bytes())?;
            }
            if !scaled.is_empty() {
                // the .smf has no room for a scale; the game reads marked sets from here
                let objs = list(scaled.iter().map(|f| tab![name: f.name.as_str(), x: f.p.x, z: f.p.y, rot: smf::heading(f.rot), scale: f.scale]));
                let set = tab![exporter: "terraform-brush", format_version: 2.0, unitlist: Val::Table(vec![]), buildinglist: Val::Table(vec![]), objectlist: objs];
                p.bytes("mapconfig/featureplacer/set.lua", set.file("Scaled features").as_bytes())?;
            }
            if !doc.meta.boxes.is_empty() {
                p.bytes("mapconfig/map_startboxes.lua", crate::boxes::write(doc).file("Start boxes on a 0-200 grid, by number of teams").as_bytes())?;
            }
            let e = &doc.meta.env;
            if e.lava {
                let l = tab![level: e.lava_level, damage: e.lava_damage, tideAmplitude: e.lava_tide, tidePeriod: 200.0];
                p.bytes("mapconfig/lava.lua", l.file("Lava").as_bytes())?;
            }
            names = std::mem::take(&mut p.1);
            p.0.finish().map_err(e2s)?;
            progress(1.0);
            Ok(())
        })?;
        Ok(names)
    })();
    let _ = std::fs::remove_file(&tmp);
    made
}

/// A picture of the opened map's ground, by the name that its mapinfo.lua gives.
fn ground<'a>(doc: &'a Doc, name: &str) -> Option<&'a [u8]> {
    let n = name.replace('\\', "/").to_lowercase();
    let n = n.rsplit('/').next()?;
    doc.assets.pack.files.iter().find(|f| f.0.starts_with(GROUND) && f.0.to_lowercase().ends_with(&format!("/{n}"))).map(|f| f.1.as_slice())
}

/// Grass density from a plain 8-bit TGA of any size, read like the game does: first row north.
fn read_grass(b: &[u8], doc: &mut Doc) {
    let half = |i: usize| b.get(i..i + 2).map_or(0, |v| u16::from_le_bytes([v[0], v[1]]) as usize);
    let (w, h, at) = (half(12), half(14), 18 + b.first().copied().unwrap_or(0) as usize);
    let Some(px) = b.get(at..at + w * h).filter(|_| b[1] == 0 && b[2] == 3 && b[16] == 8 && w * h > 0) else { return };
    let (gw, gh) = (doc.mx() / 4, doc.mz() / 4);
    for (i, o) in doc.grass.iter_mut().enumerate() {
        *o = px[(i / gw * h / gh) * w + i % gw * w / gw];
    }
}

/// 8-bit uncompressed TGA; the game reads its first row as the north edge.
fn grass_tga(doc: &Doc) -> Vec<u8> {
    let (w, h) = ((doc.mx() / 4) as u16, (doc.mz() / 4) as u16);
    let mut o = vec![0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    o.extend(w.to_le_bytes());
    o.extend(h.to_le_bytes());
    o.extend([8, 0]);
    o.extend(&doc.grass);
    o
}

// ---------------------------------------------------------------- import

/// Opens .barmap, .sd7 or a bare .smf with its .smt files next to it.
pub fn open(path: &Path) -> Res<Doc> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mut d = match ext.as_str() {
        "barmap" => return load_project(path),
        "smf" => {
            let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
            let b = std::fs::read(path).map_err(e2s)?;
            smf::read(&b, |n| std::fs::read(dir.join(Path::new(n).file_name()?)).ok(), (None, None), 1.0)?
        }
        "sd7" | "7z" => import_sd7(path)?,
        _ => return Err(format!(".{ext} files cannot be opened here")),
    };
    if d.meta.name == "Imported map" {
        d.meta.name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported map").to_string();
    }
    Ok(d)
}

/// Files of a map that make up its features.
fn carried(l: &str) -> bool {
    ["features/", "objects3d/", "unittextures/"].iter().any(|d| l.starts_with(d)) || (l.starts_with("maps/") && l.contains("sky") && l.ends_with(".dds"))
}

/// Pictures that a mapinfo.lua can refer to.
fn picture(l: &str) -> bool {
    ["maps/", "bitmaps/", "mapconfig/"].iter().any(|d| l.starts_with(d)) && [".dds", ".png", ".tga", ".bmp", ".jpg", ".jpeg"].iter().any(|e| l.ends_with(e))
}

/// Reads only the feature files of a map archive.
pub fn feature_files(path: &Path) -> Res<Vec<(String, Vec<u8>)>> {
    let mut r = ArchiveReader::open(path, Password::empty()).map_err(e2s)?;
    let mut got = vec![];
    r.for_each_entries(|f, rd| {
        let n = f.name().replace('\\', "/");
        let l = n.to_lowercase();
        if carried(&l) && !l.starts_with("maps/") && !f.is_directory() {
            let mut b = vec![];
            rd.read_to_end(&mut b)?;
            got.push((n, b));
        } else {
            std::io::copy(rd, &mut std::io::sink())?;
        }
        Ok(true)
    })
    .map_err(e2s)?;
    if got.is_empty() {
        return Err("this map carries no models of its own".into());
    }
    Ok(got)
}

fn import_sd7(path: &Path) -> Res<Doc> {
    let mut r = ArchiveReader::open(path, Password::empty()).map_err(e2s)?;
    let names: Vec<String> = r.archive().files.iter().map(|f| f.name().replace('\\', "/")).collect();
    let want = |n: &str| {
        let l = n.to_lowercase();
        l == "mapinfo.lua" || l.ends_with(".smf") || l.ends_with(".smt") || l == "mapconfig/map_metal_layout.lua" || l == "mapconfig/featureplacer/set.lua" || l == "mapconfig/lava.lua" || l == "mapconfig/map_startboxes.lua" || picture(&l) || carried(&l)
    };
    if !names.iter().any(|n| n.to_lowercase().ends_with(".smf")) {
        return Err("there is no .smf map inside this archive".into());
    }
    // one pass: some maps are packed as a single solid block
    let mut got: Vec<(String, Vec<u8>)> = vec![];
    r.for_each_entries(|f, rd| {
        let n = f.name().replace('\\', "/");
        if want(&n) && !f.is_directory() {
            let mut b = vec![];
            rd.read_to_end(&mut b)?;
            got.push((n, b));
        } else {
            std::io::copy(rd, &mut std::io::sink())?;
        }
        Ok(true)
    })
    .map_err(e2s)?;
    let find = |f: &dyn Fn(&str) -> bool| got.iter().find(|g| f(&g.0.to_lowercase())).map(|g| g.1.as_slice());
    let table = |n: &str| find(&|x| x == n).map(|b| lua::parse(&String::from_utf8_lossy(b))).unwrap_or(Val::Nil);
    let info = table("mapinfo.lua");
    let wanted = info.get("mapfile").str().unwrap_or("").to_lowercase();
    let smf_bytes = find(&|n| n == wanted).or_else(|| find(&|n| n.ends_with(".smf"))).unwrap();
    let num = |t: &Val, k: &str| t.get(k).num();
    let s = info.get("smf");
    let max_metal = num(&info, "maxmetal").unwrap_or(0.02);
    let mut d = smf::read(
        smf_bytes,
        |n| {
            let n = n.replace('\\', "/").to_lowercase();
            let n = n.rsplit('/').next().unwrap_or("").to_string();
            find(&|x| x.ends_with(&format!("/{n}"))).or_else(|| find(&|x| x.ends_with(".smt"))).map(|b| b.to_vec())
        },
        (num(s, "minheight"), num(s, "maxheight")),
        max_metal,
    )?;
    let size = d.size();
    let painted = d.assets.diffuse.is_some();
    let m = &mut d.meta;
    let text = |k: &str| info.get(k).str().map(|s| s.to_string());
    m.version = text("version").unwrap_or_default();
    if let Some(n) = text("name") {
        // the version is added to the name on export
        m.name = n.strip_suffix(m.version.as_str()).unwrap_or(&n).trim_end_matches([' ', 'v', 'V', '_', '-']).to_string();
        if m.name.is_empty() {
            m.name = n;
        }
    }
    m.author = text("author").unwrap_or_default();
    m.description = text("description").unwrap_or_default();
    let set = |o: &mut f32, v: Option<f32>| {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            *o = v;
        }
    };
    let col = |o: &mut [f32; 3], v: &Val| {
        if let Some(v) = v.vec3() {
            *o = v;
        }
    };
    let (a, l, w) = (info.get("atmosphere"), info.get("lighting"), info.get("water"));
    let e = &mut m.env;
    set(&mut e.gravity, num(&info, "gravity"));
    set(&mut e.tidal, num(&info, "tidalstrength"));
    set(&mut m.extractor_radius, num(&info, "extractorradius"));
    set(&mut e.wind_min, num(a, "minwind"));
    set(&mut e.wind_max, num(a, "maxwind"));
    set(&mut e.fog_start, num(a, "fogstart"));
    set(&mut e.fog_end, num(a, "fogend"));
    col(&mut e.fog_color, a.get("fogcolor"));
    col(&mut e.sky_color, a.get("skycolor"));
    col(&mut e.sun_color, a.get("suncolor"));
    // what lights the ground counts more than the colour of the sun's disc
    if let Some(c) = l.get("grounddiffusecolor").vec3() {
        e.sun_color = c.map(|v| v / 0.85);
    }
    col(&mut e.ambient, l.get("groundambientcolor"));
    set(&mut e.shadow, num(l, "groundshadowdensity"));
    col(&mut e.water_color, w.get("surfacecolor"));
    set(&mut e.water_damage, num(w, "damage"));
    if let Some([x, y, z]) = l.get("sundir").vec3() {
        e.sun_azimuth = x.atan2(-z).to_degrees().rem_euclid(360.0).round();
        e.sun_height = y.atan2((x * x + z * z).sqrt()).to_degrees().clamp(5.0, 90.0).round();
    }
    e.water = *info.get("voidwater") != Val::Bool(true);
    let lava = table("mapconfig/lava.lua");
    if let Some(v) = lava.get("level").num() {
        (e.lava, e.lava_level) = (true, v);
        set(&mut e.lava_damage, num(&lava, "damage"));
        set(&mut e.lava_tide, num(&lava, "tideamplitude"));
    }
    if let Val::Table(t) = info.get("teams") {
        for (i, (_, v)) in t.iter().enumerate() {
            let p = v.get("startpos");
            if let (Some(x), Some(z)) = (num(p, "x"), num(p, "z")) {
                let ally = num(v, "allyteam").map_or(i % 2, |a| (a.max(0.0) as usize).min(15));
                m.starts.push(Start { p: Vec2::new(x, z), ally });
            }
        }
    }
    if let Val::Table(t) = info.get("terraintypes") {
        for (k, v) in t {
            let Ok(i) = k.parse::<usize>() else { continue };
            if i > 31 {
                continue;
            }
            while m.types.len() <= i {
                let n = m.types.len() as u8;
                m.types.push(TerrainType { name: format!("Type {n}"), color: [n.wrapping_mul(83), n.wrapping_mul(47).wrapping_add(90), n.wrapping_mul(151)], tank: 1.0, bot: 1.0, hover: 1.0, ship: 1.0, hardness: 1.0, tracks: true });
            }
            let t = &mut m.types[i];
            let s = v.get("movespeeds");
            t.name = v.get("name").str().unwrap_or(&t.name).to_string();
            (t.tank, t.bot, t.hover, t.ship) = (num(s, "tank").unwrap_or(1.0), num(s, "kbot").unwrap_or(1.0), num(s, "hover").unwrap_or(1.0), num(s, "ship").unwrap_or(1.0));
            t.hardness = num(v, "hardness").unwrap_or(1.0);
        }
    }
    let splats = info.get("splats");
    for (i, l) in m.look.layers.iter_mut().enumerate() {
        set(&mut l.scale, num(splats.get("texscales"), &(i + 1).to_string()));
        set(&mut l.detail, num(splats.get("texmults"), &(i + 1).to_string()));
    }
    if m.spots.is_empty()
        && let Val::Table(t) = table("mapconfig/map_metal_layout.lua").get("spots") {
            m.spots = t.iter().filter_map(|(_, v)| Some(Spot { p: Vec2::new(num(v, "x")?, num(v, "z")?), value: num(v, "metal").unwrap_or(2.0), drawn: painted })).collect();
        }
    if let Val::Table(t) = table("mapconfig/featureplacer/set.lua").get("objectlist") {
        for (_, v) in t {
            let (Some(n), Some(x), Some(z)) = (v.get("name").str(), num(v, "x"), num(v, "z")) else { continue };
            let p = Vec2::new(x, z);
            if n.to_lowercase().contains("geo") {
                m.geos.push(p);
            } else {
                m.features.push(Feature { name: n.into(), p, rot: num(v, "rot").unwrap_or(0.0) / 65536.0 * std::f32::consts::TAU, scale: num(v, "scale").unwrap_or(1.0).clamp(0.1, 10.0) });
            }
        }
    }
    let sky = info.get("atmosphere").get("skybox").str().map(|s| s.to_lowercase());
    if let Some(n) = sky.and_then(|s| got.iter().find(|g| g.0.to_lowercase().ends_with(&format!("/{s}"))).map(|g| g.0.clone())) {
        m.env.skybox = Some(n);
    }
    let used: Vec<String> = m.features.iter().map(|f| f.name.clone()).collect();
    let title = info.get("name").str().map_or_else(|| m.name.clone(), |n| if n.contains(m.version.as_str()) { n.into() } else { format!("{n} {}", m.version) });
    m.boxes = crate::boxes::read(&table("mapconfig/map_startboxes.lua"), size);
    if m.boxes.is_empty() {
        m.boxes = crate::boxes::known(&title, size);
    }
    // positions without a team go to the box they stand in
    if let Val::Table(t) = info.get("teams")
        && t.iter().all(|t| t.1.get("allyteam").num().is_none()) {
            for s in &mut m.starts {
                if let Some(b) = m.boxes.iter().find(|b| b.teams == 0 && b.contains(s.p)) {
                    s.ally = b.ally;
                }
            }
        }
    // trees of this editor are made anew for every map
    got.retain(|g| !(carried(&g.0.to_lowercase()) && g.0.rsplit('/').next().is_some_and(|n| n.to_lowercase().starts_with(crate::flora::MARK))));
    got.retain(|g| !(g.0.eq_ignore_ascii_case("features/geovent.lua") && g.1.starts_with(OLD_GEOVENT)));
    let keep = |n: &str| {
        let l = n.to_lowercase();
        m.env.skybox.as_deref() == Some(n) || (carried(&l) && !l.starts_with("maps/"))
    };
    // the ground's own pictures, so that a copy looks like the map it came from
    let mut named = vec![];
    info.strings(&mut named);
    let named: Vec<String> = named.iter().filter_map(|n| n.replace('\\', "/").to_lowercase().rsplit('/').next().map(str::to_string)).filter(|n| n.contains('.')).collect();
    let mut pack = Pack::default();
    if painted && matches!(info, Val::Table(_)) {
        let sky = m.env.skybox.clone();
        for (n, b) in got.iter().filter(|g| picture(&g.0.to_lowercase()) && Some(&g.0) != sky.as_ref()) {
            if named.iter().any(|m| n.to_lowercase().ends_with(&format!("/{m}"))) {
                pack.files.push((format!("{GROUND}{n}"), Arc::new(b.clone())));
            }
        }
    }
    let grass = info.get("custom").get("grassconfig").get("grassdisttga").str().map(|s| s.replace('\\', "/").to_lowercase());
    let grass = grass.and_then(|s| got.iter().find(|g| g.0.to_lowercase() == s)).map(|g| g.1.clone());
    crate::models::merge(&mut pack, got.iter().filter(|g| keep(&g.0)).cloned().collect(), &used);
    d.assets.pack = Arc::new(pack);
    let ok = |p: &Vec2| p.is_finite() && p.cmpge(Vec2::ZERO).all() && p.cmple(size).all();
    d.meta.starts.retain(|s| ok(&s.p));
    d.meta.features.retain(|s| ok(&s.p));
    d.meta.geos.retain(ok);
    d.meta.spots.retain(|s| ok(&s.p));
    if let Some(g) = grass {
        read_grass(&g, &mut d);
    }
    if painted && matches!(info, Val::Table(_)) {
        let text = got.iter().find(|g| g.0.eq_ignore_ascii_case("mapinfo.lua")).map(|g| String::from_utf8_lossy(&g.1).into_owned()).unwrap_or_default();
        let meta = Meta { spots: vec![], geos: vec![], features: vec![], boxes: vec![], ..d.meta.clone() };
        d.meta.origin = Some(Box::new(Origin { info: text, meta, grass: fingerprint(&d.grass) }));
    }
    Ok(d)
}

// ---------------------------------------------------------------- single layers

/// Image to 0..1 greys, keeping 16 bits when the file has them.
pub fn greys(i: &DynamicImage) -> (usize, usize, Vec<f32>) {
    let g = i.to_luma16();
    (g.width() as usize, g.height() as usize, g.pixels().map(|p| p[0] as f32 / 65535.0).collect())
}

pub fn import_heights(doc: &mut Doc, i: &DynamicImage, lo: f32, hi: f32) {
    let (w, h, v) = greys(i);
    if w < 2 || h < 2 {
        return;
    }
    let (mx, mz) = (doc.mx(), doc.mz());
    for z in 0..=mz {
        for x in 0..=mx {
            let t = sample(&v, w, h, x as f32 / mx as f32 * (w - 1) as f32, z as f32 / mz as f32 * (h - 1) as f32);
            doc.h[z * (mx + 1) + x] = lo + t * (hi - lo);
        }
    }
}

/// Metal as the guide asks for: the red channel, or grey.
pub fn import_metal(doc: &mut Doc, i: &DynamicImage, value: f32) {
    let (w, h) = ((doc.mx() / 2) as u32, (doc.mz() / 2) as u32);
    let r = image::imageops::resize(&i.to_rgb8(), w, h, image::imageops::FilterType::Nearest);
    let m: Vec<u8> = r.pixels().map(|p| p[0]).collect();
    doc.meta.spots = smf::find_spots(&m, w as usize, 1.0).into_iter().map(|s| Spot { value, ..s }).collect();
}

pub fn import_bytes(i: &DynamicImage, w: usize, h: usize) -> Vec<u8> {
    image::imageops::resize(&i.to_luma8(), w as u32, h as u32, image::imageops::FilterType::Nearest).into_raw()
}

/// Writes every layer as the images that the guide and other tools use.
pub fn export_layers(doc: &Doc, dir: &Path) -> Res<Vec<String>> {
    let base = base_name(&doc.meta);
    let (mx, mz) = (doc.mx(), doc.mz());
    let (lo, hi) = doc.height_range();
    let k = 65535.0 / (hi - lo).max(1e-3);
    let hm: ImageBuffer<Luma<u16>, Vec<u16>> = ImageBuffer::from_raw(mx as u32 + 1, mz as u32 + 1, doc.h.iter().map(|h| ((h - lo) * k).round() as u16).collect()).unwrap();
    let grey = |v: &[u8], w: usize| DynamicImage::ImageLuma8(GrayImage::from_raw(w as u32, (v.len() / w) as u32, v.to_vec()).unwrap());
    let metal = smf::metal_map(doc).0;
    let red = RgbImage::from_raw(mx as u32 / 2, mz as u32 / 2, metal.iter().flat_map(|m| [*m, 0, 0]).collect()).unwrap();
    let baker = Baker::new(doc);
    let side = 8192.min(doc.meta.sx.max(doc.meta.sz) * 512);
    let (w, h) = (side * doc.meta.sx / doc.meta.sx.max(doc.meta.sz), side * doc.meta.sz / doc.meta.sx.max(doc.meta.sz));
    let splat = image::RgbaImage::from_raw(mx as u32, mz as u32, baker.splat_map(mx, mz)).unwrap();
    let all = [
        ("height.png", DynamicImage::ImageLuma16(hm)),
        ("metal.png", DynamicImage::ImageRgb8(red)),
        ("types.png", grey(&doc.types, mx / 2)),
        ("grass.png", grey(&doc.grass, mx / 4)),
        ("splat.png", DynamicImage::ImageRgba8(splat)),
        ("texture.png", DynamicImage::ImageRgb8(baker.picture(w, h, false))),
        ("minimap.png", DynamicImage::ImageRgb8(baker.picture(1024, 1024, true))),
    ];
    let mut out = vec![];
    for (n, i) in all {
        let f = format!("{base}_{n}");
        std::fs::write(dir.join(&f), png(&i)?).map_err(e2s)?;
        out.push(f);
    }
    std::fs::write(dir.join(format!("{base}_heights.txt")), format!("min height {lo}\nmax height {hi}\n")).map_err(e2s)?;
    Ok(out)
}
