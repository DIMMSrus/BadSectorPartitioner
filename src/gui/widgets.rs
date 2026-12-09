//! Переиспользуемые элементы интерфейса: карточки, кнопки, бейджи, сетка карты диска.

use crate::planner::PartitionPlan;
use crate::scanner::ScanReport;
use eframe::egui::{
    self, Color32, CursorIcon, FontFamily, FontId, InnerResponse, Pos2, Rect, Response, RichText,
    Rounding, Sense, Stroke, Ui, Vec2,
};

use super::theme::{
    self, ACCENT, ACCENT_BORDER, ACCENT_DARK, ACCENT_HOVER, ACCENT_PRESS, BG, CARD, CARD_HOVER,
    CONTROL_BG, DANGER, DANGER_BORDER, DANGER_DARK, DANGER_HOVER, DANGER_PRESS, DANGER_TEXT, DIM,
    DISABLED, DISABLED_TEXT, MAP_OK, MAP_UNSCANNED, OK, OK_BORDER, OK_DARK, OK_TEXT, STROKE,
    STROKE_STRONG, TEXT, WARN, WARN_BORDER, WARN_DARK, WARN_TEXT,
};

/// Полноширинная карточка с заданной заливкой и цветом рамки.
pub fn card_with_stroke<R>(
    ui: &mut Ui,
    fill: Color32,
    border: Color32,
    add: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    let avail = ui.available_width();
    let margin = 16.0;
    egui::Frame::none()
        .fill(fill)
        .rounding(Rounding::same(12.0))
        .stroke(Stroke::new(1.0f32, border))
        .shadow(theme::card_shadow())
        .inner_margin(egui::Margin::same(margin))
        .show(ui, |ui| {
            ui.set_min_width((avail - margin * 2.0).max(0.0));
            add(ui)
        })
}

/// Карточка с фоном и нейтральной рамкой.
pub fn card<R>(ui: &mut Ui, fill: Color32, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    card_with_stroke(ui, fill, STROKE, add)
}

/// Обычная белая карточка во всю ширину колонки.
pub fn card_default<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    card(ui, CARD, add)
}

/// Карточка-предупреждение (семантическая пара WARN_DARK + WARN_BORDER).
pub fn warn_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    card_with_stroke(ui, WARN_DARK, WARN_BORDER, add)
}

/// Карточка-ошибка / опасность (семантическая пара DANGER_DARK + DANGER_BORDER).
pub fn danger_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    card_with_stroke(ui, DANGER_DARK, DANGER_BORDER, add)
}

/// Карточка-успех (семантическая пара OK_DARK + OK_BORDER).
pub fn ok_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    card_with_stroke(ui, OK_DARK, OK_BORDER, add)
}

/// Вторичная (нейтральная контурная) кнопка: «Обновить», «Назад», «Скрипт…»,
/// «Остановить». Главное действие на экране всегда остаётся синим.
pub fn ghost_button(ui: &mut Ui, label: impl Into<egui::WidgetText>) -> Response {
    button_secondary(ui, true, label)
}

/// Сегментный переключатель языка RU|EN (R50): ровные сегменты фиксированного
/// размера, дорожка как у слайдера (CONTROL_BG), активный сегмент — белая
/// «шайба» с синим текстом. Возвращает `Some(new)` — пользователь кликнул
/// неактивный сегмент.
pub fn lang_switch(ui: &mut Ui, current: crate::i18n::Lang) -> Option<crate::i18n::Lang> {
    let (seg_w, seg_h, gap, pad) = (40.0f32, 22.0f32, 2.0f32, 2.0f32);
    let mut chosen = None;
    egui::Frame::none()
        .fill(CONTROL_BG)
        .stroke(Stroke::new(1.0f32, STROKE))
        .rounding(Rounding::same(seg_h * 0.5 + pad))
        .inner_margin(egui::Margin::same(pad))
        .show(ui, |ui| {
            // Внутренний порядок всегда [RU][EN] слева направо, независимо
            // от внешней раскладки (в шапке сайдбара она right-to-left).
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for l in [crate::i18n::Lang::Ru, crate::i18n::Lang::En] {
                    let active = l == current;
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::new(seg_w, seg_h), Sense::click());
                    let id = ui.id().with(("langseg", l.label()));
                    let resp = ui.interact(rect, id, Sense::click());
                    if resp.clicked() && !active {
                        chosen = Some(l);
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let (fill, text) = if active {
                        (CARD, ACCENT_PRESS)
                    } else if resp.hovered() || resp.is_pointer_button_down_on() {
                        (CARD_HOVER, TEXT)
                    } else {
                        (Color32::TRANSPARENT, DIM)
                    };
                    if fill != Color32::TRANSPARENT {
                        ui.painter()
                            .rect_filled(rect, Rounding::same(seg_h * 0.5), fill);
                    }
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        l.label(),
                        FontId::proportional(11.5),
                        text,
                    );
                }
            });
        });
    chosen
}

