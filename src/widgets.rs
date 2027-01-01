//! Theme, icons and the few controls the whole interface is made of.

use crate::i18n::t;
use eframe::egui::{self, *};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const BG: Color32 = Color32::from_rgb(20, 23, 26);
pub const PANEL: Color32 = Color32::from_rgb(28, 32, 36);
pub const RAISED: Color32 = Color32::from_rgb(38, 43, 48);
pub const LINE: Color32 = Color32::from_rgb(52, 59, 65);
pub const TEXT: Color32 = Color32::from_rgb(233, 236, 234);
pub const SOFT: Color32 = Color32::from_rgb(180, 189, 194);
pub const ACCENT: Color32 = Color32::from_rgb(255, 138, 61);
pub const PICKED: Color32 = Color32::from_rgb(74, 48, 32);
pub const PICKED_TEXT: Color32 = Color32::from_rgb(255, 217, 191);
pub const GOOD: Color32 = Color32::from_rgb(111, 203, 187);
pub const WARN: Color32 = Color32::from_rgb(240, 192, 74);
pub const BAD: Color32 = Color32::from_rgb(240, 110, 95);
pub const METAL: Color32 = Color32::from_rgb(240, 192, 74);
pub const VENT: Color32 = Color32::from_rgb(255, 107, 74);
pub const TEAMS: [Color32; 8] = [
    Color32::from_rgb(79, 155, 224),
    Color32::from_rgb(240, 122, 90),
    Color32::from_rgb(126, 200, 96),
    Color32::from_rgb(232, 200, 84),
    Color32::from_rgb(178, 128, 226),
    Color32::from_rgb(84, 204, 196),
    Color32::from_rgb(236, 130, 190),
    Color32::from_rgb(190, 196, 200),
];

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}

pub fn theme(ctx: &Context) {
    let mut f = FontDefinitions::default();
    for (n, d) in [
        ("barlow", &include_bytes!("../assets/fonts/Barlow_400Regular.ttf")[..]),
        ("barlow-bold", include_bytes!("../assets/fonts/Barlow_600SemiBold.ttf")),
        ("barlow-title", include_bytes!("../assets/fonts/BarlowSemiCondensed_600SemiBold.ttf")),
        ("b612", include_bytes!("../assets/fonts/B612Mono_400Regular.ttf")),
    ] {
        f.font_data.insert(n.into(), std::sync::Arc::new(FontData::from_static(d)));
    }
    let backup = f.families[&FontFamily::Proportional].clone();
    let with = |n: &str| std::iter::once(n.to_string()).chain(backup.iter().cloned()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Proportional, with("barlow"));
    f.families.insert(FontFamily::Name("bold".into()), with("barlow-bold"));
    f.families.insert(FontFamily::Name("title".into()), with("barlow-title"));
    f.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "b612".into());
    ctx.set_fonts(f);
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [(TextStyle::Body, 14.5), (TextStyle::Button, 14.5), (TextStyle::Heading, 22.0), (TextStyle::Small, 13.0)].into_iter().map(|(k, v)| (k, FontId::proportional(v))).collect();
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.5));
        s.spacing.item_spacing = vec2(6.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 6.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.scroll = style::ScrollStyle::thin();
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        *v = Visuals::dark();
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, Color32::from_rgb(65, 74, 81));
        v.window_corner_radius = CornerRadius::same(8);
        v.menu_corner_radius = CornerRadius::same(6);
        v.extreme_bg_color = BG;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = PICKED;
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        for (w, fill, line) in [(&mut v.widgets.inactive, RAISED, LINE), (&mut v.widgets.hovered, Color32::from_rgb(50, 57, 63), Color32::from_rgb(78, 88, 96)), (&mut v.widgets.active, PICKED, ACCENT), (&mut v.widgets.open, RAISED, LINE)] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, line);
            w.fg_stroke = Stroke::new(1.5, TEXT);
            w.corner_radius = CornerRadius::same(4);
            w.expansion = 0.0;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    });
}

// ---------------------------------------------------------------- icons

type Lines = Vec<Vec<Pos2>>;

fn icons() -> &'static HashMap<String, Lines> {
    static I: OnceLock<HashMap<String, Lines>> = OnceLock::new();
    I.get_or_init(|| {
        let m: HashMap<String, String> = serde_json::from_str(include_str!("../assets/icons.json")).unwrap();
        m.into_iter().map(|(k, v)| (k, path(&v))).collect()
    })
}

