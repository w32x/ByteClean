// idioma: Rust 2024, arquivo: cleaner.rs, runtime: desktop (egui), alvo: voidcleaner
//
// A tela de limpeza: mede os alvos em thread própria, mostra o que dá para
// liberar em cartões agrupados e executa a limpeza selecionada. O frame só lê
// estado; a varredura e a remoção nunca rodam na thread da interface.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use egui::{Align, Color32, CornerRadius, Layout, Rect, Sense, Stroke, Vec2};

use crate::app::action_pill;
use crate::strings as t;
use crate::theme::{self, Icon, Palette, Weight};
use crate::ui::widgets;
use voidcore::cleanup::{self, CleanCategory, CleanItem, CleanReport};
use voidcore::job::Job;

/// A ordem em que as categorias aparecem na tela.
const ORDER: [CleanCategory; 8] = [
    CleanCategory::Temp,
    CleanCategory::Browser,
    CleanCategory::Logs,
    CleanCategory::Update,
    CleanCategory::Privacy,
    CleanCategory::Cache,
    CleanCategory::Dev,
    CleanCategory::System,
];

pub struct Cleaner {
    job: Job,
    scan_slot: Arc<Mutex<Option<Vec<CleanItem>>>>,
    report_slot: Arc<Mutex<Option<CleanReport>>>,
    items: Vec<CleanItem>,
    selected: HashSet<String>,
    report: Option<CleanReport>,
    scanned: bool,
    admin: bool,
}

