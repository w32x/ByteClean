#![allow(dead_code)]
// idioma: Rust 2024, arquivo: widgets.rs, runtime: desktop (egui/eframe), alvo: voidcleaner
//
// Primitivos da família OptiScaler / ThermalStrike: cartão 16, grupo 14,
// linha 10, caixa de marcação 6, selo de 20, barra de 4. Toda cor vem da
// paleta e todo vidro passa pelo gate de `backdrop::active()`.

use egui::{
    Align, Color32, CornerRadius, Layout, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2,
};

use crate::theme::{self, Icon, Palette};
use crate::theme::palette::{CARD_RADIUS, GROUP_RADIUS, RADIUS_SMALL, RAISED_EDGE, ROW_RADIUS, TINT_HOVER, TINT_SELECTED};

/// Texto de uma linha, truncado, sem seleção.
pub fn text(ui: &mut Ui, text: &str, font: egui::FontId, color: Color32) -> Response {
    ui.add(
        egui::Label::new(egui::RichText::new(text).font(font).color(color))
            .truncate()
            .selectable(false),
    )
}

/// Galley que quebra na largura pedida.
pub fn line(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    wrap: f32,
) -> std::sync::Arc<egui::Galley> {
    ui.painter()
        .layout(text.to_owned(), font, color, wrap.max(0.0))
}

/// Prende a borda direita do cartão a `gap` pontos do cliente da janela.
/// O max_rect do escopo pode crescer com widgets internos; o screen_rect não.
pub fn fit_width(ui: &mut Ui, gap: f32) {
    let right = ui.ctx().content_rect().right() - gap;
    let left = ui.cursor().min.x;
    ui.set_max_width((right - left).max(120.0));
}

/// `cartao()` do ThermalStrike: véu `#323234CC`, raio 16, padding 18, sem borda.
pub fn card<R>(ui: &mut Ui, palette: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    fit_width(ui, 14.0);
    egui::Frame::new()
        .fill(palette.elevated_veil())
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(egui::Margin::same(18))
        .show(ui, add)
        .inner
}

/// `grupo()` do ThermalStrike: véu `#262627B3`, raio 14, borda 0.55, sem padding.
pub fn group<R>(ui: &mut Ui, palette: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    fit_width(ui, 14.0);
    egui::Frame::new()
        .fill(palette.surface_veil())
        .corner_radius(CornerRadius::same(GROUP_RADIUS))
        .stroke(Stroke::new(1.0, palette.soft_outline()))
        .show(ui, add)
        .inner
}

/// O mesmo grupo com o padding que as páginas de ajustes do ThermalStrike aplicam.
pub fn group_padded<R>(ui: &mut Ui, palette: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    fit_width(ui, 14.0);
    egui::Frame::new()
        .fill(palette.surface_veil())
        .corner_radius(CornerRadius::same(GROUP_RADIUS))
        .stroke(Stroke::new(1.0, palette.soft_outline()))
        .inner_margin(egui::Margin::same(12))
        .show(ui, add)
        .inner
}

/// Superfície levantada com sombra macia e linha clara no topo.
pub fn raised<R>(
    ui: &mut Ui,
    palette: &Palette,
    frame: egui::Frame,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    raised_kind(ui, palette, frame, true, add)
}

/// Superfície levantada sem a linha de um ponto.
pub fn raised_plain<R>(
    ui: &mut Ui,
    palette: &Palette,
    frame: egui::Frame,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    raised_kind(ui, palette, frame, false, add)
}

fn raised_kind<R>(
    ui: &mut Ui,
    palette: &Palette,
    frame: egui::Frame,
    edge: bool,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let edge_at = ui.painter().add(egui::Shape::Noop);
    let (fill, radius) = (frame.fill, frame.corner_radius);
    let shown = frame.shadow(palette.bubble_shadow()).show(ui, add);
    ui.painter().set(
        edge_at,
        if edge {
            egui::Shape::rect_filled(
                shown.response.rect.translate(vec2(0.0, -RAISED_EDGE)),
                radius,
                palette.raised_edge(fill),
            )
        } else {
            egui::Shape::Noop
        },
    );
    shown
}

