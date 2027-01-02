//! Round trips through the formats, and the rules maps must follow.

use crate::doc::*;
use crate::sym::Sym;
use crate::terrain::{self, GenParams};
use crate::{check, files, undo::History};
use glam::vec2;

fn map(style: usize, sym: Sym, sx: usize, sz: usize) -> Doc {
    let mut d = Doc::new("Test Map", sx, sz);
    d.meta.sym = sym;
    terrain::generate(&mut d, &GenParams { style, drops: 20_000, players: 2, ..Default::default() });
    d
}

fn tmp(n: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("bar-map-editor-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(n)
}

#[test]
fn archive_round_trip() {
    let mut d = map(0, Sym::Rot180, 4, 6);
    d.meta.features[0].scale = 1.5;
    d.meta.spots[0].value = 3.0;
    d.meta.author = "Ana \"A\"".into();
    let p = tmp("a.sd7");
    // a stand-in for scale stays behind
    let mut with = d.clone();
    with.meta.features.push(Feature { name: crate::scale::names()[0].clone(), p: vec2(900.0, 900.0), rot: 0.0, scale: 1.0 });
    let names = files::export_sd7(&with, &p, &files::ExportOpts { detail: 256, ..Default::default() }, &|_| ()).unwrap();
    assert!(names.contains(&"mapinfo.lua".to_string()) && names.contains(&"maps/test_map_1.0.smt".to_string()));
    let b = files::open(&p).unwrap();
    assert_eq!((b.meta.sx, b.meta.sz), (4, 6));
    assert_eq!((b.meta.name.as_str(), b.meta.version.as_str(), b.meta.author.as_str()), ("Test Map", "1.0", "Ana \"A\""));
    let worst = d.h.iter().zip(&b.h).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    assert!(worst < 0.02, "heights differ by {worst}");
    assert_eq!((&d.types, &d.grass), (&b.types, &b.grass));
    assert_eq!(d.meta.features.len(), b.meta.features.len());
    assert_eq!(d.meta.geos.len(), b.meta.geos.len());
    assert_eq!(d.meta.starts.len(), b.meta.starts.len());
    assert!(b.meta.features.iter().any(|f| f.scale == 1.5));
    for s in &d.meta.spots {
        assert!(b.meta.spots.iter().any(|t| t.p.distance(s.p) < 1.0 && (t.value - s.value).abs() < 0.05), "spot at {} lost", s.p);
    }
    let sun = (d.meta.env.sun_azimuth - b.meta.env.sun_azimuth).abs() + (d.meta.env.sun_height - b.meta.env.sun_height).abs();
    assert!(sun < 1.5, "the sun moved");
    assert!(b.assets.diffuse.is_some());
}

#[test]
fn project_round_trip() {
    let mut d = map(1, Sym::MirrorX, 4, 4);
    d.paint[10] = [9, 8, 7, 6];
    d.assets.layers[2] = Some(std::sync::Arc::new(image::RgbImage::from_pixel(4, 4, image::Rgb([1, 2, 3]))));
    let p = tmp("b.barmap");
    files::save_project(&d, &p).unwrap();
    let b = files::open(&p).unwrap();
    assert!(d.meta == b.meta && d.h == b.h && d.paint == b.paint && d.types == b.types && d.grass == b.grass);
    assert_eq!(b.assets.layers[2].as_ref().unwrap().get_pixel(1, 1).0, [1, 2, 3]);
}

#[test]
fn generated_maps_are_fair() {
    for style in 0..6 {
        for sym in [Sym::MirrorX, Sym::MirrorZ, Sym::Rot180, Sym::Quad] {
            let d = map(style, sym, 8, 8);
            let size = d.size();
            for i in 0..200 {
                let p = vec2((i * 37 % 4000) as f32, (i * 91 % 4000) as f32);
                for x in sym.group() {
                    let e = (d.height(p) - d.height(x.apply(p, size))).abs();
                    assert!(e < 0.6, "style {style} {sym:?}: {e} at {p}");
                }
            }
            let s = check::stats(&d);
            let (lo, hi) = s.metal.iter().fold((f32::MAX, 0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
            assert!(!s.metal.is_empty() && hi - lo < 0.01, "style {style} {sym:?}: metal {:?}", s.metal);
            let r = check::reach(&d, check::VEHICLE);
            assert!(d.meta.starts.iter().all(|s| r.at(s.p)), "style {style} {sym:?}: a base is cut off");
        }
    }
}

#[test]
fn undo_restores_everything() {
    let mut d = map(3, Sym::None, 4, 4);
    let mut h = History::new(&d);
    let before = d.clone();
    let b = terrain::Brush { strength: 1.0, falloff: 0.5, step: 20.0, ..terrain::Brush::new(300.0) };
    terrain::brush_height(&mut d, terrain::Op::Raise, &b, &[vec2(900.0, 900.0)], 0, 0.0, 0.1);
    d.meta.spots.pop();
    d.types[5] = 2;
    assert!(h.commit(&d));
    assert!(!h.commit(&d));
    let after = d.clone();
    assert!(h.undo(&mut d));
    assert!(d.h == before.h && d.meta == before.meta && d.types == before.types);
    assert!(h.redo(&mut d));
    assert!(d.h == after.h && d.meta == after.meta && d.types == after.types);
    d = d.resized(6, 4, false);
    h.commit(&d);
    h.undo(&mut d);
    assert!(d.h == after.h && d.meta.sx == 4);
}

#[test]
fn damaged_files_are_refused() {
    let d = map(5, Sym::None, 2, 2);
    let p = tmp("c.sd7");
    files::export_sd7(&d, &p, &files::ExportOpts { detail: 64, normal: false, specular: false, dnts: false }, &|_| ()).unwrap();
    let whole = std::fs::read(&p).unwrap();
    let q = tmp("d.sd7");
    for n in [0, 10, whole.len() / 2, whole.len() - 1] {
        std::fs::write(&q, &whole[..n]).unwrap();
        assert!(files::open(&q).is_err());
    }
    let mut smf = b"spring map file\0".to_vec();
    for v in [1i32, 0, 128, 128, 8, 8, 32, 0, 0, 80, 1 << 30, 7, -5, 80, 90, 1 << 20] {
        smf.extend(v.to_le_bytes());
    }
    smf.resize(200_000, 1);
    assert!(crate::smf::read(&smf, |_| None, (None, None), 1.0).is_err());
}

#[test]
fn routes_respect_slopes() {
    let mut d = Doc::new("Wall", 4, 4);
    let w = d.mx() + 1;
    for z in 0..w {
        for x in 120..136 {
            d.h[z * w + x] = 300.0;
        }
    }
    let (a, b) = (vec2(200.0, 1000.0), vec2(1800.0, 1000.0));
    assert!(check::route(&d, a, b, check::VEHICLE).is_none());
    let b2 = terrain::Brush { strength: 1.0, falloff: 0.4, step: 20.0, ..terrain::Brush::new(200.0) };
    terrain::ramp(&mut d, vec2(300.0, 1000.0), 60.0, vec2(1020.0, 1000.0), 300.0, &b2);
    terrain::ramp(&mut d, vec2(1030.0, 1000.0), 300.0, vec2(1750.0, 1000.0), 60.0, &b2);
    let (path, len) = check::route(&d, a, b, check::VEHICLE).unwrap();
    assert!(path.len() > 10 && len >= 1590.0);
}

/// Slow: `cargo test -- --ignored`.
#[test]
#[ignore]
fn many_seeds_connect() {
    let mut bad = vec![];
    for style in 0..6 {
        for seed in 0..25 {
            let sym = [Sym::Rot180, Sym::MirrorX, Sym::MirrorZ, Sym::Quad, Sym::Diagonal][seed as usize % 5];
            let mut d = Doc::new("x", 10 + seed as usize % 4, 12);
            d.meta.sym = sym;
            terrain::generate(&mut d, &GenParams { style, seed, ..Default::default() });
            let r = check::reach(&d, check::VEHICLE);
            let n = d.meta.starts.iter().filter(|s| r.at(s.p)).count();
            if n == 0 || n != d.meta.starts.len() || d.meta.spots.len() < 8 {
                bad.push(format!("{}/{seed} {sym:?}: {n} of {}, {} spots", terrain::STYLES[style], d.meta.starts.len(), d.meta.spots.len()));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The engine flips .dds files while loading, so the first stored row must be the south edge.
#[test]
fn map_textures_are_stored_bottom_first() {
    let mut d = Doc::new("Flip", 4, 4);
    let w = d.mx();
    (0..w * 20).for_each(|i| d.paint[i] = [0, 0, 255, 0]); // rock along the north edge
    let p = tmp("flip.sd7");
    files::export_sd7(&d, &p, &files::ExportOpts { detail: 256, ..Default::default() }, &|_| ()).unwrap();
    let mut r = sevenz_rust2::ArchiveReader::open(&p, sevenz_rust2::Password::empty()).unwrap();
    let i = image::load_from_memory(&r.read_file("maps/flip_1.0_splat.dds").unwrap()).unwrap().to_rgba8();
    let (x, h) = (i.width() / 2, i.height());
    assert!(i.get_pixel(x, h - 2)[2] > 200 && i.get_pixel(x, 1)[2] < 50);
}

/// Detail textures add brightness in the game; on average that must be none.
#[test]
fn detail_textures_keep_the_colors() {
    for k in 0..4 {
        let t = crate::bake::detail_normal(k, 256);
        let mean = t.as_chunks::<4>().0.iter().map(|p| p[3] as f32).sum::<f32>() / 65536.0;
        assert!((mean - 127.5).abs() < 2.5, "layer {k}: {mean}");
    }
}

#[test]
fn brush_shapes_follow_the_symmetry() {
    use crate::sym::Xf;
    use crate::terrain::{Brush, Form};
    for form in Form::ALL {
        let b = Brush { form, ratio: 0.5, turn: 30.0, seed: 9, ..Brush::new(300.0) };
        // the outline is where the brush ends, and nothing lies beyond its reach
        for d in b.outline(1.0) {
            assert!(b.weight(d * 1.01) == 0.0 && b.weight(d * 0.9) > 0.0, "{form:?}");
            assert!(d.length() <= b.reach() * 1.001, "{form:?}");
        }
        for side in [Xf::FlipX, Xf::FlipZ, Xf::Rot, Xf::Diag] {
            let d = vec2(90.0, 60.0);
            assert!((b.on(side).weight(side.turn(d)) - b.weight(d)).abs() < 1e-5, "{form:?}");
        }
    }
    let of = |seed| Brush { form: Form::Jagged, seed, ..Brush::new(300.0) }.outline(1.0);
    assert!(of(1) != of(2));
}

/// The blocks of every ground tile of an opened map, in map order.
fn ground(d: &Doc) -> Vec<Vec<u8>> {
    let t = d.assets.tiles.as_ref().unwrap();
    t.index.iter().map(|i| t.data[*i as usize * 680..][..680].to_vec()).collect()
}

#[test]
fn copies_keep_the_look_of_the_map() {
    let opts = files::ExportOpts { detail: 256, ..Default::default() };
    let p = tmp("copy.sd7");
    files::export_sd7(&map(0, Sym::Rot180, 4, 4), &p, &opts, &|_| ()).unwrap();
    let mut a = files::open(&p).unwrap();
    assert!(a.meta.spots.iter().all(|s| s.drawn));
    let pictures: Vec<_> = a.assets.pack.files.iter().filter(|f| f.0.starts_with("origin/")).cloned().collect();
    assert!(pictures.len() >= 4, "only {} pictures came along", pictures.len());
    // something that this editor does not know about
    let o = a.meta.origin.as_mut().unwrap();
    o.info = o.info.replacen('{', "{ custom = { own = 7 }, splats = { texScales = { 0.5, 0.25, 0.125, 0.0625 } },", 1);
    // a sky whose name does not say so
    let sky = tmp("desert.dds");
    std::fs::write(&sky, b"DDS a sky").unwrap();
    a.meta.env.skybox = Some(sky.display().to_string());
    a.meta.env.fog_start = 0.123;
    a.meta.name = "Another Name".into();

    files::export_sd7(&a, &p, &opts, &|_| ()).unwrap();
    let b = files::open(&p).unwrap();
    assert!(ground(&a) == ground(&b), "the texture changed");
    let info = crate::lua::parse(&b.meta.origin.as_ref().unwrap().info);
    assert_eq!(info.get("custom").get("own").num(), Some(7.0));
    assert_eq!(info.get("atmosphere").get("fogstart").num(), Some(0.123));
    assert_eq!(info.get("name").str(), Some("Another Name 1.0"));
    let sky = b.meta.env.skybox.clone().unwrap();
    assert!(b.assets.pack.files.iter().any(|f| f.0 == sky && **f.1 == *b"DDS a sky"));
    for (n, d) in &pictures {
        assert!(b.assets.pack.files.iter().any(|f| f.0 == *n && f.1 == *d), "{n} changed");
    }

    // painting touches only its own tiles, also after a trip through a project
    let p2 = tmp("copy.barmap");
    files::save_project(&b, &p2).unwrap();
    let mut c = files::open(&p2).unwrap();
    assert!(ground(&b) == ground(&c) && b.meta == c.meta);
    c.paint[0] = [255, 0, 0, 0];
    c.gloss[5] = 255;
    files::export_sd7(&c, &p, &opts, &|_| ()).unwrap();
    let e = files::open(&p).unwrap();
    let n = ground(&b).iter().zip(ground(&e)).filter(|(a, b)| *a != b).count();
    assert!((1..=4).contains(&n), "{n} tiles changed");
    assert!(e.assets.pack.files.iter().any(|f| f.0.contains("_gloss.dds")));
}