/// Единая кнопка с состоянием disabled (primary — синяя заливка).
pub fn button_on(ui: &mut Ui, enabled: bool, label: impl Into<egui::WidgetText>) -> Response {
    button_styled(ui, enabled, label, ACCENT, 0.0)
}

/// Полноширинная единая кнопка (для узких карточек сайдбара).
pub fn button_full(ui: &mut Ui, enabled: bool, label: impl Into<egui::WidgetText>) -> Response {
    let w = ui.available_width();
    button_styled(ui, enabled, label, ACCENT, w)
}

/// Та же форма, но красная — только для необратимой записи разметки.
pub fn button_danger_on(
    ui: &mut Ui,
    enabled: bool,
    label: impl Into<egui::WidgetText>,
) -> Response {
    button_styled(ui, enabled, label, DANGER, 0.0)
}

/// Кнопка занятого состояния: анимированный спиннер + текст («Обновление…», «Чтение данных…»).
/// Некликабельна — защищает от двойного запуска долгой операции (UX: Loading Buttons).
pub fn busy_button(ui: &mut Ui, id_salt: &str, label: &str) -> Response {
    let frame = egui::Frame::none()
        .fill(CARD)
        .rounding(Rounding::same(10.0))
        .stroke(Stroke::new(1.0f32, STROKE_STRONG))
        .inner_margin(egui::Margin::symmetric(18.0, 9.0));
    let inner = frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(15.0));
            ui.add_space(7.0);
            ui.label(RichText::new(label).size(14.0).color(TEXT));
        });
    });
    ui.interact(
        inner.response.rect,
        ui.id().with(id_salt),
        Sense::hover(),
    )
}

