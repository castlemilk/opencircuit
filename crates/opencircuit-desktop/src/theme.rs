//! The OpenCircuit look for egui: fonts, style and the small set of controls the app is built from.
//! Colours and sizes come from `tokens`, which is generated from the same file as the web studio's.
use crate::icons::{self, Icon};
use crate::tokens::*;
use eframe::egui::{
    self, epaint::PathStroke, pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Margin, Painter, Pos2, Rect, Response,
    RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};
use std::sync::Arc;

pub fn strong_family() -> FontFamily {
    FontFamily::Name("strong".into())
}
pub fn face(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn strong(size: f32) -> FontId {
    FontId::new(size, strong_family())
}
pub fn figures(size: f32) -> FontId {
    FontId::monospace(size)
}
pub fn hairline() -> Stroke {
    Stroke::new(HAIRLINE, LINE)
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    };
    add("oc-sans", include_bytes!("../assets/opencircuit-sans-regular.ttf"));
    add("oc-strong", include_bytes!("../assets/opencircuit-sans-strong.ttf"));
    add("oc-mono", include_bytes!("../assets/opencircuit-mono-regular.ttf"));
    // egui's own fonts stay behind ours, for any sign ours don't have.
    let spare = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "oc-sans".into());
    fonts.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "oc-mono".into());
    let mut heavy = vec!["oc-strong".to_string()];
    heavy.extend(spare);
    fonts.families.insert(strong_family(), heavy);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = GROUND;
    v.window_fill = RAISED;
    v.window_stroke = Stroke::new(HAIRLINE, EDGE);
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    v.extreme_bg_color = RAISED;
    v.faint_bg_color = PANEL;
    v.code_bg_color = PANEL;
    v.hyperlink_color = INK;
    v.warn_fg_color = CAUTION;
    v.error_fg_color = FAULT;
    v.selection.bg_fill = INK;
    v.selection.stroke = Stroke::new(1.0_f32, ON_INK);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 0.42 };
    let r = CornerRadius::same(RADIUS as u8);
    let set = |w: &mut egui::style::WidgetVisuals, bg: Color32, line: Color32, fg: Color32| {
        w.bg_fill = bg;
        w.weak_bg_fill = bg;
        w.bg_stroke = Stroke::new(HAIRLINE, line);
        w.fg_stroke = Stroke::new(1.0_f32, fg);
        w.corner_radius = r;
        w.expansion = 0.0;
    };
    set(&mut v.widgets.noninteractive, PANEL, LINE, INK_2);
    set(&mut v.widgets.inactive, RAISED, Color32::TRANSPARENT, INK);
    set(&mut v.widgets.hovered, HOVER, EDGE, INK);
    set(&mut v.widgets.active, LINE, INK, INK);
    set(&mut v.widgets.open, HOVER, EDGE, INK);
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles = [
            (Small, face(TEXT_SMALL)),
            (Body, face(TEXT_UI)),
            (Button, face(TEXT_UI)),
            (Heading, strong(TEXT_BODY)),
            (Monospace, figures(TEXT_SMALL)),
        ]
        .into();
        s.drag_value_text_style = Monospace;
        s.spacing.item_spacing = vec2(SPACE_2, SPACE_1 + 2.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size = vec2(CONTROL, ROW);
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.interaction.selectable_labels = false;
    });
}

/// The board outline every OpenCircuit surface shares: square, with pin 1 marked by one cut corner.
pub fn pin1(rect: Rect, cut: f32) -> Vec<Pos2> {
    vec![
        pos2(rect.left() + cut, rect.top()),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        pos2(rect.left(), rect.top() + cut),
    ]
}

pub fn fill_pin1(p: &Painter, rect: Rect, cut: f32, fill: Color32) {
    p.add(Shape::convex_polygon(pin1(rect, cut), fill, Stroke::NONE));
}

pub fn draw_icon(p: &Painter, icon: Icon, rect: Rect, colour: Color32) {
    let k = rect.width() / 16.0;
    let map = |pts: &[[f32; 2]]| -> Vec<Pos2> { pts.iter().map(|a| rect.min + vec2(a[0], a[1]) * k).collect() };
    for (closed, pts) in icon.lines {
        let stroke = PathStroke::new(1.5 * k, colour);
        p.add(if *closed { Shape::closed_line(map(pts), stroke) } else { Shape::line(map(pts), stroke) });
    }
    for (_, pts) in icon.fills {
        p.add(Shape::convex_polygon(map(pts), colour, Stroke::NONE));
    }
}