/// Frame de menu flutuante sobre o vidro.
pub fn menu_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(if palette.material() { palette.glass() } else { palette.overlay })
        .stroke(Stroke::new(1.0, palette.glass_edge().color))
        .corner_radius(CornerRadius::same(GROUP_RADIUS))
        .inner_margin(egui::Margin::same(6))
        .shadow(palette.float_shadow())
}

/// Preenchimento dos cartões agrupados: o véu elevado.
pub fn grouped_card_fill(palette: &Palette) -> Color32 {
    palette.elevated_veil()
}

/// Hover e seleção de linha dentro de um cartão.
pub fn row_highlight_card(ui: &Ui, palette: &Palette, rect: Rect, selected: bool) {
    ui.painter().rect_filled(
        rect.shrink2(vec2(6.0, 2.0)),
        CornerRadius::same(ROW_RADIUS),
        palette.tint(if selected { 0.16 } else { 0.10 }),
    );
}

/// Hover e seleção de linha em uma lista.
pub fn row_highlight(ui: &Ui, palette: &Palette, rect: Rect, color: Color32) {
    highlight_card(ui, palette, rect.shrink2(vec2(8.0, 2.0)), color);
}

/// O cartão que `row_highlight` pinta.
pub fn highlight_card(ui: &Ui, palette: &Palette, card: Rect, color: Color32) {
    let radius = CornerRadius::same(ROW_RADIUS);
    if palette.material() {
        let strength = if color == palette.surface_active {
            TINT_SELECTED
        } else {
            TINT_HOVER
        };
        ui.painter().rect_filled(card, radius, palette.tint(strength));
        return;
    }
    let mut shadow = palette.bubble_shadow();
    shadow.color = shadow.color.gamma_multiply(0.6);
    ui.painter().add(shadow.as_shape(card, radius));
    ui.painter().rect_filled(
        card.translate(vec2(0.0, -RAISED_EDGE)),
        radius,
        palette.raised_edge(color),
    );
    ui.painter().rect_filled(card, radius, color);
}

/// Uma linha de configuração: texto à esquerda, controle à direita.
pub fn setting_row(
    ui: &mut Ui,
    palette: &Palette,
    label: &str,
    description: &str,
    control: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            let reserve = 260.0_f32.min((ui.available_width() * 0.45).max(120.0));
            ui.set_width((ui.available_width() - reserve).max(120.0));
            text(ui, label, theme::medium(14.0), palette.text);
            if !description.is_empty() {
                let galley = line(
                    ui,
                    description,
                    theme::regular(12.5),
                    palette.secondary,
                    ui.available_width(),
                );
                let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
                if ui.is_rect_visible(rect) {
                    ui.painter().galley(rect.min, galley, palette.secondary);
                }
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
    ui.add_space(10.0);
}

/// Interruptor: cápsula 50×30, acento azul ligado, glifo nenhum.
pub fn switch(ui: &mut Ui, palette: &Palette, on: &mut bool) -> Response {
    let size = vec2(50.0, 30.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    theme::reveal_focus(&response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, "")
    });
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool(response.id, *on);
        let off = if palette.dark {
            Color32::from_rgb(0x39, 0x39, 0x3d)
        } else {
            Color32::from_rgb(0xe9, 0xe9, 0xeb)
        };
        let fill = egui::lerp(egui::Rgba::from(off)..=egui::Rgba::from(palette.accent), t);
        let radius = rect.height() / 2.0;
        ui.painter().rect_filled(rect, radius, Color32::from(fill));
        let center = pos2(
            egui::lerp(rect.left() + 15.5..=rect.right() - 15.5, t),
            rect.center().y,
        );
        ui.painter().circle_filled(
            center + vec2(0.0, 1.0),
            13.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, 64),
        );
        ui.painter().circle_filled(center, 13.0, Color32::WHITE);
        theme::focus_outline(ui, response.id, rect, radius);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Caixa de marcação de 20 pontos, raio 6, com tique quando ligada.
