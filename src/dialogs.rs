//! Dialogs: new map, settings, export, imports and questions.

use crate::app::*;
use crate::check::{self, Level};
use crate::doc::Doc;
use crate::files;
use crate::i18n::t;
use crate::panels::pick_picture;
use crate::terrain;
use crate::widgets::*;
use eframe::egui::*;
use rfd::FileDialog;
use std::sync::Arc;

fn size_field(ui: &mut Ui, label: &str, v: &mut usize) {
    ui.vertical(|ui| {
        ui.label(label);
        let mut n = *v as i32;
        ui.add_sized([150.0, 32.0], DragValue::new(&mut n).range(2..=32).speed(0.1));
        *v = (n as usize).div_ceil(2) * 2;
    });
}

/// Right-aligned buttons; returns (cancelled, accepted).
fn buttons(ui: &mut Ui, back: (&str, &str), go: Option<(&str, &str)>) -> (bool, bool) {
    ui.add_space(14.0);
    let mut out = (false, false);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if let Some((i, l)) = go {
            out.1 = button(ui, i, l, Kind::Main).clicked();
        }
        out.0 = button(ui, back.0, back.1, Kind::Plain).clicked();
    });
    out
}

const DISCORD: &str = "https://discord.gg/beyond-all-reason";

/// Opens the file manager where the file is.
fn show_file(f: &std::path::Path) {
    use std::process::Command;
    let dir = f.parent().unwrap_or(f);
    let _ = if cfg!(windows) {
        Command::new("explorer").arg(dir).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg("-R").arg(f).spawn()
    } else {
        Command::new("xdg-open").arg(dir).spawn()
    };
}

/// Who pays for the work: one block that opens their site.
fn sponsor(ui: &mut Ui, logo: &TextureHandle) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::click());
    let p = ui.painter();
    p.rect(rect, 6.0, if r.hovered() { RAISED } else { BG }, Stroke::new(1.0, if r.hovered() { ACCENT } else { LINE }), StrokeKind::Inside);
    p.text(rect.left_top() + vec2(18.0, 11.0), Align2::LEFT_TOP, t("Sponsored by"), FontId::proportional(12.5), SOFT);
    let s = logo.resolution_vec2();
    p.image(logo.id(), Rect::from_min_size(rect.left_top() + vec2(18.0, 32.0), vec2(s.x * 38.0 / s.y, 38.0)), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    p.text(pos2(rect.right() - 18.0, rect.top() + 42.0), Align2::RIGHT_CENTER, t("Custom software development"), bold(14.5), TEXT);
    p.text(pos2(rect.right() - 18.0, rect.top() + 61.0), Align2::RIGHT_CENTER, "brandelero.co", FontId::proportional(13.0), ACCENT);
    r.widget_info(|| WidgetInfo::labeled(Role::Link, true, "Brandelero"));
    if r.on_hover_text("https://brandelero.co").on_hover_cursor(CursorIcon::PointingHand).clicked() {
        ui.ctx().open_url(OpenUrl::new_tab("https://brandelero.co"));
    }
}

impl App {
    pub fn dialogs(&mut self, ctx: &Context) {
        // the dialog is taken out, so that its content may freely use the application
        let mut d = std::mem::replace(&mut self.dialog, Dialog::None);
        let keep = match &mut d {
            Dialog::None => return,
            Dialog::New { name, sx, sz } => self.d_new(ctx, name, sx, sz),
            Dialog::Export => self.d_export(ctx),
            Dialog::Settings => self.d_settings(ctx),
            Dialog::Resize { sx, sz, stretch } => self.d_resize(ctx, sx, sz, stretch),
            Dialog::Keys => self.d_keys(ctx),
            Dialog::About => self.d_about(ctx),
            Dialog::Publish(p) => self.d_publish(ctx, p.as_deref()),
            Dialog::Discard(a) => self.d_discard(ctx, a.clone()),
            Dialog::Recover => self.d_recover(ctx),
            Dialog::Heights { img, lo, hi } => self.d_heights(ctx, img.clone(), lo, hi),
            Dialog::Model(m) => self.d_model(ctx, m),
        };
        if keep && matches!(self.dialog, Dialog::None) {
            self.dialog = d;
        }
    }

