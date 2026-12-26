// idioma: Rust 2024, arquivo: common.rs, runtime: desktop (egui), alvo: voidcleaner
//
// Pedaços que toda tela repete: título, cartão, linha, selo, barra, cartão de
// tarefa. Os cartões são os mesmos do OptiScaler e do ThermalStrike — raio 16,
// véu elevado, fio fraco — e nenhuma cor é literal.

use egui::{Align, Color32, CornerRadius, Layout, Response, Sense, Ui, Vec2};

use crate::theme::{self, Palette, Weight};
use crate::ui::widgets;
use voidcore::job::JobSnapshot;

/// Título e subtítulo da tela: Display 22 bold, nota 13, 18 de respiro.
pub fn page(ui: &mut Ui, palette: &Palette, title: &str, subtitle: &str) {
    theme::text(ui, title, theme::display(22.0), palette.text);
    ui.add_space(3.0);
    theme::text(ui, subtitle, theme::regular(13.0), palette.secondary);
    ui.add_space(18.0);
}

/// `cartao()` do ThermalStrike: raio 16, véu elevado, padding 18, sem borda.
pub fn card<R>(ui: &mut Ui, palette: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    widgets::card(ui, palette, add)
}

/// `grupo()` do ThermalStrike: raio 14, véu de superfície, borda 0.55, padding 12.
pub fn group<R>(ui: &mut Ui, palette: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    widgets::group_padded(ui, palette, add)
}

/// Descrição que quebra linha e encolhe junto com a coluna do cartão.
/// `min_width: 0` é o equivalente ao `min-width: 0` do CSS flex: o texto não
/// empurra a borda direita — ele desce para a linha seguinte.
pub fn detail(ui: &mut Ui, palette: &Palette, text: &str, font: egui::FontId) {
    ui.set_min_width(0.0);
    theme::paragraph(ui, text, font, palette.secondary);
}

/// Uma linha dentro de um cartão. O `sense` decide se a linha responde ao clique.
pub fn row<R>(
    ui: &mut Ui,
    palette: &Palette,
    height: f32,
    sense: Sense,
    add: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), sense);
    if response.hovered() {
        ui.painter().rect_filled(
            rect.shrink2(Vec2::new(8.0, 2.0)),
            CornerRadius::same(10),
            palette.tint(0.06),
        );
    }
    let content = rect.shrink2(Vec2::new(16.0, 8.0));
    let inner = ui
        .scope_builder(egui::UiBuilder::new().max_rect(content), add)
        .inner;
    (response, inner)
}

/// Linha com título, detalhe e botão à direita.
pub fn action_row(
    ui: &mut Ui,
    palette: &Palette,
    title: &str,
    detail: &str,
    button: &str,
    primary: bool,
) -> bool {
    let mut clicked = false;
    row(ui, palette, 64.0, Sense::hover(), |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 150.0).max(120.0));
                theme::text(ui, title, theme::medium(14.0), palette.text);
                if !detail.is_empty() {
                    theme::text(ui, detail, theme::regular(12.5), palette.secondary);
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::soft_button(ui, palette, None, button, primary).clicked() {
                    clicked = true;
                }
            });
        });
    });
    clicked
}

/// Linha com interruptor.
pub fn toggle_row(
    ui: &mut Ui,
    palette: &Palette,
    title: &str,
    detail: &str,
    on: bool,
    hint: &str,
) -> bool {
    let mut toggled = false;
    row(ui, palette, 64.0, Sense::hover(), |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 170.0).max(120.0));
                theme::text(ui, title, theme::medium(14.0), palette.text);
                if !detail.is_empty() {
                    theme::text(ui, detail, theme::regular(12.5), palette.secondary);
                }
                if !hint.is_empty() {
                    theme::text(ui, hint, theme::regular(11.5), palette.dim);
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut value = on;
                if widgets::switch(ui, palette, &mut value).clicked() {
                    toggled = true;
                }
            });
        });
    });
    toggled
}

/// Selo de estado: cápsula de 20, tinta de 16% da cor, 12 semibold.
pub fn badge(ui: &mut Ui, _palette: &Palette, label: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::semibold(12.0), color);
    let size = galley.size() + Vec2::new(16.0, 8.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(
            rect,
            CornerRadius::from(rect.height() / 2.0),
            color.gamma_multiply(0.16),
        );
        ui.painter()
            .galley(theme::pos_texto_centrado(rect, &galley), galley, color);
    }
}

/// Barra fina de progresso: trilho `pressionado`, 4 pontos, raio 2.
pub fn bar(ui: &mut Ui, palette: &Palette, ratio: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter().rect_filled(rect, 2.0, palette.pressed_veil());
    let filled = egui::Rect::from_min_size(
        rect.min,
        Vec2::new(rect.width() * ratio.clamp(0.0, 1.0), rect.height()),
    );
    ui.painter().rect_filled(filled, 2.0, color);
}

/// Cartão da tarefa em andamento. `false` quando nada está rodando.
pub fn job_card(ui: &mut Ui, palette: &Palette, snapshot: &JobSnapshot) -> bool {
    if !snapshot.running {
        return false;
    }
    card(ui, palette, |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
            theme::paint_spinner(ui, rect, 20.0, palette.accent);
            theme::text(ui, &snapshot.message, theme::medium(13.5), palette.text);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::text(
                    ui,
                    format!("{}%", (snapshot.progress * 100.0).round() as i32),
                    theme::tabular(Weight::Medium, 13.0),
                    palette.secondary,
                );
            });
        });
        ui.add_space(10.0);
        bar(ui, palette, snapshot.progress, palette.accent);
    });
    true
}

/// Faixa de resultado: um ponto e uma frase.
pub fn status_card(ui: &mut Ui, palette: &Palette, text: &str, color: Color32) {
    card(ui, palette, |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 4.0, color);
            theme::text(ui, text, theme::regular(13.0), palette.text);
        });
    });
}

/// Caminho encurtado pela esquerda, preservando o nome do arquivo.
pub fn shorten_path(path: &str, limit: usize) -> String {
    let count = path.chars().count();
    if count <= limit {
        return path.to_owned();
    }
    let tail: String = path
        .chars()
        .rev()
        .take(limit.saturating_sub(1))
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    format!("…{tail}")
}

/// Texto encurtado pela direita.
pub fn shorten(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        text.to_owned()
    } else {
        format!("{}…", text.chars().take(limit).collect::<String>())
    }
}

pub fn file_label(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

pub fn gap(ui: &mut Ui, size: f32) {
    ui.add_space(size);
}

/// Pílula de ação local da tela.
pub fn button(ui: &mut Ui, palette: &Palette, label: &str, primary: bool) -> Response {
    theme::pill_button(ui, palette, label, primary)
}
