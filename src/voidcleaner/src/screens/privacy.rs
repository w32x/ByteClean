// idioma: Rust 2024, arquivo: privacy.rs, runtime: desktop (egui), alvo: voidcleaner
//
// Privacidade: o catálogo de telemetria do sistema, com interruptor por item,
// aplicação em lote e reversão a partir do backup.

use std::sync::{Arc, Mutex};

use egui::Sense;

use crate::screens::common;
use crate::strings as t;
use crate::theme::{self, Palette};
use voidcore::gamebar::{self, GameBarState};
use voidcore::job::Job;
use voidcore::startapps;
use voidcore::telemetry::{self, Tweak, TweakGroup};

type Slot<T> = Arc<Mutex<Option<T>>>;

pub struct Privacy {
    tweaks: Vec<Tweak>,
    flags: Vec<bool>,
    note: Option<String>,
    present: bool,
    gamebar_state: GameBarState,
    job: Job,
    result_slot: Slot<String>,
}

impl Privacy {
    pub fn new() -> Self {
        let tweaks = telemetry::catalog();
        let flags = tweaks.iter().map(telemetry::is_disabled).collect();
        Self {
            tweaks,
            flags,
            note: None,
            present: startapps::entries_present(),
            gamebar_state: gamebar::state(),
            job: Job::new(),
            result_slot: Arc::new(Mutex::new(None)),
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_running()
    }

    pub fn poll(&mut self) {
        if self.busy() {
            return;
        }
        self.present = startapps::entries_present();
        self.gamebar_state = gamebar::state();
        if let Some(note) = self
            .result_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        {
            self.note = Some(note);
        }
    }

    fn reload(&mut self) {
        self.flags = self.tweaks.iter().map(telemetry::is_disabled).collect();
    }

    fn remove_startapps(&mut self) {
        let slot = Arc::clone(&self.result_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let report = startapps::remove(reporter);
            let text = if report.errors.is_empty() {
                format!(
                    "entradas removidas · {} linhas do banco limpas · backup em {} · reinicie para concluir",
                    report.residue_removed, report.backup
                )
            } else {
                format!("remoção parcial: {}", report.errors.join(" · "))
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(text);
            }
        });
    }