/// The mark: an open ring with a pad waiting in the gap. `closed` runs from 0 to 1 as the circuit closes.
pub fn draw_mark(p: &Painter, rect: Rect, colour: Color32, closed: f32) {
    let k = rect.width() / 60.0;
    let at = |x: f32, y: f32| rect.min + vec2(x - 3.0, y - 4.0) * k;
    let gap = 7.5 * (1.0 - closed.clamp(0.0, 1.0));
    let ring = [
        (54.0, 32.0 - gap),
        (54.0, 22.85),
        (41.15, 10.0),
        (22.85, 10.0),
        (10.0, 22.85),
        (10.0, 41.15),
        (22.85, 54.0),
        (41.15, 54.0),
        (54.0, 41.15),
        (54.0, 32.0 + gap),
    ];
    p.add(Shape::line(ring.iter().map(|&(x, y)| at(x, y)).collect(), PathStroke::new(8.0 * k, colour)));
    p.circle_filled(at(54.0, 32.0), 5.6 * k, colour);
}

fn grounds(ui: &Ui, r: &Response, on: bool, quiet: bool) -> (Color32, Color32) {
    if !ui.is_enabled() {
        return (Color32::TRANSPARENT, INK_3);
    }
    match (on, r.is_pointer_button_down_on(), r.hovered(), quiet) {
        (true, ..) => (INK, ON_INK),
        (_, true, ..) => (LINE, INK),
        (_, _, true, _) => (HOVER, INK),
        (_, _, _, true) => (Color32::TRANSPARENT, INK_2),
        _ => (RAISED, INK),
    }
}

fn focus_ring(ui: &Ui, r: &Response) {
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect, 0.0, Stroke::new(2.0_f32, INK), StrokeKind::Inside);
    }
}

fn named(r: Response, name: &str, on: bool) -> Response {
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name));
    r
}

/// A square button with only an icon. The words show on hover and are read out.
pub fn icon_button(ui: &mut Ui, icon: Icon, says: &str, on: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(CONTROL), Sense::click());
    let (bg, fg) = grounds(ui, &r, on, true);
    ui.painter().rect_filled(rect, RADIUS, bg);
    draw_icon(ui.painter(), icon, Rect::from_center_size(rect.center(), Vec2::splat(16.0)), fg);
    focus_ring(ui, &r);
    named(r, says, on).on_hover_text(says)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Weight {
    /// The one main act in a view.
    Main,
    Plain,
    Bare,
}

pub fn button(ui: &mut Ui, icon: Option<Icon>, words: &str, weight: Weight) -> Response {
    let ink = |c| ui.painter().layout_no_wrap(words.to_string(), if weight == Weight::Main { strong(TEXT_UI) } else { face(TEXT_UI) }, c);
    let size = ink(INK).size();
    let pad = if weight == Weight::Main { 14.0 } else { 10.0 };
    let lead = if icon.is_some() { 22.0 } else { 0.0 };
    let (rect, r) = ui.allocate_exact_size(vec2(size.x + lead + pad * 2.0, CONTROL), Sense::click());
    let (mut bg, mut fg) = grounds(ui, &r, false, weight == Weight::Bare);
    if weight == Weight::Main && ui.is_enabled() {
        (bg, fg) = (if r.hovered() { LIVE } else { INK }, ON_INK);
        fill_pin1(ui.painter(), rect, PIN1, bg);
    } else {
        ui.painter().rect_filled(rect, RADIUS, bg);
    }
    if let Some(i) = icon {
        draw_icon(ui.painter(), i, Rect::from_center_size(pos2(rect.left() + pad + 8.0, rect.center().y), Vec2::splat(16.0)), fg);
    }
    let g = ui.painter().layout_no_wrap(words.to_string(), if weight == Weight::Main { strong(TEXT_UI) } else { face(TEXT_UI) }, fg);
    ui.painter().galley(pos2(rect.left() + pad + lead, rect.center().y - g.size().y * 0.5), g, fg);
    focus_ring(ui, &r);
    named(r, words, false)
}

/// One of a few. Returns true when the choice changes. With `tight`, only the chosen one shows its words.
pub fn segments<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, choices: &[(T, Icon, &str)], tight: bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        let count = choices.len();
        let back = ui.layout().prefer_right_to_left();
        for n in 0..count {
            let i = if back { count - 1 - n } else { n };
            let (choice, icon, words) = choices[i];
            let on = *value == choice;
            let show = !tight || on;
            let g = ui.painter().layout_no_wrap(words.to_string(), face(TEXT_UI), INK);
            let w = if show { g.size().x + 46.0 } else { CONTROL + 6.0 };
            let (rect, r) = ui.allocate_exact_size(vec2(w, CONTROL), Sense::click());
            let (bg, fg) = grounds(ui, &r, on, false);
            fill_pin1(ui.painter(), rect, if i == 0 { PIN1 } else { 0.0 }, bg);
            let x = if show { rect.left() + 20.0 } else { rect.center().x };
            draw_icon(ui.painter(), icon, Rect::from_center_size(pos2(x, rect.center().y), Vec2::splat(16.0)), fg);
            if show {
                let g = ui.painter().layout_no_wrap(words.to_string(), face(TEXT_UI), fg);
                ui.painter().galley(pos2(rect.left() + 34.0, rect.center().y - g.size().y * 0.5), g, fg);
            }
            focus_ring(ui, &r);
            if named(r, words, on).on_hover_text(words).clicked() && !on {
                *value = choice;
                changed = true;
            }
        }
    });
    changed
}

