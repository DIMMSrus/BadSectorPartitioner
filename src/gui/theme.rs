//! Дизайн-система: шрифты, палитра, стиль egui (R20, по методике ui-ux-pro-max-skill).
//!
//! База — палитра **File Manager & Transfer** (colors.csv №118) + стиль
//! Flat Design × Minimalism × Soft UI Evolution × Accessible & Ethical:
//! - функциональный синий `#2563EB` (основное действие) + янтарь `#D97706` (внимание);
//! - нейтральные поверхности slate: канва `#F8FAFC`, хром `#F1F5FD`, карточки `#FFFFFF`;
//! - текст ≥ 7:1 (основной) и ≥ 4.5:1 (вторичный/статусы) — WCAG AA;
//! - мягкие тени (Soft UI Evolution: offset 3, blur 14), радиусы 10–16;
//! - у каждого статуса пара «фон 10 % + рамка 30 % + текст AA»
//!   (`*_DARK` + `*_BORDER` + `*_TEXT`), как и в предыдущей системе.

use eframe::egui::{self, Color32, FontFamily, FontId, RichText, Stroke, TextStyle};

// ── поверхности (канва / хром / карточки) ──
pub const BG: Color32 = Color32::from_rgb(0xf8, 0xfa, 0xfc); // канва окна (slate-50)
pub const PANEL: Color32 = Color32::from_rgb(0xf1, 0xf5, 0xfd); // хром сайдбара (muted, тёплый синий)
pub const CARD: Color32 = Color32::from_rgb(0xff, 0xff, 0xff); // карточки первого плана
pub const CARD_HOVER: Color32 = Color32::from_rgb(0xf4, 0xf7, 0xfe); // мягкий отклик строки
pub const INPUT: Color32 = Color32::from_rgb(0xff, 0xff, 0xff); // поля ввода
pub const CONTROL_BG: Color32 = Color32::from_rgb(0xe2, 0xe8, 0xf0); // дорожка слайдера / чекбокс (slate-200)
pub const STROKE: Color32 = Color32::from_rgb(0xe4, 0xea, 0xf3); // граница карточек
pub const STROKE_STRONG: Color32 = Color32::from_rgb(0xc9, 0xd6, 0xee); // граница контролов

// ── текст ──
pub const TEXT: Color32 = Color32::from_rgb(0x0f, 0x17, 0x2a); // основной текст (slate-900, ~17:1)
pub const DIM: Color32 = Color32::from_rgb(0x47, 0x55, 0x69); // вторичный текст (slate-600, ~7.5:1)

// ── акцент (primary — функциональный синий, palette #2563EB) ──
pub const ACCENT: Color32 = Color32::from_rgb(0x25, 0x63, 0xeb); // интерактив/заливка (4.5:1 на белом)
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x1d, 0x4e, 0xd8); // наведение (blue-700)
pub const ACCENT_PRESS: Color32 = Color32::from_rgb(0x1e, 0x40, 0xaf); // нажатие/текст на мягком (8:1)
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0xea, 0xf1, 0xfe); // 10 % выделение (blue-50)
pub const ACCENT_BORDER: Color32 = Color32::from_rgb(0xb9, 0xd0, 0xfa); // 30 % контур выделения

// ── статусы (ui.status.*) ──
pub const OK: Color32 = Color32::from_rgb(0x16, 0xa3, 0x4a); // зелёный — точки/заливки (3.2:1 UI)
pub const OK_TEXT: Color32 = Color32::from_rgb(0x15, 0x80, 0x3d); // текст успеха (green-700, 4.9:1)
pub const OK_DARK: Color32 = Color32::from_rgb(0xf0, 0xfd, 0xf4);
pub const OK_BORDER: Color32 = Color32::from_rgb(0xbb, 0xe8, 0xcb);

pub const WARN: Color32 = Color32::from_rgb(0xd9, 0x77, 0x06); // янтарь — точки/заливки (palette accent)
pub const WARN_TEXT: Color32 = Color32::from_rgb(0xb4, 0x53, 0x09); // текст предупреждения (amber-700, 4.6:1)
pub const WARN_DARK: Color32 = Color32::from_rgb(0xff, 0xf8, 0xeb);
pub const WARN_BORDER: Color32 = Color32::from_rgb(0xf6, 0xdc, 0x9a);

pub const DANGER: Color32 = Color32::from_rgb(0xdc, 0x26, 0x26); // red-600 — кнопки/точки/карта
pub const DANGER_HOVER: Color32 = Color32::from_rgb(0xb9, 0x1c, 0x1c);
pub const DANGER_PRESS: Color32 = Color32::from_rgb(0x99, 0x1b, 0x1b);
pub const DANGER_TEXT: Color32 = Color32::from_rgb(0xb9, 0x1c, 0x1c); // текст на мягком фоне (5.9:1)
pub const DANGER_DARK: Color32 = Color32::from_rgb(0xfe, 0xf2, 0xf2);
pub const DANGER_BORDER: Color32 = Color32::from_rgb(0xf6, 0xc6, 0xc6);

// ── выключенные элементы ──
pub const DISABLED: Color32 = Color32::from_rgb(0xe7, 0xec, 0xf5);
pub const DISABLED_TEXT: Color32 = Color32::from_rgb(0x94, 0xa3, 0xb8); // slate-400

