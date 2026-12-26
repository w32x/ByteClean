#![allow(dead_code)]
// idioma: Rust 2024, arquivo: mod.rs, runtime: desktop (egui/eframe), alvo: voidcleaner
//
// O sistema tipográfico e os controles base da família OptiScaler /
// ThermalStrike: Display 22 bold, corpo 15, nota 13, pílulas de 38/32,
// cantos de 16/14/10/8. Nenhuma cor literal aqui; tudo vem da paleta.

use std::sync::Arc;

use egui::{Color32, CornerRadius, Response, Sense, Stroke, Vec2};

pub mod icons;
pub mod palette;
pub use icons::{Icon, icon};
pub use palette::*;

/// Os quatro pesos reais do sistema, sem itálico e sem peso sintético.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    SemiBold,
    Bold,
}

impl Weight {
    pub fn family(self) -> egui::FontFamily {
        egui::FontFamily::Name(match self {
            Weight::Regular => "ui-regular".into(),
            Weight::Medium => "ui-medium".into(),
            Weight::SemiBold => "ui-semibold".into(),
            Weight::Bold => "ui-bold".into(),
        })
    }

    pub fn font_id(self, size: f32) -> egui::FontId {
        egui::FontId::new(size, self.family())
    }

    fn name(self) -> &'static str {
        match self {
            Weight::Regular => "regular",
            Weight::Medium => "medium",
            Weight::SemiBold => "semibold",
            Weight::Bold => "bold",
        }
    }
}

/// As faces lidas do Windows, com a Inter embutida como reserva.
pub struct FontFiles {
    pub regular: Vec<u8>,
    pub medium: Vec<u8>,
    pub semibold: Vec<u8>,
    pub bold: Vec<u8>,
}