pub fn checkbox(ui: &mut Ui, palette: &Palette, value: &mut bool, label: &str) -> Response {
    let width = ui.available_width();
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    theme::reveal_focus(&response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label)
    });
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(ROW_RADIUS as u8), palette.tint(0.08));
        }
        let box_rect = Rect::from_center_size(
            pos2(rect.left() + 12.0, rect.center().y),
            Vec2::splat(20.0),
        );
        let radius = CornerRadius::same(RADIUS_SMALL);
        if *value {
            ui.painter().rect_filled(box_rect, radius, palette.accent);
            Icon::Check.paint_at(
                ui,
                Rect::from_center_size(box_rect.center(), Vec2::splat(13.0)),
                13.0,
                palette.on_accent,
            );
        } else {
            ui.painter().rect_filled(box_rect, radius, palette.elevated_veil());
            ui.painter().rect_stroke(
                box_rect,
                radius,
                Stroke::new(1.0, palette.soft_outline()),
                egui::StrokeKind::Inside,
            );
        }
        let text_x = rect.left() + 32.0;
        let galley = line(
            ui,
            label,
            theme::medium(13.5),
            palette.text,
            (rect.right() - 10.0 - text_x).max(0.0),
        );
        ui.painter().galley(
            pos2(text_x, rect.center().y - theme::centro_visual(&galley)),
            galley,
            palette.text,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Alias mantido para as telas: hoje é a caixa de marcação de 20 pontos.
pub fn check_toggle(ui: &mut Ui, palette: &Palette, value: &mut bool, label: &str) -> Response {
    checkbox(ui, palette, value, label)
}

/// Pílula de vidro pequena, para separadores e marcadores.
pub fn chip(ui: &mut Ui, palette: &Palette, label: &str) -> Response {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), theme::medium(12.0), palette.secondary);
    let size = galley.size() + vec2(20.0, 10.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::from(rect.height() / 2.0);
        ui.painter().rect_filled(rect, radius, palette.glass());
        ui.painter()
            .rect_stroke(rect, radius, palette.glass_edge(), egui::StrokeKind::Inside);
        ui.painter()
            .galley(theme::pos_texto_centrado(rect, &galley), galley, palette.secondary);
    }
    response
}

/// Chip de filtro: 32 de altura, raio total, acento a 16% quando ativo.
pub fn filter_chip(ui: &mut Ui, palette: &Palette, label: &str, selected: bool) -> Response {
    let font = theme::semibold(12.5);
    let color = if selected { palette.accent } else { palette.secondary };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let size = vec2(galley.size().x + 24.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    theme::reveal_focus(&response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            label,
        )
    });
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::from(rect.height() / 2.0);
        let fill = if selected {
            palette.accent_tint(0.16)
        } else if response.hovered() {
            palette.pressed_veil()
        } else {
            palette.elevated_veil()
        };
        ui.painter().rect_filled(rect, radius, fill);
        if !selected {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, palette.soft_outline()),
                egui::StrokeKind::Inside,
            );
        }
        theme::focus_outline(ui, response.id, rect, rect.height() / 2.0);
        ui.painter()
            .galley(theme::pos_texto_centrado(rect, &galley), galley, color);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Segmento de navegação do trilho secundário: ícone de 16 e rótulo de 13.
