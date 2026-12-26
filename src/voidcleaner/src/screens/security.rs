// idioma: Rust 2024, arquivo: security.rs, runtime: desktop (egui), alvo: voidcleaner
//
// Segurança: motor YARA próprio com heurística de PE, scripts e persistência.
// Os alvos são escolhidos pelo usuário; a varredura roda em thread própria.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::Sense;

use crate::screens::common;
use crate::strings as t;
use crate::theme::{self, Icon, Palette};
use crate::ui::widgets;
use voidcore::job::Job;
use voidcore::scanner::{self, ScanReport};
use voidcore::yara::Severity;

type Slot<T> = Arc<Mutex<Option<T>>>;

pub struct Security {
    targets: Vec<PathBuf>,
    report: Option<ScanReport>,
    rules: usize,
    note: Option<String>,
    job: Job,
    report_slot: Slot<ScanReport>,
    picker_slot: Slot<PathBuf>,
}

impl Security {
    pub fn new() -> Self {
        let _ = scanner::ensure_default_rules();
        let (rules, _) = scanner::load_all_rules();
        Self {
            targets: Vec::new(),
            report: None,
            rules: rules.len(),
            note: None,
            job: Job::new(),
            report_slot: Arc::new(Mutex::new(None)),
            picker_slot: Arc::new(Mutex::new(None)),
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_running()
    }

    pub fn poll(&mut self) {
        if let Some(path) = self
            .picker_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            && !self.targets.contains(&path)
        {
            self.targets.push(path);
        }
        if self.busy() {
            return;
        }
        if let Some(report) = self
            .report_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        {
            self.note = Some(format!(
                "{} · {} {}",
                voidcore::sys::plural(
                    report.findings.len() as u64,
                    t::FINDING_ONE,
                    t::FINDING_MANY
                ),
                voidcore::sys::plural(report.stats.files, t::FILE_ONE, t::FILE_MANY),
                t::SCANNED
            ));
            self.report = Some(report);
        }
    }

    fn scan(&mut self) {
        let targets = self.targets.clone();
        let slot = Arc::clone(&self.report_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            let cancel = reporter.cancel_flag();
            let report = scanner::scan_targets(&targets, reporter, &cancel);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(report);
            }
        });
    }

    fn pick(&mut self) {
        let slot = Arc::clone(&self.picker_slot);
        std::thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new()
                .set_title(t::PICK_TITLE)
                .pick_folder()
                && let Ok(mut guard) = slot.lock()
            {
                *guard = Some(path);
            }
        });
        self.note = Some(t::PICK_HINT.to_owned());
    }

    pub fn header_actions(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let busy = self.busy();
        if crate::app::action_pill(
            ui,
            palette,
            t::ACTION_SCAN,
            true,
            !busy && !self.targets.is_empty(),
        )
        .clicked()
        {
            self.scan();
        }
        if busy {
            ui.add_space(6.0);
            if crate::app::action_pill(ui, palette, t::ACTION_CANCEL, false, true).clicked() {
                self.job.cancel();
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        common::page(ui, palette, t::SCREEN_SECURITY, t::SECURITY_SUBTITLE);

        common::card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                theme::text(ui, t::SCAN_TARGETS, theme::medium(14.0), palette.text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::text(ui, t::SCAN_TARGETS_HINT, theme::regular(12.0), palette.dim);
                });
            });
            ui.add_space(6.0);
            let mut remove = None;
            ui.horizontal_wrapped(|ui| {
                for (index, target) in self.targets.iter().enumerate() {
                    let label = common::file_label(target);
                    if theme::soft_button(ui, palette, None, &label, true).clicked() {
                        remove = Some(index);
                    }
                }
                if theme::soft_button(ui, palette, None, t::ACTION_ADD_FOLDER, false).clicked() {
                    self.pick();
                }
            });
            if self.targets.is_empty() {
                theme::text(ui, t::SCAN_NO_TARGETS, theme::regular(12.0), palette.dim);
            }
            if let Some(index) = remove {
                self.targets.remove(index);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if common::button(ui, palette, t::ACTION_SCAN_TARGETS, true).clicked() {
                    self.scan();
                }
                if self.busy()
                    && theme::soft_button(ui, palette, None, t::ACTION_CANCEL, false).clicked()
                {
                    self.job.cancel();
                }
                if theme::soft_button(ui, palette, None, t::ACTION_OPEN_RULES, false).clicked() {
                    let dir = voidcore::sys::rules_dir();
                    let _ = std::process::Command::new("explorer.exe")
                        .arg(dir.to_string_lossy().to_string())
                        .spawn();
                }
            });
        });

        common::gap(ui, 10.0);
        if common::job_card(ui, palette, &self.job.snapshot()) {
            common::gap(ui, 10.0);
        }
        if let Some(note) = self.note.clone() {
            common::status_card(ui, palette, &note, palette.accent);
            common::gap(ui, 10.0);
        }

        if let Some(report) = self.report.clone() {
            self.summary(ui, palette, &report);
        }

        common::gap(ui, 12.0);
        theme::section_title(
            ui,
            palette,
            &format!(
                "{} · {} {}",
                t::FINDINGS,
                self.rules,
                voidcore::sys::plural(self.rules as u64, t::RULE_ONE, t::RULE_MANY)
            ),
        );

        let Some(report) = self.report.clone() else {
            widgets::empty_state(
                ui,
                palette,
                Icon::Shield,
                t::SECURITY_EMPTY_TITLE,
                t::SECURITY_EMPTY_BODY,
            );
            return;
        };

        if report.findings.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Shield,
                t::SECURITY_CLEAN_TITLE,
                t::SECURITY_CLEAN_BODY,
            );
            return;
        }

        common::card(ui, palette, |ui| {
            for (index, finding) in report.findings.iter().take(200).enumerate() {
                if index > 0 {
                    ui.add_space(8.0);
                }
                let color = severity_color(palette, finding.severity);
                ui.horizontal(|ui| {
                    common::badge(ui, palette, finding.severity.label(), color);
                    theme::text(ui, &finding.rule, theme::medium(13.0), palette.text);
                });
                theme::text(
                    ui,
                    &finding.description,
                    theme::regular(12.0),
                    palette.secondary,
                );
                theme::text(
                    ui,
                    common::shorten_path(&finding.path, 100),
                    theme::regular(11.0),
                    palette.dim,
                );
                for detail in finding.details.iter().take(3) {
                    theme::text(ui, detail, theme::regular(11.0), palette.dim);
                }
            }
        });
    }

    fn summary(&self, ui: &mut egui::Ui, palette: &Palette, report: &ScanReport) {
        let critical = report
            .findings
            .iter()
            .filter(|finding| finding.severity == Severity::Critical)
            .count();
        let high = report
            .findings
            .iter()
            .filter(|finding| finding.severity == Severity::High)
            .count();
        common::card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                theme::text(ui, t::RESULT, theme::medium(14.0), palette.text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    common::badge(
                        ui,
                        palette,
                        if report.findings.is_empty() {
                            t::CLEAN
                        } else {
                            t::FINDINGS
                        },
                        if report.findings.is_empty() {
                            palette.accent
                        } else {
                            palette.danger
                        },
                    );
                });
            });
            ui.add_space(4.0);
            theme::text(
                ui,
                format!(
                    "{} · {} · {} · {} {}",
                    voidcore::sys::plural(report.stats.files, t::FILE_ONE, t::FILE_MANY),
                    voidcore::sys::format_bytes(report.stats.bytes),
                    voidcore::sys::plural(report.rules_loaded as u64, t::RULE_ONE, t::RULE_MANY),
                    report.stats.skipped,
                    t::SKIPPED
                ),
                theme::regular(11.5),
                palette.secondary,
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                common::badge(
                    ui,
                    palette,
                    &voidcore::sys::plural(critical as u64, t::CRITICAL_ONE, t::CRITICAL_MANY),
                    severity_color(palette, Severity::Critical),
                );
                common::badge(
                    ui,
                    palette,
                    &voidcore::sys::plural(high as u64, t::HIGH_ONE, t::HIGH_MANY),
                    severity_color(palette, Severity::High),
                );
                let rest = report.findings.len().saturating_sub(critical + high);
                common::badge(
                    ui,
                    palette,
                    &format!("{rest} {}", t::LOW_MEDIUM),
                    severity_color(palette, Severity::Medium),
                );
            });
        });
    }
}

fn severity_color(palette: &Palette, severity: Severity) -> egui::Color32 {
    match severity {
        Severity::Low => palette.accent,
        Severity::Medium => palette.warning,
        Severity::High => palette.danger,
        Severity::Critical => palette.danger,
    }
}

/// Linha neutra para telas que só precisam do texto.
#[allow(dead_code)]
fn line(ui: &mut egui::Ui, palette: &Palette, text: &str) {
    common::row(ui, palette, 40.0, Sense::hover(), |ui| {
        theme::text(ui, text, theme::regular(12.5), palette.secondary);
    });
}