// ── карта диска ──
pub const MAP_OK: Color32 = Color32::from_rgb(0xb4, 0xe8, 0xc8); // отчётливый мягкий зелёный
pub const MAP_UNSCANNED: Color32 = Color32::from_rgb(0xe3, 0xe8, 0xf0); // нейтральный непрочитанный

// ── мягкие тени (Soft UI Evolution) ──
pub fn card_shadow() -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: egui::Vec2::new(0.0, 3.0),
        blur: 14.0,
        spread: 0.0,
        color: Color32::from_black_alpha(16),
    }
}

pub fn modal_shadow() -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: egui::Vec2::new(0.0, 16.0),
        blur: 48.0,
        spread: 0.0,
        color: Color32::from_black_alpha(64),
    }
}

// ── шрифты (Inter + встроенные глифы-стрелки/символы egui как fallback) ──
pub fn init_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let default_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let inter = include_bytes!("../../assets/Inter-Regular.ttf");
    let inter_bold = include_bytes!("../../assets/Inter-SemiBold.ttf");
    fonts
        .font_data
        .insert("inter".into(), egui::FontData::from_owned(inter.to_vec()));
    fonts
        .font_data
        .insert("inter_bold".into(), egui::FontData::from_owned(inter_bold.to_vec()));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "inter".into());
    }
    let bold_fam = fonts.families.entry(FontFamily::Name("bold".into())).or_default();
    bold_fam.push("inter_bold".into());
    for fb in default_prop {
        bold_fam.push(fb);
    }

    ctx.set_fonts(fonts);
    let mut s = egui::Style {
        text_styles: [
            (TextStyle::Small, FontId::new(12.5f32, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(14.0f32, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(14.0f32, FontFamily::Name("bold".into()))),
            (TextStyle::Heading, FontId::new(20.0f32, FontFamily::Name("bold".into()))),
            (TextStyle::Monospace, FontId::new(13.0f32, FontFamily::Monospace)),
        ]
        .into(),
        ..egui::Style::default()
    };
    s.spacing.item_spacing = egui::vec2(12.0, 10.0);
    s.spacing.button_padding = egui::vec2(18.0, 10.0);
    s.spacing.slider_width = 190.0;
    s.spacing.slider_rail_height = 6.0;
    ctx.set_style(s);
}

/// Светлая тема (File Manager × Soft UI Evolution).
pub fn style() -> egui::Visuals {
    let mut v = egui::Visuals::light();
    v.override_text_color = Some(TEXT);
    v.panel_fill = PANEL;
    v.window_fill = CARD;
    v.extreme_bg_color = INPUT;
    v.faint_bg_color = PANEL;
    v.window_rounding = egui::Rounding::same(16.0f32);
    v.window_stroke = Stroke::new(1.0f32, STROKE);
    v.window_highlight_topmost = false;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = CARD;
    w.noninteractive.weak_bg_fill = PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0f32, STROKE);
    w.noninteractive.fg_stroke = Stroke::new(1.0f32, TEXT);
    w.noninteractive.rounding = egui::Rounding::same(8.0f32);

    // Дорожки слайдеров и чекбоксы рисуют `inactive.bg_fill` — он обязан отличаться от CARD (#fff)!
    // Радиус 6 делает чекбокс аккуратным квадратом со скруглением (не путается с круглой радио-меткой).
    w.inactive.bg_fill = CONTROL_BG;
    w.inactive.weak_bg_fill = PANEL;
    w.inactive.bg_stroke = Stroke::new(1.0f32, STROKE_STRONG);
    w.inactive.fg_stroke = Stroke::new(1.5f32, TEXT);
    w.inactive.rounding = egui::Rounding::same(6.0f32);

    w.hovered.bg_fill = Color32::from_rgb(0xdc, 0xe7, 0xfb);
    w.hovered.weak_bg_fill = Color32::from_rgb(0xe9, 0xf0, 0xfd);
    w.hovered.bg_stroke = Stroke::new(1.5f32, ACCENT);
    w.hovered.fg_stroke = Stroke::new(1.5f32, ACCENT);
    w.hovered.rounding = egui::Rounding::same(6.0f32);

    w.active.bg_fill = ACCENT_DARK;
    w.active.weak_bg_fill = ACCENT_DARK;
    w.active.bg_stroke = Stroke::new(1.5f32, ACCENT_PRESS);
    w.active.fg_stroke = Stroke::new(2.0f32, ACCENT_PRESS);
    w.active.rounding = egui::Rounding::same(6.0f32);

    w.open.bg_fill = ACCENT_DARK;
    w.open.weak_bg_fill = ACCENT_DARK;
    w.open.bg_stroke = Stroke::new(1.0f32, ACCENT);
    w.open.fg_stroke = Stroke::new(1.5f32, TEXT);
    w.open.rounding = egui::Rounding::same(6.0f32);

    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.5f32, Color32::WHITE);
    v.slider_trailing_fill = true;
    v
}

/// Применить шрифты и светлую палитру к контексту.
pub fn apply(ctx: &egui::Context) {
    init_fonts(ctx);
    ctx.set_visuals(style());
}

// ── типографика ──

/// Крупный заголовок экрана.
pub fn h1(text: impl Into<String>) -> RichText {
    RichText::new(text.into())
        .size(22.0)
        .family(FontFamily::Name("bold".into()))
        .color(TEXT)
}

/// Полужирный текст произвольного кегля.
pub fn bold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text.into())
        .size(size)
        .family(FontFamily::Name("bold".into()))
        .color(color)
}
