//! The bars and side panels around the map view.

use crate::app::*;
use crate::check;
use crate::doc::*;
use crate::i18n::t;
use crate::models;
use crate::render::{stand_in, Camera};
use crate::terrain::{self, feature_names, Form, GenParams};
use crate::widgets::*;
use eframe::egui::{self, *};
use glam::Vec2 as V2;
use rfd::FileDialog;

const PICTURES: [&str; 7] = ["png", "jpg", "jpeg", "bmp", "tif", "tiff", "tga"];

pub fn pick_picture() -> Option<std::path::PathBuf> {
    FileDialog::new().add_filter("Image", &PICTURES).pick_file()
}

impl App {
    pub fn frame(&mut self, ui: &mut Ui) {
        let bar = |m: Margin| Frame::new().fill(PANEL).inner_margin(m);
        Panel::top("top").exact_size(48.0).resizable(false).frame(bar(Margin::symmetric(12, 7))).show(ui, |ui| self.top_bar(ui));
        Panel::bottom("status").exact_size(30.0).resizable(false).frame(bar(Margin::symmetric(14, 4))).show(ui, |ui| self.status(ui));
        Panel::left("rail").exact_size(86.0).resizable(false).frame(bar(Margin::symmetric(6, 8))).show(ui, |ui| {
            ScrollArea::vertical().scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for m in MODES {
                    let on = self.mode == m;
                    let r = ui.scope(|ui| rail(ui, m.icon(), m.name(), on)).inner;
                    if r.clicked() {
                        self.set_mode(m);
                    }
                }
            });
        });
        Panel::left("tools").exact_size(300.0).resizable(false).frame(bar(Margin::same(0))).show(ui, |ui| {
            ScrollArea::vertical().id_salt(self.mode as usize).auto_shrink(false).show(ui, |ui| {
                Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
                    ui.set_width(268.0);
                    ui.label(RichText::new(self.mode.name()).font(title(22.0)));
                    self.panel(ui);
                });
            });
        });
        Panel::right("info").exact_size(260.0).resizable(false).frame(bar(Margin::same(16))).show(ui, |ui| {
            ScrollArea::vertical().id_salt("info").show(ui, |ui| self.info(ui));
        });
        CentralPanel::default().frame(Frame::new().fill(BG)).show(ui, |ui| {
            self.viewport(ui);
            self.overlay(ui);
        });
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("Cartograph").font(title(18.0)));
            ui.add_space(10.0);
            menu(ui, "file", t("File"), |ui| {
                if item(ui, "new", t("New map"), "Ctrl+N") {
                    self.guarded(After::New, &ctx);
                }
                if item(ui, "open", t("Open…"), "Ctrl+O") {
                    self.ask_open(&ctx);
                }
                let recent = self.set.recent.clone();
                if !recent.is_empty() {
                    ui.menu_button(t("Open recent"), |ui| {
                        for p in recent {
                            if ui.button(p.file_name().and_then(|n| n.to_str()).unwrap_or("?")).on_hover_text(p.display().to_string()).clicked() {
                                self.guarded(After::Open(p), &ctx);
                                ui.close();
                            }
                        }
                    });
                }
                if item(ui, "save", t("Save"), "Ctrl+S") {
                    self.save(false);
                }
                if item(ui, "save", t("Save as…"), "Ctrl+Shift+S") {
                    self.save(true);
                }
                ui.separator();
                if item(ui, "import", t("Import heightmap…"), "")
                    && let Some(p) = pick_picture() {
                        self.load_heights(&p);
                    }
                if item(ui, "import", t("Import map texture…"), "")
                    && let Some(p) = pick_picture() {
                        self.load_diffuse(&p);
                    }
                for (i, l) in [t("Import metal map…"), t("Import type map…"), t("Import grass map…")].into_iter().enumerate() {
                    if item(ui, "import", l, "")
                        && let Some(p) = pick_picture() {
                            self.import_raster(i, &p);
                        }
                }
                ui.separator();
                if item(ui, "export", t("Export for BAR…"), "Ctrl+E") {
                    self.dialog = Dialog::Export;
                }
                if item(ui, "export", t("Export layers as images…"), "")
                    && let Some(d) = FileDialog::new().pick_folder() {
                        let doc = self.doc.clone();
                        self.start_job(t("Exporting"), &ctx, move |_| crate::files::export_layers(&doc, &d).map(|_| format!("{} {}", t("Saved"), d.display())));
                    }
                ui.separator();
                if item(ui, "cancel", t("Quit"), "") {
                    self.guarded(After::Quit, &ctx);
                }
            });
            menu(ui, "edit", t("Edit"), |ui| {
                if ui.add_enabled_ui(self.hist.can_undo(), |ui| item(ui, "undo", t("Undo"), "Ctrl+Z")).inner {
                    self.undo(true);
                }
                if ui.add_enabled_ui(self.hist.can_redo(), |ui| item(ui, "redo", t("Redo"), "Ctrl+Y")).inner {
                    self.undo(false);
                }
                ui.separator();
                if item(ui, "edit", t("Map settings…"), "") {
                    self.shown = None;
                    self.dialog = Dialog::Settings;
                }
                if item(ui, "area", t("Resize map…"), "") {
                    self.dialog = Dialog::Resize { sx: self.doc.meta.sx, sz: self.doc.meta.sz, stretch: true };
                }
                if ui.add_enabled_ui(self.doc.meta.sym != crate::sym::Sym::None, |ui| item(ui, "mirror", t("Copy one side to the others"), "")).inner {
                    self.mirror_all();
                }
            });
            menu(ui, "view", t("View"), |ui| {
                if item(ui, if self.top { "cube" } else { "map" }, if self.top { t("3D view") } else { t("Top view") }, "V") {
                    self.top = !self.top;
                }
                if item(ui, "back", t("Reset camera"), "Home") {
                    let (s, top) = (self.doc.size(), self.top);
                    *self.cam() = Camera::home(s, top);
                }
                check(ui, t("512 elmo grid"), &mut self.show.grid);
                ui.separator();
                ui.label(t("Interface size"));
                ui.horizontal(|ui| {
                    for z in [0.85, 1.0, 1.15, 1.3, 1.5] {
                        if ui.selectable_label(self.set.scale == z, format!("{:.0}%", z * 100.0)).clicked() {
                            self.set.scale = z;
                            ctx.set_zoom_factor(z);
                            self.save_settings();
                        }
                    }
                });
            });
            menu(ui, "help", t("Help"), |ui| {
                if item(ui, "help", t("Controls and shortcuts"), "F1") {
                    self.dialog = Dialog::Keys;
                }
                if item(ui, "globe", t("BAR mapping guide"), "") {
                    ctx.open_url(OpenUrl::new_tab("https://www.beyondallreason.info/guide/mapmaking-resources"));
                }
                if item(ui, "check", t("BAR map checklist"), "") {
                    ctx.open_url(OpenUrl::new_tab("https://www.beyondallreason.info/guide/map-checklist"));
                }
                if item(ui, "export", t("Publish your map in BAR"), "") {
                    self.dialog = Dialog::Publish(None);
                }
                ui.separator();
                if item(ui, "info", t("About Cartograph"), "") {
                    self.dialog = Dialog::About;
                }
            });
            ui.add_space(6.0);
            if ui.add_enabled_ui(self.hist.can_undo(), |ui| button(ui, "undo", "", Kind::Quiet).on_hover_text(t("Undo"))).inner.clicked() {
                self.undo(true);
            }
            if ui.add_enabled_ui(self.hist.can_redo(), |ui| button(ui, "redo", "", Kind::Quiet).on_hover_text(t("Redo"))).inner.clicked() {
                self.undo(false);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "export", t("Export .sd7"), Kind::Main).clicked() {
                    self.dialog = Dialog::Export;
                }
                if button(ui, "new", t("New map"), Kind::Plain).clicked() {
                    self.guarded(After::New, &ctx);
                }
                let now = self.langs.iter().position(|l| l.code == self.set.lang).unwrap_or(0);
                let names: Vec<(String, String)> = self.langs.iter().map(|l| (l.code.clone(), l.name.clone())).collect();
                ComboBox::from_id_salt("lang").width(64.0).selected_text(names[now].0.to_uppercase()).show_ui(ui, |ui| {
                    for (i, (_, n)) in names.iter().enumerate() {
                        if ui.selectable_label(i == now, n).clicked() {
                            crate::i18n::select(&self.langs[i]);
                            self.set.lang = names[i].0.clone();
                            self.save_settings();
                        }
                    }
                });
                ui.with_layout(Layout::centered_and_justified(Direction::LeftToRight), |ui| {
                    let m = &self.doc.meta;
                    let s = self.doc.size();
                    let name = format!("{}{}   {} × {}   {} × {} elmos", crate::files::full_name(m), if self.unsaved { " •" } else { "" }, m.sx, m.sz, s.x, s.y);
                    if ui.add(Label::new(RichText::new(name).color(SOFT)).sense(Sense::click()).truncate()).on_hover_text(t("Map settings…")).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.shown = None;
                        self.dialog = Dialog::Settings;
                    }
                });
            });
        });
    }

    fn import_raster(&mut self, k: usize, p: &std::path::Path) {
        let (mx, mz) = (self.doc.mx(), self.doc.mz());
        match crate::files::open_image(p) {
            Ok(i) => {
                match k {
                    0 => crate::files::import_metal(&mut self.doc, &i, self.spot_value),
                    1 => self.doc.types = crate::files::import_bytes(&i, mx / 2, mz / 2),
                    _ => self.doc.grass = crate::files::import_bytes(&i, mx / 4, mz / 4),
                }
                self.stale_aux = true;
                self.touch(k == 0);
            }
            Err(e) => self.say(e, true),
        }
    }

    pub fn mirror_all(&mut self) {
        let s = self.doc.meta.sym;
        self.doc.symmetrize_terrain(s);
        self.doc.symmetrize_items(s);
        self.sel = None;
        self.touch(true);
    }

    fn status(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            let mono = |ui: &mut Ui, s: String, c: Color32| drop(ui.label(RichText::new(s).monospace().color(c)));
            if let Some(p) = self.hover {
                let s = self.doc.slope(p);
                mono(ui, format!("x {:>5.0}  z {:>5.0}", p.x, p.y), SOFT);
                mono(ui, format!("{} {:.0}", t("height"), self.doc.height(p)), SOFT);
                mono(ui, format!("{} {s:.0}°", t("slope")), SOFT);
                let wet = self.doc.has_liquid() && self.doc.height(p) < self.doc.liquid_level() - 22.0;
                let (l, c) = if wet { (t("deep water"), Color32::from_rgb(110, 170, 215)) } else if s <= check::VEHICLE { (t("vehicles pass"), GOOD) } else if s <= check::BOT { (t("bots only"), WARN) } else { (t("all-terrain only"), BAD) };
                mono(ui, l.into(), c);
            } else {
                mono(ui, t("Right drag turns, middle drag moves, wheel zooms").into(), SOFT);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(j) = &self.job {
                    let v = j.progress.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0;
                    ui.add(ProgressBar::new(v).desired_width(170.0).desired_height(8.0).fill(ACCENT));
                    mono(ui, format!("{} {:.0}%", j.label, v * 100.0), TEXT);
                } else if let Some((s, bad, _)) = self.toast.as_ref().filter(|t| t.2.elapsed().as_secs() < 9) {
                    ui.add(Label::new(RichText::new(s).color(if *bad { BAD } else { GOOD })).truncate()).on_hover_text(s);
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs(2));
                } else if self.unsaved {
                    mono(ui, t("unsaved changes").into(), SOFT);
                } else if self.saved_at.is_some() {
                    mono(ui, t("saved").into(), SOFT);
                }
            });
        });
    }

    /// Controls that float over the map.
    fn overlay(&mut self, ui: &mut Ui) {
        let r = self.view;
        Area::new(Id::unique("view")).fixed_pos(r.left_top() + vec2(12.0, 12.0)).show(ui.ctx(), |ui| {
            Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(5.0).inner_margin(3.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (top, ic, l) in [(false, "cube", "3D"), (true, "map", "2D")] {
                        let k = if self.top == top { Kind::Plain } else { Kind::Quiet };
                        if button(ui, ic, l, k).clicked() {
                            self.top = top;
                        }
                    }
                });
            });
        });
        let legend: Vec<(Color32, String)> = if self.show.path || self.mode == Mode::Pathing {
            vec![(Color32::from_rgb(63, 167, 150), t("Vehicles pass, up to 27°").into()), (METAL, t("Bots only, up to 54°").into()), (Color32::from_rgb(184, 53, 44), t("All-terrain only").into()), (Color32::from_rgb(41, 87, 133), t("Too deep for vehicles").into()), (Color32::from_rgb(40, 44, 48), t("Striped: out of reach from the first base").into())]
        } else if self.mode == Mode::Types {
            self.doc.meta.types.iter().map(|k| (Color32::from_rgb(k.color[0], k.color[1], k.color[2]), k.name.clone())).collect()
        } else {
            vec![]
        };
        if !legend.is_empty() {
            Area::new(Id::unique("legend")).pivot(Align2::RIGHT_TOP).fixed_pos(r.right_top() + vec2(-12.0, 12.0)).interactable(false).show(ui.ctx(), |ui| {
                Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(5.0).inner_margin(Margin::symmetric(13, 10)).show(ui, |ui| {
                    for (c, l) in legend {
                        ui.horizontal(|ui| {
                            swatch(ui, c);
                            ui.label(RichText::new(l).size(13.5));
                        });
                    }
                });
            });
        }
    }

    fn info(&mut self, ui: &mut Ui) {
        ui.set_width(228.0);
        if let Some(m) = &self.mini {
            let s = m.resolution_vec2();
            let k = 228.0 / s.x.max(s.y);
            let (rect, r) = ui.allocate_exact_size(s * k, Sense::click_and_drag());
            ui.painter().image(m.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
            let size = self.doc.size();
            let at = |p: V2| rect.min + vec2(p.x / size.x * rect.width(), p.y / size.y * rect.height());
            let p = ui.painter_at(rect);
            let d = &self.doc.meta;
            if self.show.metal {
                d.spots.iter().for_each(|s| { p.circle(at(s.p), 2.6, METAL, Stroke::new(1.0, Color32::from_rgb(42, 33, 8))); });
                d.geos.iter().for_each(|g| { p.circle(at(*g), 3.2, VENT, Stroke::new(1.0, Color32::from_rgb(43, 14, 8))); });
            }
            if self.show.starts {
                for (i, s) in d.starts.iter().enumerate() {
                    p.circle_filled(at(s.p), 7.0, TEAMS[s.ally % 8]);
                    p.text(at(s.p), Align2::CENTER_CENTER, i + 1, bold(10.5), BG);
                }
            }
            let c = self.cams[self.top as usize];
            p.circle_stroke(at(c.target), 5.0, Stroke::new(1.5, Color32::WHITE));
            if let Some(q) = r.interact_pointer_pos() {
                let f = ((q - rect.min) / rect.size()).clamp(Vec2::ZERO, Vec2::splat(1.0));
                self.cam().target = glam::vec2(f.x, f.y) * size;
            }
            r.on_hover_cursor(CursorIcon::PointingHand);
        }
        ui.add_space(8.0);
        ui.label(RichText::new(t("Visible layers")).font(bold(14.5)));
        check(ui, t("Water and lava"), &mut self.show.water);
        check(ui, t("Metal and vents"), &mut self.show.metal);
        check(ui, t("Features"), &mut self.show.features);
        check(ui, t("Units for scale"), &mut self.show.scale);
        check(ui, t("Reclaim fields"), &mut self.show.reclaim);
        check(ui, t("Start positions"), &mut self.show.starts);
        check(ui, t("Who can pass"), &mut self.show.path);
        check(ui, t("Grass"), &mut self.show.grass);
        check(ui, t("Contour lines"), &mut self.show.contour);
        head(ui, t("Balance"));
        let s = self.stats.clone();
        if s.metal.len() > 1 {
            row(ui, t("Metal per team"), &check::joined(&s.metal.iter().map(|v| (v * 10.0).round() / 10.0).collect::<Vec<_>>()));
            row(ui, t("Vents per team"), &check::joined(&s.geos));
        } else {
            note(ui, t("Place start positions for two teams to compare them."));
        }
        row(ui, t("Vehicle area"), &format!("{:.0}%", s.vehicle * 100.0));
        row(ui, t("Height range"), &format!("{:.0} – {:.0}", self.range.0, self.range.1));
    }

    fn sym_group(&mut self, ui: &mut Ui) {
        head(ui, t("Symmetry"));
        let mut s = self.doc.meta.sym;
        if symmetry(ui, &mut s) {
            self.set_sym(s);
        }
    }

    fn brush_group(&mut self, ui: &mut Ui, strength: bool) {
        head(ui, t("Brush"));
        self.forms(ui);
        if strength {
            percent(ui, t("Strength"), &mut self.brush.strength);
            percent(ui, t("Falloff"), &mut self.brush.falloff);
        }
    }

    /// Shape and size of the brush.
    fn forms(&mut self, ui: &mut Ui) {
        let round = self.mode == Mode::Terrain && matches!(self.tool[0], 4 | 8);
        if !round && brush_forms(ui, &mut self.brush) {
            // an ellipse as wide as long would be the circle again
            self.brush.ratio = if self.brush.form == Form::Ellipse { 0.5 } else { 1.0 };
            self.reshape();
        }
        slider(ui, t("Radius"), &mut self.brush.radius, 16.0..=2000.0, "");
        if !round && self.brush.form != Form::Circle {
            percent(ui, t("Width"), &mut self.brush.ratio);
            self.brush.ratio = self.brush.ratio.max(0.1);
            slider(ui, t("Direction"), &mut self.brush.turn, 0.0..=359.0, "°");
            if self.brush.form.random() {
                note(ui, t("The outline changes after every use."));
            }
        }
    }

    fn panel(&mut self, ui: &mut Ui) {
        match self.mode {
            Mode::Terrain => self.p_terrain(ui),
            Mode::Generate => self.p_generate(ui),
            Mode::Texture => self.p_texture(ui),
            Mode::Metal => self.p_metal(ui),
            Mode::Features => self.p_features(ui),
            Mode::Starts => self.p_starts(ui),
            Mode::Types => self.p_types(ui),
            Mode::Grass => self.p_grass(ui),
            Mode::Env => self.p_env(ui),
            Mode::Pathing => self.p_path(ui),
        }
    }

    fn pick_tool(&mut self, ui: &mut Ui, list: &[(&str, &str)]) -> Option<usize> {
        let m = self.mode as usize;
        let now = self.tool[m];
        let hit = tiles(ui, list, |i| i == now);
        if let Some(i) = hit {
            self.tool[m] = i;
        }
        hit
    }

    fn p_terrain(&mut self, ui: &mut Ui) {
        self.pick_tool(ui, &[("raise", t("Raise")), ("lower", t("Lower")), ("smooth", t("Smooth")), ("flatten", t("Flatten")), ("ramp", t("Ramp")), ("noise", t("Noise")), ("terrace", t("Terrace")), ("erode", t("Erode")), ("stamp", t("Stamp"))]);
        let tool = self.tool[0];
        match tool {
            3 => {
                head(ui, t("Height to flatten to"));
                let mut fixed = self.flat_to.is_some();
                if check(ui, t("Exact height"), &mut fixed) {
                    self.flat_to = fixed.then_some(self.range.1.min(100.0).round());
                }
                if let Some(h) = &mut self.flat_to {
                    slider(ui, t("Height"), h, self.range.0.min(-200.0).round()..=self.range.1.max(600.0).round(), "");
                }
                note(ui, t("Without it, the brush uses the height where you press. Alt+click takes the height under the pointer."));
            }
            4 => {
                ui.add_space(4.0);
                note(ui, t("Press at one end, drag and release at the other. The ramp joins both heights. Up to 27° vehicles can climb it."));
            }
            6 => {
                head(ui, t("Terrace"));
                slider(ui, t("Step height"), &mut self.brush.step, 12.0..=200.0, "");
            }
            8 => {
                head(ui, t("Shape"));
                let names = [t("Hill"), t("Mesa"), t("Crater"), t("Ridge"), t("Pit"), t("Image")];
                if let Some(i) = choice(ui, &names[..3], self.stamp) {
                    self.stamp = i;
                }
                if let Some(i) = choice(ui, &names[3..], self.stamp.wrapping_sub(3)) {
                    self.stamp = i + 3;
                }
                if self.stamp == 5 && wide(ui, "import", t("Load grey image…")).clicked()
                    && let Some(p) = pick_picture() {
                        self.load_stamp(&p);
                    }
                slider(ui, t("Height"), &mut self.stamp_h, -600.0..=600.0, "");
                slider(ui, t("Turn"), &mut self.stamp_rot, 0.0..=359.0, "°");
            }
            _ => {}
        }
        self.brush_group(ui, tool != 8);
        self.sym_group(ui);
        head(ui, t("Whole map"));
        let mut run: Option<fn(&mut Doc, f32, f32)> = None;
        ui.horizontal(|ui| {
            if button(ui, "smooth", t("Smooth"), Kind::Plain).clicked() {
                run = Some(|d, _, _| {
                    let (w, h) = (d.mx() + 1, d.mz() + 1);
                    let old = d.h.clone();
                    for z in 0..h {
                        for x in 0..w {
                            let at = |a: usize, b: usize| old[b.min(h - 1) * w + a.min(w - 1)];
                            d.h[z * w + x] = (at(x, z) * 2.0 + at(x + 1, z) + at(x.saturating_sub(1), z) + at(x, z + 1) + at(x, z.saturating_sub(1))) / 6.0;
                        }
                    }
                });
            }
            if button(ui, "erode", t("Erode"), Kind::Plain).clicked() {
                run = Some(|d, _, _| {
                    let (w, h) = (d.mx() + 1, d.mz() + 1);
                    terrain::erode_rain(&mut d.h, w, h, w * h / 8, 5, None);
                    terrain::talus(&mut d.h, w, h, 60.0, 6);
                    let s = d.meta.sym;
                    d.symmetrize_terrain(s);
                });
            }
        });
        let id = ui.scope_id().with("range");
        let (mut lo, mut hi) = ui.data(|d| d.get_temp::<(f32, f32)>(id)).unwrap_or(self.range);
        ui.horizontal(|ui| {
            ui.label(t("Range"));
            let a = ui.add(DragValue::new(&mut lo).max_decimals(0));
            let b = ui.add(DragValue::new(&mut hi).max_decimals(0));
            if a.changed() || b.changed() {
                ui.data_mut(|d| d.insert_temp(id, (lo, hi)));
            } else if !a.has_focus() && !b.has_focus() && !a.dragged() && !b.dragged() && ui.button(t("Apply")).clicked() && hi > lo {
                run = Some(|d, lo, hi| {
                    let (a, b) = d.height_range();
                    let k = (hi - lo) / (b - a).max(1e-3);
                    d.h.iter_mut().for_each(|h| *h = lo + (*h - a) * k);
                });
            }
        });
        if let Some(f) = run {
            f(&mut self.doc, lo, hi);
            ui.data_mut(|d| d.remove::<(f32, f32)>(id));
            self.touch(true);
        }
    }

    fn p_generate(&mut self, ui: &mut Ui) {
        let list = [("valleys", t("Valleys")), ("islands", t("Islands")), ("canyons", t("Canyons")), ("plateau", t("Plateau")), ("craters", t("Craters")), ("flat", t("Flat"))];
        if let Some(i) = tiles(ui, &list, |i| i == self.gen_.style) {
            self.gen_.style = i;
        }
        let g = &mut self.gen_;
        head(ui, t("Landform"));
        slider(ui, t("Scale"), &mut g.scale, 0.3..=3.0, "×");
        slider(ui, t("Relief"), &mut g.relief, 40.0..=1200.0, "");
        percent(ui, t("Under water"), &mut g.water);
        percent(ui, t("Flat areas"), &mut g.flat);
        head(ui, t("Erosion"));
        let mut k = g.drops as f32 / 1000.0;
        if slider(ui, t("Rain drops"), &mut k, 0.0..=400.0, "k") {
            g.drops = (k * 1000.0) as u32;
        }
        slider(ui, t("Steepest slope"), &mut g.talus, 25.0..=89.0, "°");
        head(ui, t("Seed"));
        ui.horizontal(|ui| {
            ui.add(DragValue::new(&mut g.seed).speed(1.0));
            if button(ui, "dice", t("New seed"), Kind::Plain).clicked() {
                g.seed = (self.rng.f() * 1e6) as u32;
            }
        });
        check(ui, t("Also place bases, metal and features"), &mut g.populate);
        if g.populate {
            whole(ui, t("Players per team"), &mut g.players, 1..=16);
        }
        self.sym_group(ui);
        ui.add_space(8.0);
        let w = ui.available_width();
        if button_w(ui, "generate", t("Generate"), Kind::Main, w).clicked() {
            self.regenerate();
        }
        note(ui, t("This replaces the terrain. Undo brings the old one back."));
    }

    pub fn regenerate(&mut self) {
        let g: GenParams = self.gen_.clone();
        terrain::generate(&mut self.doc, &g);
        self.sel = None;
        self.touch(true);
    }

    fn p_texture(&mut self, ui: &mut Ui) {
        self.pick_tool(ui, &[("auto", t("Automatic")), ("texture", t("Paint")), ("erase", t("Erase")), ("shine", t("Shine"))]);
        if self.tool[2] == 3 {
            self.brush_group(ui, true);
            head(ui, t("Shine"));
            slider(ui, t("Shine"), &mut self.shine, 0.0..=2.0, "×");
            note(ui, t("How much the ground glints in the sun. 1 is the layer's own, 0 is dull and 2 looks wet or metallic. Turn the 3D view to see it."));
            if self.doc.gloss.iter().any(|g| *g != 128) && wide(ui, "erase", t("Clear the painted shine")).clicked() {
                self.doc.gloss.fill(128);
                self.stale_aux = true;
                self.touch(false);
            }
        } else if self.tool[2] == 0 {
            head(ui, t("By slope and height"));
            let l = &mut self.doc.meta.look;
            let mut ch = slider(ui, t("Gravel from"), &mut l.gravel_from, 5.0..=80.0, "°");
            ch |= slider(ui, t("Rock from"), &mut l.rock_from, 10.0..=85.0, "°");
            ch |= slider(ui, t("Shore height"), &mut l.shore, 0.0..=80.0, "");
            if wide(ui, "erase", t("Clear everything painted")).clicked() {
                self.doc.paint.fill([0; 4]);
                ch = true;
            }
            if ch {
                self.touch(true);
            }
        } else {
            self.brush_group(ui, true);
        }
        head(ui, t("Layers"));
        let names = [t("Ground"), t("Gravel"), t("Rock"), t("Shore")];
        for (i, n) in names.into_iter().enumerate() {
            let on = self.layer == i;
            ui.horizontal(|ui| {
                let l = &mut self.doc.meta.look.layers[i];
                let mut ch = ui.color_edit_button_srgb(&mut l.color).on_hover_text(t("Main color")).changed();
                ch |= ui.color_edit_button_srgb(&mut l.alt).on_hover_text(t("Second color")).changed();
                if ui.selectable_label(on, n).clicked() {
                    self.layer = i;
                    if self.tool[2] == 0 {
                        self.tool[2] = 1;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.doc.assets.layers[i].is_some() && ui.small_button("×").on_hover_text(t("Remove picture")).clicked() {
                        self.doc.assets.layers[i] = None;
                        self.stale_assets = true;
                        self.touch(true);
                    }
                    if ui.small_button(t("Picture…")).on_hover_text(t("A tiling picture instead of the built-in material")).clicked()
                        && let Some(p) = pick_picture() {
                            self.load_layer(i, &p);
                        }
                });
                if ch {
                    self.touch(false);
                }
            });
        }
        let i = self.layer;
        let has = self.doc.assets.layers[i].is_some();
        let l = &mut self.doc.meta.look.layers[i];
        let mut ch = false;
        if has {
            ch |= slider(ui, t("Picture size"), &mut l.tile, 32.0..=2048.0, "");
        }
        ch |= percent(ui, t("Relief in the game"), &mut l.detail);
        head(ui, t("Finish"));
        let l = &mut self.doc.meta.look;
        ch |= percent(ui, t("Color variation"), &mut l.variation);
        ch |= percent(ui, t("Topolines"), &mut l.topolines);
        if l.topolines > 0.0 {
            ch |= slider(ui, t("Topoline spacing"), &mut l.topo_step, 8.0..=120.0, "");
        }
        ch |= percent(ui, t("Baked shade"), &mut l.shade);
        ch |= percent(ui, t("Stains at metal and vents"), &mut l.marks);
        ch |= percent(ui, t("Exposed metal under spots"), &mut l.veins);
        if ch {
            self.touch(false);
            self.stale_mini = true;
        }
        head(ui, t("Finished texture"));
        if let Some(d) = &self.doc.assets.diffuse {
            row(ui, t("In use"), &format!("{} × {}", d.width(), d.height()));
            note(ui, t("Painted layers cover it. Ideal size: 512 pixels per map unit."));
            if wide(ui, "erase", t("Go back to the layers")).clicked() {
                self.doc.assets.diffuse = None;
                self.doc.assets.tiles = None;
                self.doc.meta.origin = None;
                let (l, d) = (&mut self.doc.meta.look, look_preset(0).0);
                (l.shade, l.topolines, l.marks, l.veins) = (d.shade, d.topolines, d.marks, d.veins);
                self.stale_assets = true;
                self.touch(true);
            }
        } else if wide(ui, "import", t("Import map texture…")).clicked()
            && let Some(p) = pick_picture() {
                self.load_diffuse(&p);
            }
        self.sym_group(ui);
    }

    fn p_metal(&mut self, ui: &mut Ui) {
        let before = self.tool[3];
        match self.pick_tool(ui, &[("spot", t("Metal spot")), ("geo", t("Geo vent")), ("move", t("Select")), ("erase", t("Erase")), ("mirror", t("Mirror")), ("distribute", t("Distribute"))]) {
            Some(4) => {
                self.tool[3] = before;
                let s = self.doc.meta.sym;
                let keep = (self.doc.meta.features.clone(), self.doc.meta.starts.clone(), self.doc.meta.boxes.clone());
                self.doc.symmetrize_items(s);
                (self.doc.meta.features, self.doc.meta.starts, self.doc.meta.boxes) = keep;
                self.touch(true);
            }
            Some(5) => {
                self.tool[3] = before;
                let seed = (self.rng.f() * 1e7) as u64;
                terrain::distribute_metal(&mut self.doc, self.per_side, self.spot_value, seed);
                self.sel = None;
                self.touch(true);
            }
            _ => {}
        }
        if let Some(Item::Spot(i)) = self.sel.filter(|s| matches!(s, Item::Spot(k) if *k < self.doc.meta.spots.len())) {
            head(ui, t("Selected spot"));
            let mut v = self.doc.meta.spots[i].value;
            if slider(ui, t("Metal per second"), &mut v, 0.1..=8.0, "") {
                for (j, _) in self.twins(Item::Spot(i)) {
                    if let Item::Spot(j) = j {
                        self.doc.meta.spots[j].value = v;
                    }
                }
                self.touch(false);
            }
            note(ui, t("Drag to move it. Delete removes it. The other sides follow."));
        }
        head(ui, t("New spots"));
        slider(ui, t("Metal per second"), &mut self.spot_value, 0.1..=8.0, "");
        if !self.doc.meta.spots.is_empty() && wide(ui, "check", t("Use this value for every spot")).clicked() {
            let v = self.spot_value;
            self.doc.meta.spots.iter_mut().for_each(|s| s.value = v);
            self.touch(false);
        }
        whole(ui, t("Spots per side, for Distribute"), &mut self.per_side, 3..=120);
        head(ui, t("On the map"));
        let m = &mut self.doc.meta;
        count(ui, METAL, t("Metal spots"), m.spots.len());
        count(ui, VENT, t("Geo vents"), m.geos.len());
        row(ui, t("Metal per second, total"), &format!("{:.1}", m.spots.iter().map(|s| s.value).sum::<f32>()));
        if slider(ui, t("Extractor radius"), &mut m.extractor_radius, 40.0..=200.0, "") {
            self.touch(false);
        }
        self.sym_group(ui);
    }

    /// Small picture of a feature type, drawn once.
    fn thumb(&mut self, ctx: &egui::Context, name: &str) -> TextureHandle {
        let packed = self.doc.assets.pack.names.iter().any(|n| n == name);
        let key = if packed { format!("pack:{name}") } else { name.to_string() };
        if let Some(t) = self.thumbs.get(&key) {
            return t.clone();
        }
        let m = if packed { models::from_pack(&self.doc.assets.pack, name) } else { crate::flora::model(name).or_else(|| crate::scale::model(name)) }.unwrap_or_else(|| stand_in(name));
        let t = ctx.load_texture(&key, thumbnail(&m, 96), TextureOptions::LINEAR);
        self.thumbs.insert(key, t.clone());
        t
    }

    fn p_features(&mut self, ui: &mut Ui) {
        self.pick_tool(ui, &[("place", t("Place")), ("scatter", t("Scatter")), ("move", t("Select")), ("erase", t("Erase"))]);
        let tool = self.tool[4];
        head(ui, t("What to use"));
        if let Some(i) = choice(ui, &[t("Trees"), t("Rocks")], self.set_tab) {
            self.set_tab = i;
        }
        if let Some(i) = choice(ui, &[t("Crystals"), t("Custom")], self.set_tab.wrapping_sub(2)) {
            self.set_tab = i + 2;
        }
        if choice(ui, &[t("Units for scale")], self.set_tab.wrapping_sub(4)).is_some() {
            self.set_tab = 4;
        }
        let units = self.set_tab == 4;
        // one brush should not mix trees and stand-ins
        self.chosen.retain(|n| crate::scale::is(n) == units);
        let names = match self.set_tab { 4 => crate::scale::names(), 3 => self.doc.assets.pack.names.clone(), k => feature_names(k) };
        if units {
            if self.chosen.is_empty() {
                self.chosen.insert(names[0].clone());
            }
            if tool == 1 {
                self.tool[4] = 0;
            }
            note(ui, t("Put units and buildings on the map to see how big things are. They have the sizes of the game, are saved in the project and are not exported."));
        }
        if self.set_tab == 3 {
            if wide(ui, "import", t("Import model…")).on_hover_text(".glb .gltf .obj .s3o").clicked()
                && let Some(p) = FileDialog::new().add_filter("3D model", &["glb", "gltf", "obj", "s3o"]).pick_file() {
                    let c = ui.ctx().clone();
                    self.load_model(&p, &c);
                }
            if wide(ui, "open", t("From another map…")).clicked()
                && let Some(p) = FileDialog::new().add_filter("BAR map", &["sd7"]).pick_file() {
                    self.load_features(&p);
                }
            if names.is_empty() {
                note(ui, t("Bring your own trees and props, or the ones another map carries. They are packed into your map."));
            }
        }
        let w = (ui.available_width() - 15.0 - 8.0) / 4.0;
        ScrollArea::vertical().id_salt(("pal", self.set_tab)).max_height(264.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for line in names.chunks(4) {
                ui.horizontal(|ui| {
                    for n in line {
                        let (rect, r) = ui.allocate_exact_size(vec2(w, 60.0), Sense::click());
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        let on = self.chosen.contains(n);
                        let tex = self.thumb(ui.ctx(), n);
                        let p = ui.painter();
                        p.rect(rect.shrink(0.5), 4.0, if on { PICKED } else if r.hovered() { Color32::from_rgb(50, 57, 63) } else { RAISED }, Stroke::new(if on { 1.5 } else { 1.0 }, if on { ACCENT } else { LINE }), StrokeKind::Inside);
                        let k = size_hint(n);
                        let b = Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 4.0 - 26.0 * k), Vec2::splat(52.0 * k));
                        p.image(tex.id(), b, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                        if on {
                            icon(p, rect.right_top() + vec2(-9.0, 9.0), 12.0, "check", ACCENT);
                        }
                        r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, n));
                        let r = match crate::scale::size(n) {
                            Some([x, y, z]) => r.on_hover_text(format!("{}\n{x} × {z} × {y} elmos", scale_title(n))),
                            None => r.on_hover_text(n),
                        };
                        let picked = r.on_hover_cursor(CursorIcon::PointingHand).clicked();
                        if picked && units {
                            self.chosen.clear();
                        }
                        if picked && !self.chosen.remove(n) {
                            self.chosen.insert(n.clone());
                        }
                    }
                });
            }
        });
        if !units { ui.horizontal(|ui| {
            note(ui, &format!("{}: {}", t("Selected"), self.chosen.len()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button(t("None")).clicked() {
                    self.chosen.clear();
                }
                if ui.small_button(t("All here")).clicked() {
                    self.chosen.extend(names.iter().cloned());
                }
            });
        }); }
        match tool {
            0 | 1 if units => {
                slider(ui, t("Direction"), &mut self.heading, 0.0..=359.0, "°");
            }
            0 | 1 => {
                if tool == 1 {
                    head(ui, t("Scatter"));
                    self.forms(ui);
                    percent(ui, t("Density"), &mut self.density);
                    slider(ui, t("Closest distance"), &mut self.spacing, 8.0..=400.0, "");
                    slider(ui, t("Maximum slope"), &mut self.max_slope, 2.0..=90.0, "°");
                }
                head(ui, t("Size and direction"));
                slider(ui, t("Size"), &mut self.size_mid, 0.3..=3.0, "×");
                percent(ui, t("Size variation"), &mut self.size_var);
                if self.size_var > 0.0 || (self.size_mid - 1.0).abs() > 0.02 {
                    note(ui, t("Resized features need a current version of BAR."));
                }
                check(ui, t("Turn at random"), &mut self.spin);
                if !self.spin {
                    slider(ui, t("Direction"), &mut self.heading, 0.0..=359.0, "°");
                }
            }
            3 => {
                head(ui, t("Erase"));
                self.forms(ui);
                check(ui, t("Only the selected types"), &mut self.only_chosen);
            }
            _ => {
                if let Some(Item::Feature(i)) = self.sel.filter(|s| matches!(s, Item::Feature(k) if *k < self.doc.meta.features.len())) {
                    head(ui, t("Selected feature"));
                    let f = self.doc.meta.features[i].clone();
                    row(ui, t("Type"), &f.name);
                    let [m, e] = crate::reclaim::worths(&self.doc.assets.pack, [f.name.clone()].into_iter())[&f.name];
                    row(ui, t("Metal to reclaim"), &format!("{m:.0}"));
                    row(ui, t("Energy to reclaim"), &format!("{e:.0}"));
                    let (mut a, mut s) = (f.rot.to_degrees().rem_euclid(360.0), f.scale);
                    let ch = slider(ui, t("Direction"), &mut a, 0.0..=359.0, "°") | slider(ui, t("Size"), &mut s, 0.3..=3.0, "×");
                    if ch {
                        for (j, x) in self.twins(Item::Feature(i)) {
                            if let Item::Feature(j) = j {
                                self.doc.meta.features[j].rot = x.heading(a.to_radians());
                                self.doc.meta.features[j].scale = if crate::scale::is(&f.name) { 1.0 } else { s };
                            }
                        }
                        self.stale_items = true;
                        self.touch(false);
                    }
                    note(ui, t("Drag to move it. Delete removes it. The other sides follow."));
                } else {
                    ui.add_space(4.0);
                    note(ui, t("Click a feature on the map to change it."));
                }
            }
        }
        head(ui, t("On the map"));
        let mut n = [0; 4];
        let mut by = std::collections::BTreeMap::<&str, usize>::new();
        for f in self.doc.meta.features.iter().filter(|f| !crate::scale::is(&f.name)) {
            n[terrain::feature_kind(&f.name)] += 1;
            *by.entry(&f.name).or_default() += 1;
        }
        for (k, (l, c)) in [(t("Trees"), Color32::from_rgb(79, 122, 69)), (t("Rocks"), Color32::from_rgb(138, 133, 128)), (t("Crystals"), Color32::from_rgb(140, 107, 196)), (t("Other"), SOFT)].into_iter().enumerate() {
            if n[k] > 0 || k < 2 {
                count(ui, c, l, n[k]);
            }
        }
        let [metal, energy] = self.reclaim.0;
        row(ui, t("Metal to reclaim"), &format!("{metal:.0}"));
        row(ui, t("Energy to reclaim"), &format!("{energy:.0}"));
        check(ui, t("Show reclaim fields"), &mut self.fields_on);
        note(ui, t("White fields hold metal, yellow ones energy, grouped as in the game."));
        if !self.doc.meta.features.is_empty() && wide(ui, "erase", t("Remove the selected types")).clicked() {
            let c = self.chosen.clone();
            self.doc.meta.features.retain(|f| !c.contains(&f.name));
            self.sel = None;
            self.stale_items = true;
            self.touch(false);
        }
        self.sym_group(ui);
    }

    fn p_starts(&mut self, ui: &mut Ui) {
        if self.pick_tool(ui, &[("starts", t("Position")), ("area", t("Start box")), ("move", t("Select")), ("erase", t("Erase")), ("polygon", t("Polygon box"))]).is_some() {
            self.corners.clear();
        }
        match self.tool[5] {
            2 => note(ui, t("Drag positions, or the corners of a start box.")),
            4 => note(ui, t("Click the corners one by one and close the shape on the first one, or press Enter. Backspace takes the last corner back.")),
            _ => {}
        }
        head(ui, t("Start boxes"));
        let name = |n: usize| if n == 0 { t("Default").to_string() } else { format!("{n} {}", t("teams")) };
        let have = |n: usize| self.doc.meta.boxes.iter().any(|b| b.teams == n);
        let mut set = self.box_set;
        ui.horizontal(|ui| {
            ui.label(t("Games with"));
            ComboBox::from_id_salt("box-set").selected_text(name(set)).show_ui(ui, |ui| {
                let more: std::collections::BTreeSet<usize> = self.doc.meta.boxes.iter().map(|b| b.teams).filter(|n| *n > 16).collect();
                for n in std::iter::once(0).chain(2..=16).chain(more) {
                    let l = if have(n) { format!("{}  •", name(n)) } else { name(n) };
                    ui.selectable_value(&mut set, n, l);
                }
            });
        });
        if set != self.box_set {
            self.box_set = set;
            self.corners.clear();
        }
        if set == 0 {
            note(ui, t("The default boxes serve every game that has no boxes of its own number of teams."));
        } else if !have(set) {
            note(ui, t("No boxes of their own yet: these games use the default ones."));
            if have(0) && wide(ui, "new", t("Start from the default boxes")).clicked() {
                let b: Vec<StartBox> = self.doc.meta.boxes.iter().filter(|b| b.teams == 0).map(|b| StartBox { teams: set, ..b.clone() }).collect();
                self.doc.meta.boxes.extend(b);
                self.touch(false);
            }
        }
        head(ui, t("Teams"));
        let n = check::allies(&self.doc).max(self.doc.meta.boxes.iter().map(|b| b.ally + 1).max().unwrap_or(0)).max(2).max(self.team + 1).max(self.box_set);
        for k in 0..n {
            let c = self.doc.meta.starts.iter().filter(|s| s.ally == k).count();
            let has = self.doc.meta.boxes.iter().any(|b| b.ally == k && b.teams == self.box_set);
            ui.horizontal(|ui| {
                swatch(ui, TEAMS[k % 8]);
                if ui.selectable_label(self.team == k, format!("{} {}", t("Team"), k + 1)).clicked() {
                    self.team = k;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(c.to_string()).monospace());
                    if has {
                        icon(ui.painter(), ui.cursor().right_center() - vec2(12.0, 0.0), 14.0, "area", SOFT);
                    }
                });
            });
        }
        if n < 16 && wide(ui, "new", t("Add team")).clicked() {
            self.team = n;
        }
        note(ui, t("New positions go to the highlighted team. With symmetry on, the other sides get the other teams."));
        head(ui, t("Place automatically"));
        whole(ui, t("Players per team"), &mut self.gen_.players, 1..=16);
        if wide(ui, "distribute", t("Place bases")).clicked() {
            let keep = self.doc.meta.clone();
            let mut g = self.gen_.clone();
            g.seed = (self.rng.f() * 1e6) as u32;
            terrain::populate(&mut self.doc, &g);
            let m = &mut self.doc.meta;
            (m.spots, m.geos, m.features) = (keep.spots, keep.geos, keep.features);
            if m.starts.is_empty() {
                (m.starts, m.boxes) = (keep.starts, keep.boxes);
                self.say(t("No level ground near the edges"), true);
            }
            self.touch(false);
        }
        self.sym_group(ui);
    }

    fn p_types(&mut self, ui: &mut Ui) {
        if self.pick_tool(ui, &[("types", t("Paint")), ("slope", t("By slope")), ("erase", t("Erase"))]) == Some(1) {
            self.tool[6] = 0;
            terrain::types_by_slope(&mut self.doc);
            self.stale_aux = true;
            self.touch(false);
        }
        self.brush_group(ui, false);
        head(ui, t("Terrain types"));
        note(ui, t("They change how fast units move. The picture of the map stays the same."));
        let mut ch = false;
        let mut gone = None;
        let n = self.doc.meta.types.len();
        for (i, k) in self.doc.meta.types.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ch |= ui.color_edit_button_srgb(&mut k.color).changed();
                if ui.radio(self.kind == i, "").clicked() {
                    self.kind = i;
                }
                ch |= ui.add(TextEdit::singleline(&mut k.name).desired_width(128.0)).changed();
                if i > 0 && i + 1 == n && ui.small_button("×").on_hover_text(t("Remove")).clicked() {
                    gone = Some(i);
                }
            });
            if self.kind == i {
                ch |= slider(ui, t("Vehicles"), &mut k.tank, 0.0..=2.0, "×");
                ch |= slider(ui, t("Bots"), &mut k.bot, 0.0..=2.0, "×");
                ch |= slider(ui, t("Hovercraft"), &mut k.hover, 0.0..=2.0, "×");
                ch |= slider(ui, t("Ships"), &mut k.ship, 0.0..=2.0, "×");
                ch |= slider(ui, t("Hardness"), &mut k.hardness, 0.1..=10.0, "×");
                ch |= check(ui, t("Units leave tracks"), &mut k.tracks);
            }
        }
        if let Some(i) = gone {
            self.doc.meta.types.remove(i);
            self.doc.types.iter_mut().filter(|t| **t as usize >= i).for_each(|t| *t = 0);
            self.kind = 0;
            self.stale_aux = true;
            ch = true;
        }
        if n < 8 && wide(ui, "new", t("Add type")).clicked() {
            self.doc.meta.types.push(TerrainType { name: format!("{} {}", t("Type"), n + 1), color: [90, (n * 53 % 200) as u8 + 40, 200 - (n * 31 % 150) as u8], tank: 1.0, bot: 1.0, hover: 1.0, ship: 1.0, hardness: 1.0, tracks: true });
            self.kind = n;
            ch = true;
        }
        if ch {
            self.touch(false);
        }
        self.sym_group(ui);
    }

    fn p_grass(&mut self, ui: &mut Ui) {
        if self.pick_tool(ui, &[("grass", t("Paint")), ("erase", t("Erase")), ("auto", t("Automatic"))]) == Some(2) {
            self.tool[7] = 0;
            terrain::auto_grass(&mut self.doc, self.grass);
            self.stale_aux = true;
            self.touch(false);
        }
        self.brush_group(ui, true);
        head(ui, t("Grass"));
        percent(ui, t("Density"), &mut self.grass);
        let g = self.doc.grass.iter().filter(|g| **g > 0).count() as f32 / self.doc.grass.len() as f32;
        row(ui, t("Covered"), &format!("{:.0}%", g * 100.0));
        if g > 0.0 && wide(ui, "erase", t("Clear all grass")).clicked() {
            self.doc.grass.fill(0);
            self.stale_aux = true;
            self.touch(false);
        }
        note(ui, t("Automatic grows grass where the ground layer shows, away from water and slopes."));
        self.sym_group(ui);
    }

    fn p_env(&mut self, ui: &mut Ui) {
        let list = [("earth", t("Earth")), ("sea", t("Sea")), ("lava", t("Lava")), ("desert", t("Desert")), ("ice", t("Ice")), ("alien", t("Alien"))];
        if let Some(i) = tiles(ui, &list, |_| false) {
            let (look, env) = look_preset(i);
            let sky = self.doc.meta.env.skybox.take();
            let m = &mut self.doc.meta;
            (m.look, m.env) = (look, Env { skybox: sky, ..env });
            self.touch(true);
        }
        note(ui, t("A preset changes light, liquid and layer colors."));
        let e = &mut self.doc.meta.env;
        let mut ch = false;
        let mut ground = false;
        head(ui, t("Sun"));
        ch |= slider(ui, t("Direction, 0° is north"), &mut e.sun_azimuth, 0.0..=359.0, "°");
        ch |= slider(ui, t("Height"), &mut e.sun_height, 5.0..=90.0, "°");
        ch |= percent(ui, t("Shadow"), &mut e.shadow);
        ch |= slider(ui, t("Unit brightness"), &mut e.unit_light, 0.3..=2.0, "×");
        ch |= color3(ui, t("Sunlight"), &mut e.sun_color);
        ch |= color3(ui, t("Ambient light"), &mut e.ambient);
        head(ui, t("Wind and tide"));
        ch |= slider(ui, t("Minimum wind"), &mut e.wind_min, 0.0..=30.0, "");
        ch |= slider(ui, t("Maximum wind"), &mut e.wind_max, 0.0..=30.0, "");
        e.wind_max = e.wind_max.max(e.wind_min);
        ch |= slider(ui, t("Tide"), &mut e.tidal, 0.0..=25.0, "");
        ch |= slider(ui, t("Gravity"), &mut e.gravity, 40.0..=250.0, "");
        head(ui, t("Liquid"));
        let now = if e.lava { 2 } else { e.water as usize };
        if let Some(i) = choice(ui, &[t("None"), t("Water"), t("Lava")], now) {
            (e.water, e.lava) = (i == 1, i == 2);
            ch = true;
            ground = true;
        }
        if e.water {
            ch |= color3(ui, t("Water color"), &mut e.water_color);
            ch |= percent(ui, t("Opacity"), &mut e.water_alpha);
            ch |= slider(ui, t("Damage per second"), &mut e.water_damage, 0.0..=500.0, "");
            let id = ui.scope_id().with("shift");
            let mut v = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
            slider(ui, t("Raise or lower the water by"), &mut v, -200.0..=200.0, "");
            ui.data_mut(|d| d.insert_temp(id, v));
            if v != 0.0 && wide(ui, "check", t("Apply")).clicked() {
                // the engine's water never moves, so the ground does
                self.doc.h.iter_mut().for_each(|h| *h -= v);
                ui.data_mut(|d| d.insert_temp(id, 0.0f32));
                ch = true;
                ground = true;
            }
        }
        let e = &mut self.doc.meta.env;
        if e.lava {
            let l = slider(ui, t("Level"), &mut e.lava_level, -200.0..=600.0, "");
            ground |= l;
            ch |= l;
            ch |= slider(ui, t("Damage per second"), &mut e.lava_damage, 0.0..=1000.0, "");
            ch |= slider(ui, t("Lava tide"), &mut e.lava_tide, 0.0..=100.0, "");
        }
        head(ui, t("Sky and fog"));
        ch |= color3(ui, t("Sky color"), &mut e.sky_color);
        ch |= color3(ui, t("Fog color"), &mut e.fog_color);
        ch |= percent(ui, t("Fog starts at"), &mut e.fog_start);
        ch |= percent(ui, t("Fog is full at"), &mut e.fog_end);
        e.fog_end = e.fog_end.max(e.fog_start);
        match e.skybox.clone() {
            Some(s) => {
                row(ui, t("Skybox"), std::path::Path::new(&s).file_name().and_then(|n| n.to_str()).unwrap_or("?"));
                if wide(ui, "erase", t("Remove skybox")).clicked() {
                    e.skybox = None;
                    ch = true;
                }
            }
            None => {
                if wide(ui, "import", t("Choose skybox (.dds cube map)…")).clicked()
                    && let Some(p) = FileDialog::new().add_filter("DDS", &["dds"]).pick_file() {
                        e.skybox = Some(p.display().to_string());
                        ch = true;
                    }
            }
        }
        if ch {
            self.stale_mini = true;
            self.touch(ground);
        }
    }

    fn p_path(&mut self, ui: &mut Ui) {
        let units = [("vehicle", t("Vehicles")), ("bot", t("Bots")), ("allterrain", t("All-terrain"))];
        if let Some(i) = tiles(ui, &units, |i| i == self.unit) {
            self.unit = i;
            self.stale_aux = true;
            self.find_route();
        }
        head(ui, t("Reach from the first base"));
        let s = self.stats.clone();
        for ((_, l), (c, v)) in units.iter().zip([(Color32::from_rgb(63, 167, 150), s.vehicle), (METAL, s.bot), (Color32::from_rgb(184, 53, 44), s.all)]) {
            ui.horizontal(|ui| {
                swatch(ui, c);
                ui.label(*l);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(format!("{:.0}%", v * 100.0)).monospace()));
            });
        }
        let cut = self.doc.meta.starts.iter().filter(|s| !self.reach.at(s.p)).count();
        if self.unit == 0 && cut > 0 {
            ui.colored_label(WARN, format!("{}: {cut}", t("Bases out of reach")));
            if wide(ui, "ramp", t("Open passages between bases")).clicked() {
                terrain::connect(&mut self.doc);
                self.touch(true);
            }
        }
        head(ui, t("Test a route"));
        match &self.path {
            None if self.route[0].is_some() => note(ui, t("Now click the destination.")),
            None => note(ui, t("Click two points on the map to see the way between them.")),
            Some(None) => drop(ui.colored_label(BAD, t("No way through for these units"))),
            Some(Some((_, l))) => {
                row(ui, t("Distance"), &format!("{l:.0} elmos"));
                let direct = self.route[0].zip(self.route[1]).map_or(1.0, |(a, b)| a.distance(b)).max(1.0);
                row(ui, t("Detour"), &format!("+{:.0}%", (l / direct - 1.0).max(0.0) * 100.0));
            }
        }
        if self.route[0].is_some() && wide(ui, "erase", t("Clear")).clicked() {
            self.route = [None; 2];
            self.path = None;
        }
    }
}