/// Flattens the SVG path commands that the icon set uses.
fn path(d: &str) -> Lines {
    let b = d.as_bytes();
    let (mut i, mut out, mut cur, mut start) = (0, Lines::new(), Pos2::ZERO, Pos2::ZERO);
    let mut last = Pos2::ZERO;
    let mut cmd = b'M';
    let num = |i: &mut usize| -> f32 {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') {
            *i += 1;
        }
        let s = *i;
        let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || (b[*i] == b'-' && *i == s) || (b[*i] == b'.' && !dot)) {
            dot |= b[*i] == b'.';
            *i += 1;
        }
        d[s..*i].parse().unwrap_or(0.0)
    };
    while i < b.len() {
        if b[i] == b' ' {
            i += 1;
            continue;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
        }
        let rel = cmd.is_ascii_lowercase();
        let o = if rel { cur.to_vec2() } else { Vec2::ZERO };
        let add = |out: &mut Lines, p: Pos2| out.last_mut().map(|l| l.push(p)).unwrap_or(());
        match cmd.to_ascii_uppercase() {
            b'M' => {
                cur = pos2(num(&mut i), num(&mut i)) + o;
                start = cur;
                out.push(vec![cur]);
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                cur = pos2(num(&mut i), num(&mut i)) + o;
                add(&mut out, cur);
            }
            b'H' => {
                cur.x = num(&mut i) + o.x;
                add(&mut out, cur);
            }
            b'V' => {
                cur.y = num(&mut i) + o.y;
                add(&mut out, cur);
            }
            b'Z' => {
                cur = start;
                add(&mut out, cur);
                if i < b.len() && !b[i].is_ascii_alphabetic() {
                    i += 1;
                }
            }
            c @ (b'C' | b'S') => {
                let c1 = if c == b'C' { pos2(num(&mut i), num(&mut i)) + o } else { cur + (cur - last) };
                let c2 = pos2(num(&mut i), num(&mut i)) + o;
                let e = pos2(num(&mut i), num(&mut i)) + o;
                for k in 1..=10 {
                    let t = k as f32 / 10.0;
                    let (a, b) = (1.0 - t, t);
                    let p = cur.to_vec2() * a * a * a + c1.to_vec2() * 3.0 * a * a * b + c2.to_vec2() * 3.0 * a * b * b + e.to_vec2() * b * b * b;
                    add(&mut out, p.to_pos2());
                }
                last = c2;
                cur = e;
                continue;
            }
            b'A' => {
                let r = vec2(num(&mut i), num(&mut i)).max(vec2(0.01, 0.01));
                num(&mut i);
                let (large, sweep) = (num(&mut i) > 0.5, num(&mut i) > 0.5);
                let e = pos2(num(&mut i), num(&mut i)) + o;
                // scale to a unit circle and find its centre
                let (p, q) = (cur.to_vec2() / r, e.to_vec2() / r);
                let half = (q - p) / 2.0;
                let l = half.length().max(1e-4);
                let k = l.max(1.0);
                let h = (k * k - l * l).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
                let c = p + half + vec2(-half.y, half.x) / l * h;
                let (a0, a1) = ((p - c).angle(), (q - c).angle());
                let mut da = a1 - a0;
                if sweep && da < 0.0 { da += std::f32::consts::TAU }
                if !sweep && da > 0.0 { da -= std::f32::consts::TAU }
                for s in 1..=14 {
                    let a = a0 + da * s as f32 / 14.0;
                    add(&mut out, ((c + Vec2::angled(a) * k) * r).to_pos2());
                }
                cur = e;
            }
            _ => i += 1,
        }
        last = cur;
    }
    out
}

pub fn icon(p: &Painter, c: Pos2, size: f32, name: &str, color: Color32) {
    let Some(l) = icons().get(name) else { return };
    let k = size / 24.0;
    for line in l {
        p.line(line.iter().map(|q| c + (q.to_vec2() - Vec2::splat(12.0)) * k).collect(), Stroke::new((k * 1.8).max(1.3), color));
    }
}

// ---------------------------------------------------------------- controls