/// Нейтральная контурная кнопка (white bg + рамка), та же геометрия, что и primary.
pub fn button_secondary(ui: &mut Ui, enabled: bool, label: impl Into<egui::WidgetText>) -> Response {
    let resp = ui
        .scope(|ui| {
            let v = ui.visuals_mut();
            let r = Rounding::same(10.0);
            if enabled {
                v.override_text_color = Some(TEXT);
                v.widgets.inactive.bg_fill = CARD;
                v.widgets.inactive.weak_bg_fill = CARD;
                v.widgets.inactive.bg_stroke = Stroke::new(1.0f32, STROKE_STRONG);
                v.widgets.inactive.fg_stroke = Stroke::new(1.0f32, TEXT);

                v.widgets.hovered.bg_fill = CARD_HOVER;
                v.widgets.hovered.weak_bg_fill = CARD_HOVER;
                v.widgets.hovered.bg_stroke = Stroke::new(1.0f32, ACCENT_BORDER);
                v.widgets.hovered.fg_stroke = Stroke::new(1.0f32, ACCENT_PRESS);

                v.widgets.active.bg_fill = ACCENT_DARK;
                v.widgets.active.weak_bg_fill = ACCENT_DARK;
                v.widgets.active.bg_stroke = Stroke::new(1.0f32, ACCENT_BORDER);
                v.widgets.active.fg_stroke = Stroke::new(1.0f32, ACCENT_PRESS);

                v.widgets.open.bg_fill = CARD_HOVER;
                v.widgets.open.weak_bg_fill = CARD_HOVER;
                v.widgets.open.bg_stroke = Stroke::new(1.0f32, ACCENT_BORDER);
                v.widgets.open.fg_stroke = Stroke::new(1.0f32, ACCENT_PRESS);
            } else {
                v.override_text_color = Some(DISABLED_TEXT);
                for st in [
                    &mut v.widgets.inactive,
                    &mut v.widgets.hovered,
                    &mut v.widgets.active,
                    &mut v.widgets.open,
                ] {
                    st.bg_fill = DISABLED;
                    st.weak_bg_fill = DISABLED;
                    st.bg_stroke = Stroke::new(1.0f32, STROKE_STRONG);
                    st.fg_stroke = Stroke::new(1.0f32, DISABLED_TEXT);
                }
            }
            for st in [
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                st.rounding = r;
            }
            ui.add(
                egui::Button::new(label)
                    .wrap_mode(egui::TextWrapMode::Extend)
                    .min_size(Vec2::new(0.0, 38.0)),
            )
        })
        .inner;
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

fn button_styled(
    ui: &mut Ui,
    enabled: bool,
    label: impl Into<egui::WidgetText>,
    base: Color32,
    min_w: f32,
) -> Response {
    let (hover, press) = if base == DANGER {
        (DANGER_HOVER, DANGER_PRESS)
    } else {
        (ACCENT_HOVER, ACCENT_PRESS)
    };
    let resp = ui
        .scope(|ui| {
            let v = ui.visuals_mut();
            v.override_text_color = Some(if enabled {
                Color32::WHITE
            } else {
                DISABLED_TEXT
            });
            let r = Rounding::same(10.0);
            if enabled {
                // Важно: egui::Button читает `weak_bg_fill` во всех состояниях!
                v.widgets.inactive.bg_fill = base;
                v.widgets.inactive.weak_bg_fill = base;
                v.widgets.inactive.bg_stroke = Stroke::new(1.0f32, press);
                v.widgets.inactive.fg_stroke = Stroke::new(1.0f32, Color32::WHITE);

                v.widgets.hovered.bg_fill = hover;
                v.widgets.hovered.weak_bg_fill = hover;
                v.widgets.hovered.bg_stroke = Stroke::new(1.0f32, press);
                v.widgets.hovered.fg_stroke = Stroke::new(1.0f32, Color32::WHITE);

                v.widgets.active.bg_fill = press;
                v.widgets.active.weak_bg_fill = press;
                v.widgets.active.bg_stroke = Stroke::new(1.0f32, press);
                v.widgets.active.fg_stroke = Stroke::new(1.0f32, Color32::WHITE);

                v.widgets.open.bg_fill = hover;
                v.widgets.open.weak_bg_fill = hover;
                v.widgets.open.bg_stroke = Stroke::new(1.0f32, press);
                v.widgets.open.fg_stroke = Stroke::new(1.0f32, Color32::WHITE);
            } else {
                for st in [
                    &mut v.widgets.inactive,
                    &mut v.widgets.hovered,
                    &mut v.widgets.active,
                    &mut v.widgets.open,
                ] {
                    st.bg_fill = DISABLED;
                    st.weak_bg_fill = DISABLED;
                    st.bg_stroke = Stroke::new(1.0f32, STROKE_STRONG);
                    st.fg_stroke = Stroke::new(1.0f32, DISABLED_TEXT);
                }
            }
            v.widgets.inactive.rounding = r;
            v.widgets.hovered.rounding = r;
            v.widgets.active.rounding = r;
            v.widgets.open.rounding = r;
            ui.add(
                egui::Button::new(label)
                    .wrap_mode(egui::TextWrapMode::Extend)
                    .min_size(Vec2::new(min_w, 38.0)),
            )
        })
        .inner;
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Круглая радио-метка без клиппинга краёв.
pub fn radio_dot(ui: &mut Ui, selected: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::hover());
    let p = ui.painter();
    let c = r.center();
    p.circle_filled(c, 7.5, CARD);
    p.circle_stroke(
        c,
        7.5,
        Stroke::new(
            if selected { 1.8f32 } else { 1.4f32 },
            if selected { ACCENT } else { STROKE_STRONG },
        ),
    );
    if selected {
        p.circle_filled(c, 4.0, ACCENT);
    }
}

/// Насколько фон светлый.
fn is_light(c: Color32) -> bool {
    let [r, g, b, _] = c.to_array();
    (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) > 150.0
}

/// Семантический цветной бейдж с точным оптическим центрированием текста.
pub fn badge_ui(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    let (fg_use, border) = if bg == WARN_DARK {
        (WARN_TEXT, Some(WARN_BORDER))
    } else if bg == OK_DARK {
        (OK_TEXT, Some(OK_BORDER))
    } else if bg == DANGER_DARK {
        (DANGER_TEXT, Some(DANGER_BORDER))
    } else if bg == ACCENT_DARK {
        (ACCENT_PRESS, Some(ACCENT_BORDER))
    } else if is_light(bg) {
        (TEXT, Some(STROKE))
    } else {
        (fg, None)
    };
    let g = ui.fonts(|f| {
        f.layout_no_wrap(
            text.to_string(),
            FontId::new(11.0, FontFamily::Name("bold".into())),
            fg_use,
        )
    });
    let size = Vec2::new(g.size().x + 16.0, (g.size().y + 8.0).max(22.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(6.0), bg);
    if let Some(bc) = border {
        p.rect_stroke(rect.shrink(0.5), Rounding::same(6.0), Stroke::new(1.0, bc));
    }
    let pos = Pos2::new(
        rect.center().x - g.size().x * 0.5,
        rect.center().y - g.size().y * 0.5,
    );
    p.galley(pos, g, fg_use);
}

/// Полоса прогресса.
pub fn progress_bar(ui: &mut Ui, frac: f32, fill: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(5.0), CONTROL_BG);
    let w = rect.width() * frac.clamp(0.0, 1.0);
    if w > 1.5 {
        let r = Rect::from_min_size(rect.min, Vec2::new(w.max(6.0).min(rect.width()), rect.height()));
        painter.rect_filled(r, Rounding::same(5.0), fill);
    }
}

/// Карта поверхности диска — сетка квадратиков-ячеек (как в дефрагментаторе):
/// каждый квадрат = участок LBA, при наведении — мгновенный тултип.
pub fn disk_map(ui: &mut Ui, report: &ScanReport, height: f32, lang: crate::i18n::Lang) {
    let width = ui.available_width();
    let well_h = height + 12.0;
    let (outer, resp) = ui.allocate_exact_size(Vec2::new(width, well_h), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(outer, Rounding::same(8.0), BG);
    painter.rect_stroke(outer.shrink(0.5), Rounding::same(8.0), Stroke::new(1.0, STROKE));

    let rect = outer.shrink(8.0);
    const SIDE: f32 = 9.0;
    const GAP: f32 = 1.5;
    let step = SIDE + GAP;
    let cols = ((rect.width() / step).floor() as usize).max(1);
    let rows = ((rect.height() / step).floor() as usize).max(1);
    let cells = cols * rows;

    let grid_w = cols as f32 * SIDE + cols.saturating_sub(1) as f32 * GAP;
    let grid_h = rows as f32 * SIDE + rows.saturating_sub(1) as f32 * GAP;
    let origin = Pos2::new(
        rect.center().x - grid_w / 2.0,
        rect.center().y - grid_h / 2.0,
    );

    let total = report.total_sectors.max(1);
    // 0 = не прочитано, 1 = прочитано, 2 = медленный, 3 = битый
    let mut st = vec![0u8; cells];
    let cell_of = |lba: u64| -> usize {
        (((lba as u128) * (cells as u128)) / (total as u128)) as usize
    };
    for &lba in report.bad_sectors.iter().take(3_000_000) {
        let i = cell_of(lba);
        if i < cells {
            st[i] = st[i].max(3);
        }
    }
    for &lba in report.slow_sectors.iter().take(3_000_000) {
        let i = cell_of(lba);
        if i < cells {
            st[i] = st[i].max(2);
        }
    }
    let frontier = report.next_lba.min(total);
    for i in 0..cells {
        let cell_start = (i as u64 * total) / cells as u64;
        if cell_start < frontier && st[i] == 0 {
            st[i] = 1;
        }
    }

    let colors = [MAP_UNSCANNED, MAP_OK, WARN, DANGER];
    for i in 0..cells {
        let c = (i % cols) as f32;
        let r = (i / cols) as f32;
        let cell = Rect::from_min_size(
            Pos2::new(origin.x + c * step, origin.y + r * step),
            Vec2::new(SIDE, SIDE),
        );
        painter.rect_filled(cell, Rounding::same(2.0), colors[st[i] as usize]);
    }

    if let Some(pos) = resp.hover_pos() {
        if pos.x >= origin.x
            && pos.y >= origin.y
            && pos.x < origin.x + grid_w
            && pos.y < origin.y + grid_h
        {
            let c = ((pos.x - origin.x) / step) as usize;
            let r = ((pos.y - origin.y) / step) as usize;
            let i = (r * cols + c).min(cells - 1);
            let s = (i as u64 * total) / cells as u64;
            let e = (((i as u128 + 1) * total as u128 / cells as u128) as u64)
                .saturating_sub(1)
                .max(s);
            let status = match st[i] {
                3 => "битый",
                2 => crate::i18n::S::map_status(lang, 2),
                1 => crate::i18n::S::map_status(lang, 1),
                _ => crate::i18n::S::map_status(lang, 0),
            };
            resp.on_hover_text(format!("LBA {} … {} · {}", grp(s), grp(e), status));
        }
    }
}

/// Легенда под картой.
pub fn map_legend(ui: &mut Ui, lang: crate::i18n::Lang) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        swatch_label(ui, MAP_OK, crate::i18n::S::legend_map_healthy(lang));
        swatch_label(ui, WARN, crate::i18n::S::legend_map_slow(lang));
        swatch_label(ui, DANGER, crate::i18n::S::legend_map_bad(lang));
        swatch_label(ui, MAP_UNSCANNED, crate::i18n::S::legend_map_unread(lang));
    });
}