pub fn segment(
    ui: &mut Ui,
    palette: &Palette,
    icon: Icon,
    label: &str,
    selected: bool,
) -> Response {
    let font = theme::medium(13.0);
    let color = if selected { palette.text } else { palette.secondary };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let size = vec2(galley.size().x + 30.0 + 16.0, 36.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    theme::reveal_focus(&response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            label,
        )
    });
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::from(rect.height() / 2.0);
        let fill = if selected {
            palette.tint(0.14)
        } else if response.hovered() {
            palette.tint(0.06)
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, radius, fill);
        }
        icon.paint_at(
            ui,
            Rect::from_center_size(pos2(rect.left() + 19.0, rect.center().y), Vec2::splat(16.0)),
            16.0,
            if selected { palette.accent } else { palette.secondary },
        );
        ui.painter().galley(
            pos2(rect.left() + 30.0, rect.center().y - theme::centro_visual(&galley)),
            galley,
            color,
        );
        theme::focus_outline(ui, response.id, rect, rect.height() / 2.0);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Avatar circular: foto ou iniciais sobre a cor derivada do matiz.
pub fn avatar(ui: &mut Ui, palette: &Palette, name: &str, hue: f32, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_avatar(ui, palette, rect, name, hue);
    }
    response
}

pub fn paint_avatar(ui: &Ui, palette: &Palette, rect: Rect, name: &str, hue: f32) {
    ui.painter()
        .circle_filled(rect.center(), rect.width() / 2.0, palette.avatar(hue));
    let initials = initials_of(name);
    let galley = ui.painter().layout_no_wrap(
        initials,
        theme::semibold((rect.width() * 0.38).round()),
        palette.text,
    );
    ui.painter()
        .galley(theme::pos_texto_centrado(rect, &galley), galley, palette.text);
}

fn initials_of(name: &str) -> String {
    let mut words = name.split_whitespace();
    let mut out = String::new();
    if let Some(first) = words.next().and_then(|word| word.chars().next()) {
        out.extend(first.to_uppercase());
    }
    if let Some(second) = words.next().and_then(|word| word.chars().next()) {
        out.extend(second.to_uppercase());
    }
    out
}

/// Contador de não lidos: cápsula no acento.
pub fn badge(ui: &Ui, palette: &Palette, at: egui::Pos2, count: u32, muted: bool) -> f32 {
    let label = if count > 99 { "99+".to_owned() } else { count.to_string() };
    let (fill, color) = if muted {
        (palette.surface_active, palette.secondary)
    } else {
        (palette.accent, palette.on_accent)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label, theme::semibold(11.5), color);
    let width = (galley.size().x + 10.0).max(18.0);
    let rect = Rect::from_min_size(pos2(at.x - width, at.y - 9.0), vec2(width, 18.0));
    ui.painter().rect_filled(rect, 9.0, fill);
    ui.painter()
        .galley(theme::pos_texto_centrado(rect, &galley), galley, color);
    width
}

/// Estado vazio: ícone 40, título 17 semibold, nota 13, centralizado.
pub fn empty_state(ui: &mut Ui, palette: &Palette, icon: Icon, title: &str, body: &str) {
    ui.add_space(48.0);
    ui.vertical_centered(|ui| {
        theme::icon(ui, icon, 40.0, palette.dim);
        ui.add_space(10.0);
        text(ui, title, theme::semibold(17.0), palette.text);
        ui.add_space(4.0);
        text(ui, body, theme::regular(13.0), palette.secondary);
    });
}

/// Aviso: um ponto de 8 e texto de 13, sobre tinta de 12% da cor.
pub fn notice(ui: &mut Ui, palette: &Palette, label: &str, color: Color32) {
    let galley = line(ui, label, theme::regular(13.0), palette.text, ui.available_width() - 40.0);
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), galley.size().y + 20.0),
        Sense::hover(),
    );
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, GROUP_RADIUS as f32, color.gamma_multiply(0.12));
        ui.painter().circle_filled(
            pos2(rect.left() + 16.0, rect.center().y),
            4.0,
            color,
        );
        ui.painter().galley(
            pos2(rect.left() + 30.0, rect.center().y - theme::centro_visual(&galley)),
            galley,
            palette.text,
        );
    }
}