/// Tabs along the top of a dock: words, with a white bar under the open one. With `tight`, only the open one shows its words.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, choices: &[(T, Icon, &str)], tight: bool) {
    ui.spacing_mut().item_spacing.x = 0.0;
    for &(choice, icon, words) in choices {
        let on = *value == choice;
        let show = on || !tight;
        let g = ui.painter().layout_no_wrap(words.to_string(), face(TEXT_UI), INK);
        let (rect, r) = ui.allocate_exact_size(vec2(if show { g.size().x + 46.0 } else { 40.0 }, 34.0), Sense::click());
        let fg = if on || r.hovered() { INK } else { INK_3 };
        draw_icon(ui.painter(), icon, Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(14.0)), fg);
        if show {
            let g = ui.painter().layout_no_wrap(words.to_string(), face(TEXT_UI), fg);
            ui.painter().galley(pos2(rect.left() + 34.0, rect.center().y - g.size().y * 0.5), g, fg);
        }
        if on {
            ui.painter().rect_filled(Rect::from_min_max(pos2(rect.left() + 10.0, rect.bottom() - 2.0), rect.right_bottom() - vec2(10.0, 0.0)), 0.0, INK);
        }
        focus_ring(ui, &r);
        let r = named(r, words, on);
        let r = if show { r } else { r.on_hover_text(words) };
        if r.clicked() {
            *value = choice;
        }
    }
    ui.spacing_mut().item_spacing.x = SPACE_2;
}

/// A panel's head: what it holds, and how many.
pub fn head(ui: &mut Ui, title: &str, count: Option<usize>) {
    ui.horizontal(|ui| {
        ui.set_height(30.0);
        ui.label(RichText::new(title).font(strong(TEXT_UI)).color(INK));
        if let Some(n) = count {
            ui.label(RichText::new(n.to_string()).font(figures(TEXT_SMALL)).color(INK_3));
        }
    });
}

pub fn rule(ui: &mut Ui) {
    ui.add_space(SPACE_2);
    let w = ui.available_rect_before_wrap();
    let y = w.top();
    let full = ui.clip_rect().x_range();
    ui.painter().hline(full, y, hairline());
    ui.add_space(SPACE_1);
}

pub fn note(ui: &mut Ui, words: impl Into<String>) {
    ui.label(RichText::new(words.into()).font(face(TEXT_SMALL)).color(INK_3));
}

/// A live figure: small label over a large value, unit after it.
pub fn readout(ui: &mut Ui, width: f32, label: &str, value: &str, unit: &str, colour: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    let p = ui.painter();
    p.text(rect.left_top() + vec2(0.0, 1.0), Align2::LEFT_TOP, label, face(TEXT_MICRO), INK_3);
    let r = p.text(rect.left_bottom() - vec2(0.0, 0.0), Align2::LEFT_BOTTOM, value, figures(16.0), colour);
    p.text(pos2(r.right() + 4.0, rect.bottom() - 2.0), Align2::LEFT_BOTTOM, unit, figures(TEXT_MICRO), INK_3);
}

/// A labelled row: the name on the left, the control filling the rest.
pub fn field<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.set_height(CONTROL);
        let (rect, _) = ui.allocate_exact_size(vec2(84.0, CONTROL), Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, label, face(TEXT_SMALL), INK_2);
        add(ui)
    })
    .inner
}

pub fn text_field(ui: &mut Ui, text: &mut String, width: f32) -> Response {
    let w = if width > 0.0 { width } else { ui.available_width() };
    ui.add(egui::TextEdit::singleline(text).font(figures(TEXT_SMALL)).margin(Margin::symmetric(8, 6)).desired_width(w - 16.0))
}