fn rail(ui: &mut Ui, ic: &str, label: &str, on: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(74.0, 56.0), Sense::click());
    let text = if on { PICKED_TEXT } else if r.hovered() { Color32::WHITE } else { Color32::from_rgb(200, 207, 211) };
    let fill = if on { PICKED } else if r.hovered() { RAISED } else { Color32::TRANSPARENT };
    let p = ui.painter();
    p.rect_filled(rect, 5.0, fill);
    icon(p, rect.center_top() + vec2(0.0, 20.0), 22.0, ic, text);
    p.text(rect.center_bottom() - vec2(0.0, 12.0), Align2::CENTER_CENTER, label, FontId::proportional(13.0), text);
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, label));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

fn swatch(ui: &mut Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
    ui.painter().rect_filled(r, 3.0, c);
}

fn count(ui: &mut Ui, c: Color32, l: &str, n: usize) {
    ui.horizontal(|ui| {
        swatch(ui, c);
        ui.label(l);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(n.to_string()).monospace()));
    });
}

/// How big a picture is next to the others of its set.
pub fn scale_title(name: &str) -> &'static str {
    match name.rsplit(':').next().unwrap_or("") {
        "commander" => t("Commander"),
        "tank" => t("T2 tank"),
        "titan" => t("T3 bot"),
        "mex" => t("Metal extractor"),
        "wind" => t("Wind turbine"),
        "fusion" => t("Fusion reactor"),
        "lab1" => t("T1 lab"),
        "lab2" => t("T2 lab"),
        _ => t("T3 lab"),
    }
}