/// Элемент легенды с чёткой цветной меткой (видна даже для светлых тонов).
pub fn swatch_label(ui: &mut Ui, color: Color32, text: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(11.0, 11.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(3.0), color);
    if is_light(color) {
        p.rect_stroke(rect.shrink(0.5), Rounding::same(3.0), Stroke::new(1.0, STROKE_STRONG));
    }
    ui.label(RichText::new(text).size(12.5).color(DIM));
    ui.add_space(8.0);
}

/// Визуальная раскладка разделов диска.
pub fn layout_bar(ui: &mut Ui, plan: &PartitionPlan, height: f32, lang: crate::i18n::Lang) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(8.0), MAP_UNSCANNED);
    painter.rect_stroke(rect.shrink(0.5), Rounding::same(8.0), Stroke::new(1.0, STROKE));

    let total = plan.total_sectors.max(1) as f64;
    let mut segments: Vec<(u64, u64, Color32, String)> = Vec::new();
    for p in &plan.partitions {
        segments.push((
            p.start_lba,
            p.end_lba,
            ACCENT,
            format!(
                "{} · {}",
                p.label,
                crate::i18n::S::size_l(lang, &fmt_size_dec(p.size_mib.saturating_mul(1_048_576)))
            ),
        ));
    }
    for s in &plan.skipped {
        segments.push((
            s.start_lba,
            s.end_lba,
            DANGER,
            format!(
                "{} · {} · {}",
                if lang == crate::i18n::Lang::En { "skip" } else { "пропуск" },
                crate::i18n::S::size_l(lang, &fmt_size_dec(s.size_mib.saturating_mul(1_048_576))),
                if lang == crate::i18n::Lang::En && !s.reason_en.is_empty() {
                    s.reason_en.as_str()
                } else {
                    s.reason.as_str()
                }
            ),
        ));
    }
    segments.sort_by_key(|s| s.0);

    let inner = rect.shrink(4.0);
    for (start, end, color, tip) in &segments {
        let x1 = inner.min.x + (*start as f64 / total) as f32 * inner.width();
        let x2 = inner.min.x + ((*end as f64 + 1.0) / total) as f32 * inner.width();
        let w = (x2 - x1).max(2.0);
        let r = Rect::from_min_size(Pos2::new(x1, inner.min.y), Vec2::new(w, inner.height()));
        painter.rect_filled(r, Rounding::same(5.0), *color);
        if *color == ACCENT && w > 96.0 {
            let name = tip.split(" · ").next().unwrap_or("");
            let g = ui.fonts(|f| {
                f.layout_no_wrap(
                    name.to_string(),
                    FontId::new(12.5, FontFamily::Name("bold".into())),
                    Color32::WHITE,
                )
            });
            painter.galley(r.center() - g.size() * 0.5, g, Color32::WHITE);
        }
        let resp = ui.interact(r, ui.id().with(("seg", *start, *end)), Sense::hover());
        resp.on_hover_text(tip);
    }
}