    fn restore_startapps(&mut self) {
        let slot = Arc::clone(&self.result_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let ok = startapps::restore(reporter);
            let text = if ok {
                "manifesto restaurado — reinicie para concluir"
            } else {
                "nenhum backup encontrado ou falha no re-registro"
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(text.to_string());
            }
        });
    }

    fn apply_gamebar(&mut self) {
        let slot = Arc::clone(&self.result_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let text = match gamebar::neutralize(reporter) {
                Ok(()) => t::GAMEBAR_APPLIED.to_string(),
                Err(error) => format!("{}: {error}", t::FAILED),
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(text);
            }
        });
    }

    fn revert_gamebar(&mut self) {
        let slot = Arc::clone(&self.result_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let text = match gamebar::revert(reporter) {
                Ok(()) => t::GAMEBAR_REVERTED.to_string(),
                Err(error) => format!("{}: {error}", t::FAILED),
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(text);
            }
        });
    }

    fn toggle(&mut self, index: usize) {
        let tweak = self.tweaks[index].clone();
        let disabled = telemetry::is_disabled(&tweak);
        let ok = if disabled {
            telemetry::revert(&tweak)
        } else {
            telemetry::apply_many(std::slice::from_ref(&tweak)).changed > 0
        };
        self.reload();
        self.note = Some(format!(
            "{} · {}",
            tweak.name,
            if ok {
                if disabled { t::RESTORED } else { t::DISABLED }
            } else {
                t::FAILED
            }
        ));
    }

    pub fn header_actions(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        if crate::app::action_pill(ui, palette, t::ACTION_REVERT_ALL, false, true).clicked() {
            let count = telemetry::revert_all(&self.tweaks);
            self.reload();
            self.note = Some(format!(
                "{} {}",
                count,
                voidcore::sys::plural(count as u64, t::REVERTED_ONE, t::REVERTED_MANY)
            ));
        }
        ui.add_space(6.0);
        if crate::app::action_pill(ui, palette, t::ACTION_DISABLE_ALL, true, true).clicked() {
            let report = telemetry::apply_many(&self.tweaks);
            self.reload();
            self.note = Some(format!(
                "{} · {} {}",
                voidcore::sys::plural(report.changed as u64, t::APPLIED_ONE, t::APPLIED_MANY),
                report.failed.len(),
                t::FAILURES
            ));
        }
        if self.busy() {
            ui.add_space(6.0);
            if crate::app::action_pill(ui, palette, t::ACTION_CANCEL, false, true).clicked() {
                self.job.cancel();
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        common::page(ui, palette, t::SCREEN_PRIVACY, t::PRIVACY_SUBTITLE);
        let disabled = self.flags.iter().filter(|flag| **flag).count();
        let total = self.flags.len();

        common::card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_min_width(0.0);
                    ui.set_max_width((ui.available_width() - 120.0).max(120.0));
                    theme::paragraph(ui, t::TELEMETRY_STATE, theme::medium(14.0), palette.text);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    common::badge(
                        ui,
                        palette,
                        &format!("{disabled} {} {total}", t::OF),
                        if disabled == total && total > 0 {
                            palette.accent
                        } else if disabled > 0 {
                            palette.warning
                        } else {
                            palette.dim
                        },
                    );
                });
            });
            ui.add_space(4.0);
            common::detail(
                ui,
                palette,
                if telemetry::has_backup() {
                    t::PRIVACY_BACKUP_YES
                } else {
                    t::PRIVACY_BACKUP_NO
                },
                theme::regular(12.0),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if common::button(ui, palette, t::ACTION_DISABLE_ALL, true).clicked() {
                    let report = telemetry::apply_many(&self.tweaks);
                    self.reload();
                    self.note = Some(format!(
                        "{} · {} {}",
                        voidcore::sys::plural(
                            report.changed as u64,
                            t::APPLIED_ONE,
                            t::APPLIED_MANY
                        ),
                        report.failed.len(),
                        t::FAILURES
                    ));
                }
                if theme::soft_button(ui, palette, None, t::ACTION_REVERT_ALL, false).clicked() {
                    let count = telemetry::revert_all(&self.tweaks);
                    self.reload();
                    self.note = Some(format!(
                        "{} {}",
                        count,
                        voidcore::sys::plural(count as u64, t::REVERTED_ONE, t::REVERTED_MANY)
                    ));
                }
            });
        });

        common::gap(ui, 14.0);
        theme::section_title(ui, palette, t::STARTAPPS_TITLE);
        let present = self.present;
        let busy = self.busy();
        let mut remove_click = false;
        let mut restore_click = false;
        common::card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_min_width(0.0);
                    ui.set_max_width((ui.available_width() - 120.0).max(120.0));
                    theme::paragraph(ui, t::STARTAPPS_TITLE, theme::medium(14.0), palette.text);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    common::badge(
                        ui,
                        palette,
                        if present {
                            t::STARTAPPS_PRESENT
                        } else {
                            t::STARTAPPS_REMOVED
                        },
                        if present { palette.warning } else { palette.accent },
                    );
                });
            });
            ui.add_space(4.0);
            common::detail(ui, palette, t::STARTAPPS_NOTE, theme::regular(12.0));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if common::button(ui, palette, t::ACTION_STARTAPPS_REMOVE, true).clicked() {
                    remove_click = true;
                }
                if theme::soft_button(ui, palette, None, t::ACTION_STARTAPPS_RESTORE, false)
                    .clicked()
                {
                    restore_click = true;
                }
                if busy {
                    common::badge(ui, palette, "…", palette.dim);
                }
            });
        });
        if remove_click {
            self.remove_startapps();
        }
        if restore_click {
            self.restore_startapps();
        }
        if common::job_card(ui, palette, &self.job.snapshot()) {
            common::gap(ui, 10.0);
        }

        common::gap(ui, 14.0);
        theme::section_title(ui, palette, t::GAMEBAR_TITLE);
        let (badge_text, badge_color) = match self.gamebar_state {
            GameBarState::Neutralized => (t::GAMEBAR_NEUTRALIZED, palette.accent),
            GameBarState::Orphaned => (t::GAMEBAR_ORPHANED, palette.warning),
            GameBarState::Bound => (t::GAMEBAR_BOUND, palette.dim),
            GameBarState::Absent => (t::GAMEBAR_ABSENT, palette.dim),
        };
        let mut gamebar_apply_click = false;
        let mut gamebar_revert_click = false;
        common::card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_min_width(0.0);
                    ui.set_max_width((ui.available_width() - 120.0).max(120.0));
                    theme::paragraph(ui, t::GAMEBAR_TITLE, theme::medium(14.0), palette.text);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    common::badge(ui, palette, badge_text, badge_color);
                });
            });
            ui.add_space(4.0);
            common::detail(ui, palette, t::GAMEBAR_NOTE, theme::regular(12.0));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if common::button(ui, palette, t::ACTION_GAMEBAR_APPLY, true).clicked() {
                    gamebar_apply_click = true;
                }
                if theme::soft_button(ui, palette, None, t::ACTION_GAMEBAR_REVERT, false).clicked()
                {
                    gamebar_revert_click = true;
                }
            });
        });
        if gamebar_apply_click {
            self.apply_gamebar();
        }
        if gamebar_revert_click {
            self.revert_gamebar();
        }

        if let Some(note) = self.note.clone() {
            common::gap(ui, 10.0);
            common::status_card(ui, palette, &note, palette.accent);
        }

        let groups = group_indices(&self.tweaks);
        for (group, indices) in groups {
            theme::section_title(ui, palette, group.label());
            let mut toggle: Option<usize> = None;
            common::group(ui, palette, |ui| {
                for (position, index) in indices.iter().enumerate() {
                    if position > 0 {
                        ui.add_space(4.0);
                    }
                    let tweak = &self.tweaks[*index];
                    let hint = if tweak.requires_admin {
                        t::REQUIRES_ADMIN
                    } else {
                        ""
                    };
                    if common::toggle_row(
                        ui,
                        palette,
                        tweak.name,
                        tweak.detail,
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

fn group_indices(tweaks: &[Tweak]) -> Vec<(TweakGroup, Vec<usize>)> {
    let mut groups: Vec<(TweakGroup, Vec<usize>)> = Vec::new();
    for (index, tweak) in tweaks.iter().enumerate() {
        if let Some((_, list)) = groups.iter_mut().find(|(group, _)| *group == tweak.group) {
            list.push(index);
        } else {
            groups.push((tweak.group, vec![index]));
        }
    }
    groups
}

/// Uma linha neutra, para telas que só precisam do texto.
#[allow(dead_code)]
fn line(ui: &mut egui::Ui, palette: &Palette, text: &str) {
    common::row(ui, palette, 40.0, Sense::hover(), |ui| {
        theme::text(ui, text, theme::regular(12.5), palette.secondary);
    });
}
