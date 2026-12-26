// idioma: Rust 2024, arquivo: updates.rs, runtime: desktop (egui), alvo: voidcleaner
//
// Atualizações: winget em lote, inventário de drivers e dispositivos com
// problema. Nada roda no frame: cada chamada externa vai para a tarefa.

use std::sync::{Arc, Mutex};

use egui::Sense;

use crate::screens::common;
use crate::strings as t;
use crate::theme::{self, Icon, Palette, Weight};
use crate::ui::widgets;
use voidcore::job::Job;
use voidcore::updates::{self, DriverInfo, Upgrade};

type Slot<T> = Arc<Mutex<Option<T>>>;

pub struct Updates {
    winget_ok: bool,
    upgrades: Vec<Upgrade>,
    drivers: Vec<DriverInfo>,
    problems: Vec<String>,
    log: String,
    note: Option<String>,
    job: Job,
    upgrade_slot: Slot<(Vec<Upgrade>, Vec<String>)>,
    driver_slot: Slot<Vec<DriverInfo>>,
    result_slot: Slot<(bool, String)>,
}

impl Updates {
    pub fn new() -> Self {
        Self {
            winget_ok: updates::winget_available(),
            upgrades: Vec::new(),
            drivers: Vec::new(),
            problems: updates::problem_devices(),
            log: String::new(),
            note: None,
            job: Job::new(),
            upgrade_slot: Arc::new(Mutex::new(None)),
            driver_slot: Arc::new(Mutex::new(None)),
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
        if let Some((items, errors)) = self
            .upgrade_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        {
            self.note = Some(format!(
                "{} · {}",
                voidcore::sys::plural(items.len() as u64, t::UPDATE_ONE, t::UPDATE_MANY),
                if errors.is_empty() {
                    t::UPDATE_NO_ERRORS.to_owned()
                } else {
                    format!("{} {}", errors.len(), t::UPDATE_ERRORS)
                }
            ));
            self.upgrades = items;
        }
        if let Some(drivers) = self
            .driver_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        {
            self.note = Some(voidcore::sys::plural(
                drivers.len() as u64,
                t::DRIVER_ONE,
                t::DRIVER_MANY,
            ));
            self.drivers = drivers;
        }
        if let Some((ok, log)) = self
            .result_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        {
            self.log = log;
            self.note = Some(if ok {
                t::UPDATE_DONE.to_owned()
            } else {
                t::UPDATE_FAILED.to_owned()
            });
        }
    }

    fn check(&mut self) {
        let slot = Arc::clone(&self.upgrade_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let result = updates::list_upgrades(reporter);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(result);
            }
        });
    }

    fn upgrade_all(&mut self) {
        let slot = Arc::clone(&self.result_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let report = updates::upgrade_all(reporter);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((report.ok, report.log));
            }
        });
    }

    fn upgrade_one(&mut self, id: String) {
        let slot = Arc::clone(&self.result_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let report = updates::upgrade_one(&id, reporter);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((report.ok, report.log));
            }
        });
    }

    fn load_drivers(&mut self) {
        let slot = Arc::clone(&self.driver_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            reporter.set(0.2, t::DRIVERS_READING);
            let drivers = updates::list_drivers();
            reporter.set(1.0, t::DRIVERS_READ);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(drivers);
            }
        });
    }

    fn scan_drivers(&mut self) {
        let slot = Arc::clone(&self.result_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let (ok, log) = updates::scan_drivers(reporter);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((ok, log));
            }
        });
    }

    pub fn header_actions(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let busy = self.busy();
        if crate::app::action_pill(ui, palette, t::ACTION_CHECK_UPDATES, true, !busy).clicked() {
            self.check();
        }
        if busy {
            ui.add_space(6.0);
            if crate::app::action_pill(ui, palette, t::ACTION_CANCEL, false, true).clicked() {
                self.job.cancel();
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        common::page(ui, palette, t::SCREEN_UPDATES, t::UPDATES_SUBTITLE);
        ui.horizontal(|ui| {
            if common::button(ui, palette, t::ACTION_CHECK_UPDATES, true).clicked() {
                self.check();
            }
            if theme::soft_button(ui, palette, None, t::ACTION_UPGRADE_ALL, false).clicked() {
                self.upgrade_all();
            }
            if !self.winget_ok {
                common::badge(ui, palette, t::WINGET_MISSING, palette.danger);
            }
        });
        common::gap(ui, 10.0);
        if common::job_card(ui, palette, &self.job.snapshot()) {
            common::gap(ui, 10.0);
        }
        if let Some(note) = self.note.clone() {
            common::status_card(ui, palette, &note, palette.accent);
            common::gap(ui, 10.0);
        }

        if self.upgrades.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Download,
                t::UPDATES_EMPTY_TITLE,
                t::UPDATES_EMPTY_BODY,
            );
        } else {
            let mut update: Option<usize> = None;
            common::card(ui, palette, |ui| {
                for (index, upgrade) in self.upgrades.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(6.0);
                    }
                    common::row(ui, palette, 58.0, Sense::hover(), |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width((ui.available_width() - 150.0).max(120.0));
                                theme::text(ui, &upgrade.name, theme::medium(13.5), palette.text);
                                let mut detail = format!(
                                    "{} · {} → {}",
                                    upgrade.id, upgrade.current, upgrade.available
                                );
                                if !upgrade.source.is_empty() {
                                    detail.push_str(&format!(" · {}", upgrade.source));
                                }
                                theme::text(
                                    ui,
                                    common::shorten(&detail, 96),
                                    theme::regular(11.5),
                                    palette.secondary,
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if theme::soft_button(
                                        ui,
                                        palette,
                                        None,
                                        t::ACTION_UPDATE,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        update = Some(index);
                                    }
                                },
                            );
                        });
                    });
                }
            });
            if let Some(index) = update {
                self.upgrade_one(self.upgrades[index].id.clone());
            }
        }

        common::gap(ui, 16.0);
        theme::section_title(ui, palette, t::DRIVERS_TITLE);
        ui.horizontal(|ui| {
            if common::button(ui, palette, t::ACTION_LOAD_DRIVERS, true).clicked() {
                self.load_drivers();
            }
            if theme::soft_button(ui, palette, None, t::ACTION_SCAN_DRIVERS, false).clicked() {
                self.scan_drivers();
            }
            if !self.problems.is_empty() {
                common::badge(
                    ui,
                    palette,
                    &voidcore::sys::plural(
                        self.problems.len() as u64,
                        t::PROBLEM_ONE,
                        t::PROBLEM_MANY,
                    ),
                    palette.warning,
                );
            }
        });
        common::gap(ui, 8.0);

        if self.drivers.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Settings,
                t::DRIVERS_EMPTY_TITLE,
                t::DRIVERS_EMPTY_BODY,
            );
        } else {
            common::card(ui, palette, |ui| {
                for (index, driver) in self.drivers.iter().take(160).enumerate() {
                    if index > 0 {
                        ui.add_space(4.0);
                    }
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 120.0).max(120.0));
                            theme::text(
                                ui,
                                if driver.provider.is_empty() {
                                    driver.original.clone()
                                } else {
                                    driver.provider.clone()
                                },
                                theme::medium(12.5),
                                palette.text,
                            );
                            theme::text(
                                ui,
                                common::shorten(
                                    &format!("{} · {}", driver.class, driver.published),
                                    80,
                                ),
                                theme::regular(11.0),
                                palette.secondary,
                            );
                        });
                        theme::text(
                            ui,
                            driver.version.clone(),
                            theme::tabular(Weight::Regular, 11.0),
                            palette.dim,
                        );
                    });
                }
            });
        }

        if !self.problems.is_empty() {
            common::gap(ui, 12.0);
            theme::section_title(ui, palette, t::PROBLEMS_TITLE);
            common::card(ui, palette, |ui| {
                for (index, problem) in self.problems.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(4.0);
                    }
                    theme::text(ui, problem.clone(), theme::regular(11.5), palette.warning);
                }
            });
        }

        common::gap(ui, 16.0);
        theme::section_title(ui, palette, t::OUTPUT_TITLE);
        common::card(ui, palette, |ui| {
            let text = if self.log.trim().is_empty() {
                t::OUTPUT_EMPTY.to_owned()
            } else {
                self.log
                    .lines()
                    .rev()
                    .take(18)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .font(theme::regular(11.5))
                        .color(palette.secondary),
                )
                .wrap()
                .selectable(true),
            );
        });
    }
}