pub fn install(ctx: &egui::Context, files: FontFiles) {
    let mut fonts = egui::FontDefinitions::default();
    // Bahnschrift (variável, eixo wght) nos quatro pesos; a Inter embutida é o
    // reserva quando o Windows não traz a fonte.
    let bahn = std::fs::read(r"C:\Windows\Fonts\bahnschrift.ttf").ok();
    let FontFiles {
        regular,
        medium,
        semibold,
        bold,
    } = files;
    for (weight, key, fallback, wght) in [
        (Weight::Regular, "ui-regular", regular, 400.0f32),
        (Weight::Medium, "ui-medium", medium, 500.0),
        (Weight::SemiBold, "ui-semibold", semibold, 600.0),
        (Weight::Bold, "ui-bold", bold, 700.0),
    ] {
        let data = match &bahn {
            Some(bytes) => egui::FontData::from_owned(bytes.clone()).tweak(egui::FontTweak {
                coords: egui::epaint::text::VariationCoords::new([("wght", wght)]),
                ..Default::default()
            }),
            None => egui::FontData::from_owned(fallback),
        };
        fonts
            .font_data
            .insert(key.to_owned(), Arc::new(data));
        fonts.families.insert(weight.family(), vec![key.to_owned()]);
        if weight == Weight::Regular
            && let Some(default) = fonts.families.get_mut(&egui::FontFamily::Proportional)
        {
            default.insert(0, key.to_owned());
        }
    }
    // Display é o 700 da Bahnschrift nos dois projetos irmãos.
    fonts.families.insert(
        egui::FontFamily::Name("ui-display".into()),
        vec!["ui-bold".to_owned()],
    );
    // Tabular: o dígito não muda de largura entre 1 e 8.
    for weight in [
        Weight::Regular,
        Weight::Medium,
        Weight::SemiBold,
        Weight::Bold,
    ] {
        fonts.families.insert(
            tabular_family(weight),
            vec![format!("ui-{}", weight.name())],
        );
    }
    // Consolas no monoespaço do egui.
    if let Some(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf").ok() {
        fonts.font_data.insert(
            "ui-mono".to_owned(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        let mut mono = fonts
            .families
            .get(&egui::FontFamily::Monospace)
            .cloned()
            .unwrap_or_default();
        mono.insert(0, "ui-mono".to_owned());
        fonts.families.insert(egui::FontFamily::Monospace, mono);
    }
    ctx.set_fonts(fonts);
    install_loaders(ctx);
}
pub fn install_without_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for weight in [
        Weight::Regular,
        Weight::Medium,
        Weight::SemiBold,
        Weight::Bold,
    ] {
        fonts
            .families
            .insert(weight.family(), vec!["Ubuntu-Light".to_owned()]);
    }
    ctx.set_fonts(fonts);
    install_loaders(ctx);
}

fn install_loaders(ctx: &egui::Context) {
    egui_extras::install_image_loaders(ctx);
    ctx.options_mut(|options| options.reduce_texture_memory = true);
}

/// Aplica a paleta e a geometria ao estilo global do egui.
pub fn apply(ctx: &egui::Context, palette: &Palette) {
    let mut style = (*ctx.global_style()).clone();
    let visuals = &mut style.visuals;
    *visuals = if palette.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.dark_mode = palette.dark;
    visuals.panel_fill = palette.panel;
    visuals.window_fill = palette.overlay;
    visuals.extreme_bg_color = palette.surface;
    visuals.faint_bg_color = palette.surface;
    visuals.code_bg_color = palette.surface;
    visuals.override_text_color = Some(palette.text);
    visuals.weak_text_color = Some(palette.secondary);
    visuals.hyperlink_color = palette.link;
    visuals.selection.bg_fill = palette.accent.gamma_multiply(0.28);
    visuals.selection.stroke = Stroke::new(FOCUS_STROKE_WIDTH, palette.accent);
    visuals.window_stroke = Stroke::new(1.0, palette.outline);
    visuals.window_corner_radius = CornerRadius::same(CARD_RADIUS);
    visuals.menu_corner_radius = CornerRadius::same(GROUP_RADIUS);
    visuals.window_shadow = palette.modal_shadow();
    visuals.popup_shadow = palette.float_shadow();
    let corner = CornerRadius::same(RADIUS);
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = corner;
        widget.bg_stroke = Stroke::NONE;
        widget.fg_stroke = Stroke::new(1.0, palette.text);
        widget.expansion = 0.0;
    }
    visuals.widgets.noninteractive.corner_radius = corner;
    visuals.widgets.noninteractive.bg_fill = palette.panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.outline);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.inactive.bg_fill = palette.surface;
    visuals.widgets.inactive.weak_bg_fill = palette.surface;
    visuals.widgets.hovered.bg_fill = palette.surface_hover;
    visuals.widgets.hovered.weak_bg_fill = palette.surface_hover;
    visuals.widgets.active.bg_fill = palette.surface_active;
    visuals.widgets.active.weak_bg_fill = palette.surface_active;
    visuals.widgets.open.bg_fill = palette.surface_hover;
    visuals.widgets.open.weak_bg_fill = palette.surface_hover;
    visuals.text_cursor.stroke = Stroke::new(2.0, palette.accent);
    visuals.striped = false;
    visuals.slider_trailing_fill = true;
    visuals.handle_shape = egui::style::HandleShape::Circle;

    use egui::FontFamily::Proportional;
    use egui::{FontId, TextStyle};
    style.text_styles = [
        (TextStyle::Small, FontId::new(11.5, Proportional)),
        (TextStyle::Body, FontId::new(15.0, Proportional)),
        (TextStyle::Button, FontId::new(13.0, Proportional)),
        (TextStyle::Heading, FontId::new(22.0, Proportional)),
        (
            TextStyle::Monospace,
            FontId::new(13.0, egui::FontFamily::Monospace),
        ),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(14.0, 7.0);
    style.spacing.interact_size = Vec2::new(40.0, 28.0);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 8.0,
        floating_width: 6.0,
        floating_allocated_width: 0.0,
        handle_min_length: 28.0,
        bar_inner_margin: 3.0,
        bar_outer_margin: 2.0,
        dormant_background_opacity: 0.0,
        dormant_handle_opacity: 0.0,
        active_background_opacity: 0.35,
        active_handle_opacity: 0.55,
        interact_handle_opacity: 0.85,
        foreground_color: true,
        ..egui::style::ScrollStyle::floating()
    };
    style.interaction.selectable_labels = false;
    style.interaction.tooltip_delay = 0.4;
    style.animation_time = 0.12;
    style.url_in_tooltip = false;
    ctx.set_global_style(style);
}

pub fn regular(size: f32) -> egui::FontId {
    Weight::Regular.font_id(size)
}

pub fn medium(size: f32) -> egui::FontId {
    Weight::Medium.font_id(size)
}

