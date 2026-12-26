// idioma: Rust 2024, arquivo: programs.rs, runtime: desktop (egui), alvo: voidcleaner
//
// Programas: pacotes da Store marcados como bloatware e o inventário completo
// de programas instalados, com desinstalação e limpeza de rastros.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use egui::Sense;

use crate::screens::common;
use crate::strings as t;
use crate::theme::{self, Icon, Palette, Weight};
use crate::ui::widgets;
use voidcore::bloatware::{self, BloatItem};
use voidcore::job::Job;
use voidcore::uninstall::{self, InstalledApp};

type Slot<T> = Arc<Mutex<Option<T>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProgramsTab {
    Bloat,
    Apps,
}

pub struct Programs {
    tab: ProgramsTab,
    bloat: Vec<BloatItem>,
    selected: HashSet<String>,
    apps: Vec<InstalledApp>,
    note: Option<String>,
    log: String,
    job: Job,
    bloat_slot: Slot<(Vec<BloatItem>, Vec<String>)>,
    apps_slot: Slot<(Vec<InstalledApp>, Vec<String>)>,
    result_slot: Slot<(bool, String)>,
}

impl Programs {
    pub fn new() -> Self {
        Self {
            tab: ProgramsTab::Bloat,
            bloat: Vec::new(),
            selected: HashSet::new(),
            apps: Vec::new(),
            note: None,
            log: String::new(),
            job: Job::new(),
            bloat_slot: Arc::new(Mutex::new(None)),
            apps_slot: Arc::new(Mutex::new(None)),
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
        if let Some((items, errors)) = self.bloat_slot.lock().ok().and_then(|mut slot| slot.take())
        {
            self.selected = items
                .iter()
                .filter(|item| item.recommended && !item.package.non_removable)
                .map(|item| item.package.name.clone())
                .collect();
            self.note = Some(format!(
                "{} · {}",
                voidcore::sys::plural(items.len() as u64, t::PACKAGE_ONE, t::PACKAGE_MANY),
                if errors.is_empty() {
                    t::NO_ERRORS.to_owned()
                } else {
                    format!("{} {}", errors.len(), t::FAILURES)
                }
            ));
            self.bloat = items;
        }
        if let Some((apps, errors)) = self.apps_slot.lock().ok().and_then(|mut slot| slot.take()) {
            self.note = Some(format!(
                "{} · {}",
                voidcore::sys::plural(apps.len() as u64, t::PROGRAM_ONE, t::PROGRAM_MANY),
                if errors.is_empty() {
                    t::NO_ERRORS.to_owned()
                } else {
                    format!("{} {}", errors.len(), t::FAILURES)
                }
            ));
            self.apps = apps;
        }
        if let Some((ok, log)) = self
            .result_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        {
            self.log = log;
            self.note = Some(if ok {
                t::DONE.to_owned()
            } else {
                t::FAILED.to_owned()
            });
        }
    }

    fn load_bloat(&mut self) {
        let slot = Arc::clone(&self.bloat_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            reporter.set(0.3, t::BLOAT_READING);
            let result = bloatware::list();
            reporter.set(1.0, t::BLOAT_READ);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(result);
            }
        });
    }

    fn load_apps(&mut self) {
        let slot = Arc::clone(&self.apps_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let cancel = reporter.cancel_flag();
            reporter.set(0.2, t::APPS_READING);
            let result = uninstall::list(&cancel);
            reporter.set(1.0, t::APPS_READ);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(result);
            }
        });
    }

    fn remove_bloat(&mut self) {
        let names: Vec<String> = self
            .bloat
            .iter()
            .filter(|item| self.selected.contains(&item.package.name))
            .map(|item| item.package.name.clone())
            .collect();
        if names.is_empty() {
            self.note = Some(t::NOTHING_SELECTED.to_owned());
            return;
        }
        let slot = Arc::clone(&self.result_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let report = bloatware::remove(&names, reporter);
            let log = report.log.join("\n");
            let ok = report.failed == 0;
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((ok, log));
            }
        });
    }

    fn uninstall_app(&mut self, app: InstalledApp) {
        let slot = Arc::clone(&self.result_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let report = uninstall::uninstall(&app, reporter);
            let traces = uninstall::scan_traces(&app);
            let mut log = format!("{}\n{}\n", report.message, report.command);
            if report.removed && !traces.is_empty() {
                let purge = uninstall::purge(&app, &traces, reporter);
                log.push_str(&format!(
                    "{} {} · {} {} · {} {}",
                    purge.keys,
                    t::PURGE_KEYS,
                    purge.dirs,
                    t::PURGE_DIRS,
                    purge.files,
                    t::PURGE_FILES
                ));
            }
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((report.removed, log));
            }
        });
    }

    pub fn header_actions(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let busy = self.busy();
        if crate::app::action_pill(ui, palette, t::ACTION_REFRESH, true, !busy).clicked() {
            match self.tab {
                ProgramsTab::Bloat => self.load_bloat(),
                ProgramsTab::Apps => self.load_apps(),
            }
        }
        if busy {
            ui.add_space(6.0);
            if crate::app::action_pill(ui, palette, t::ACTION_CANCEL, false, true).clicked() {
                self.job.cancel();
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        common::page(ui, palette, t::SCREEN_PROGRAMS, t::PROGRAMS_SUBTITLE);
        ui.horizontal(|ui| {
            if widgets::filter_chip(ui, palette, t::TAB_BLOAT, self.tab == ProgramsTab::Bloat)
                .clicked()
            {
                self.tab = ProgramsTab::Bloat;
            }
            if widgets::filter_chip(ui, palette, t::TAB_APPS, self.tab == ProgramsTab::Apps)
                .clicked()
            {
                self.tab = ProgramsTab::Apps;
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

        match self.tab {
            ProgramsTab::Bloat => self.bloat_body(ui, palette),
            ProgramsTab::Apps => self.apps_body(ui, palette),
        }
    }

    fn bloat_body(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.horizontal(|ui| {
            if common::button(ui, palette, t::ACTION_LIST_BLOAT, true).clicked() {
                self.load_bloat();
            }
            if !self.bloat.is_empty()
                && common::button(ui, palette, t::ACTION_REMOVE_SELECTED, false).clicked()
            {
                self.remove_bloat();
            }
            if !self.bloat.is_empty() {
                common::badge(
                    ui,
                    palette,
                    &format!("{} {}", self.selected.len(), t::SELECTED),
                    palette.accent,
                );
            }
        });
        common::gap(ui, 10.0);

        if self.bloat.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Archive,
                t::BLOAT_EMPTY_TITLE,
                t::BLOAT_EMPTY_BODY,
            );
            return;
        }

        let mut toggle: Option<String> = None;
        common::card(ui, palette, |ui| {
            for (index, item) in self.bloat.iter().enumerate() {
                if index > 0 {
                    ui.add_space(4.0);
                }
                let mut on = self.selected.contains(&item.package.name);
                let removable = !item.package.non_removable;
                common::row(ui, palette, 52.0, Sense::hover(), |ui| {
                    ui.horizontal(|ui| {
                        let mut value = on;
                        let response = widgets::switch(ui, palette, &mut value);
                        if response.clicked() && removable {
                            on = !on;
                            toggle = Some(item.package.name.clone());
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 150.0).max(120.0));
                            theme::text(ui, &item.label, theme::medium(13.5), palette.text);
                            theme::text(
                                ui,
                                common::shorten(
                                    &format!("{} · {}", item.package.name, item.package.version),
                                    78,
                                ),
                                theme::regular(11.0),
                                palette.secondary,
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !removable {
                                common::badge(ui, palette, t::PROTECTED, palette.dim);
                            } else if item.recommended {
                                common::badge(ui, palette, t::RECOMMENDED, palette.warning);
                            }
                        });
                    });
                });
            }
        });

        if let Some(name) = toggle
            && !self.selected.remove(&name)
        {
            self.selected.insert(name);
        }

        if !self.log.trim().is_empty() {
            common::gap(ui, 12.0);
            theme::section_title(ui, palette, t::OUTPUT_TITLE);
            common::card(ui, palette, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(self.log.clone())
                            .font(theme::regular(11.0))
                            .color(palette.secondary),
                    )
                    .wrap()
                    .selectable(true),
                );
            });
        }
    }

    fn apps_body(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.horizontal(|ui| {
            if common::button(ui, palette, t::ACTION_LIST_APPS, true).clicked() {
                self.load_apps();
            }
            if !self.apps.is_empty() {
                let total: u64 = self.apps.iter().map(|app| app.size_bytes).sum();
                common::badge(
                    ui,
                    palette,
                    &format!(
                        "{} · {}",
                        voidcore::sys::plural(
                            self.apps.len() as u64,
                            t::PROGRAM_ONE,
                            t::PROGRAM_MANY
                        ),
                        voidcore::sys::format_bytes(total)
                    ),
                    palette.accent,
                );
            }
        });
        common::gap(ui, 10.0);

        if self.apps.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Folder,
                t::APPS_EMPTY_TITLE,
                t::APPS_EMPTY_BODY,
            );
            return;
        }

        let mut uninstall_index: Option<usize> = None;
        common::card(ui, palette, |ui| {
            for (index, app) in self.apps.iter().enumerate() {
                if index > 0 {
                    ui.add_space(4.0);
                }
                common::row(ui, palette, 56.0, Sense::hover(), |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 220.0).max(120.0));
                            theme::text(ui, &app.name, theme::medium(13.5), palette.text);
                            theme::text(
                                ui,
                                common::shorten(
                                    &format!(
                                        "{} · {} · {}",
                                        app.publisher,
                                        app.version,
                                        app.kind.label()
                                    ),
                                    88,
                                ),
                                theme::regular(11.0),
                                palette.secondary,
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::soft_button(ui, palette, None, t::ACTION_UNINSTALL, false)
                                .clicked()
                            {
                                uninstall_index = Some(index);
                            }
                            theme::text(
                                ui,
                                voidcore::sys::format_bytes(app.size_bytes),
                                theme::tabular(Weight::Regular, 11.5),
                                palette.secondary,
                            );
                        });
                    });
                });
            }
        });

        if let Some(index) = uninstall_index {
            self.uninstall_app(self.apps[index].clone());
        }

        if !self.log.trim().is_empty() {
            common::gap(ui, 12.0);
            theme::section_title(ui, palette, t::OUTPUT_TITLE);
            common::card(ui, palette, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(self.log.clone())
                            .font(theme::regular(11.0))
                            .color(palette.secondary),
                    )
                    .wrap()
                    .selectable(true),
                );
            });
        }
    }
}