fn colors(r: &Response, on: bool) -> (Color32, Color32, Color32) {
    if on {
        (PICKED, ACCENT, PICKED_TEXT)
    } else if r.hovered() {
        (Color32::from_rgb(50, 57, 63), Color32::from_rgb(78, 88, 96), Color32::WHITE)
    } else {
        (RAISED, LINE, TEXT)
    }
}

/// Icon over label, for tools and modes.
pub fn tile(ui: &mut Ui, size: Vec2, ic: &str, label: &str, on: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let (fill, line, text) = colors(&r, on);
    let p = ui.painter_at(rect);
    p.rect(rect.shrink(0.5), 4.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    icon(&p, rect.center_top() + vec2(0.0, size.y * 0.37), 21.0, ic, text);
    let mut g = p.layout_no_wrap(label.into(), FontId::proportional(13.5), text);
    if g.size().x > size.x - 4.0 {
        g = p.layout_no_wrap(label.into(), FontId::proportional(11.5), text);
    }
    p.galley(pos2(rect.center().x - g.size().x / 2.0, rect.bottom() - size.y * 0.16 - g.size().y / 2.0 - 2.0), g, text);
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, label));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// A row of three tiles per line. Returns the clicked index.
pub fn tiles(ui: &mut Ui, list: &[(&str, &str)], on: impl Fn(usize) -> bool) -> Option<usize> {
    let mut hit = None;
    let w = (ui.available_width() - 12.0) / 3.0;
    for (r, row) in list.chunks(3).enumerate() {
        ui.horizontal(|ui| {
            for (c, (ic, l)) in row.iter().enumerate() {
                let i = r * 3 + c;
                if tile(ui, vec2(w, 54.0), ic, l, on(i)).clicked() {
                    hit = Some(i);
                }
            }
        });
    }
    hit
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Plain,
    Main,
    Quiet,
}

/// Icon beside label.
pub fn button(ui: &mut Ui, ic: &str, label: &str, kind: Kind) -> Response {
    button_w(ui, ic, label, kind, 0.0)
}

pub fn button_w(ui: &mut Ui, ic: &str, label: &str, kind: Kind, width: f32) -> Response {
    let font = if kind == Kind::Main { bold(14.5) } else { FontId::proportional(14.5) };
    let g = ui.painter().layout_no_wrap(label.into(), font, TEXT);
    let gap = if label.is_empty() { 0.0 } else { 7.0 };
    let need = g.size().x + 17.0 + gap + if kind == Kind::Quiet { 16.0 } else { 24.0 };
    let (rect, r) = ui.allocate_exact_size(vec2(need.max(width), 32.0), Sense::click());
    let on = ui.is_enabled();
    let (mut fill, mut line, mut text) = colors(&r, false);
    match kind {
        Kind::Main => {
            fill = if r.hovered() { Color32::from_rgb(255, 160, 96) } else { ACCENT };
            line = fill;
            text = Color32::from_rgb(26, 16, 6);
        }
        Kind::Quiet if !r.hovered() => (fill, line) = (Color32::TRANSPARENT, Color32::TRANSPARENT),
        _ => {}
    }
    if !on {
        text = text.gamma_multiply(0.45);
    }
    let p = ui.painter_at(rect);
    p.rect(rect.shrink(0.5), 4.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    let x = rect.center().x - (17.0 + gap + g.size().x) / 2.0;
    icon(&p, pos2(x + 8.5, rect.center().y), 17.0, ic, text);
    p.galley_with_override_text_color(pos2(x + 17.0 + gap, rect.center().y - g.size().y / 2.0), g, text);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, on, label));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn wide(ui: &mut Ui, ic: &str, label: &str) -> Response {
    let w = ui.available_width();
    button_w(ui, ic, label, Kind::Plain, w)
}

/// Starts a group of controls: a rule and a title.
pub fn head(ui: &mut Ui, label: &str) {
    ui.add_space(8.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, LINE));
    ui.add_space(4.0);
    ui.label(RichText::new(label).font(bold(14.5)));
}

pub fn note(ui: &mut Ui, s: &str) {
    ui.add(Label::new(RichText::new(s).color(SOFT).size(13.5)).wrap());
}

