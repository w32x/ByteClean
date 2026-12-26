// idioma: Rust 2024, arquivo: performance.rs, runtime: desktop (egui), alvo: voidcleaner
//
// Desempenho: Modo Jogo, inicialização automática e leitura ao vivo do
// hardware. O sampler roda no frame a cada segundo; as ações demoradas vão
// para a tarefa em thread própria.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Sense, Vec2};

use crate::screens::common;
use crate::strings as t;
use crate::theme::{self, Icon, Palette, Weight};
use crate::ui::widgets;
use voidcore::hardware::{self, Sampler, Snapshot};
use voidcore::job::Job;
use voidcore::startup::{self, StartupItem, StartupSource};

type Slot<T> = Arc<Mutex<Option<T>>>;

pub struct Performance {
    sampler: Sampler,
    snapshot: Snapshot,
    cpu_ready: bool,
    last_sample: Instant,
    game_active: bool,
    startup: Vec<StartupItem>,
    startup_loaded: bool,
    note: Option<String>,
    job: Job,
    game_slot: Slot<bool>,
    startup_slot: Slot<Vec<StartupItem>>,
}

impl Performance {
    pub fn new() -> Self {
        let mut sampler = Sampler::new();
        // O sysinfo mede uso por diferença entre duas leituras. Uma segunda
        // leitura no mesmo instante da construção devolve 100% em todos os
        // núcleos; a primeira amostra de CPU só vale depois de um segundo.
        let mut snapshot = sampler.sample();
        snapshot.cpu_usage = 0.0;
        for core in &mut snapshot.cores {
            core.usage = 0.0;
        }
        Self {
            sampler,
            snapshot,
            cpu_ready: false,
            last_sample: Instant::now(),
            game_active: voidcore::gamemode::is_active(),
            startup: Vec::new(),
            startup_loaded: false,
            note: None,
            job: Job::new(),
            game_slot: Arc::new(Mutex::new(None)),
            startup_slot: Arc::new(Mutex::new(None)),
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_running()
    }

    pub fn poll(&mut self) {
        if self.last_sample.elapsed() >= Duration::from_secs(1) {
            self.snapshot = self.sampler.sample();
            self.cpu_ready = true;
            self.last_sample = Instant::now();
        }
        if self.busy() {
            return;
        }
        if let Some(active) = self.game_slot.lock().ok().and_then(|mut slot| slot.take()) {
            self.game_active = active;
        }
        if let Some(items) = self
            .startup_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        {
            self.startup = items;
            self.startup_loaded = true;
        }
    }

    pub fn load_startup(&mut self) {
        let slot = Arc::clone(&self.startup_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            reporter.set(0.2, t::STARTUP_READING);
            let items = startup::list();
            reporter.set(1.0, t::STARTUP_READ);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(items);
            }
        });
    }

    fn toggle_game(&mut self) {
        let active = self.game_active;
        let slot = Arc::clone(&self.game_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let result = if active {
                voidcore::gamemode::deactivate(reporter).map(|_| false)
            } else {
                voidcore::gamemode::activate(reporter).map(|_| true)
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(result.unwrap_or(active));
            }
        });
    }

    pub fn header_actions(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let busy = self.busy();
        if crate::app::action_pill(ui, palette, t::ACTION_REFRESH, true, !busy).clicked() {
            self.load_startup();
        }
        if busy {
            ui.add_space(6.0);
            if crate::app::action_pill(ui, palette, t::ACTION_CANCEL, false, true).clicked() {
                self.job.cancel();
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        common::page(ui, palette, t::SCREEN_PERFORMANCE, t::PERFORMANCE_SUBTITLE);
        self.game_card(ui, palette);
        common::gap(ui, 10.0);
        if common::job_card(ui, palette, &self.job.snapshot()) {
            common::gap(ui, 10.0);
        }
        if let Some(note) = self.note.clone() {
            common::status_card(ui, palette, &note, palette.accent);
            common::gap(ui, 10.0);
        }
        self.startup_card(ui, palette);
        common::gap(ui, 16.0);
        self.hardware(ui, palette);
    }

    fn game_card(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        common::card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                theme::text(ui, t::GAME_MODE, theme::medium(14.0), palette.text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    common::badge(
                        ui,
                        palette,
                        if self.game_active {
                            t::STATE_ACTIVE
                        } else {
                            t::STATE_INACTIVE
                        },
                        if self.game_active {
                            palette.accent
                        } else {
                            palette.dim
                        },
                    );
                });
            });
            ui.add_space(4.0);
            theme::text(
                ui,
                t::GAME_MODE_DETAIL,
                theme::regular(12.5),
                palette.secondary,
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if common::button(
                    ui,
                    palette,
                    if self.game_active {
                        t::ACTION_GAME_OFF
                    } else {
                        t::ACTION_GAME_ON
                    },
                    !self.game_active,
                )
                .clicked()
                {
                    self.toggle_game();
                }
                if theme::soft_button(ui, palette, None, t::ACTION_FREE_MEMORY, false).clicked() {
                    let (standby, working) = voidcore::gamemode::purge_memory();
                    self.note = Some(format!(
                        "{} · {}",
                        if standby {
                            t::MEM_STANDBY_OK
                        } else {
                            t::MEM_NO_PERMISSION
                        },
                        if working {
                            t::MEM_WORKING_OK
                        } else {
                            t::MEM_NO_PERMISSION
                        }
                    ));
                }
            });
        });
    }

    fn startup_card(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let enabled = self.startup.iter().filter(|item| item.enabled).count();
        theme::section_title(
            ui,
            palette,
            &format!(
                "{} · {}",
                t::STARTUP_TITLE,
                voidcore::sys::plural(enabled as u64, t::STARTUP_ONE, t::STARTUP_MANY)
            ),
        );
        if !self.startup_loaded && !self.busy() {
            self.load_startup();
        }
        if self.startup.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Play,
                t::STARTUP_EMPTY_TITLE,
                t::STARTUP_EMPTY_BODY,
            );
            return;
        }

        let mut toggle: Option<usize> = None;
        let mut remove: Option<usize> = None;
        common::card(ui, palette, |ui| {
            for (index, item) in self.startup.iter().enumerate() {
                if index > 0 {
                    ui.add_space(6.0);
                }
                common::row(ui, palette, 58.0, Sense::hover(), |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 210.0).max(120.0));
                            theme::text(ui, &item.name, theme::medium(13.5), palette.text);
                            theme::text(
                                ui,
                                format!(
                                    "{} · {}",
                                    item.source.label(),
                                    common::shorten(&item.command, 70)
                                ),
                                theme::regular(11.5),
                                palette.secondary,
                            );
                            if item.stale || item.source == StartupSource::ScheduledTask {
                                ui.horizontal(|ui| {
                                    if item.stale {
                                        common::badge(
                                            ui,
                                            palette,
                                            t::STARTUP_STALE,
                                            palette.warning,
                                        );
                                    }
                                    if item.source == StartupSource::ScheduledTask {
                                        common::badge(ui, palette, t::STARTUP_TASK, palette.dim);
                                    }
                                });
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::soft_button(ui, palette, None, t::ACTION_REMOVE_ITEM, false)
                                .clicked()
                            {
                                remove = Some(index);
                            }
                            if theme::soft_button(
                                ui,
                                palette,
                                None,
                                if item.enabled {
                                    t::ACTION_DISABLE
                                } else {
                                    t::ACTION_ENABLE
                                },
                                !item.enabled,
                            )
                            .clicked()
                            {
                                toggle = Some(index);
                            }
                        });
                    });
                });
            }
        });

        if let Some(index) = toggle {
            let item = self.startup[index].clone();
            let ok = if item.enabled {
                startup::disable(&item)
            } else {
                startup::enable(&item)
            };
            self.note = Some(format!(
                "{} · {}",
                item.name,
                if ok { t::CHANGED } else { t::FAILED }
            ));
            self.load_startup();
        }
        if let Some(index) = remove {
            let item = self.startup[index].clone();
            let ok = startup::delete(&item);
            self.note = Some(format!(
                "{} · {}",
                item.name,
                if ok { t::REMOVED } else { t::FAILED }
            ));
            self.load_startup();
        }
    }

    fn hardware(&self, ui: &mut egui::Ui, palette: &Palette) {
        let snapshot = &self.snapshot;
        theme::section_title(ui, palette, t::HARDWARE_TITLE);
        common::card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                theme::text(ui, t::HARDWARE_CPU, theme::medium(14.0), palette.text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.cpu_ready {
                        theme::text(
                            ui,
                            format!(
                                "{:.0}% · {} {}",
                                snapshot.cpu_usage,
                                snapshot.cores.len().max(1),
                                t::CORES
                            ),
                            theme::tabular(Weight::Regular, 12.0),
                            palette.secondary,
                        );
                    } else {
                        theme::text(
                            ui,
                            format!(
                                "{} · {} {}",
                                t::HARDWARE_READING,
                                snapshot.cores.len().max(1),
                                t::CORES
                            ),
                            theme::tabular(Weight::Regular, 12.0),
                            palette.dim,
                        );
                    }
                });
            });
            theme::text(
                ui,
                common::shorten(&snapshot.cpu_name, 74),
                theme::regular(11.5),
                palette.dim,
            );
            if !self.cpu_ready {
                return;
            }
            ui.add_space(6.0);
            for core in snapshot.cores.iter().take(24) {
                ui.horizontal(|ui| {
                    theme::text(
                        ui,
                        format!("{:02}", core.index),
                        theme::tabular(Weight::Regular, 11.0),
                        palette.dim,
                    );
                    ui.add_space(6.0);
                    let width = (ui.available_width() - 52.0).max(40.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, 8.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let color = if core.usage > 85.0 {
                                palette.danger
                            } else if core.usage > 60.0 {
                                palette.warning
                            } else {
                                palette.accent
                            };
                            common::bar(ui, palette, core.usage / 100.0, color);
                        },
                    );
                    theme::text(
                        ui,
                        format!("{:.0}%", core.usage),
                        theme::tabular(Weight::Regular, 11.0),
                        palette.secondary,
                    );
                });
                ui.add_space(2.0);
            }
        });

        common::gap(ui, 10.0);
        common::card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                theme::text(ui, t::HARDWARE_MEMORY, theme::medium(14.0), palette.text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::text(
                        ui,
                        format!("{:.0}%", snapshot.memory_percent()),
                        theme::tabular(Weight::Regular, 12.0),
                        palette.secondary,
                    );
                });
            });
            ui.add_space(4.0);
            common::bar(
                ui,
                palette,
                snapshot.memory_percent() / 100.0,
                if snapshot.memory_percent() > 85.0 {
                    palette.danger
                } else {
                    palette.accent
                },
            );
            ui.add_space(4.0);
            theme::text(
                ui,
                format!(
                    "{} · {} · {} {}",
                    voidcore::sys::format_bytes(snapshot.used_memory),
                    voidcore::sys::format_bytes(snapshot.available_memory),
                    voidcore::sys::format_bytes(snapshot.used_swap),
                    t::SWAP
                ),
                theme::regular(11.5),
                palette.secondary,
            );
        });

        common::gap(ui, 10.0);
        common::card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                theme::text(ui, t::HARDWARE_NETWORK, theme::medium(14.0), palette.text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::text(
                        ui,
                        format!(
                            "{} {}",
                            t::UPTIME,
                            hardware::format_uptime(snapshot.uptime_secs)
                        ),
                        theme::regular(11.5),
                        palette.dim,
                    );
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                theme::text(ui, t::DOWNLOAD, theme::regular(12.5), palette.secondary);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::text(
                        ui,
                        hardware::format_rate(snapshot.download_bps),
                        theme::tabular(Weight::Medium, 13.0),
                        palette.accent,
                    );
                });
            });
            ui.horizontal(|ui| {
                theme::text(ui, t::UPLOAD, theme::regular(12.5), palette.secondary);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::text(
                        ui,
                        hardware::format_rate(snapshot.upload_bps),
                        theme::tabular(Weight::Medium, 13.0),
                        palette.accent,
                    );
                });
            });
        });

        common::gap(ui, 10.0);
        theme::section_title(ui, palette, t::PROCESSES_TITLE);
        if snapshot.processes.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Play,
                t::PROCESSES_EMPTY_TITLE,
                t::PROCESSES_EMPTY_BODY,
            );
            return;
        }
        common::card(ui, palette, |ui| {
            for (index, process) in snapshot.processes.iter().enumerate() {
                if index > 0 {
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| {
                    theme::text(
                        ui,
                        common::shorten(&process.name, 34),
                        theme::regular(12.5),
                        palette.text,
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::text(
                            ui,
                            voidcore::sys::format_bytes(process.memory),
                            theme::tabular(Weight::Regular, 11.5),
                            palette.secondary,
                        );
                        theme::text(
                            ui,
                            format!("{:.1}%", process.cpu),
                            theme::tabular(Weight::Regular, 11.5),
                            palette.secondary,
                        );
                        theme::text(
                            ui,
                            process.pid.to_string(),
                            theme::tabular(Weight::Regular, 10.5),
                            palette.dim,
                        );
                    });
                });
            }
        });
    }
}