/// A contact that opens and closes, with what it does beside it. An optional colour ties it to a layer or a net.
pub fn switch(ui: &mut Ui, on: &mut bool, words: &str, tail: &str, metal: Option<Color32>) -> bool {
    let (rect, mut r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let p = ui.painter();
    if r.hovered() {
        p.rect_filled(rect.expand2(vec2(6.0, 0.0)), RADIUS, HOVER);
    }
    let mut x = rect.left();
    if let Some(c) = metal {
        let s = Rect::from_center_size(pos2(x + 5.0, rect.center().y), Vec2::splat(10.0));
        if *on {
            p.rect_filled(s, 0.0, c);
        } else {
            p.rect_stroke(s, 0.0, Stroke::new(1.0_f32, c), StrokeKind::Inside);
        }
        x += 20.0;
    }
    p.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, words, face(TEXT_SMALL), if *on { INK } else { INK_2 });
    let t = ui.ctx().animate_bool_with_time(r.id, *on, 0.12);
    let track = Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y), vec2(30.0, 16.0));
    p.rect_filled(track, 0.0, if *on { INK } else { RAISED });
    if !*on {
        p.rect_stroke(track, 0.0, Stroke::new(1.0_f32, EDGE), StrokeKind::Inside);
    }
    p.rect_filled(
        Rect::from_min_size(pos2(track.left() + 3.0 + 14.0 * t, track.top() + 3.0), Vec2::splat(10.0)),
        0.0,
        if *on { ON_INK } else { INK_3 },
    );
    if !tail.is_empty() {
        p.text(pos2(track.left() - 10.0, rect.center().y), Align2::RIGHT_CENTER, tail, figures(TEXT_MICRO), INK_3);
    }
    focus_ring(ui, &r);
    let changed = r.changed();
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, words));
    changed
}

/// A fader: name, travel, and the figure at the end.
pub fn fader(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, words: &str) -> bool {
    let (rect, mut r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click_and_drag());
    let track = Rect::from_min_max(pos2(rect.left() + 92.0, rect.top()), pos2(rect.right() - 44.0, rect.bottom()));
    let (lo, hi) = (*range.start(), *range.end());
    if let Some(p) = r.interact_pointer_pos() {
        let next = lo + ((p.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0) * (hi - lo);
        if next != *value {
            *value = next;
            r.mark_changed();
        }
    }
    if r.has_focus() {
        let d = ui.input(|i| i.key_pressed(egui::Key::ArrowRight) as i32 - i.key_pressed(egui::Key::ArrowLeft) as i32);
        if d != 0 {
            *value = (*value + d as f32 * (hi - lo) * 0.02).clamp(lo, hi);
            r.mark_changed();
        }
    }
    let t = ((*value - lo) / (hi - lo)).clamp(0.0, 1.0);
    let (y, x) = (rect.center().y, track.left() + t * track.width());
    let p = ui.painter();
    p.text(rect.left_center(), Align2::LEFT_CENTER, words, face(TEXT_SMALL), INK_2);
    p.hline(track.x_range(), y, Stroke::new(2.0_f32, LINE));
    p.hline(track.left()..=x, y, Stroke::new(2.0_f32, INK_2));
    let grip = if r.hovered() || r.dragged() { LIVE } else { INK };
    p.rect_filled(Rect::from_center_size(pos2(x, y), vec2(5.0, 14.0)), 0.0, grip);
    p.text(rect.right_center(), Align2::RIGHT_CENTER, format!("{:.2}", *value), figures(TEXT_SMALL), INK);
    focus_ring(ui, &r);
    r.changed()
}

/// A row in a table: cells at fixed places, each with its own colour. White ground when it's the selected one.
pub struct Cell<'a> {
    pub x: f32,
    pub right: bool,
    pub text: &'a str,
    pub colour: Color32,
    pub figures: bool,
}

pub fn row(ui: &mut Ui, on: bool, name: &str, cells: &[Cell<'_>]) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let wide = rect.expand2(vec2(6.0, 0.0));
        if on {
            ui.painter().rect_filled(wide, 0.0, INK);
        } else if r.hovered() {
            ui.painter().rect_filled(wide, 0.0, HOVER);
        }
        for c in cells {
            let at = pos2(rect.left() + c.x * rect.width(), rect.center().y);
            let font = if c.figures { figures(TEXT_SMALL) } else { face(TEXT_SMALL) };
            let align = if c.right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
            ui.painter().text(at, align, c.text, font, if on { ON_INK } else { c.colour });
        }
        focus_ring(ui, &r);
    }
    named(r, name, on)
}

pub fn icon_for(kind: opencircuit_core::ComponentKind) -> Icon {
    use opencircuit_core::ComponentKind as K;
    match kind {
        K::Resistor => icons::RESISTOR,
        K::Capacitor => icons::CAPACITOR,
        K::Inductor => icons::INDUCTOR,
        K::Diode => icons::DIODE,
        K::Led => icons::LED,
        K::MosfetN | K::MosfetP => icons::MOSFET,
        K::BjtNpn => icons::BJT,
        K::OpAmp => icons::OPAMP,
        K::VoltageSource | K::CurrentSource => icons::SOURCE,
        K::Clock => icons::CLOCK,
        K::Switch => icons::SWITCH,
        K::LogicAnd | K::LogicOr | K::LogicXor | K::LogicNand | K::LogicNot => icons::GATE,
        _ => icons::MODULE,
    }
}