/// Label, typed value and track. Double-click the value to type a number.
pub fn slider(ui: &mut Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, unit: &str) -> bool {
    let span = range.end() - range.start();
    slide(ui, label, v, range, unit, if span > 24.0 { 0 } else if span > 4.0 { 1 } else { 2 })
}

/// The same for things that only come whole.
pub fn whole(ui: &mut Ui, label: &str, v: &mut usize, range: std::ops::RangeInclusive<usize>) -> bool {
    let mut f = *v as f32;
    let ch = slide(ui, label, &mut f, *range.start() as f32..=*range.end() as f32, "", 0);
    *v = f.round() as usize;
    ch
}

fn slide(ui: &mut Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, unit: &str, digits: usize) -> bool {
    let span = range.end() - range.start();
    let mut ch = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.spacing_mut().interact_size.y = 20.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).color(Color32::from_rgb(200, 207, 211)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
                ui.spacing_mut().button_padding = vec2(4.0, 1.0);
                ui.style_mut().drag_value_text_style = TextStyle::Monospace;
                ch |= ui.add(DragValue::new(v).range(range.clone()).speed(span / 300.0).max_decimals(digits).min_decimals(digits).suffix(unit)).changed();
            });
        });
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::click_and_drag());
        if let (true, Some(p)) = (r.is_pointer_button_down_on() || r.dragged(), r.interact_pointer_pos()) {
            let t = ((p.x - rect.left() - 7.0) / (rect.width() - 14.0)).clamp(0.0, 1.0);
            let k = 10f32.powi(digits as i32);
            let n = ((range.start() + t * span) * k).round() / k;
            ch |= n != *v;
            *v = n;
        }
        if r.has_focus() {
            let d = ui.input(|i| i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32) as f32;
            if d != 0.0 {
                *v = (*v + d * span / 50.0).clamp(*range.start(), *range.end());
                ch = true;
            }
        }
        let t = ((*v - range.start()) / span).clamp(0.0, 1.0);
        let y = rect.center().y;
        let x = rect.left() + 7.0 + t * (rect.width() - 14.0);
        let p = ui.painter();
        p.rect_filled(Rect::from_min_max(pos2(rect.left(), y - 2.5), pos2(rect.right(), y + 2.5)), 3.0, Color32::from_rgb(58, 66, 73));
        p.rect_filled(Rect::from_min_max(pos2(rect.left(), y - 2.5), pos2(x, y + 2.5)), 3.0, ACCENT);
        p.circle_filled(pos2(x, y), if r.hovered() || r.dragged() || r.has_focus() { 8.0 } else { 7.0 }, ACCENT);
        r.widget_info(|| WidgetInfo::slider(true, *v as f64, label));
    });
    ch
}

pub fn percent(ui: &mut Ui, label: &str, v: &mut f32) -> bool {
    let mut p = (*v * 100.0).round();
    let ch = slider(ui, label, &mut p, 0.0..=100.0, "%");
    if ch {
        *v = p / 100.0;
    }
    ch
}

pub fn check(ui: &mut Ui, label: &str, v: &mut bool) -> bool {
    ui.scope(|ui| {
        ui.visuals_mut().widgets.inactive.bg_fill = if *v { ACCENT } else { BG };
        ui.visuals_mut().widgets.hovered.bg_fill = if *v { Color32::from_rgb(255, 160, 96) } else { RAISED };
        let c = if *v { Color32::from_rgb(26, 16, 6) } else { TEXT };
        let all = &mut ui.visuals_mut().widgets;
        for w in [&mut all.inactive, &mut all.hovered, &mut all.active] {
            w.fg_stroke = Stroke::new(2.0, c);
        }
        ui.checkbox(v, RichText::new(label).color(TEXT)).changed()
    })
    .inner
}

/// A labelled line with a value on the right.
pub fn row(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(Color32::from_rgb(200, 207, 211)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(value).monospace()));
    });
}

pub fn color3(ui: &mut Ui, label: &str, c: &mut [f32; 3]) -> bool {
    ui.horizontal(|ui| {
        let ch = ui.color_edit_button_rgb(c).changed();
        ui.label(label);
        ch
    })
    .inner
}