pub fn semibold(size: f32) -> egui::FontId {
    Weight::SemiBold.font_id(size)
}

pub fn bold(size: f32) -> egui::FontId {
    Weight::Bold.font_id(size)
}

/// A face de Display: títulos de janela e números grandes.
pub fn display(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("ui-display".into()))
}

fn tabular_family(weight: Weight) -> egui::FontFamily {
    egui::FontFamily::Name(format!("ui-tabular-{}", weight.name()).into())
}

pub fn tabular(weight: Weight, size: f32) -> egui::FontId {
    egui::FontId::new(size, tabular_family(weight))
}

/// Centro vertical do desenho real dos glifos dentro da galley. O layout do
/// egui reserva descendente e entrelinha abaixo do texto, então `size().y / 2`
/// deixa o texto alguns pixels acima do centro do controle; a caixa justa do
/// mesh (`mesh_bounds`) é a altura que o olho enxerga. Todo item de uma linha
/// (nome, selo, ícone, botão) centraliza por este eixo, nunca pelo `size()`.
pub fn centro_visual(galley: &egui::Galley) -> f32 {
    if galley.mesh_bounds.is_positive() {
        galley.mesh_bounds.center().y
    } else {
        galley.size().y / 2.0
    }
}

/// Posição para centralizar a galley no rect, usando o centro visual.
pub fn pos_texto_centrado(rect: egui::Rect, galley: &egui::Galley) -> egui::Pos2 {
    egui::pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.center().y - centro_visual(galley),
    )
}

/// Texto de uma linha, truncado, sem seleção.
pub fn text(
    ui: &mut egui::Ui,
    text: impl Into<String>,
    font: egui::FontId,
    color: Color32,
) -> Response {
    ui.add(
        egui::Label::new(egui::RichText::new(text).font(font).color(color))
            .truncate()
            .selectable(false),
    )
}

/// Texto quebrado em linhas, para descrições dentro de cartões. Diferente de
/// `text`, não trunca: a coluna encolhe e o cartão cresce com as linhas.
pub fn paragraph(
    ui: &mut egui::Ui,
    text: impl Into<String>,
    font: egui::FontId,
    color: Color32,
) -> Response {
    ui.add(
        egui::Label::new(egui::RichText::new(text).font(font).color(color))
            .wrap()
            .selectable(false),
    )
}

/// Título de janela, 22 bold Display.
pub fn titulo_janela(ui: &mut egui::Ui, palette: &Palette, label: &str) {
    text(ui, label, display(22.0), palette.text);
}

/// Cabeçalho de bloco, 17 semibold.
pub fn cabecalho(ui: &mut egui::Ui, palette: &Palette, label: &str) {
    text(ui, label, semibold(17.0), palette.text);
}

/// Nota de rodapé, 13 na secundária.
pub fn nota(ui: &mut egui::Ui, palette: &Palette, label: &str) {
    text(ui, label, regular(13.0), palette.secondary);
}

/// Rótulo pequeno, 12 medium.
pub fn legenda(ui: &mut egui::Ui, palette: &Palette, label: &str) {
    text(ui, label, medium(12.0), palette.secondary);
}

/// Título de seção: 11.5 semibold, caixa alta, na terciária.
pub fn section_title(ui: &mut egui::Ui, palette: &Palette, label: &str) -> Response {
    ui.add_space(22.0);
    let response = text(
        ui,
        label.to_uppercase(),
        Weight::SemiBold.font_id(11.5),
        palette.dim,
    );
    ui.add_space(10.0);
    response
}

/// Botão redondo de vidro para o cabeçalho.
pub fn circle_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    diameter: f32,
    color: Color32,
) -> (Response, egui::Rect) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    reveal_focus(&response);
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, diameter / 2.0, palette.vibrant_pill(palette.chat));
        ui.painter().rect_stroke(
            rect,
            diameter / 2.0,
            palette.glass_edge(),
            egui::StrokeKind::Inside,
        );
        focus_outline(ui, response.id, rect, diameter / 2.0);
        let _ = color;
    }
    (response, rect)
}

