#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bake;
mod boxes;
mod check;
mod dialogs;
mod doc;
mod files;
mod flora;
mod i18n;
mod lua;
mod models;
mod noise;
mod panels;
mod reclaim;
mod render;
mod scale;
mod smf;
mod sym;
mod terrain;
#[cfg(test)]
mod tests;
mod undo;
mod widgets;

use eframe::egui;
use std::path::{Path, PathBuf};

const USAGE: &str = "Cartograph, a map editor for Beyond All Reason

  bar-map-editor [FILES]                    open the editor with a map, models or images
  bar-map-editor export IN OUT.sd7          build a map without the window
  bar-map-editor check IN                   print the BAR checklist
  bar-map-editor generate OUT [OPTIONS]     make a new map (.sd7 or .barmap)
      --style valleys|islands|canyons|plateau|craters|flat
      --size 12x12   --seed 7   --players 4   --name NAME";

fn generate(args: &[String]) -> Result<(), String> {
    let out = PathBuf::from(args.first().ok_or(USAGE)?);
    let mut g = terrain::GenParams::default();
    let (mut size, mut name) = ((12, 12), "New map".to_string());
    for a in args[1..].chunks(2) {
        let [k, v] = a else { return Err(USAGE.into()) };
        let num = || v.parse::<u32>().map_err(|_| format!("{k} needs a number"));
        match k.as_str() {
            "--style" => g.style = terrain::STYLES.iter().position(|s| s == v).ok_or(format!("unknown style {v}"))?,
            "--size" => size = v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).ok_or("--size looks like 12x12")?,
            "--seed" => g.seed = num()?,
            "--players" => g.players = num()? as usize,
            "--name" => name = v.clone(),
            _ => return Err(format!("unknown option {k}")),
        }
    }
    let mut d = doc::Doc::new(&name, size.0, size.1);
    terrain::generate(&mut d, &g);
    write(&d, &out)
}

fn write(d: &doc::Doc, out: &Path) -> Result<(), String> {
    if out.extension().is_some_and(|e| e == "barmap") {
        files::save_project(d, out)?;
    } else {
        files::export_sd7(d, out, &Default::default(), &|_| ())?;
    }
    println!("{}", out.display());
    Ok(())
}

fn command(args: &[String]) -> Result<bool, String> {
    match args.first().map(String::as_str) {
        Some("export") if args.len() == 3 => write(&files::open(args[1].as_ref())?, args[2].as_ref())?,
        Some("check") if args.len() == 2 => {
            let d = files::open(args[1].as_ref())?;
            for c in check::checklist(&d, &check::stats(&d)) {
                println!("{:<5} {:<40} {}", format!("{:?}", c.level).to_uppercase(), c.key, c.value);
            }
        }
        Some("generate") => generate(&args[1..])?,
        Some("--version" | "-V") => println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
        Some("--help" | "-h" | "export" | "check") => println!("{USAGE}"),
        _ => return Ok(false),
    }
    Ok(true)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match command(&args) {
        Ok(true) => return,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
        Ok(false) => {}
    }
    let files: Vec<PathBuf> = args.iter().map(PathBuf::from).collect();
    // some drivers refuse smoothed edges: the program then starts itself again without them
    let plain = std::env::var_os("BAR_MAP_EDITOR_PLAIN").is_some();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).ok();
    let mut view = egui::ViewportBuilder::default().with_title("Cartograph").with_app_id("bar-map-editor").with_inner_size([1440.0, 900.0]).with_min_inner_size([1060.0, 640.0]).with_drag_and_drop(true);
    if let Some(i) = icon {
        view = view.with_icon(i);
    }
    let opt = eframe::NativeOptions { viewport: view, renderer: eframe::Renderer::Glow, depth_buffer: 24, multisampling: if plain { 0 } else { 4 }, ..Default::default() };
    let r = eframe::run_native("bar-map-editor", opt, Box::new(move |cc| Ok(Box::new(app::App::new(cc, files)?))));
    if let Err(e) = r {
        eprintln!("{e}");
        if !plain {
            let again = std::env::current_exe().and_then(|p| std::process::Command::new(p).args(&args).env("BAR_MAP_EDITOR_PLAIN", "1").status());
            if let Ok(s) = again {
                std::process::exit(s.code().unwrap_or(1));
            }
        }
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Cartograph").set_description(format!("The editor could not start: {e}\n\nIt needs OpenGL 3.3 or newer.")).show();
        std::process::exit(1);
    }
}