/// Равномерный ряд KPI-карточек во всю ширину контейнера (без рваного правого края).
pub fn stat_grid(ui: &mut Ui, items: &[(&str, String, Color32)]) {
    if items.is_empty() {
        return;
    }
    let n = items.len();
    let gap = 12.0f32;
    let avail = ui.available_width();
    let col_w = ((avail - gap * (n.saturating_sub(1) as f32)) / n as f32).max(90.0);
    let card_h = 74.0f32;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (label, value, color) in items {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(col_w, card_h), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, Rounding::same(12.0), CARD);
            p.rect_stroke(rect.shrink(0.5), Rounding::same(12.0), Stroke::new(1.0, STROKE));

            let lbl_g = ui.fonts(|f| {
                f.layout_no_wrap(
                    (*label).to_string(),
                    FontId::new(12.0, FontFamily::Proportional),
                    DIM,
                )
            });
            p.galley(Pos2::new(rect.min.x + 16.0, rect.min.y + 13.0), lbl_g, DIM);

            let val_g = ui.fonts(|f| {
                f.layout_no_wrap(
                    value.clone(),
                    FontId::new(22.0, FontFamily::Name("bold".into())),
                    *color,
                )
            });
            p.galley(Pos2::new(rect.min.x + 16.0, rect.min.y + 34.0), val_g, *color);
        }
    });
}