impl Cleaner {
    pub fn new() -> Self {
        Self {
            job: Job::new(),
            scan_slot: Arc::new(Mutex::new(None)),
            report_slot: Arc::new(Mutex::new(None)),
            items: Vec::new(),
            selected: HashSet::new(),
            report: None,
            scanned: false,
            admin: voidcore::sys::is_admin(),
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_running()
    }

    /// Recolhe o que a thread da tarefa terminou. Chamado uma vez por frame.
    pub fn poll(&mut self) {
        if self.busy() {
            return;
        }
        if let Some(items) = self.scan_slot.lock().ok().and_then(|mut slot| slot.take()) {
            self.selected = items
                .iter()
                .filter(|item| !item.is_empty() && item.bytes > 0)
                .map(|item| item.target_id.clone())
                .collect();
            self.items = items;
            self.scanned = true;
            self.report = None;
        }
        if let Some(report) = self
            .report_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        {
            self.items.clear();
            self.selected.clear();
            self.scanned = false;
            self.report = Some(report);
        }
    }

    fn scan(&mut self) {
        let slot = Arc::clone(&self.scan_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let cancel = reporter.cancel_flag();
            let items = cleanup::scan(reporter, &cancel);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(items);
            }
        });
    }

    fn clean(&mut self) {
        let items: Vec<CleanItem> = self
            .items
            .iter()
            .filter(|item| self.selected.contains(&item.target_id))
            .cloned()
            .collect();
        if items.is_empty() {
            return;
        }
        let slot = Arc::clone(&self.report_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let cancel = reporter.cancel_flag();
            let report = cleanup::clean(&items, reporter, &cancel);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(report);
            }
        });
    }

    /// As ações da tela, desenhadas no cabeçalho da janela.
    pub fn header_actions(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let busy = self.busy();
        if action_pill(
            ui,
            palette,
            t::ACTION_CLEAN,
            true,
            !busy && !self.selected.is_empty(),
        )
        .clicked()
        {
            self.clean();
        }
        ui.add_space(6.0);
        if action_pill(ui, palette, t::ACTION_SCAN, false, !busy).clicked() {
            self.scan();
        }
        if busy {
            ui.add_space(6.0);
            if action_pill(ui, palette, t::ACTION_CANCEL, false, true).clicked() {
                self.job.cancel();
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        theme::text(ui, t::SCREEN_CLEAN, theme::display(22.0), palette.text);
        ui.add_space(2.0);
        let subtitle = if self.admin {
            t::CLEAN_SUBTITLE_ADMIN
        } else {
            t::CLEAN_SUBTITLE_STANDARD
        };
        theme::text(ui, subtitle, theme::regular(13.0), palette.secondary);
        ui.add_space(14.0);

        self.summary(ui, palette);
        if self.busy() {
            self.progress(ui, palette);
        }
        if let Some(report) = self.report.clone() {
            self.report_card(ui, palette, &report);
        }

        if self.items.is_empty() && !self.busy() {
            let (title, body) = if self.scanned {
                (t::NOTHING_TITLE, t::NOTHING_BODY)
            } else {
                (t::EMPTY_TITLE, t::EMPTY_BODY)
            };
            widgets::empty_state(ui, palette, Icon::Trash, title, body);
            return;
        }

        for category in ORDER {
            let rows: Vec<&CleanItem> = self
                .items
                .iter()
                .filter(|item| item.category == category && !item.is_empty())
                .collect();
            if rows.is_empty() {
                continue;
            }
            theme::section_title(ui, palette, category.label());
            let mut toggle: Option<String> = None;
            widgets::fit_width(ui, 14.0);
            egui::Frame::new()
                .fill(widgets::grouped_card_fill(palette))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(egui::Margin::same(18))
                .show(ui, |ui| {
                    for item in rows {
                        let selected = self.selected.contains(&item.target_id);
                        if self.target_row(ui, palette, item, selected) {
                            toggle = Some(item.target_id.clone());
                        }
                    }
                });
            if let Some(id) = toggle
                && !self.selected.remove(&id)
            {
                self.selected.insert(id);
            }
        }
    }

    fn summary(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let (bytes, files) = cleanup::totals(
            &self
                .items
                .iter()
                .filter(|item| self.selected.contains(&item.target_id))
                .cloned()
                .collect::<Vec<_>>(),
        );
        widgets::fit_width(ui, 14.0);
        egui::Frame::new()
            .fill(widgets::grouped_card_fill(palette))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        theme::text(ui, t::RECOVERABLE, theme::regular(12.5), palette.secondary);
                        theme::text(
                            ui,
                            voidcore::sys::format_bytes(bytes),
                            theme::tabular(Weight::SemiBold, 26.0),
                            palette.text,
                        );
                    });
                    ui.add_space(28.0);
                    ui.vertical(|ui| {
                        theme::text(ui, t::FILES, theme::regular(12.5), palette.secondary);
                        theme::text(
                            ui,
                            voidcore::sys::plural(files, t::FILE_ONE, t::FILE_MANY),
                            theme::tabular(Weight::Medium, 16.0),
                            palette.text,
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::soft_button(ui, palette, None, t::ACTION_SELECT_NONE, false)
                            .clicked()
                        {
                            self.selected.clear();
                        }
                        if theme::soft_button(ui, palette, None, t::ACTION_SELECT_ALL, false)
                            .clicked()
                        {
                            self.selected = self
                                .items
                                .iter()
                                .filter(|item| !item.is_empty() && item.bytes > 0)
                                .map(|item| item.target_id.clone())
                                .collect();
                        }
                    });
                });
            });
    }

    fn progress(&self, ui: &mut egui::Ui, palette: &Palette) {
        let snapshot = self.job.snapshot();
        ui.add_space(10.0);
        widgets::fit_width(ui, 14.0);
        egui::Frame::new()
            .fill(widgets::grouped_card_fill(palette))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    theme::paint_spinner(ui, rect, 20.0, palette.accent);
                    theme::text(
                        ui,
                        snapshot.message.clone(),
                        theme::regular(13.0),
                        palette.text,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        theme::text(
                            ui,
                            format!("{}%", (snapshot.progress * 100.0).round() as i32),
                            theme::tabular(Weight::Medium, 13.0),
                            palette.secondary,
                        );
                    });
                });
                ui.add_space(8.0);
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
                ui.painter().rect_filled(rect, 2.0, palette.surface);
                let filled = egui::Rect::from_min_size(
                    rect.min,
                    Vec2::new(rect.width() * snapshot.progress, rect.height()),
                );
                ui.painter().rect_filled(filled, 2.0, palette.accent);
            });
    }

    fn report_card(&self, ui: &mut egui::Ui, palette: &Palette, report: &CleanReport) {
        ui.add_space(10.0);
        widgets::fit_width(ui, 14.0);
        egui::Frame::new()
            .fill(widgets::grouped_card_fill(palette))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                theme::text(ui, t::LAST_CLEAN, theme::regular(12.5), palette.secondary);
                theme::text(
                    ui,
                    format!("{} {}", voidcore::sys::format_bytes(report.bytes), t::FREED),
                    theme::tabular(Weight::SemiBold, 26.0),
                    palette.text,
                );
                ui.add_space(6.0);
                let mut facts = vec![voidcore::sys::plural(
                    report.files,
                    t::FILE_ONE,
                    t::FILE_MANY,
                )];
                if report.traces > 0 {
                    facts.push(format!("{} {}", report.traces, t::TRACES));
                }
                if report.pending > 0 {
                    facts.push(format!("{} {}", report.pending, t::PENDING_BOOT));
                }
                if report.failed > 0 {
                    facts.push(format!("{} {}", report.failed, t::STUCK));
                }
                theme::text(
                    ui,
                    facts.join(" · "),
                    theme::regular(13.0),
                    palette.secondary,
                );
                for error in report.errors.iter().take(3) {
                    theme::text(ui, error.clone(), theme::regular(12.5), palette.dim);
                }
            });
    }

    /// Uma linha de alvo: marcação, nome, detalhe e tamanho. Devolve `true`
    /// quando o clique caiu na linha.
    fn target_row(
        &self,
        ui: &mut egui::Ui,
        palette: &Palette,
        item: &CleanItem,
        selected: bool,
    ) -> bool {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::click());
        if ui.is_rect_visible(rect) {
            let inner = rect.shrink2(Vec2::new(14.0, 8.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.horizontal(|ui| {
                    let (mark, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    let center = mark.center();
                    if selected {
                        ui.painter().circle_filled(center, 11.0, palette.accent);
                        Icon::Check.paint_at(
                            ui,
                            Rect::from_center_size(center, Vec2::splat(13.0)),
                            13.0,
                            palette.on_accent,
                        );
                    } else {
                        ui.painter().circle_stroke(
                            center,
                            11.0,
                            Stroke::new(1.5, palette.text.gamma_multiply(0.25)),
                        );
                    }
                    ui.add_space(14.0);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 150.0).max(120.0));
                        theme::text(ui, &item.name, theme::medium(14.0), palette.text);
                        theme::text(ui, &item.detail, theme::regular(12.5), palette.secondary);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let right = rect.right() - 14.0;
                        ui.painter().text(
                            egui::pos2(right, rect.center().y - 9.0),
                            egui::Align2::RIGHT_CENTER,
                            voidcore::sys::format_bytes(item.bytes),
                            theme::tabular(Weight::Medium, 13.0),
                            palette.text,
                        );
                        ui.painter().text(
                            egui::pos2(right, rect.center().y + 11.0),
                            egui::Align2::RIGHT_CENTER,
                            voidcore::sys::plural(item.files, t::FILE_ONE, t::FILE_MANY),
                            theme::regular(12.0),
                            palette.secondary,
                        );
                    });
                });
            });
        }
        let clicked = response.clicked();
        let _ = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        clicked
    }
}

/// A cor de destaque de um cartão levantado, para telas que precisem dela.
#[allow(dead_code)]
fn card_edge(palette: &Palette) -> Color32 {
    palette.raised_edge(palette.surface)
}
