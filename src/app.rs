//! Application state, the map view and what the tools do in it.

use crate::bake::Baker;
use crate::check::{self, Region, Stats};
use crate::doc::*;
use crate::files;
use crate::i18n::{self, t};
use crate::render::{Camera, Frame as Shot, Renderer, Show};
use crate::sym::{Sym, Xf};
use crate::terrain::{self, Brush, Form, GenParams, Op};
use crate::undo::History;
use crate::widgets::*;
use eframe::egui::*;
use eframe::{egui_glow, glow};
use glam::{Vec2 as V2, Vec3, Vec4};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Terrain,
    Generate,
    Texture,
    Metal,
    Features,
    Starts,
    Types,
    Grass,
    Env,
    Pathing,
}

pub const MODES: [Mode; 10] = [Mode::Terrain, Mode::Generate, Mode::Texture, Mode::Metal, Mode::Features, Mode::Starts, Mode::Types, Mode::Grass, Mode::Env, Mode::Pathing];

impl Mode {
    pub fn icon(self) -> &'static str {
        ["terrain", "generate", "texture", "metal", "features", "starts", "types", "grass", "env", "pathing"][self as usize]
    }
    pub fn name(self) -> &'static str {
        match self {
            Mode::Terrain => t("Terrain"),
            Mode::Generate => t("Generate"),
            Mode::Texture => t("Texture"),
            Mode::Metal => t("Metal"),
            Mode::Features => t("Features"),
            Mode::Starts => t("Starts"),
            Mode::Types => t("Types"),
            Mode::Grass => t("Grass"),
            Mode::Env => t("Environment"),
            Mode::Pathing => t("Pathing"),
        }
    }
}

/// Something on the map that can be picked up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    Spot(usize),
    Geo(usize),
    Feature(usize),
    Start(usize),
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub lang: String,
    pub recent: Vec<PathBuf>,
    pub author: String,
    pub scale: f32,
    /// Show how to publish a map after each export.
    pub guide: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { lang: "en".into(), recent: vec![], author: String::new(), scale: 1.0, guide: true }
    }
}