/// Two or more exclusive choices on one line.
pub fn choice(ui: &mut Ui, list: &[&str], on: usize) -> Option<usize> {
    let w = (ui.available_width() - 6.0 * (list.len() - 1) as f32) / list.len() as f32;
    let mut hit = None;
    ui.horizontal(|ui| {
        for (i, l) in list.iter().enumerate() {
            let (rect, r) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
            let (fill, line, text) = colors(&r, on == i);
            ui.painter().rect(rect.shrink(0.5), 4.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, l, FontId::proportional(13.5), text);
            r.widget_info(|| WidgetInfo::selected(Role::Button, true, on == i, *l));
            if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                hit = Some(i);
            }
        }
    });
    hit
}

/// The shapes of the brush, drawn as they paint.
pub fn brush_forms(ui: &mut Ui, b: &mut crate::terrain::Brush) -> bool {
    use crate::terrain::{Brush, Form};
    let names = [t("Circle"), t("Rectangle"), t("Ellipse"), t("Diamond"), t("Jagged"), t("Rounded jagged")];
    let w = (ui.available_width() - 25.0) / 6.0;
    let mut ch = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (f, name) in Form::ALL.into_iter().zip(names) {
            let (rect, r) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
            let (fill, line, text) = colors(&r, b.form == f);
            let p = ui.painter();
            p.rect(rect.shrink(0.5), 4.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
            let ratio = match f { Form::Rectangle => 0.8, Form::Ellipse => 0.6, _ => 1.0 };
            let shape = Brush { form: f, ratio, seed: 5, ..Brush::new(if f.random() { 12.5 } else { 10.0 }) }.outline(1.0);
            p.add(Shape::closed_line(shape.iter().map(|d| rect.center() + vec2(d.x, d.y)).collect(), Stroke::new(1.4, text)));
            r.widget_info(|| WidgetInfo::selected(Role::Button, true, b.form == f, name));
            if r.on_hover_text(name).on_hover_cursor(CursorIcon::PointingHand).clicked() && b.form != f {
                b.form = f;
                ch = true;
            }
        }
    });
    ui.add_space(4.0);
    ch
}


/// The six symmetry buttons.
pub fn symmetry(ui: &mut Ui, sym: &mut crate::sym::Sym) -> bool {
    use crate::sym::Sym;
    let w = (ui.available_width() - 25.0) / 6.0;
    let mut ch = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for s in Sym::ALL {
            let (rect, r) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
            let (fill, line, text) = colors(&r, *sym == s);
            let p = ui.painter();
            p.rect(rect.shrink(0.5), 4.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
            let b = Rect::from_center_size(rect.center(), Vec2::splat(18.0));
            let st = Stroke::new(1.4, text);
            p.rect_stroke(b, 1.0, st, StrokeKind::Middle);
            let (v, h) = ([b.center_top(), b.center_bottom()], [b.left_center(), b.right_center()]);
            match s {
                Sym::None => {}
                Sym::MirrorX => drop(p.line_segment(v, st)),
                Sym::MirrorZ => drop(p.line_segment(h, st)),
                Sym::Rot180 => {
                    p.line_segment([b.left_bottom(), b.right_top()], st);
                    p.circle_filled(b.left_top() + vec2(5.0, 5.0), 2.2, text);
                    p.circle_filled(b.right_bottom() - vec2(5.0, 5.0), 2.2, text);
                }
                Sym::Quad => {
                    p.line_segment(v, st);
                    p.line_segment(h, st);
                }
                Sym::Diagonal => drop(p.line_segment([b.left_bottom(), b.right_top()], st)),
            }
            r.widget_info(|| WidgetInfo::selected(Role::Button, true, *sym == s, sym_name(s)));
            if r.on_hover_text(sym_name(s)).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                ch = *sym != s;
                *sym = s;
            }
        }
    });
    note(ui, sym_name(*sym));
    ch
}

pub fn sym_name(s: crate::sym::Sym) -> &'static str {
    use crate::sym::Sym::*;
    match s {
        None => t("No symmetry"),
        MirrorX => t("East–west mirror"),
        MirrorZ => t("North–south mirror"),
        Rot180 => t("180° rotation"),
        Quad => t("Four corners"),
        Diagonal => t("Diagonal"),
    }
}