/// Заголовок шага мастера: синий квадрат с номером + заголовок + мягкий счётчик шагов.
pub fn step_header(ui: &mut Ui, num: u32, title: &str, sub: &str, badge: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(32.0, 32.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, Rounding::same(9.0), ACCENT);
        let dg = ui.fonts(|f| {
            f.layout_no_wrap(
                num.to_string(),
                FontId::new(15.0, FontFamily::Name("bold".into())),
                Color32::WHITE,
            )
        });
        p.galley(r.center() - dg.size() * 0.5, dg, Color32::WHITE);

        ui.add_space(2.0);
        ui.label(theme::h1(title));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            badge_ui(ui, badge, ACCENT, ACCENT_DARK);
        });
    });
    ui.add_space(4.0);
    ui.label(RichText::new(sub).size(13.5).color(DIM));
    ui.add_space(14.0);
}

/// Кликабельная карточка списка с авто-высотой по содержимому.
/// Важно: `egui::Frame::begin` + `allocate_space` корректно сдвигает курсор
/// родительского `Ui` ровно на внешний прямоугольник карточки — в отличие от
/// `allocate_new_ui(max_rect)`, который откатывал курсор назад на величину
/// нижнего внутреннего поля и вызывал наезд карточек друг на друга.
pub fn clickable_card<R>(
    ui: &mut Ui,
    id: egui::Id,
    selected: bool,
    fill: Color32,
    add: impl FnOnce(&mut Ui) -> R,
) -> Response {
    let avail = ui.available_width();
    let margin = egui::Margin::symmetric(18.0, 14.0);
    let mut prepared = egui::Frame::none()
        .rounding(Rounding::same(12.0))
        .inner_margin(margin)
        .begin(ui);
    {
        let cui = &mut prepared.content_ui;
        cui.set_min_width((avail - margin.sum().x).max(0.0));
        add(cui);
    }
    let outer_rect = prepared.allocate_space(ui).rect;
    let resp = ui.interact(outer_rect, id, Sense::click());
    let hovered = resp.hovered();
    prepared.frame.fill = if selected {
        ACCENT_DARK
    } else if hovered {
        CARD_HOVER
    } else {
        fill
    };
    let (sw, sc) = if selected {
        (2.0f32, ACCENT)
    } else if hovered {
        (1.2f32, ACCENT_BORDER)
    } else {
        (1.0f32, STROKE)
    };
    prepared.frame.stroke = Stroke::new(sw, sc);
    prepared.paint(ui);
    resp
}