pub fn config_dir() -> Option<PathBuf> {
    let v = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        v("APPDATA")
    } else if cfg!(target_os = "macos") {
        v("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        v("XDG_CONFIG_HOME").or_else(|| v("HOME").map(|h| h.join(".config")))
    };
    let d = base?.join("bar-map-editor");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

/// The maps folder of an installed Beyond All Reason, if it is in a usual place.
pub fn game_maps() -> Option<PathBuf> {
    let v = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut c = vec![];
    if let Some(l) = v("LOCALAPPDATA") {
        c.push(l.join("Programs/Beyond-All-Reason/data"));
    }
    if let Some(h) = v("XDG_STATE_HOME").or_else(|| v("HOME").map(|h| h.join(".local/state"))) {
        c.push(h.join("Beyond All Reason"));
    }
    if let Some(h) = v("HOME") {
        c.push(h.join("Documents/Beyond All Reason"));
        c.push(h.join(".var/app/info.beyondallreason.bar/data"));
    }
    c.into_iter().find(|p| p.is_dir()).map(|p| p.join("maps"))
}

pub struct Job {
    pub label: &'static str,
    pub progress: Arc<AtomicU32>,
    pub done: std::sync::mpsc::Receiver<Result<String, String>>,
}

#[derive(Default)]
pub struct Gesture {
    pub from: V2,
    pub height: f32,
    pub item: Option<Item>,
    pub grab: V2,
    pub active: bool,
    pub moved: bool,
    /// Corner of a start box that is being dragged: box and corner.
    pub corner: Option<(usize, usize)>,
}

pub enum Dialog {
    None,
    New { name: String, sx: usize, sz: usize },
    Export,
    Settings,
    Resize { sx: usize, sz: usize, stretch: bool },
    Keys,
    About,
    /// How a map gets into the game; with the file that was just exported.
    Publish(Option<PathBuf>),
    /// Leave or replace the map although there are unsaved changes.
    Discard(After),
    Recover,
    Heights { img: Arc<image::DynamicImage>, lo: f32, hi: f32 },
    Model(Box<ModelDialog>),
}

pub struct ModelDialog {
    pub model: crate::models::Model,
    pub props: crate::models::Props,
    pub picture: TextureHandle,
}

#[derive(Clone)]
pub enum After {
    Quit,
    Open(PathBuf),
    New,
}

pub struct App {
    pub doc: Doc,
    pub hist: History,
    pub langs: Vec<i18n::Lang>,
    pub set: Settings,
    pub gl: Arc<glow::Context>,
    pub ren: Arc<Mutex<Renderer>>,
    pub mode: Mode,
    pub tool: [usize; 10],
    pub brush: Brush,
    pub show: Show,
    pub cams: [Camera; 2],
    pub top: bool,
    pub drag: Gesture,
    pub sel: Option<Item>,
    pub hover: Option<V2>,
    // tool settings
    pub gen_: GenParams,
    pub flat_to: Option<f32>,
    pub stamp: usize,
    pub stamp_h: f32,
    pub stamp_rot: f32,
    pub stamp_img: Option<terrain::StampImage>,
    pub layer: usize,
    /// The preview image in the map settings, and its proportions.
    pub shown: Option<(TextureHandle, f32)>,
    /// What the shine brush paints: 0 dull, 1 as it was, 2 wet.
    pub shine: f32,
    pub spot_value: f32,
    pub per_side: usize,
    pub set_tab: usize,
    pub chosen: HashSet<String>,
    pub thumbs: HashMap<String, TextureHandle>,
    pub density: f32,
    pub max_slope: f32,
    pub spacing: f32,
    pub size_var: f32,
    pub size_mid: f32,
    pub spin: bool,
    pub heading: f32,
    pub only_chosen: bool,
    /// Reclaim fields while working on features.
    pub fields_on: bool,
    pub team: usize,
    /// Start boxes on show: 0 for the default ones, or a number of teams.
    pub box_set: usize,
    /// Corners of the polygon that is being drawn.
    pub corners: Vec<V2>,
    pub kind: usize,
    pub grass: f32,
    pub unit: usize,
    pub route: [Option<V2>; 2],
    pub path: Option<Option<(Vec<V2>, f32)>>,
    pub opts: files::ExportOpts,
    // derived from the document
    pub stats: Stats,
    pub reach: Region,
    /// Metal and energy that the features hold, and where.
    pub reclaim: (crate::reclaim::Worth, Vec<crate::reclaim::Field>),
    pub range: (f32, f32),
    pub mini: Option<TextureHandle>,
    // bookkeeping
    pub dirty: Option<Rows>,
    pub stale_ground: bool,
    pub stale_aux: bool,
    pub stale_items: bool,
    pub stale_assets: bool,
    pub stale_mini: bool,
    pub touched: bool,
    pub unsaved: bool,
    pub file: Option<PathBuf>,
    pub saved_at: Option<std::time::Instant>,
    pub auto_at: std::time::Instant,
    pub dialog: Dialog,
    pub job: Option<Job>,
    /// The map that the running export writes.
    pub exported: Option<PathBuf>,
    pub toast: Option<(String, bool, std::time::Instant)>,
    pub rng: crate::noise::Rng,
    pub view: Rect,
    pub quitting: bool,
    /// Files from the command line, handled one per frame.
    pub waiting: Vec<PathBuf>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, files: Vec<PathBuf>) -> Result<Self, String> {
        theme(&cc.egui_ctx);
        let gl = cc.gl.clone().ok_or("OpenGL is not available")?;
        let ren = Renderer::new(&gl)?;
        let set: Settings = config_dir().and_then(|d| std::fs::read(d.join("settings.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let langs = i18n::available();
        if let Some(l) = langs.iter().find(|l| l.code == set.lang) {
            i18n::select(l);
        }
        cc.egui_ctx.set_zoom_factor(set.scale.clamp(0.6, 2.5));
        let gen_ = GenParams::default();
        let mut doc = Doc::new("Iguazu Valley", 12, 12);
        doc.meta.author = set.author.clone();
        terrain::generate(&mut doc, &gen_);
        let size = doc.size();
        let mut a = App {
            hist: History::new(&doc),
            doc,
            langs,
            set,
            gl,
            ren: Arc::new(Mutex::new(ren)),
            mode: Mode::Terrain,
            tool: [0; 10],
            brush: Brush::new(320.0),
            show: Show { path: false, types: false, grass: false, contour: false, grid: false, water: true, features: true, scale: true, reclaim: false, metal: true, starts: true },
            cams: [Camera::home(size, false), Camera::home(size, true)],
            top: false,
            drag: Default::default(),
            sel: None,
            hover: None,
            gen_,
            flat_to: None,
            stamp: 0,
            stamp_h: 120.0,
            stamp_rot: 0.0,
            stamp_img: None,
            layer: 0,
            shine: 1.7,
            shown: None,
            spot_value: 2.0,
            per_side: 20,
            set_tab: 0,
            chosen: ["treetype1", "treetype2", "treetype3"].map(String::from).into(),
            thumbs: HashMap::new(),
            density: 0.35,
            max_slope: 30.0,
            spacing: 48.0,
            size_var: 0.0,
            size_mid: 1.0,
            spin: true,
            heading: 0.0,
            only_chosen: false,
            fields_on: true,
            team: 0,
            box_set: 0,
            corners: vec![],
            kind: 1,
            grass: 0.7,
            unit: 0,
            route: [None; 2],
            path: None,
            opts: Default::default(),
            stats: Default::default(),
            reach: Region { w: 1, cells: vec![], count: 0 },
            reclaim: Default::default(),
            range: (0.0, 1.0),
            mini: None,
            dirty: None,
            stale_ground: true,
            stale_aux: true,
            stale_items: true,
            stale_assets: true,
            stale_mini: true,
            touched: false,
            unsaved: false,
            file: None,
            saved_at: None,
            auto_at: std::time::Instant::now(),
            dialog: Dialog::None,
            job: None,
            exported: None,
            toast: None,
            rng: crate::noise::Rng::new(std::time::UNIX_EPOCH.elapsed().map_or(1, |d| d.as_nanos() as u64)),
            view: Rect::NOTHING,
            quitting: false,
            waiting: vec![],
        };
        if !files.is_empty() {
            a.waiting = files;
        } else if a.auto_file().is_some_and(|f| f.exists()) {
            a.dialog = Dialog::Recover;
        }
        Ok(a)
    }

    pub fn auto_file(&self) -> Option<PathBuf> {
        config_dir().map(|d| d.join("recovery.barmap"))
    }

    pub fn save_settings(&self) {
        if let (Some(d), Ok(b)) = (config_dir(), serde_json::to_vec_pretty(&self.set)) {
            let _ = std::fs::write(d.join("settings.json"), b);
        }
    }

    pub fn say(&mut self, s: impl Into<String>, bad: bool) {
        self.toast = Some((s.into(), bad, std::time::Instant::now()));
    }

    pub fn cam(&mut self) -> &mut Camera {
        &mut self.cams[self.top as usize]
    }

    // ------------------------------------------------------------ document

    /// The document was replaced: refresh everything and forget the history.
    pub fn adopt(&mut self, doc: Doc, file: Option<PathBuf>) {
        self.doc = doc;
        self.hist = History::new(&self.doc);
        self.file = file;
        self.unsaved = false;
        self.saved_at = None;
        self.thumbs.retain(|k, _| !k.starts_with("pack:"));
        self.refit();
        if let Some(f) = self.auto_file() {
            let _ = std::fs::remove_file(f);
        }
    }

    /// After the map size or everything in it changed.
    pub fn refit(&mut self) {
        let s = self.doc.size();
        self.cams = [Camera::home(s, false), Camera::home(s, true)];
        self.sel = None;
        self.route = [None; 2];
        self.path = None;
        self.team = 0;
        self.box_set = 0;
        self.corners.clear();
        self.refresh();
    }

    pub fn refresh(&mut self) {
        self.stale_ground = true;
        self.stale_items = true;
        self.stale_assets = true;
        self.stale_aux = true;
        self.stale_mini = true;
    }

    pub fn open(&mut self, p: &Path) {
        match files::open(p) {
            Ok(d) => {
                let own = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("barmap"));
                self.adopt(d, own.then(|| p.to_path_buf()));
                self.set.recent.retain(|r| r != p);
                self.set.recent.insert(0, p.to_path_buf());
                self.set.recent.truncate(8);
                self.save_settings();
            }
            Err(e) => self.say(format!("{}: {e}", p.display()), true),
        }
    }

    /// Runs `a` now, or asks first when there are unsaved changes.
    pub fn guarded(&mut self, a: After, ctx: &Context) {
        if self.unsaved {
            self.dialog = Dialog::Discard(a);
        } else {
            self.after(a, ctx);
        }
    }

    pub fn after(&mut self, a: After, ctx: &Context) {
        self.dialog = Dialog::None;
        match a {
            After::Quit => {
                self.quitting = true;
                if let Some(f) = self.auto_file() {
                    let _ = std::fs::remove_file(f);
                }
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            After::Open(p) => self.open(&p),
            After::New => self.dialog = Dialog::New { name: t("New map").into(), sx: 12, sz: 12 },
        }
    }

    pub fn save(&mut self, as_new: bool) -> bool {
        let p = match (&self.file, as_new) {
            (Some(f), false) => f.clone(),
            _ => {
                let Some(p) = rfd::FileDialog::new().add_filter("Map project", &["barmap"]).set_file_name(format!("{}.barmap", files::base_name(&self.doc.meta))).save_file() else { return false };
                p.with_extension("barmap")
            }
        };
        match files::save_project(&self.doc, &p) {
            Ok(()) => {
                self.unsaved = false;
                self.saved_at = Some(std::time::Instant::now());
                self.set.recent.retain(|r| *r != p);
                self.set.recent.insert(0, p.clone());
                self.set.recent.truncate(8);
                self.save_settings();
                self.say(format!("{} {}", t("Saved"), p.display()), false);
                self.file = Some(p);
                if let Some(f) = self.auto_file() {
                    let _ = std::fs::remove_file(f);
                }
                true
            }
            Err(e) => {
                self.say(e, true);
                false
            }
        }
    }

    pub fn start_job(&mut self, label: &'static str, ctx: &Context, f: impl FnOnce(&(dyn Fn(f32) + Sync)) -> Result<String, String> + Send + 'static) {
        let progress = Arc::new(AtomicU32::new(0));
        let (tx, done) = std::sync::mpsc::channel();
        let (p, ctx) = (progress.clone(), ctx.clone());
        std::thread::spawn(move || {
            let c2 = ctx.clone();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                f(&|v| {
                    p.store((v * 1000.0) as u32, Ordering::Relaxed);
                    c2.request_repaint();
                })
            }))
            .unwrap_or_else(|_| Err("the task stopped unexpectedly".into()));
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.job = Some(Job { label, progress, done });
    }

    pub fn export(&mut self, p: PathBuf, ctx: &Context) {
        let mut doc = self.doc.clone();
        if doc.assets.preview.is_none() {
            doc.assets.preview = self.portrait(1024).map(Arc::new);
        }
        let o = files::ExportOpts { detail: self.opts.detail, normal: self.opts.normal, specular: self.opts.specular, dnts: self.opts.dnts };
        self.dialog = Dialog::None;
        self.exported = Some(p.clone());
        self.start_job(t("Exporting"), ctx, move |f| files::export_sd7(&doc, &p, &o, f).map(|_| format!("{} {}", t("Saved"), p.display())));
    }

    /// Call after any change; `ground` when heights or texture settings moved.
    pub fn touch(&mut self, ground: bool) {
        self.touched = true;
        self.stale_ground |= ground;
    }

    pub fn grow(&mut self, a: Rows) {
        self.dirty = Some(self.dirty.map_or(a, |d| d.union(a)));
        self.touched = true;
    }

    pub fn undo(&mut self, back: bool) {
        let size = self.doc.size();
        if if back { self.hist.undo(&mut self.doc) } else { self.hist.redo(&mut self.doc) } {
            self.sel = None;
            self.unsaved = true;
            if self.doc.size() != size {
                self.refit();
            } else {
                self.refresh();
            }
        }
    }

    /// Brings textures, statistics and the minimap in line with the document.
    fn sync(&mut self, ctx: &Context) {
        let busy = ctx.input(|i| i.pointer.any_down());
        let mut r = self.ren.lock().unwrap();
        if self.stale_assets {
            r.sync_assets(&self.gl, &self.doc);
            self.stale_assets = false;
            self.stale_items = true;
        }
        if self.stale_ground || self.dirty.is_some() {
            r.sync_ground(&self.gl, &self.doc, if self.stale_ground { None } else { self.dirty });
            self.stale_ground = false;
            self.dirty = None;
            self.stale_items = true;
            self.stale_aux = true;
            self.stale_mini = true;
        }
        if self.stale_items {
            let sel = self.sel;
            r.sync_features(&self.gl, &self.doc, &|i| sel == Some(Item::Feature(i)));
            self.reclaim = crate::reclaim::survey(&self.doc);
            self.stale_items = false;
            self.stale_mini = true;
        }
        if !busy && self.stale_aux {
            self.reach = check::reach(&self.doc, [check::VEHICLE, check::BOT, check::ALL_TERRAIN][self.unit]);
            r.sync_aux(&self.gl, &self.doc, &self.reach);
            self.stale_aux = false;
            self.range = self.doc.height_range();
            self.stats = check::stats(&self.doc);
        }
        drop(r);
        if !busy && self.stale_mini {
            self.stale_mini = false;
            self.stats = check::stats(&self.doc);
            let (sx, sz) = (self.doc.meta.sx as f32, self.doc.meta.sz as f32);
            let k = 456.0 / sx.max(sz);
            let img = Baker::new(&self.doc).picture((sx * k) as usize, (sz * k) as usize, true);
            let c = ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw());
            self.mini = Some(ctx.load_texture("minimap", c, TextureOptions::LINEAR));
        }
        if !busy && self.touched && !ctx.egui_wants_keyboard_input() {
            self.touched = false;
            self.stale_aux = true;
            if self.hist.commit(&self.doc) {
                self.unsaved = true;
            }
            ctx.request_repaint();
        }
        if self.unsaved && self.auto_at.elapsed().as_secs() > 120 && self.job.is_none() && !busy {
            self.auto_at = std::time::Instant::now();
            if let Some(f) = self.auto_file() {
                let d = self.doc.clone();
                std::thread::spawn(move || files::save_project(&d, &f));
            }
        }
    }

    // ------------------------------------------------------------ items

    pub fn pos(&self, i: Item) -> Option<V2> {
        let m = &self.doc.meta;
        match i {
            Item::Spot(k) => m.spots.get(k).map(|s| s.p),
            Item::Geo(k) => m.geos.get(k).copied(),
            Item::Feature(k) => m.features.get(k).map(|s| s.p),
            Item::Start(k) => m.starts.get(k).map(|s| s.p),
        }
    }

    fn place(&mut self, i: Item, p: V2) {
        let m = &mut self.doc.meta;
        match i {
            Item::Spot(k) => (m.spots[k].p, m.spots[k].drawn) = (p, false),
            Item::Geo(k) => m.geos[k] = p,
            Item::Feature(k) => m.features[k].p = p,
            Item::Start(k) => m.starts[k].p = p,
        }
    }

    /// Items of the current mode, as candidates for picking.
    fn items(&self) -> Vec<Item> {
        let m = &self.doc.meta;
        match self.mode {
            Mode::Metal => (0..m.spots.len()).map(Item::Spot).chain((0..m.geos.len()).map(Item::Geo)).collect(),
            Mode::Features => (0..m.features.len()).map(Item::Feature).collect(),
            Mode::Starts => (0..m.starts.len()).map(Item::Start).collect(),
            _ => vec![],
        }
    }

    fn nearest(&self, p: V2, within: f32) -> Option<Item> {
        self.items().into_iter().filter_map(|i| Some((i, self.pos(i)?.distance(p)))).filter(|x| x.1 < within).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
    }

    /// The same item on the other sides of the symmetry, with the way to get there.
    pub fn twins(&self, i: Item) -> Vec<(Item, Xf)> {
        let Some(p) = self.pos(i) else { return vec![] };
        let size = self.doc.size();
        let same = |a: Item, b: Item| std::mem::discriminant(&a) == std::mem::discriminant(&b);
        let mut out = vec![(i, Xf::Id)];
        for x in &self.doc.meta.sym.group()[1..] {
            let q = x.apply(p, size);
            let hit = self.items().into_iter().filter(|j| same(i, *j) && self.pos(*j).is_some_and(|r| r.distance(q) < 20.0)).find(|j| out.iter().all(|o| o.0 != *j));
            if let Some(j) = hit {
                out.push((j, *x));
            }
        }
        out
    }

    pub fn remove(&mut self, list: Vec<Item>) {
        let idx = |f: &dyn Fn(&Item) -> Option<usize>| list.iter().filter_map(f).collect::<HashSet<_>>();
        fn drop_at<T>(v: &mut Vec<T>, s: HashSet<usize>) {
            let mut i = 0;
            v.retain(|_| {
                i += 1;
                !s.contains(&(i - 1))
            });
        }
        let m = &mut self.doc.meta;
        drop_at(&mut m.spots, idx(&|i| if let Item::Spot(k) = i { Some(*k) } else { None }));
        drop_at(&mut m.geos, idx(&|i| if let Item::Geo(k) = i { Some(*k) } else { None }));
        drop_at(&mut m.features, idx(&|i| if let Item::Feature(k) = i { Some(*k) } else { None }));
        drop_at(&mut m.starts, idx(&|i| if let Item::Start(k) = i { Some(*k) } else { None }));
        self.sel = None;
        self.stale_items = true;
        self.touch(false);
    }

    /// Centres of the brush on every side of the symmetry.
    pub fn copies(&self, p: V2) -> Vec<V2> {
        self.copies_on(p).0
    }

    /// The points that symmetry makes of one, and the side each of them is on.
    pub fn copies_on(&self, p: V2) -> (Vec<V2>, Vec<Xf>) {
        let size = self.doc.size();
        let (mut v, mut on): (Vec<V2>, Vec<Xf>) = (vec![], vec![]);
        for x in self.doc.meta.sym.group() {
            let q = x.apply(p, size);
            if v.iter().all(|o| o.distance(q) > 1.0) {
                v.push(q);
                on.push(*x);
            }
        }
        (v, on)
    }

    /// The team that plays the part of `team` on side `k` of the symmetry.
    pub fn team_on(&self, team: usize, k: usize) -> usize {
        let n = self.doc.meta.sym.group().len();
        team / n * n + (team % n + k) % n
    }

    fn snap(p: V2) -> V2 {
        ((p / 16.0).floor() + 0.5) * 16.0
    }

    // ------------------------------------------------------------ view

    fn ground_under_target(&self) -> f32 {
        let c = self.cams[self.top as usize];
        if self.top { 0.0 } else { self.doc.height(c.target.clamp(V2::ZERO, self.doc.size())) }
    }

    /// The point on the ground under a screen position.
    fn pick(&self, inv: glam::Mat4, at: Pos2) -> Option<V2> {
        let n = glam::vec2((at.x - self.view.left()) / self.view.width() * 2.0 - 1.0, 1.0 - (at.y - self.view.top()) / self.view.height() * 2.0);
        let un = |z: f32| {
            let v = inv * Vec4::new(n.x, n.y, z, 1.0);
            v.truncate() / v.w
        };
        let (a, b) = (un(-1.0), un(1.0));
        let d = (b - a).normalize();
        let xz = |p: Vec3| glam::vec2(p.x, p.z);
        if self.top {
            return Some(xz(a)).filter(|p| self.doc.inside(*p));
        }
        let (lo, hi) = self.range;
        // start where the ray enters the slab that holds the terrain
        let mut t0 = if a.y > hi + 1.0 { if d.y >= 0.0 { return None } else { (hi + 1.0 - a.y) / d.y } } else { 0.0 };
        let end = if d.y < 0.0 { (lo - 300.0 - a.y) / d.y } else { a.distance(b) };
        let step = ((end - t0) / 1500.0).max(6.0);
        while t0 < end {
            let p = a + d * (t0 + step);
            if self.doc.inside(xz(p)) && p.y < self.doc.height(xz(p)) {
                let (mut u, mut v) = (t0, t0 + step);
                for _ in 0..14 {
                    let m = (u + v) / 2.0;
                    let q = a + d * m;
                    if q.y < self.doc.height(xz(q)) { v = m } else { u = m }
                }
                return Some(xz(a + d * v)).filter(|p| self.doc.inside(*p));
            }
            t0 += step;
        }
        None
    }

    pub fn viewport(&mut self, ui: &mut Ui) {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.view = rect;
        let ctx = ui.ctx().clone();
        let aspect = rect.width() / rect.height().max(1.0);
        let (dt, scroll, zoom, mods, delta, space) = ctx.input(|i| (i.stable_dt.min(0.05), i.smooth_scroll_delta.y, i.zoom_delta(), i.modifiers, i.pointer.delta(), i.key_down(Key::Space)));
        let size = self.doc.size();
        // camera
        let orbit = resp.dragged_by(PointerButton::Secondary);
        let pan = resp.dragged_by(PointerButton::Middle) || (space && resp.dragged_by(PointerButton::Primary));
        let over = resp.hovered();
        {
            let top = self.top;
            let c = self.cam();
            let per = c.dist * 0.94 / rect.height();
            if orbit && !top {
                c.yaw -= delta.x * 0.006;
                c.pitch = (c.pitch + delta.y * 0.005).clamp(0.12, 1.54);
            }
            let mut mv = if pan || (orbit && top) { glam::vec2(-delta.x, -delta.y) * per } else { V2::ZERO };
            if !ctx.egui_wants_keyboard_input() && !mods.command {
                let k = |a, b| ctx.input(|i| i.key_down(a) || i.key_down(b)) as i32 as f32;
                let key = glam::vec2(k(Key::D, Key::ArrowRight) - k(Key::A, Key::ArrowLeft), k(Key::S, Key::ArrowDown) - k(Key::W, Key::ArrowUp));
                if key != V2::ZERO && ctx.memory(|m| m.focused().is_none()) {
                    mv += key * c.dist * 0.8 * dt;
                    ctx.request_repaint();
                }
            }
            let (s, co) = if top { (0.0, 1.0) } else { c.yaw.sin_cos() };
            c.target += glam::vec2(mv.x * co - mv.y * s, mv.x * s + mv.y * co);
            c.target = c.target.clamp(V2::ZERO, size);
        }
        if over && scroll != 0.0 || zoom != 1.0 && over {
            if mods.command || mods.ctrl {
                self.brush.radius = (self.brush.radius * if zoom != 1.0 { zoom } else { (scroll * 0.004).exp() }).clamp(16.0, 2000.0);
            } else if mods.shift {
                self.brush.strength = (self.brush.strength + scroll * 0.002).clamp(0.02, 1.0);
            } else {
                let before = self.hover;
                let max = size.max_element() * 2.4;
                let c = self.cam();
                let old = c.dist;
                c.dist = (c.dist * (-scroll * 0.0025).exp()).clamp(120.0, max);
                let k = 1.0 - c.dist / old;
                if let Some(h) = before {
                    c.target = (c.target + (h - c.target) * k).clamp(V2::ZERO, size);
                }
            }
        }
        let ground = self.ground_under_target();
        let cam = self.cams[self.top as usize];
        let mvp = cam.matrix(ground, aspect);
        let inv = mvp.inverse();
        self.hover = resp.hover_pos().filter(|_| !orbit && !pan).and_then(|p| self.pick(inv, p));
        // tools
        let down = resp.is_pointer_button_down_on() && ctx.input(|i| i.pointer.primary_down()) && !space;
        if down && !self.drag.active {
            if let Some(p) = self.hover {
                self.drag = Gesture { from: p, height: self.doc.height(p), active: true, ..Default::default() };
                self.press(p, mods, cam.dist);
            }
        } else if down && self.drag.active {
            if let Some(p) = self.hover {
                self.hold(p, dt);
            }
            ctx.request_repaint();
        } else if self.drag.active {
            self.drag.active = false;
            if let Some(p) = self.hover {
                self.release(p);
            }
        } else if resp.clicked() && !space {
            // pressed and released between two frames
            if let Some(p) = self.hover {
                self.drag = Gesture { from: p, height: self.doc.height(p), ..Default::default() };
                self.press(p, mods, cam.dist);
                self.hold(p, 0.05);
                self.reshape();
            }
        }
        self.sync(&ctx);
        // picture
        let m = &self.doc.meta;
        let show = Show {
            path: self.show.path || self.mode == Mode::Pathing,
            types: self.mode == Mode::Types,
            grass: self.show.grass || self.mode == Mode::Grass,
            ..self.show.clone()
        };
        let moving = m.env.lava && show.water;
        let f = self.scene(mvp, if self.top { Vec3::new(cam.target.x, cam.dist, cam.target.y) } else { cam.eye(ground) }, show, if moving { ctx.input(|i| i.time) as f32 } else { 3.0 });
        if moving {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let ren = self.ren.clone();
        ui.painter().add(PaintCallback { rect, callback: Arc::new(egui_glow::CallbackFn::new(move |_, p| ren.lock().unwrap().paint(p.gl(), &f))) });
        let p = ui.painter_at(rect);
        self.marks(&p, mvp, cam.dist);
        if let (Some(h), true) = (self.hover, over) {
            self.cursor(&p, mvp, h);
            ctx.set_cursor_icon(CursorIcon::Crosshair);
        }
    }

    fn scene(&self, mvp: glam::Mat4, eye: Vec3, show: Show, time: f32) -> Shot {
        let m = &self.doc.meta;
        let maps = if m.origin.is_some() { [false; 3] } else { [self.opts.normal, self.opts.specular, self.opts.dnts] };
        Shot { mvp, eye, show, env: m.env.clone(), look: m.look.clone(), types: m.types.iter().map(|t| t.color).collect(), size: self.doc.size(), base: self.range.0.min(0.0) - 140.0, time, liquid: self.doc.liquid_level(), maps }
    }

    /// The map from straight above, in its own proportions, with its features and water.
    pub fn portrait(&self, longest: u32) -> Option<image::RgbImage> {
        let size = self.doc.size();
        let k = longest as f32 / size.max_element();
        let (w, h) = ((size.x * k) as u32, (size.y * k) as u32);
        let cam = Camera { target: size / 2.0, dist: size.y / 2.0 / 0.47, top: true, ..Camera::home(size, true) };
        let show = Show { features: true, water: true, ..Default::default() };
        let mut f = self.scene(cam.matrix(0.0, size.x / size.y), Vec3::new(size.x / 2.0, cam.dist, size.y / 2.0), show, 3.0);
        (f.env.fog_start, f.env.fog_end) = (50.0, 60.0);
        // twice the size, then halved, for smooth edges
        let i = self.ren.lock().unwrap().shot(&self.gl, &f, w * 2, h * 2)?;
        Some(image::imageops::resize(&i, w, h, image::imageops::FilterType::Triangle))
    }

    fn project(&self, mvp: &glam::Mat4, p: V2, lift: f32) -> Option<Pos2> {
        let y = if self.top { 0.0 } else { self.doc.height(p).max(if self.show.water && self.doc.has_liquid() { self.doc.liquid_level() } else { f32::MIN }) + lift };
        let v = *mvp * Vec4::new(p.x, y, p.y, 1.0);
        if v.w <= 1.0 && !self.top {
            return None;
        }
        Some(pos2(self.view.left() + (v.x / v.w + 1.0) * 0.5 * self.view.width(), self.view.top() + (1.0 - v.y / v.w) * 0.5 * self.view.height()))
    }

    /// Does the ground hide this point from the camera?
    fn hidden(&self, p: V2, lift: f32) -> bool {
        if self.top {
            return false;
        }
        let eye = self.cams[0].eye(self.ground_under_target());
        let a = Vec3::new(p.x, self.doc.height(p) + lift.max(14.0), p.y);
        (1..40).any(|i| {
            let q = a + (eye - a).normalize() * (i as f32 * 45.0);
            let g = glam::vec2(q.x, q.z);
            self.doc.inside(g) && self.doc.height(g) > q.y + 4.0
        })
    }

    fn outline(&self, p: &Painter, mvp: &glam::Mat4, c: V2, shape: &[V2], s: Stroke) {
        let all = shape.iter().chain(&shape[..1]).map(|d| self.project(mvp, (c + *d).clamp(V2::ZERO, self.doc.size()), 3.0));
        if let Some(l) = all.collect::<Option<Vec<Pos2>>>() {
            p.line(l, s);
        }
    }

    fn ring(&self, p: &Painter, mvp: &glam::Mat4, c: V2, r: f32, s: Stroke) {
        let n = 72;
        let mut line: Vec<Pos2> = vec![];
        for i in 0..=n {
            let q = c + V2::from_angle(i as f32 / n as f32 * std::f32::consts::TAU) * r;
            match self.project(mvp, q.clamp(V2::ZERO, self.doc.size()), 3.0) {
                Some(s) => line.push(s),
                None => return,
            }
        }
        p.line(line, s);
    }

    /// Reclaim fields like the game's: white for metal, yellow for energy.
    fn fields(&self, p: &Painter, mvp: &glam::Mat4) {
        let size = self.doc.size();
        let mut labels: Vec<Rect> = vec![];
        for energy in [true, false] {
            let rgb = if energy { (255, 226, 40) } else { (255, 255, 255) };
            let tint = |a: u8| Color32::from_rgba_unmultiplied(rgb.0, rgb.1, rgb.2, a);
            for f in self.reclaim.1.iter().filter(|f| f.energy == energy) {
                let at = |q: V2| self.project(mvp, q.clamp(V2::ZERO, size), 4.0);
                let Some(line) = f.outline.iter().map(|q| at(*q)).collect::<Option<Vec<Pos2>>>() else { continue };
                let Some(mid) = at(f.center) else { continue };
                if !Rect::from_points(&line).intersects(self.view) {
                    continue;
                }
                let mut m = Mesh::default();
                m.colored_vertex(mid, tint(10));
                line.iter().for_each(|q| m.colored_vertex(*q, tint(if energy { 38 } else { 60 })));
                let n = line.len() as u32;
                (0..n).for_each(|i| m.add_triangle(0, i + 1, (i + 1) % n + 1));
                p.add(m);
                p.add(Shape::closed_line(line, Stroke::new(1.5, tint(if energy { 110 } else { 170 }))));
            }
        }
        // metal comes first and keeps its place; an energy label in the way moves down
        for energy in [false, true] {
            for f in self.reclaim.1.iter().filter(|f| f.energy == energy) {
                let Some(c) = self.project(mvp, f.center.clamp(V2::ZERO, size), 4.0).filter(|c| self.view.contains(*c)) else { continue };
                let s = crate::reclaim::label_size(f);
                let g = p.layout_no_wrap(crate::reclaim::short(f.amount), bold(s), if energy { Color32::from_rgb(255, 232, 60) } else { Color32::WHITE });
                let mut r = Rect::from_center_size(c, g.size());
                for _ in 0..4 {
                    let Some(hit) = labels.iter().find(|l| l.intersects(r)) else { break };
                    r = r.translate(vec2(0.0, hit.bottom() - r.top() + 1.0));
                }
                labels.push(r);
                p.rect_filled(r.expand2(vec2(4.0, 0.0)), 3.0, Color32::from_black_alpha(150));
                p.galley(r.min, g, Color32::WHITE);
            }
        }
    }

    fn marks(&self, p: &Painter, mvp: glam::Mat4, dist: f32) {
        let m = &self.doc.meta;
        let near = (3400.0 / dist).clamp(0.45, 1.6);
        if self.show.reclaim || (self.mode == Mode::Features && self.fields_on) {
            self.fields(p, &mvp);
        }
        if self.show.metal {
            for (i, s) in m.spots.iter().enumerate() {
                let Some(c) = self.project(&mvp, s.p, 2.0).filter(|c| self.view.contains(*c)) else { continue };
                if self.hidden(s.p, 2.0) {
                    continue;
                }
                let on = self.sel == Some(Item::Spot(i));
                self.ring(p, &mvp, s.p, 40.0, Stroke::new(if on { 3.5 } else { 2.0 }, if on { Color32::WHITE } else { METAL }));
                p.circle(c, 4.0 * near, METAL, Stroke::new(1.0, Color32::from_rgb(42, 33, 8)));
                if self.mode == Mode::Metal && dist < 9000.0 {
                    p.text(c - vec2(0.0, 12.0), Align2::CENTER_BOTTOM, format!("{:.1}", s.value), FontId::monospace(12.0), METAL);
                }
            }
            for (i, g) in m.geos.iter().enumerate() {
                let Some(c) = self.project(&mvp, *g, 2.0).filter(|c| self.view.contains(*c)) else { continue };
                if self.hidden(*g, 2.0) {
                    continue;
                }
                let r = 9.0 * near.max(0.7);
                let on = self.sel == Some(Item::Geo(i));
                p.add(Shape::convex_polygon(vec![c - vec2(0.0, r), c + vec2(r, 0.0), c + vec2(0.0, r), c - vec2(r, 0.0)], VENT, Stroke::new(if on { 3.0 } else { 1.2 }, if on { Color32::WHITE } else { Color32::from_rgb(43, 14, 8) })));
            }
        }
        if self.show.scale && dist < 7000.0 {
            for f in m.features.iter().filter(|f| crate::scale::is(&f.name)) {
                let top = crate::scale::size(&f.name).map_or(0.0, |s| s[1]);
                let Some(c) = self.project(&mvp, f.p, top).filter(|c| self.view.contains(*c)) else { continue };
                if !self.hidden(f.p, top) {
                    let c = c - vec2(0.0, 6.0);
                    let g = p.layout_no_wrap(crate::panels::scale_title(&f.name).into(), bold(12.5), Color32::WHITE);
                    let r = Align2::CENTER_BOTTOM.anchor_size(c, g.size());
                    p.rect_filled(r.expand2(vec2(5.0, 1.0)), 3.0, Color32::from_black_alpha(150));
                    p.galley(r.min, g, Color32::WHITE);
                }
            }
        }
        if self.show.starts {
            for b in m.boxes.iter().filter(|b| b.teams == self.box_set) {
                self.area(p, &mvp, &b.ring(), true, TEAMS[b.ally % 8]);
                if self.mode == Mode::Starts && self.tool[5] == 2 {
                    for c in b.ring().iter().filter_map(|c| self.project(&mvp, *c, 6.0)) {
                        p.rect_filled(Rect::from_center_size(c, Vec2::splat(9.0)), 1.0, TEAMS[b.ally % 8]);
                    }
                }
            }
            for (i, s) in m.starts.iter().enumerate() {
                let Some(c) = self.project(&mvp, s.p, 2.0) else { continue };
                let up = if self.top { Some(c) } else { self.project(&mvp, s.p, 130.0) };
                let Some(h) = up.filter(|h| self.view.contains(*h)) else { continue };
                let col = TEAMS[s.ally % 8];
                p.line_segment([c, h], Stroke::new(2.0, col));
                p.circle(h, 11.0, col, if self.sel == Some(Item::Start(i)) { Stroke::new(2.5, Color32::WHITE) } else { Stroke::NONE });
                p.text(h, Align2::CENTER_CENTER, i + 1, bold(13.0), Color32::from_rgb(15, 18, 20));
            }
        }
        if let (Mode::Pathing, Some(r)) = (self.mode, &self.path)
            && let Some((pts, _)) = r {
                let l: Vec<Pos2> = pts.iter().step_by(2).chain(pts.last()).filter_map(|q| self.project(&mvp, *q, 8.0)).collect();
                p.line(l, Stroke::new(3.5, Color32::WHITE));
            }
        if self.mode == Mode::Pathing {
            for (q, n) in self.route.iter().zip(["A", "B"]) {
                if let Some(c) = q.and_then(|q| self.project(&mvp, q, 6.0)) {
                    p.circle_filled(c, 11.0, Color32::WHITE);
                    p.text(c, Align2::CENTER_CENTER, n, bold(13.0), BG);
                }
            }
        }
    }

    /// A line along the ground, closed when `ring` is set.
    fn area(&self, p: &Painter, mvp: &glam::Mat4, c: &[V2], ring: bool, col: Color32) {
        for i in 0..c.len() - !ring as usize {
            let (u, v) = (c[i], c[(i + 1) % c.len()]);
            let n = ((u.distance(v) / 100.0) as usize).clamp(2, 40);
            let l: Vec<Pos2> = (0..=n).filter_map(|k| self.project(mvp, u.lerp(v, k as f32 / n as f32), 6.0)).collect();
            p.line(l, Stroke::new(2.0, col));
        }
    }

    /// Shows what the current tool would do under the pointer.
    fn cursor(&self, p: &Painter, mvp: glam::Mat4, h: V2) {
        let tool = self.tool[self.mode as usize];
        let (c, sides) = self.copies_on(h);
        let style = |i: usize| Stroke::new(2.0, if i == 0 { ACCENT } else { Color32::from_white_alpha(150) });
        let brush = matches!((self.mode, tool), (Mode::Terrain, _) | (Mode::Texture, 1..=3) | (Mode::Features, 1 | 3) | (Mode::Types, 0 | 2) | (Mode::Grass, 0 | 1));
        if self.mode == Mode::Terrain && tool == 4 && self.drag.active {
            let (a, b) = (self.copies(self.drag.from), &c);
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                let l: Vec<Pos2> = (0..=30).filter_map(|k| self.project(&mvp, a.lerp(*b, k as f32 / 30.0), 6.0)).collect();
                p.line(l, style(i));
                self.ring(p, &mvp, *a, self.brush.radius, style(i));
            }
        }
        if brush {
            for (i, q) in c.iter().enumerate().rev() {
                let b = self.brush.on(sides[i]);
                // a stamp has a shape of its own
                let b = if self.mode == Mode::Terrain && matches!(tool, 4 | 8) { Brush { form: Form::Circle, ..b } } else { b };
                self.outline(p, &mvp, *q, &b.outline(1.0), style(i));
                let inner = 1.0 - b.falloff;
                if inner * b.radius > 8.0 && self.mode != Mode::Features {
                    self.outline(p, &mvp, *q, &b.outline(inner), Stroke::new(1.0, style(i).color.gamma_multiply(0.6)));
                }
            }
        } else if matches!((self.mode, tool), (Mode::Metal, 0 | 1) | (Mode::Features, 0) | (Mode::Starts, 0)) {
            let r = match self.mode { Mode::Metal => 40.0, Mode::Features => 24.0, _ => 90.0 };
            let ok = self.mode == Mode::Features || self.doc.buildable(h, r);
            for (i, q) in c.iter().enumerate() {
                self.ring(p, &mvp, *q, r, if ok { style(i) } else { Stroke::new(2.0, BAD) });
            }
        }
        if self.mode == Mode::Starts && tool == 1 && self.drag.active {
            self.area(p, &mvp, &StartBox::rect(self.drag.from, h, 0, 0).ring(), true, TEAMS[self.team % 8]);
        }
        if self.mode == Mode::Starts && tool == 4 {
            let col = TEAMS[self.team % 8];
            let mut l = self.corners.clone();
            let end = self.closes(h);
            l.push(if end { l[0] } else { h });
            self.area(p, &mvp, &l, false, col);
            for (i, c) in l.iter().enumerate() {
                if let Some(c) = self.project(&mvp, *c, 6.0) {
                    p.circle_filled(c, if i == 0 && end { 8.0 } else { 4.5 }, col);
                }
            }
        }
    }

    // ------------------------------------------------------------ tools

    /// Would a click here finish the polygon?
    fn closes(&self, p: V2) -> bool {
        self.corners.len() > 2 && self.corners[0].distance(p) < self.cams[self.top as usize].dist * 0.018 + 30.0
    }

    /// Ends the polygon and gives the box to the team, and its copies to the others.
    pub fn close_polygon(&mut self) {
        let b = StartBox::new(std::mem::take(&mut self.corners), self.team, self.box_set);
        match b.filter(|b| b.poly.len() > 2 && (b.max - b.min).min_element() > 100.0) {
            Some(b) => self.put_box(b),
            None => self.say(t("The polygon is too small"), true),
        }
    }

    fn put_box(&mut self, b: StartBox) {
        let size = self.doc.size();
        for (k, x) in self.doc.meta.sym.group().iter().enumerate() {
            let c = StartBox { ally: self.team_on(b.ally, k), ..b.map(|p| x.apply(p, size)) };
            self.doc.meta.boxes.retain(|o| o.ally != c.ally || o.teams != c.teams);
            self.doc.meta.boxes.push(c);
        }
        self.touch(false);
    }

    /// Moves a corner of a box, and the same corner of its mirror images.
    fn move_corner(&mut self, i: usize, j: usize, to: V2) {
        let size = self.doc.size();
        let to = to.clamp(V2::ZERO, size).round();
        let Some(old) = self.doc.meta.boxes.get(i).cloned() else { return };
        let mut ring = old.ring();
        if ring[j] == to {
            return;
        }
        let new = if old.poly.is_empty() {
            StartBox::rect(ring[(j + 2) % 4], to, old.ally, old.teams)
        } else {
            ring[j] = to;
            StartBox::new(ring, old.ally, old.teams).unwrap_or(old.clone())
        };
        if (new.max - new.min).min_element() < 100.0 {
            return;
        }
        for x in self.doc.meta.sym.group() {
            let was = old.map(|p| x.apply(p, size));
            let twin = self.doc.meta.boxes.iter_mut().find(|b| b.teams == old.teams && b.poly.len() == old.poly.len() && b.min.distance(was.min) + b.max.distance(was.max) < 40.0);
            if let Some(b) = twin {
                *b = StartBox { ally: b.ally, ..new.map(|p| x.apply(p, size)) };
            }
        }
        // a rectangle may have turned over: keep hold of the corner under the pointer
        let now = self.doc.meta.boxes[i].ring();
        self.drag.corner = (0..now.len()).min_by(|a, b| now[*a].distance(to).total_cmp(&now[*b].distance(to))).map(|j| (i, j));
        self.touch(false);
    }

    fn press(&mut self, p: V2, mods: Modifiers, dist: f32) {
        let tool = self.tool[self.mode as usize];
        let reach = dist * 0.018 + 30.0;
        let size = self.doc.size();
        let group = self.doc.meta.sym.group();
        match (self.mode, tool) {
            (Mode::Terrain, 3) if mods.alt => {
                self.flat_to = Some(self.drag.height.round());
                self.drag.active = false;
            }
            (Mode::Terrain, 8) => {
                for x in group {
                    let q = x.apply(p, size);
                    let a = terrain::stamp(&mut self.doc, self.stamp, q, self.brush.radius, self.stamp_h, x.heading(self.stamp_rot.to_radians()), self.stamp_img.as_ref());
                    self.grow(a);
                }
            }
            (Mode::Metal, 0 | 1) => {
                let p = Self::snap(p);
                if self.nearest(p, 64.0).is_some() {
                    self.sel = self.nearest(p, 64.0);
                    return;
                }
                for q in self.copies(p) {
                    let m = &mut self.doc.meta;
                    if tool == 0 { m.spots.push(Spot { p: q, value: self.spot_value, drawn: false }) } else { m.geos.push(q) }
                }
                self.stale_ground = true;
                self.touch(false);
            }
            (Mode::Metal, 2) | (Mode::Features, 2) | (Mode::Starts, 2) => {
                self.sel = self.nearest(p, reach);
                self.drag.item = self.sel;
                self.drag.grab = self.sel.and_then(|s| self.pos(s)).map_or(V2::ZERO, |q| q - p);
                self.stale_items |= self.mode == Mode::Features;
                if self.mode == Mode::Starts && self.sel.is_none() {
                    let all = self.doc.meta.boxes.iter().enumerate().filter(|b| b.1.teams == self.box_set);
                    let near = all.flat_map(|(i, b)| b.ring().into_iter().enumerate().map(move |(j, c)| (c.distance(p), i, j))).filter(|c| c.0 < reach * 1.5);
                    self.drag.corner = near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|c| (c.1, c.2));
                }
            }
            (Mode::Starts, 4) => {
                if self.closes(p) { self.close_polygon() } else { self.corners.push(p.round()) }
            }
            (Mode::Metal, 3) | (Mode::Starts, 3) => {
                if let Some(i) = self.nearest(p, reach) {
                    let l = self.twins(i).into_iter().map(|t| t.0).collect();
                    self.stale_ground |= self.mode == Mode::Metal;
                    self.remove(l);
                } else if self.mode == Mode::Starts {
                    let (c, set) = (self.copies(p), self.box_set);
                    self.doc.meta.boxes.retain(|b| b.teams != set || !c.iter().any(|q| b.contains(*q)));
                    self.touch(false);
                }
            }
            (Mode::Features, 0) => {
                if let Some(f) = self.random_feature(p) {
                    // stand-ins are no part of the map, so the other sides do without
                    let group = if crate::scale::is(&f.name) { &group[..1] } else { group };
                    for x in group {
                        self.doc.meta.features.push(Feature { p: x.apply(f.p, size), rot: x.heading(f.rot), ..f.clone() });
                    }
                    self.stale_items = true;
                    self.touch(false);
                } else {
                    self.say(t("Pick at least one type first"), true);
                }
            }
            (Mode::Starts, 0) => {
                for (k, x) in group.iter().enumerate() {
                    let ally = self.team_on(self.team, k);
                    self.doc.meta.starts.push(Start { p: x.apply(p.round(), size), ally });
                }
                self.touch(false);
            }
            (Mode::Pathing, _) => {
                if self.route[0].is_none() || self.route[1].is_some() {
                    self.route = [Some(p), None];
                    self.path = None;
                } else {
                    self.route[1] = Some(p);
                    self.find_route();
                }
            }
            _ => {}
        }
    }

    pub fn find_route(&mut self) {
        if let [Some(a), Some(b)] = self.route {
            self.path = Some(check::route(&self.doc, a, b, [check::VEHICLE, check::BOT, check::ALL_TERRAIN][self.unit]));
        }
    }

    fn random_feature(&mut self, p: V2) -> Option<Feature> {
        let mut names: Vec<&String> = self.chosen.iter().collect();
        names.sort();
        let name = names.get((self.rng.f() * names.len() as f32) as usize)?.to_string();
        if crate::scale::is(&name) {
            return Some(Feature { name, p: p.round(), rot: self.heading.to_radians(), scale: 1.0 });
        }
        let scale = ((self.size_mid * (1.0 + self.rng.range(-1.0, 1.0) * self.size_var)).max(0.1) * 100.0).round() / 100.0;
        let rot = if self.spin { self.rng.range(0.0, std::f32::consts::TAU) } else { self.heading.to_radians() };
        Some(Feature { name, p: p.round(), rot, scale })
    }

    fn hold(&mut self, p: V2, dt: f32) {
        let tool = self.tool[self.mode as usize];
        let (all, sides) = self.copies_on(p);
        let brushes: Vec<Brush> = sides.iter().map(|x| self.brush.on(*x)).collect();
        let size = self.doc.size();
        match self.mode {
            Mode::Terrain => {
                let op = [Op::Raise, Op::Lower, Op::Smooth, Op::Flatten, Op::Ramp, Op::Noise, Op::Terrace, Op::Erode, Op::Stamp][tool];
                if matches!(op, Op::Ramp | Op::Stamp) {
                    return;
                }
                let to = self.flat_to.unwrap_or(self.drag.height);
                for i in 0..all.len() {
                    let a = terrain::brush_height(&mut self.doc, op, &brushes[i], &all, i, to, dt);
                    self.grow(a);
                }
            }
            Mode::Texture if tool == 3 => {
                let w = self.doc.mx() / 2;
                let to = self.shine * 127.5;
                let s = (self.brush.strength * dt * 14.0).min(1.0);
                for (c, b) in all.iter().zip(&brushes) {
                    terrain::paint_bytes(&mut self.doc.gloss, w, 16.0, *c, b, |k, v| {
                        let d = (to - v as f32) * k * s;
                        (v as f32 + if d > 0.0 { d.ceil().min(to.round() - v as f32) } else { d.floor().max(to.round() - v as f32) }) as u8
                    });
                }
                self.ren.lock().unwrap().sync_near(&self.gl, &self.doc);
                self.touched = true;
            }
            Mode::Texture if tool > 0 => {
                for i in 0..all.len() {
                    let a = terrain::paint_layer(&mut self.doc, (tool == 1).then_some(self.layer), &brushes[i], &all, i, dt);
                    self.grow(a);
                }
            }
            Mode::Types if tool != 1 => {
                let v = if tool == 0 { self.kind.min(self.doc.meta.types.len() - 1) as u8 } else { 0 };
                let w = self.doc.mx() / 2;
                for (c, b) in all.iter().zip(&brushes) {
                    terrain::paint_bytes(&mut self.doc.types, w, 16.0, *c, &Brush { falloff: 0.02, ..b.clone() }, |_, _| v);
                }
                self.paint_aux();
            }
            Mode::Grass if tool < 2 => {
                let w = self.doc.mx() / 4;
                let to = if tool == 0 { self.grass * 254.0 } else { 0.0 };
                let s = (self.brush.strength * dt * 14.0).min(1.0);
                for (c, b) in all.iter().zip(&brushes) {
                    terrain::paint_bytes(&mut self.doc.grass, w, 32.0, *c, b, |k, v| {
                        let d = (to - v as f32) * k * s;
                        (v as f32 + if d > 0.0 { d.ceil() } else { d.floor() }) as u8
                    });
                }
                self.paint_aux();
            }
            Mode::Features if tool == 1 => self.scatter(p, dt),
            Mode::Features if tool == 3 => {
                let (only, chosen) = (self.only_chosen, &self.chosen);
                let n = self.doc.meta.features.len();
                self.doc.meta.features.retain(|f| !(all.iter().zip(&brushes).any(|(c, b)| b.weight(f.p - *c) > 0.0) && (!only || chosen.contains(&f.name))));
                if self.doc.meta.features.len() != n {
                    self.sel = None;
                    self.stale_items = true;
                    self.touch(false);
                }
            }
            _ => {
                if let Some((i, j)) = self.drag.corner {
                    return self.move_corner(i, j, p);
                }
                let Some(i) = self.drag.item else { return };
                let mut q = p + self.drag.grab;
                if matches!(i, Item::Spot(_)) {
                    q = Self::snap(q);
                }
                let q = q.clamp(V2::splat(8.0), size - 8.0);
                if self.pos(i) != Some(q) && (self.drag.moved || p.distance(self.drag.from) > 6.0) {
                    self.drag.moved = true;
                    for (j, x) in self.twins(i) {
                        self.place(j, x.apply(q, size));
                    }
                    self.stale_items = true;
                    self.touch(false);
                }
            }
        }
    }

    /// Types and grass show up while painting, without the slower statistics.
    fn paint_aux(&mut self) {
        self.ren.lock().unwrap().sync_aux(&self.gl, &self.doc, &self.reach);
        self.touched = true;
    }

    /// Random outlines change after every use.
    pub fn reshape(&mut self) {
        if self.brush.form.random() {
            self.brush.seed = (self.rng.f() * 1e6) as u32;
        }
    }

    fn scatter(&mut self, p: V2, dt: f32) {
        if self.chosen.is_empty() {
            return self.say(t("Pick at least one type first"), true);
        }
        let size = self.doc.size();
        let sym = self.doc.meta.sym;
        let want = self.density * dt * 90.0;
        let n = want as usize + (self.rng.f() < want.fract()) as usize;
        for _ in 0..n {
            let d = V2::from_angle(self.rng.range(0.0, std::f32::consts::TAU)) * self.brush.reach() * self.rng.f().sqrt();
            if self.brush.weight(d) <= 0.0 {
                continue;
            }
            let q = p + d;
            let dry = !self.doc.has_liquid() || self.doc.height(q.clamp(V2::ZERO, size)) > self.doc.liquid_level() + 4.0;
            if !self.doc.inside(q) || !dry || self.doc.slope(q) > self.max_slope {
                continue;
            }
            let m = &self.doc.meta;
            let gap = self.spacing;
            if m.features.iter().any(|f| f.p.distance(q) < gap) || m.spots.iter().any(|s| s.p.distance(q) < 70.0) || m.geos.iter().any(|g| g.distance(q) < 70.0) {
                continue;
            }
            // copies must not crowd each other near the axis
            let c: Vec<V2> = sym.group().iter().map(|x| x.apply(q, size)).collect();
            if (1..c.len()).any(|i| c[0].distance(c[i]) < gap) {
                continue;
            }
            let Some(f) = self.random_feature(q) else { return };
            for x in sym.group() {
                self.doc.meta.features.push(Feature { p: x.apply(f.p, size), rot: x.heading(f.rot), ..f.clone() });
            }
            self.stale_items = true;
            self.touch(false);
        }
    }

    fn release(&mut self, p: V2) {
        self.reshape();
        match (self.mode, self.tool[self.mode as usize]) {
            (Mode::Terrain, 4) if self.drag.from.distance(p) > 16.0 => {
                let (ya, yc) = (self.drag.height, self.doc.height(p));
                for (a, c) in self.copies(self.drag.from).into_iter().zip(self.copies(p)) {
                    let r = terrain::ramp(&mut self.doc, a, ya, c, yc, &self.brush);
                    self.grow(r);
                }
            }
            (Mode::Starts, 1) => {
                let (a, b) = (self.drag.from.min(p), self.drag.from.max(p));
                if (b - a).min_element() > 100.0 {
                    self.put_box(StartBox::rect(a, b, self.team, self.box_set));
                }
            }
            (Mode::Metal, 2) if self.drag.moved => self.stale_ground = true,
            _ => {}
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.shortcuts(&ctx);
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.unsaved {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.dialog = Dialog::Discard(After::Quit);
        }
        if matches!(self.dialog, Dialog::None) && !self.waiting.is_empty() {
            let p = self.waiting.remove(0);
            self.dropped(p, &ctx);
        }
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            self.dropped(p, &ctx);
        }
        if let Some(j) = &self.job
            && let Ok(r) = j.done.try_recv() {
                self.job = None;
                let exported = self.exported.take();
                match r {
                    Ok(s) => {
                        self.say(s, false);
                        if self.set.guide && exported.is_some() && matches!(self.dialog, Dialog::None) {
                            self.dialog = Dialog::Publish(exported);
                        }
                    }
                    Err(e) => self.say(e, true),
                }
            }
        self.frame(ui);
        self.dialogs(&ctx);
    }
    fn on_exit(&mut self, _: Option<&glow::Context>) {
        self.save_settings();
    }
}