/// Draws a model as a small picture for the feature picker.
pub fn thumbnail(m: &crate::models::Model, size: usize) -> ColorImage {
    use glam::Vec3;
    let (lo, hi) = m.mesh.bounds();
    let mid = (lo + hi) / 2.0;
    let (s, c) = 0.6f32.sin_cos();
    let turn = |p: Vec3| {
        let p = p - mid;
        let (x, z) = (p.x * c - p.z * s, p.x * s + p.z * c);
        // look slightly down
        Vec3::new(x, p.y * 0.94 - z * 0.34, z * 0.94 + p.y * 0.34)
    };
    let pts: Vec<Vec3> = m.mesh.v.iter().map(|v| turn(v.p.into())).collect();
    let (a, b) = pts.iter().fold((Vec3::MAX, Vec3::MIN), |a, p| (a.0.min(*p), a.1.max(*p)));
    let n = size as f32;
    // small models stay a little smaller, so that sizes can be told apart
    let k = n * 0.92 / (b.x - a.x).max(b.y - a.y).max(1e-3);
    let mut px = vec![Color32::TRANSPARENT; size * size];
    let mut depth = vec![f32::MIN; size * size];
    let scr: Vec<Vec3> = pts.iter().map(|p| Vec3::new((p.x - (a.x + b.x) / 2.0) * k + n / 2.0, n * 0.96 - (p.y - a.y) * k, p.z)).collect();
    let light = Vec3::new(-0.45, 0.8, 0.5).normalize();
    for f in m.mesh.i.as_chunks::<3>().0 {
        let [i, j, l] = [f[0] as usize, f[1] as usize, f[2] as usize];
        let (p, q, r) = (scr[i], scr[j], scr[l]);
        let area = (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
        if area.abs() < 1e-4 {
            continue;
        }
        let (x0, x1) = (p.x.min(q.x).min(r.x).max(0.0) as usize, (p.x.max(q.x).max(r.x) + 1.0).clamp(0.0, n) as usize);
        let (y0, y1) = (p.y.min(q.y).min(r.y).max(0.0) as usize, (p.y.max(q.y).max(r.y) + 1.0).clamp(0.0, n) as usize);
        for y in y0..y1 {
            for x in x0..x1 {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let u = ((q.x - fx) * (r.y - fy) - (q.y - fy) * (r.x - fx)) / area;
                let v = ((r.x - fx) * (p.y - fy) - (r.y - fy) * (p.x - fx)) / area;
                let w = 1.0 - u - v;
                if u < 0.0 || v < 0.0 || w < 0.0 {
                    continue;
                }
                let z = p.z * u + q.z * v + r.z * w;
                if z <= depth[y * size + x] {
                    continue;
                }
                let (va, vb, vc) = (&m.mesh.v[i], &m.mesh.v[j], &m.mesh.v[l]);
                let col = match &m.skin {
                    Some(s) => {
                        let uv: [f32; 2] = std::array::from_fn(|k| (va.uv[k] * u + vb.uv[k] * v + vc.uv[k] * w).rem_euclid(1.0));
                        s.get_pixel(((uv[0] * s.width() as f32) as u32).min(s.width() - 1), ((uv[1] * s.height() as f32) as u32).min(s.height() - 1)).0
                    }
                    None => [150, 146, 138, 255],
                };
                if col[3] < 128 {
                    continue;
                }
                let nn = Vec3::from(va.n) * u + Vec3::from(vb.n) * v + Vec3::from(vc.n) * w;
                let nn = Vec3::new(nn.x * c - nn.z * s, nn.y, nn.x * s + nn.z * c).normalize_or_zero();
                let l = 0.55 + 0.75 * nn.dot(light).max(0.0);
                depth[y * size + x] = z;
                px[y * size + x] = Color32::from_rgb((col[0] as f32 * l).min(255.0) as u8, (col[1] as f32 * l).min(255.0) as u8, (col[2] as f32 * l).min(255.0) as u8);
            }
        }
    }
    ColorImage::new([size, size], px)
}

pub fn modal<R>(ctx: &egui::Context, id: &str, heading: &str, width: f32, add: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let r = Modal::new(Id::unique(id)).frame(Frame::popup(&ctx.global_style()).inner_margin(24.0).corner_radius(8.0)).show(ctx, |ui| {
        ui.set_width(width);
        ui.label(RichText::new(heading).font(title(25.0)));
        ui.add_space(8.0);
        add(ui)
    });
    let close = r.should_close();
    (r.inner, close)
}