fn size_hint(name: &str) -> f32 {
    let n: f32 = name.trim_start_matches(|c: char| !c.is_ascii_digit()).rsplit('_').next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    match terrain::feature_kind(name) {
        0 if name.starts_with("treetype") => 0.5 + n * 0.166,
        1 if name.starts_with("rocks30") => 0.45 + n / 30.0 * 0.55,
        2 if name.starts_with("pilha") => 0.5 + name.chars().last().and_then(|c| c.to_digit(10)).unwrap_or(1) as f32 * 0.166,
        _ => 1.0,
    }
}

fn menu(ui: &mut Ui, ic: &str, label: &str, add: impl FnOnce(&mut Ui)) {
    let r = button(ui, ic, label, Kind::Quiet);
    Popup::menu(&r).show(|ui| {
        ui.set_width(285.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        add(ui)
    });
}

fn item(ui: &mut Ui, ic: &str, label: &str, key: &str) -> bool {
    let key = if cfg!(target_os = "macos") { key.replace("Ctrl", "Cmd") } else { key.into() };
    let g = ui.painter().layout_no_wrap(label.into(), FontId::proportional(14.5), TEXT);
    let need = g.size().x + 48.0 + key.len() as f32 * 8.0;
    let (rect, r) = ui.allocate_exact_size(vec2(need.max(ui.available_width()), 29.0), Sense::click());
    let c = if ui.is_enabled() { TEXT } else { TEXT.gamma_multiply(0.4) };
    if r.hovered() && ui.is_enabled() {
        ui.painter().rect_filled(rect, 4.0, Color32::from_rgb(50, 57, 63));
    }
    icon(ui.painter(), rect.left_center() + vec2(15.0, 0.0), 16.0, ic, c);
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 31.0, rect.center().y - g.size().y / 2.0), g, c);
    ui.painter().text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, key, FontId::monospace(11.5), SOFT);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    if r.clicked() {
        ui.close();
    }
    r.clicked()
}