impl App {
    fn dropped(&mut self, p: PathBuf, ctx: &Context) {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        match ext.as_str() {
            "glb" | "gltf" | "obj" | "s3o" => self.load_model(&p, ctx),
            "png" | "bmp" | "tif" | "tiff" | "jpg" | "jpeg" | "tga" => match self.mode {
                Mode::Texture => self.load_diffuse(&p),
                Mode::Terrain if self.tool[0] == 8 => self.load_stamp(&p),
                _ => self.load_heights(&p),
            },
            _ => self.guarded(After::Open(p), ctx),
        }
    }

    fn shortcuts(&mut self, ctx: &Context) {
        if !matches!(self.dialog, Dialog::None) || ctx.egui_wants_keyboard_input() {
            return;
        }
        let key = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        if key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || key(Modifiers::COMMAND, Key::Y) {
            self.undo(false);
        }
        if key(Modifiers::COMMAND, Key::Z) {
            self.undo(true);
        }
        if key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
            self.save(true);
        }
        if key(Modifiers::COMMAND, Key::S) {
            self.save(false);
        }
        if key(Modifiers::COMMAND, Key::O) {
            self.ask_open(ctx);
        }
        if key(Modifiers::COMMAND, Key::N) {
            self.guarded(After::New, ctx);
        }
        if key(Modifiers::COMMAND, Key::E) {
            self.dialog = Dialog::Export;
        }
        for (i, k) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9, Key::Num0].into_iter().enumerate() {
            if key(Modifiers::NONE, k) {
                self.set_mode(MODES[i]);
            }
        }
        if key(Modifiers::NONE, Key::OpenBracket) {
            self.brush.radius = (self.brush.radius / 1.15).max(16.0);
        }
        if key(Modifiers::NONE, Key::CloseBracket) {
            self.brush.radius = (self.brush.radius * 1.15).min(2000.0);
        }
        if key(Modifiers::NONE, Key::V) {
            self.top = !self.top;
        }
        if key(Modifiers::NONE, Key::Home) {
            let s = self.doc.size();
            let top = self.top;
            *self.cam() = Camera::home(s, top);
        }
        if !self.corners.is_empty() {
            if key(Modifiers::NONE, Key::Enter) {
                self.close_polygon();
            } else if key(Modifiers::NONE, Key::Backspace) || key(Modifiers::NONE, Key::Delete) {
                self.corners.pop();
            } else if key(Modifiers::NONE, Key::Escape) {
                self.corners.clear();
            }
        }
        if (key(Modifiers::NONE, Key::Delete) || key(Modifiers::NONE, Key::Backspace))
            && let Some(i) = self.sel {
                self.stale_ground |= matches!(i, Item::Spot(_) | Item::Geo(_));
                let l = self.twins(i).into_iter().map(|t| t.0).collect();
                self.remove(l);
            }
        if key(Modifiers::NONE, Key::Escape) {
            self.sel = None;
            self.stale_items = true;
        }
        if key(Modifiers::NONE, Key::F1) {
            self.dialog = Dialog::Keys;
        }
    }

    pub fn set_mode(&mut self, m: Mode) {
        if self.mode != m {
            self.mode = m;
            self.corners.clear();
            self.sel = None;
            self.stale_items = true;
            self.stale_aux = true;
        }
    }

    pub fn ask_open(&mut self, ctx: &Context) {
        if let Some(p) = rfd::FileDialog::new().add_filter("Map", &["barmap", "sd7", "smf"]).pick_file() {
            self.guarded(After::Open(p), ctx);
        }
    }

    pub fn set_sym(&mut self, s: Sym) {
        self.doc.meta.sym = s;
        self.touch(false);
    }

    fn picture(&mut self, p: &Path) -> Option<image::DynamicImage> {
        files::open_image(p).map_err(|e| self.say(format!("{}: {e}", p.display()), true)).ok()
    }

    pub fn load_heights(&mut self, p: &Path) {
        if let Some(i) = self.picture(p) {
            let (lo, hi) = self.range;
            self.dialog = Dialog::Heights { img: Arc::new(i), lo: lo.round(), hi: hi.round() };
        }
    }

    pub fn load_preview(&mut self, p: &Path) {
        match files::open_image(p) {
            // no list shows more than this
            Ok(i) if i.width().max(i.height()) > 2048 => self.doc.assets.preview = Some(Arc::new(i.resize(2048, 2048, image::imageops::FilterType::Triangle).to_rgb8())),
            Ok(i) => self.doc.assets.preview = Some(Arc::new(i.to_rgb8())),
            Err(e) => return self.say(e, true),
        }
        self.shown = None;
        self.touch(false);
    }

        pub fn load_diffuse(&mut self, p: &Path) {
        if let Some(i) = self.picture(p) {
            self.doc.assets.diffuse = Some(Arc::new(i.to_rgb8()));
            self.doc.assets.tiles = None;
            self.doc.meta.origin = None;
            // the picture brings its own shading
            let l = &mut self.doc.meta.look;
            (l.shade, l.topolines, l.marks, l.veins) = (0.0, 0.0, 0.0, 0.0);
            self.stale_assets = true;
            self.touch(true);
        }
    }

    pub fn load_layer(&mut self, k: usize, p: &Path) {
        if let Some(i) = self.picture(p) {
            self.doc.assets.layers[k] = Some(Arc::new(if i.width().max(i.height()) > 2048 { i.thumbnail(2048, 2048) } else { i }.to_rgb8()));
            self.stale_assets = true;
            self.touch(true);
        }
    }

    pub fn load_stamp(&mut self, p: &Path) {
        if let Some(i) = self.picture(p) {
            let i = if i.width().max(i.height()) > 1024 { i.thumbnail(1024, 1024) } else { i };
            let (w, h, v) = files::greys(&i);
            if w > 1 && h > 1 {
                self.stamp_img = Some(terrain::StampImage { w, h, v });
                self.stamp = 5;
            }
        }
    }

    pub fn load_model(&mut self, p: &Path, ctx: &Context) {
        match crate::models::load(p) {
            Ok(model) => {
                let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("model").to_string();
                let picture = ctx.load_texture("model", thumbnail(&model, 220), TextureOptions::LINEAR);
                self.dialog = Dialog::Model(Box::new(ModelDialog { model, picture, props: crate::models::Props { name, height: 70.0, energy: 250.0, metal: 0.0, blocking: true, sway: true } }));
            }
            Err(e) => self.say(format!("{}: {e}", p.display()), true),
        }
    }

    pub fn load_features(&mut self, p: &Path) {
        match files::feature_files(p) {
            Ok(f) => {
                let mut pack = (*self.doc.assets.pack).clone();
                let n = pack.names.len();
                crate::models::merge(&mut pack, f, &[]);
                let found = pack.names.len() - n;
                self.doc.assets.pack = Arc::new(pack);
                self.thumbs.retain(|k, _| !k.starts_with("pack:"));
                self.stale_assets = true;
                self.touch(false);
                self.say(format!("{found} {}", t("types added")), found == 0);
            }
            Err(e) => self.say(e, true),
        }
    }
}