/// Pílula de ação: preenchida no primário, contornada no secundário,
/// tinta vermelha no destrutivo. Altura 38, raio total, 13 semibold.
pub fn pill_button(ui: &mut egui::Ui, palette: &Palette, label: &str, primary: bool) -> Response {
    let font = semibold(13.0);
    let color = palette.text;
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let padding = Vec2::new(18.0, 10.0);
    let size = galley.size() + padding * 2.0;
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    reveal_focus(&response);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    let enabled = ui.is_enabled();
    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let radius = rect.height() / 2.0;
        if primary {
            let fill = if hovered {
                palette.tint(0.20)
            } else {
                palette.pressed_veil()
            };
            ui.painter().rect_filled(rect, radius, fill);
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, palette.soft_outline()),
                egui::StrokeKind::Inside,
            );
        } else {
            let stroke_color = if hovered { palette.text } else { palette.soft_outline() };
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, stroke_color),
                egui::StrokeKind::Inside,
            );
            if hovered {
                ui.painter().rect_filled(rect, radius, palette.tint(0.06));
            }
        }
        ui.painter()
            .galley(pos_texto_centrado(rect, &galley), galley, color);
        focus_outline(ui, response.id, rect, radius);
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Botão suave de 32 pontos: superfície no repouso, tinta do acento no ativo.
pub fn soft_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: Option<&str>,
    label: &str,
    active: bool,
) -> Response {
    let font = semibold(12.5);
    let color = if active { palette.text } else { palette.secondary };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let icon_size = 15.0;
    let icon_width = if icon.is_some() { icon_size + 6.0 } else { 0.0 };
    let padding = Vec2::new(13.0, 8.0);
    let size = Vec2::new(galley.size().x + icon_width, galley.size().y) + padding * 2.0;
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    reveal_focus(&response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), active, label)
    });
    focus_outline(ui, response.id, rect, rect.height() / 2.0);
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let fill = if active {
            palette.pressed_veil()
        } else if hovered {
            palette.tint(0.08)
        } else {
            palette.elevated_veil()
        };
        ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
        let mut x = rect.left() + padding.x;
        if let Some(nome) = icon {
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(x + icon_size / 2.0, rect.center().y),
                Vec2::splat(icon_size),
            );
            if let Some(glifo) = icons::by_name(nome.trim_end_matches(".svg").rsplit('/').next().unwrap_or(nome)) {
                glifo.paint_at(ui, icon_rect, icon_size, color);
            }
            x += icon_width;
        }
        ui.painter().galley(
            egui::pos2(x, rect.center().y - centro_visual(&galley)),
            galley,
            color,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Indicador de atividade: arco de 250 graus, 20 pontos.
pub fn paint_spinner(ui: &egui::Ui, rect: egui::Rect, size: f32, color: Color32) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
    let radius = size / 2.0 - 2.0;
    let start = ui.input(|input| input.time) * std::f64::consts::TAU * 1.2;
    let sweep = 250_f64.to_radians();
    let points: Vec<egui::Pos2> = (0..20)
        .map(|index| {
            let angle = start + sweep * f64::from(index) / 19.0;
            let (sin, cos) = angle.sin_cos();
            rect.center() + radius * egui::vec2(cos as f32, sin as f32)
        })
        .collect();
    ui.painter().add(egui::Shape::line(points, Stroke::new(2.0, color)));
}

/// Contorno de foco: só quando a navegação veio do teclado.
pub fn focus_outline(ui: &egui::Ui, id: egui::Id, rect: egui::Rect, radius: f32) {
    if !ui.ctx().memory(|memory| memory.has_focus(id)) {
        return;
    }
    if !keyboard_focus(ui.ctx()) {
        return;
    }
    ui.painter().rect_stroke(
        rect.expand(1.0),
        CornerRadius::same(radius as u8),
        Stroke::new(
            FOCUS_STROKE_WIDTH,
            ui.style().visuals.selection.stroke.color,
        ),
        egui::StrokeKind::Outside,
    );
}

pub fn reveal_focus(response: &Response) {
    if response.gained_focus() {
        response
            .ctx
            .data_mut(|data| data.insert_temp(egui::Id::new("keyboard-focus"), true));
    }
    if response.clicked() {
        response
            .ctx
            .data_mut(|data| data.insert_temp(egui::Id::new("keyboard-focus"), false));
    }
}

pub fn keyboard_focus(ctx: &egui::Context) -> bool {
    ctx.data(|data| {
        data.get_temp::<bool>(egui::Id::new("keyboard-focus"))
            .unwrap_or(false)
    })
}