/// Цвет счётчика битых секторов.
pub fn count_color(n: usize) -> Color32 {
    if n == 0 {
        OK_TEXT
    } else if n < 100 {
        WARN_TEXT
    } else {
        DANGER
    }
}

/// Сохранить текст рядом с программой.
pub fn save_next_to_exe(
    data_dir: &std::path::Path,
    name: &str,
    content: &str,
) -> std::io::Result<std::path::PathBuf> {
    std::fs::create_dir_all(data_dir)?;
    let p = data_dir.join(name);
    std::fs::write(&p, content)?;
    Ok(p)
}

/// Тонкий разделитель.
pub fn hline(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, Rounding::same(0.0), STROKE);
}

/// Точка статуса (не режется scissor-прямоугольником).
pub fn status_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.2, color);
}

/// «931,5 Гб» — десятичные единицы (алиас `fmt_size_dec`).
pub fn fmt_size(bytes: u64) -> String {
    fmt_size_dec(bytes)
}

/// «1 234 567».
pub fn grp(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    let bytes = s.as_bytes();
    for (i, c) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(*c as char);
    }
    out
}

/// «149 Мб/с» — скорость в десятичных единицах (как в дисковых утилитах).
pub fn fmt_speed(bytes_per_sec: f64) -> String {
    if bytes_per_sec < 1e6 {
        format!("{:.0} Кб/с", bytes_per_sec / 1e3)
    } else {
        format!("{}/с", fmt_size_dec(bytes_per_sec as u64))
    }
}

/// «5 мин 12 с» / «1:02:03».
pub fn fmt_dur(secs: u64) -> String {
    if secs < 60 {
        format!("{} с", secs)
    } else if secs < 3600 {
        format!("{} мин {} с", secs / 60, secs % 60)
    } else {
        format!("{}:{}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
    }
}

/// R48: скорость/длительность/размер с учётом языка интерфейса.
pub fn fmt_speed_l(bytes_per_sec: f64, lang: crate::i18n::Lang) -> String {
    crate::i18n::S::speed_l(lang, &fmt_speed(bytes_per_sec))
}

pub fn fmt_dur_l(secs: u64, lang: crate::i18n::Lang) -> String {
    crate::i18n::S::dur_l(lang, &fmt_dur(secs))
}

pub fn fmt_size_dec_l(bytes: u64, lang: crate::i18n::Lang) -> String {
    crate::i18n::S::size_l(lang, &fmt_size_dec(bytes))
}

/// «512 Гб» / «7,74 Гб» / «480 Мб» — десятичные единицы (как в «Управлении дисками»).
pub fn fmt_size_dec(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    let s = if bytes >= 1_000_000_000_000 {
        format!("{:.2} Тб", gb / 1000.0)
    } else if bytes >= 1_000_000_000 {
        if gb >= 100.0 {
            format!("{:.0} Гб", gb)
        } else if gb >= 10.0 {
            format!("{:.1} Гб", gb)
        } else {
            format!("{:.2} Гб", gb)
        }
    } else if bytes >= 1_000_000 {
        format!("{:.0} Мб", bytes as f64 / 1e6)
    } else {
        format!("{bytes} Кб")
    };
    s.replace('.', ",")
}
