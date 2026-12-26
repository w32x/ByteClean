// idioma: Rust 2024, arquivo: tweaks.rs, runtime: desktop (egui), alvo: voidcleaner
//
// Ajustes do sistema: o catálogo Win11Debloat/otm.bat com aplicação e reversão
// por item, avisos de administrador e de reinício, e o lote inteiro.

use egui::Sense;

use crate::screens::common;
use crate::strings as t;
use crate::theme::{self, Palette};
use voidcore::tweaks::{self, SystemGroup, TweakItem};

pub struct Tweaks {
    items: Vec<TweakItem>,
    flags: Vec<bool>,
    note: Option<String>,
}

impl Tweaks {
    pub fn new() -> Self {
        let items = tweaks::catalog();
        let flags = tweaks::applied_states(&items);
        Self {
            items,
            flags,
            note: None,
        }
    }

    pub fn poll(&mut self) {}

    fn reload(&mut self) {
        self.flags = tweaks::applied_states(&self.items);
    }

    fn toggle(&mut self, index: usize) {
        let item = self.items[index].clone();
        let was_on = tweaks::is_applied(&item);
        let ok = if was_on {
            tweaks::revert_one(&item)
        } else {
            tweaks::apply_one(&item)
        };
        self.reload();
        let reboot =
            !was_on && (item.group == SystemGroup::Performance || item.touches_command_line());
        self.note = Some(format!(
            "{} · {}{}",
            item.name,
            if ok {
                if was_on { t::RESTORED } else { t::APPLIED }
            } else {
                t::FAILED
            },
            if ok && reboot { t::REBOOT_HINT } else { "" }
        ));
    }

    fn apply_all(&mut self) {
        let report = tweaks::apply_many(&self.items);
        self.reload();
        self.note = Some(format!(
            "{} · {} {} · {}",
            voidcore::sys::plural(report.changed as u64, t::APPLIED_ONE, t::APPLIED_MANY),
            report.failed.len(),
            t::FAILURES,
            t::REBOOT_HINT.trim_start_matches(" · ")
        ));
    }

    fn revert_all(&mut self) {
        let count = tweaks::revert_all(&self.items);
        self.reload();
        self.note = Some(format!(
            "{} {}",
            count,
            voidcore::sys::plural(count as u64, t::REVERTED_ONE, t::REVERTED_MANY)
        ));
    }

    pub fn header_actions(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        if crate::app::action_pill(ui, palette, t::ACTION_REVERT_ALL, false, true).clicked() {
            self.revert_all();
        }
        ui.add_space(6.0);
        if crate::app::action_pill(ui, palette, t::ACTION_APPLY_ALL, true, true).clicked() {
            self.apply_all();
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        common::page(ui, palette, t::SCREEN_TWEAKS, t::TWEAKS_SUBTITLE);
        let applied = self.flags.iter().filter(|flag| **flag).count();
        let total = self.flags.len();

        common::card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                theme::text(ui, t::TWEAKS_STATE, theme::medium(14.0), palette.text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    common::badge(
                        ui,
                        palette,
                        &format!("{applied} {} {total}", t::OF),
                        if applied == total && total > 0 {
                            palette.accent
                        } else if applied > 0 {
                            palette.warning
                        } else {
                            palette.dim
                        },
                    );
                });
            });
            ui.add_space(4.0);
            theme::text(
                ui,
                if tweaks::has_backup() {
                    t::TWEAKS_BACKUP_YES
                } else {
                    t::TWEAKS_BACKUP_NO
                },
                theme::regular(12.0),
                palette.secondary,
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if common::button(ui, palette, t::ACTION_APPLY_ALL, true).clicked() {
                    self.apply_all();
                }
                if theme::soft_button(ui, palette, None, t::ACTION_REVERT_ALL, false).clicked() {
                    self.revert_all();
                }
            });
        });

        if let Some(note) = self.note.clone() {
            common::gap(ui, 10.0);
            common::status_card(ui, palette, &note, palette.accent);
        }

        let groups = group_indices(&self.items);
        for (group, indices) in groups {
            theme::section_title(ui, palette, group.label());
            let mut toggle: Option<usize> = None;
            common::group(ui, palette, |ui| {
                for (position, index) in indices.iter().enumerate() {
                    if position > 0 {
                        ui.add_space(4.0);
                    }
                    let item = &self.items[*index];
                    let hint = if item.requires_admin() {
                        t::REQUIRES_ADMIN
                    } else {
                        ""
                    };
                    if common::toggle_row(
                        ui,
                        palette,
                        item.name,
                        item.detail,
                        self.flags[*index],
                        hint,
                    ) {
                        toggle = Some(*index);
                    }
                }
            });
            if let Some(index) = toggle {
                self.toggle(index);
            }
        }
    }
}

fn group_indices(items: &[TweakItem]) -> Vec<(SystemGroup, Vec<usize>)> {
    let mut groups: Vec<(SystemGroup, Vec<usize>)> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if let Some((_, list)) = groups.iter_mut().find(|(group, _)| *group == item.group) {
            list.push(index);
        } else {
            groups.push((item.group, vec![index]));
        }
    }
    groups
}

/// Linha neutra para telas que só precisam do texto.
#[allow(dead_code)]
fn line(ui: &mut egui::Ui, palette: &Palette, text: &str) {
    common::row(ui, palette, 40.0, Sense::hover(), |ui| {
        theme::text(ui, text, theme::regular(12.5), palette.secondary);
    });
}