    fn d_new(&mut self, ctx: &Context, name: &mut String, sx: &mut usize, sz: &mut usize) -> bool {
        let ((no, yes), close) = modal(ctx, "new", t("New map"), 560.0, |ui| {
            ui.label(t("Name"));
            ui.add(TextEdit::singleline(name).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                size_field(ui, t("Width"), sx);
                size_field(ui, t("Height"), sz);
                ui.vertical(|ui| {
                    ui.add_space(26.0);
                    note(ui, &format!("{} × {} elmos", *sx * 512, *sz * 512));
                });
            });
            ui.add_space(6.0);
            let list = [("valleys", t("Valleys")), ("islands", t("Islands")), ("canyons", t("Canyons")), ("plateau", t("Plateau")), ("craters", t("Craters")), ("flat", t("Flat"))];
            if let Some(i) = tiles(ui, &list, |i| i == self.gen_.style) {
                self.gen_.style = i;
            }
            ui.add_space(6.0);
            let mut s = self.doc.meta.sym;
            if symmetry(ui, &mut s) {
                self.doc.meta.sym = s;
            }
            check(ui, t("Also place bases, metal and features"), &mut self.gen_.populate);
            if self.gen_.populate {
                whole(ui, t("Players per team"), &mut self.gen_.players, 1..=16);
            }
            buttons(ui, ("cancel", t("Cancel")), (!name.trim().is_empty()).then_some(("generate", t("Generate map"))))
        });
        if yes {
            let mut d = Doc::new(name.trim(), *sx, *sz);
            d.meta.sym = self.doc.meta.sym;
            d.meta.author = self.set.author.clone();
            self.gen_.seed = (self.rng.f() * 1e6) as u32;
            terrain::generate(&mut d, &self.gen_);
            self.adopt(d, None);
            return false;
        }
        !(no || close)
    }

    fn d_export(&mut self, ctx: &Context) -> bool {
        let list = check::checklist(&self.doc, &self.stats);
        let maps = game_maps();
        let mut go = None;
        let (no, close) = modal(ctx, "export", t("Export for BAR"), 620.0, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for c in &list {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(22.0, 24.0), Sense::hover());
                    let (i, col) = match c.level {
                        Level::Ok => ("check", GOOD),
                        Level::Warn => ("warn", WARN),
                        Level::Bad => ("cancel", BAD),
                    };
                    icon(ui.painter(), r.center(), 17.0, i, col);
                    ui.label(t(c.key));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(&c.value).monospace().color(SOFT)));
                });
            }
            head(ui, t("Quality"));
            ui.horizontal(|ui| {
                check(ui, t("Normal map"), &mut self.opts.normal);
                check(ui, t("Specular map"), &mut self.opts.specular);
                check(ui, t("Detail textures"), &mut self.opts.dnts);
            });
            let sizes = [2048, 4096, 8192];
            if let Some(i) = choice(ui, &["2K", "4K", "8K"], sizes.iter().position(|s| *s == self.opts.detail).unwrap_or(1)) {
                self.opts.detail = sizes[i];
            }
            if list.iter().any(|c| c.level == Level::Bad) {
                ui.add_space(4.0);
                ui.colored_label(BAD, t("The map can be saved, but it will not play well until the red items are fixed."));
            }
            ui.add_space(14.0);
            let mut no = false;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let file = format!("{}.sd7", files::base_name(&self.doc.meta));
                if let Some(m) = &maps
                    && button(ui, "export", t("Install in BAR"), Kind::Main).on_hover_text(m.display().to_string()).clicked() {
                        go = Some(m.join(&file));
                    }
                if button(ui, "save", t("Save .sd7"), if maps.is_some() { Kind::Plain } else { Kind::Main }).clicked() {
                    let mut f = FileDialog::new().add_filter("BAR map", &["sd7"]).set_file_name(&file);
                    if let Some(m) = maps.as_ref().filter(|m| m.is_dir()) {
                        f = f.set_directory(m);
                    }
                    go = f.save_file().map(|p| p.with_extension("sd7"));
                }
                no = button(ui, "back", t("Back to the map"), Kind::Plain).clicked();
            });
            no
        });
        if let Some(p) = go {
            if self.job.is_some() {
                self.say(t("Another export is still running"), true);
            } else {
                let made = p.parent().map_or(Ok(()), std::fs::create_dir_all);
                match made {
                    Ok(()) => self.export(p, ctx),
                    Err(e) => self.say(e.to_string(), true),
                }
            }
            return false;
        }
        !(no || close)
    }

    fn d_settings(&mut self, ctx: &Context) -> bool {
        let mut ch = false;
        let size = self.doc.size();
        if self.shown.is_none() {
            let own = self.doc.assets.preview.clone();
            if let Some(i) = own.or_else(|| self.portrait(512).map(Arc::new)) {
                let c = ColorImage::from_rgb([i.width() as usize, i.height() as usize], i.as_raw());
                self.shown = Some((ctx.load_texture("preview", c, TextureOptions::LINEAR), i.width() as f32 / i.height() as f32));
            }
        }
        let (own, shown) = (self.doc.assets.preview.is_some(), self.shown.clone());
        // 0 pick a picture, 1 back to the automatic one, 2 save it
        let mut act = None;
        let ((done, _), close) = modal(ctx, "settings", t("Map settings"), 520.0, |ui| {
            ScrollArea::vertical().max_height(ctx.content_rect().height() - 190.0).show(ui, |ui| {
                let m = &mut self.doc.meta;
                let mut line = |ui: &mut Ui, l: &str, v: &mut String| {
                    ui.label(l);
                    ch |= ui.add(TextEdit::singleline(v).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8))).changed();
                    ui.add_space(4.0);
                };
                line(ui, t("Name"), &mut m.name);
                line(ui, t("Version"), &mut m.version);
                line(ui, t("Author"), &mut m.author);
                ui.label(t("Description"));
                ch |= ui.add(TextEdit::multiline(&mut m.description).desired_rows(3).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8))).changed();
                ui.add_space(4.0);
                note(ui, &format!("{} {}.sd7", t("File name:"), files::base_name(m)));
                note(ui, t("Raise the version for every release. Players who have the old file cannot join a changed map with the same name."));
                head(ui, t("Preview image"));
                ui.horizontal(|ui| {
                    if let Some((tex, r)) = &shown {
                        ui.add(Image::new((tex.id(), vec2(190.0 * r.min(1.0), 190.0 / r.max(1.0)))).corner_radius(4.0));
                    }
                    ui.vertical(|ui| {
                        note(ui, if own { t("Your own picture.") } else { t("Made from the map, as seen from above.") });
                        for (k, i, l) in [(0, "open", t("Picture…")), (1, "undo", t("Make it from the map")), (2, "save", t("Save as .png…"))] {
                            if (k != 1 || own) && wide(ui, i, l).clicked() {
                                act = Some(k);
                            }
                        }
                        if shown.as_ref().is_some_and(|s| (s.1 / (size.x / size.y) - 1.0).abs() > 0.03) {
                            ui.colored_label(WARN, t("BAR asks for a picture with the proportions of the map."));
                        }
                    });
                });
                note(ui, t("It becomes the minimap in the .sd7. The list of maps in the lobby shows the picture that is sent to BAR together with the map, so save it for that."));
            });
            buttons(ui, ("check", t("Done")), None)
        });
        match act {
            Some(0) => {
                if let Some(p) = pick_picture() {
                    self.load_preview(&p);
                }
            }
            Some(1) => {
                self.doc.assets.preview = None;
                self.shown = None;
                ch = true;
            }
            Some(2) => {
                let i = self.doc.assets.preview.as_deref().cloned().or_else(|| self.portrait(2048));
                let name = format!("{}.png", files::base_name(&self.doc.meta));
                if let (Some(i), Some(p)) = (i, FileDialog::new().add_filter("PNG", &["png"]).set_file_name(name).save_file()) {
                    match i.save(p.with_extension("png")) {
                        Ok(()) => self.say(format!("{} {}", t("Saved"), p.display()), false),
                        Err(e) => self.say(e.to_string(), true),
                    }
                }
            }
            _ => {}
        }
        if ch {
            self.set.author = self.doc.meta.author.clone();
            self.touch(false);
        }
        !(done || close)
    }

    fn d_resize(&mut self, ctx: &Context, sx: &mut usize, sz: &mut usize, stretch: &mut bool) -> bool {
        let ((no, yes), close) = modal(ctx, "resize", t("Resize map"), 460.0, |ui| {
            ui.horizontal(|ui| {
                size_field(ui, t("Width"), sx);
                size_field(ui, t("Height"), sz);
            });
            ui.add_space(6.0);
            if let Some(i) = choice(ui, &[t("Stretch"), t("Crop or extend")], !*stretch as usize) {
                *stretch = i == 0;
            }
            note(ui, if *stretch { t("Everything keeps its place relative to the edges. Slopes change.") } else { t("The center stays as it is. Items outside the new edges are removed.") });
            let same = (*sx, *sz) == (self.doc.meta.sx, self.doc.meta.sz);
            buttons(ui, ("cancel", t("Cancel")), (!same).then_some(("check", t("Resize"))))
        });
        if yes {
            self.doc = self.doc.resized(*sx, *sz, *stretch);
            self.refit();
            self.touch(true);
            return false;
        }
        !(no || close)
    }

    fn d_keys(&mut self, ctx: &Context) -> bool {
        let ((done, _), close) = modal(ctx, "keys", t("Controls and shortcuts"), 560.0, |ui| {
            let cmd = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
            let list: [(String, &str); 17] = [
                (t("Left button").into(), t("Use the tool")),
                (t("Right drag").into(), t("Turn the camera")),
                (t("Middle drag, or Space + drag").into(), t("Move the camera")),
                ("WASD".into(), t("Move the camera")),
                (t("Wheel").into(), t("Zoom to the pointer")),
                (format!("{cmd} + {}", t("Wheel")), t("Brush radius")),
                ("[  ]".into(), t("Brush radius")),
                (format!("Shift + {}", t("Wheel")), t("Brush strength")),
                ("1 – 0".into(), t("Modes, top to bottom")),
                ("V".into(), t("Switch between 3D and top view")),
                ("Home".into(), t("Reset camera")),
                ("Alt + click".into(), t("Flatten: take the height under the pointer")),
                ("Delete".into(), t("Remove the selected item")),
                (format!("{cmd} + Z / Y"), t("Undo and redo")),
                (format!("{cmd} + S"), t("Save")),
                (format!("{cmd} + E"), t("Export for BAR")),
                (t("Drop a file").into(), t("Opens maps, heightmaps, textures and models")),
            ];
            Grid::new("keys").num_columns(2).spacing([28.0, 7.0]).show(ui, |ui| {
                for (k, v) in list {
                    ui.label(RichText::new(k).font(bold(14.5)));
                    ui.label(v);
                    ui.end_row();
                }
            });
            buttons(ui, ("check", t("Done")), None)
        });
        !(done || close)
    }

    fn d_about(&mut self, ctx: &Context) -> bool {
        const REPO: &str = env!("CARGO_PKG_REPOSITORY");
        let logo = self.thumbs.entry("logo".into()).or_insert_with(|| {
            let i = image::load_from_memory(include_bytes!("../assets/icon.png")).map(|i| i.to_rgba8()).unwrap_or_default();
            ctx.load_texture("logo", ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()), TextureOptions::LINEAR)
        });
        let logo = logo.id();
        let sponsored = self.thumbs.entry("sponsor".into()).or_insert_with(|| {
            let i = image::load_from_memory(include_bytes!("../assets/sponsor.png")).map(|i| i.to_rgba8()).unwrap_or_default();
            ctx.load_texture("sponsor", ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()), TextureOptions::LINEAR)
        });
        let sponsored = &sponsored.clone();
        let ((done, _), close) = modal(ctx, "about", t("About Cartograph"), 480.0, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(84.0, 84.0), Sense::hover());
                ui.painter().image(logo, r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Cartograph").font(title(22.0)));
                    ui.label(t("A map editor for Beyond All Reason"));
                    ui.label(RichText::new(format!("{} {}", t("Version"), env!("CARGO_PKG_VERSION"))).color(SOFT));
                });
            });
            ui.add_space(10.0);
            let w = ui.available_width();
            if button_w(ui, "code", t("Open the repository on GitHub"), Kind::Main, w).on_hover_text(REPO).clicked() {
                ctx.open_url(OpenUrl::new_tab(REPO));
            }
            if wide(ui, "import", t("Check for a newer version")).clicked() {
                ctx.open_url(OpenUrl::new_tab(format!("{REPO}/releases/latest")));
            }
            if wide(ui, "warn", t("Report a problem")).clicked() {
                ctx.open_url(OpenUrl::new_tab(format!("{REPO}/issues/new")));
            }
            ui.add_space(8.0);
            sponsor(ui, sponsored);
            ui.add_space(6.0);
            note(ui, t("Free and open source, under the GPL. An independent project, not affiliated with the Beyond All Reason team."));
            buttons(ui, ("check", t("Done")), None)
        });
        !(done || close)
    }

    /// The way into the online rooms, which only offer maps that the BAR team has added.
    fn d_publish(&mut self, ctx: &Context, file: Option<&std::path::Path>) -> bool {
        let head = if file.is_some() { t("Your map is ready") } else { t("Publish your map in BAR") };
        let ((done, _), close) = modal(ctx, "publish", head, 580.0, |ui| {
            if let Some(f) = file {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "open", t("Show the file"), Kind::Plain).clicked() {
                            show_file(f);
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(f.display().to_string()).monospace().color(SOFT)).truncate()).on_hover_text(f.display().to_string()));
                    });
                });
                ui.add_space(8.0);
            }
            ui.add(Label::new(t("You can play it in Skirmish right away. Online rooms only offer maps that the BAR team has added to the game, so ask for a review on their Discord:")).wrap());
            ui.add_space(8.0);
            for (i, (name, about)) in [
                (t("Play it in Skirmish"), t("Put the .sd7 in the maps folder of BAR, play a full match, and go through the map checklist.")),
                (t("Open a thread in #mapping"), t("Join the BAR Discord, open the #mapping channel, create a thread for your map and attach the .sd7.")),
                (t("Ask for feedback"), t("Ping @mapper in the thread, so that experienced map makers look at it. Improve the map with what they say.")),
                (t("Ask for the formal review"), t("When the map is ready, say so in the thread and attach the final .sd7. Two reviewers must approve it.")),
            ]
            .into_iter()
            .enumerate()
            {
                ui.horizontal_top(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(34.0, 30.0), Sense::hover());
                    let c = pos2(r.left() + 13.0, r.top() + 14.0);
                    ui.painter().circle(c, 13.0, PICKED, Stroke::new(1.0, ACCENT));
                    ui.painter().text(c, Align2::CENTER_CENTER, i + 1, bold(14.0), TEXT);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(name).font(bold(14.5)));
                        note(ui, about);
                    });
                });
                ui.add_space(5.0);
            }
            ui.add_space(4.0);
            let w = ui.available_width();
            if button_w(ui, "globe", t("Open the BAR Discord"), Kind::Main, w).on_hover_text(DISCORD).clicked() {
                ctx.open_url(OpenUrl::new_tab(DISCORD));
            }
            if wide(ui, "check", t("BAR map checklist")).clicked() {
                ctx.open_url(OpenUrl::new_tab("https://www.beyondallreason.info/guide/map-checklist"));
            }
            if wide(ui, "info", t("How the review works")).clicked() {
                ctx.open_url(OpenUrl::new_tab("https://www.beyondallreason.info/guide/map-reviews-process"));
            }
            ui.add_space(6.0);
            check(ui, t("Show this after each export"), &mut self.set.guide);
            buttons(ui, ("check", t("Done")), None)
        });
        if done || close {
            self.save_settings();
        }
        !(done || close)
    }

    fn d_discard(&mut self, ctx: &Context, a: After) -> bool {
        let (r, close) = modal(ctx, "discard", t("Save your changes first?"), 460.0, |ui| {
            ui.label(format!("{} {}", files::full_name(&self.doc.meta), t("has changes that are not saved.")));
            ui.add_space(14.0);
            let mut r = 0;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "save", t("Save"), Kind::Main).clicked() {
                    r = 1;
                }
                if button(ui, "erase", t("Do not save"), Kind::Plain).clicked() {
                    r = 2;
                }
                if button(ui, "cancel", t("Cancel"), Kind::Plain).clicked() {
                    r = 3;
                }
            });
            r
        });
        match r {
            1 => {
                if self.save(false) {
                    self.after(a, ctx);
                    return false;
                }
                true
            }
            2 => {
                self.unsaved = false;
                self.after(a, ctx);
                false
            }
            3 => false,
            _ => !close,
        }
    }

    fn d_recover(&mut self, ctx: &Context) -> bool {
        let ((no, yes), _) = modal(ctx, "recover", t("Recover your last map?"), 460.0, |ui| {
            ui.label(t("The editor closed before the map was saved. An automatic copy is available."));
            buttons(ui, ("erase", t("Discard the copy")), Some(("open", t("Recover"))))
        });
        let Some(f) = self.auto_file() else { return false };
        if yes {
            match files::load_project(&f) {
                Ok(d) => {
                    self.adopt(d, None);
                    self.unsaved = true;
                }
                Err(e) => self.say(e, true),
            }
            return false;
        }
        if no {
            let _ = std::fs::remove_file(f);
            return false;
        }
        true
    }

    fn d_heights(&mut self, ctx: &Context, img: Arc<image::DynamicImage>, lo: &mut f32, hi: &mut f32) -> bool {
        let ((no, yes), close) = modal(ctx, "heights", t("Import heightmap"), 500.0, |ui| {
            let want = (self.doc.mx() + 1, self.doc.mz() + 1);
            row(ui, t("Image"), &format!("{} × {}", img.width(), img.height()));
            row(ui, t("Map needs"), &format!("{} × {}", want.0, want.1));
            let deep = matches!(*img, image::DynamicImage::ImageLuma16(_) | image::DynamicImage::ImageLumaA16(_) | image::DynamicImage::ImageRgb16(_) | image::DynamicImage::ImageRgba16(_) | image::DynamicImage::ImageRgb32F(_) | image::DynamicImage::ImageRgba32F(_));
            if (img.width() as usize, img.height() as usize) != want {
                note(ui, t("The image will be resampled to fit."));
            }
            if !deep {
                ui.colored_label(WARN, t("This image has 8 bits per pixel, which leaves visible steps. Use a 16-bit PNG if you can."));
            }
            slider(ui, t("Height of black"), lo, -1000.0..=1000.0, "");
            slider(ui, t("Height of white"), hi, -500.0..=3000.0, "");
            note(ui, t("Water is at height 0."));
            buttons(ui, ("cancel", t("Cancel")), (*hi > *lo).then_some(("import", t("Import"))))
        });
        if yes {
            files::import_heights(&mut self.doc, &img, *lo, *hi);
            self.touch(true);
            return false;
        }
        !(no || close)
    }

    fn d_model(&mut self, ctx: &Context, m: &mut ModelDialog) -> bool {
        let ((no, yes), close) = modal(ctx, "model", t("Import model"), 620.0, |ui| {
            ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(230.0, 250.0), Sense::hover());
                ui.painter().rect_filled(r, 5.0, BG);
                ui.painter().image(m.picture.id(), Rect::from_center_size(r.center(), vec2(216.0, 216.0)), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.set_width(350.0);
                    ui.label(t("Name"));
                    ui.add(TextEdit::singleline(&mut m.props.name).desired_width(f32::INFINITY));
                    slider(ui, t("Height in the game"), &mut m.props.height, 4.0..=400.0, "");
                    slider(ui, t("Energy when reclaimed"), &mut m.props.energy, 0.0..=2000.0, "");
                    slider(ui, t("Metal when reclaimed"), &mut m.props.metal, 0.0..=500.0, "");
                    check(ui, t("Blocks units"), &mut m.props.blocking);
                    check(ui, t("Sways in the wind, like a tree"), &mut m.props.sway);
                });
            });
            let n = m.model.mesh.i.len() / 3;
            row(ui, t("Triangles"), &n.to_string());
            if n > 4000 {
                ui.colored_label(WARN, t("This is a heavy model. Hundreds of copies will slow the game down."));
            }
            note(ui, t("The model travels inside your map, so make sure its license allows that."));
            buttons(ui, ("cancel", t("Cancel")), (!m.props.name.trim().is_empty()).then_some(("import", t("Import"))))
        });
        if yes {
            let pack = crate::models::add_to_pack(&self.doc.assets.pack, &m.model, &m.props);
            let name = crate::models::clean_name(&m.props.name);
            self.doc.assets.pack = Arc::new(pack);
            self.chosen = [name].into();
            self.set_mode(Mode::Features);
            (self.set_tab, self.tool[4]) = (3, 0);
            self.thumbs.retain(|k, _| !k.starts_with("pack:"));
            self.stale_assets = true;
            self.touch(false);
            return false;
        }
        !(no || close)
    }
}
