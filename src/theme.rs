//! Colours, fonts and the few custom controls of the desktop window.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};

use crate::job::Task;

pub const BG: Color32 = Color32::from_rgb(244, 245, 250);
pub const CARD: Color32 = Color32::WHITE;
pub const TEXT: Color32 = Color32::from_rgb(28, 30, 44);
pub const MUTED: Color32 = Color32::from_rgb(110, 114, 134);
pub const LINE: Color32 = Color32::from_rgb(224, 226, 236);
pub const ACCENT: Color32 = Color32::from_rgb(91, 76, 240);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(238, 236, 254);
pub const GREEN: Color32 = Color32::from_rgb(22, 163, 98);
pub const RED: Color32 = Color32::from_rgb(200, 50, 60);

pub fn install(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    // The system's own font makes it look at home; egui's built-in one is the fallback.
    let system = [
        "/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        "C:\\Windows\\Fonts\\segoeui.ttf",
    ];
    if let Some(bytes) = system.iter().find_map(|p| std::fs::read(p).ok()) {
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("system".into(), egui::FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "system".into());
        ctx.set_fonts(fonts);
    }
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(10.0, 10.0);
        s.spacing.button_padding = vec2(16.0, 9.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.slider_width = 300.0;
        s.spacing.slider_rail_height = 6.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.extreme_bg_color = Color32::from_rgb(232, 233, 242);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.corner_radius = CornerRadius::same(8);
        }
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(236, 237, 244);
        v.widgets.inactive.bg_fill = Color32::from_rgb(214, 216, 230);
        v.widgets.hovered.weak_bg_fill = ACCENT_SOFT;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    });
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).color(MUTED).size(13.0)
}

pub fn primary(ui: &mut Ui, text: &str, width: f32, enabled: bool) -> Response {
    let button = egui::Button::new(RichText::new(text).size(16.0).color(Color32::WHITE))
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10))
        .min_size(vec2(width, 46.0));
    ui.add_enabled(enabled, button)
}

/// A row of choices of which one is on.
pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, label: &str, now: &mut T, choices: &[(T, String)]) {
    ui.horizontal(|ui| {
        ui.add_sized([64.0, 30.0], egui::Label::new(muted(label)));
        for (value, name) in choices {
            let on = *now == *value;
            let text = RichText::new(name).color(if on { Color32::WHITE } else { TEXT });
            let mut button = egui::Button::new(text).min_size(vec2(84.0, 32.0));
            if on {
                button = button.fill(ACCENT);
            }
            if ui.add(button).clicked() {
                *now = *value;
            }
        }
    });
}

/// A clickable tile: picture, name.
pub fn tile(ui: &mut Ui, task: Task, selected: bool, enabled: bool, size: Vec2) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, task.label()));
    let hot = enabled && response.hovered();
    let (fill, border, ink) = match (enabled, selected, hot) {
        (false, ..) => (BG, LINE, Color32::from_rgb(180, 183, 198)),
        (true, true, _) => (ACCENT_SOFT, ACCENT, ACCENT),
        (true, false, true) => (CARD, ACCENT, TEXT),
        (true, false, false) => (CARD, LINE, TEXT),
    };
    let width = if selected { 2.0 } else { 1.0 };
    ui.painter().rect(
        rect,
        CornerRadius::same(12),
        fill,
        Stroke::new(width, border),
        StrokeKind::Inside,
    );
    icon(ui.painter(), pos2(rect.center().x, rect.top() + 28.0), task, ink);
    ui.painter().text(
        pos2(rect.center().x, rect.bottom() - 18.0),
        Align2::CENTER_CENTER,
        task.label(),
        FontId::proportional(13.0),
        ink,
    );
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Small line drawings, so nothing depends on an icon font.
fn icon(p: &egui::Painter, c: egui::Pos2, task: Task, ink: Color32) {
    let s = Stroke::new(2.0, ink);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let line = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([at(a.0, a.1), at(b.0, b.1)], s);
    };
    let frame = |w: f32, h: f32| {
        p.rect_stroke(
            Rect::from_center_size(c, vec2(w, h)),
            CornerRadius::same(4),
            s,
            StrokeKind::Middle,
        );
    };
    let word = |w: &str| {
        frame(32.0, 22.0);
        p.text(c, Align2::CENTER_CENTER, w, FontId::proportional(10.0), ink);
    };
    match task {
        // Two arrows pointing at each other.
        Task::Compress => {
            for d in [-1.0, 1.0] {
                line((d * 14.0, d * 14.0), (d * 4.0, d * 4.0));
                line((d * 4.0, d * 4.0), (d * 11.0, d * 4.0));
                line((d * 4.0, d * 4.0), (d * 4.0, d * 11.0));
            }
        }
        // Scissors.
        Task::Trim => {
            for y in [-7.0, 7.0] {
                p.circle_stroke(at(-9.0, y), 4.5, s);
                line((-5.0, y * 0.7), (13.0, -y));
            }
        }
        // A note.
        Task::Audio => {
            p.circle_filled(at(-6.0, 8.0), 4.5, ink);
            p.circle_filled(at(9.0, 5.0), 4.5, ink);
            line((-2.0, 8.0), (-2.0, -10.0));
            line((13.0, 5.0), (13.0, -13.0));
            line((-2.0, -10.0), (13.0, -13.0));
        }
        Task::Mp3 => word("MP3"),
        Task::Wav => word("WAV"),
        Task::Gif => word("GIF"),
        // Two opposite arrows.
        Task::Convert => {
            line((-13.0, -6.0), (13.0, -6.0));
            line((13.0, -6.0), (7.0, -11.0));
            line((13.0, -6.0), (7.0, -1.0));
            line((13.0, 7.0), (-13.0, 7.0));
            line((-13.0, 7.0), (-7.0, 2.0));
            line((-13.0, 7.0), (-7.0, 12.0));
        }
        // A picture.
        Task::Thumb => {
            frame(30.0, 24.0);
            p.circle_filled(at(-6.0, -4.0), 3.0, ink);
            line((-12.0, 9.0), (1.0, -1.0));
            line((1.0, -1.0), (12.0, 9.0));
        }
    }
}

/// A round green tick.
pub fn check(ui: &mut Ui, radius: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(radius * 2.0), Sense::hover());
    let (c, p, s) = (rect.center(), ui.painter(), Stroke::new(radius / 7.0, Color32::WHITE));
    p.circle_filled(c, radius, GREEN);
    let at = |x: f32, y: f32| c + vec2(x, y) * radius;
    p.line_segment([at(-0.42, 0.02), at(-0.12, 0.32)], s);
    p.line_segment([at(-0.12, 0.32), at(0.45, -0.28)], s);
}
