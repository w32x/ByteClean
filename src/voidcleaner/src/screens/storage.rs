// idioma: Rust 2024, arquivo: storage.rs, runtime: desktop (egui), alvo: voidcleaner
//
// Armazenamento: duplicados por hash, arquivos grandes, pastas vazias e
// triturador. Toda varredura roda em thread própria; o frame só lê o resultado.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::{Color32, Sense};

use crate::screens::common;
use crate::strings as t;
use crate::theme::{self, Icon, Palette, Weight};
use crate::ui::widgets;
use voidcore::job::Job;
use voidcore::storage::{self, DuplicateGroup, FileEntry};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageTab {
    Duplicates,
    Large,
    Empty,
    Shredder,
}

impl StorageTab {
    const ALL: [StorageTab; 4] = [
        StorageTab::Duplicates,
        StorageTab::Large,
        StorageTab::Empty,
        StorageTab::Shredder,
    ];

    fn label(self) -> &'static str {
        match self {
            StorageTab::Duplicates => t::TAB_DUPLICATES,
            StorageTab::Large => t::TAB_LARGE,
            StorageTab::Empty => t::TAB_EMPTY,
            StorageTab::Shredder => t::TAB_SHREDDER,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Picker {
    Root,
    Shred,
}

type Slot<T> = Arc<Mutex<Option<T>>>;

pub struct Storage {
    tab: StorageTab,
    roots: Vec<PathBuf>,
    drives: Vec<(String, u64, u64)>,
    duplicates: Vec<DuplicateGroup>,
    large: Vec<FileEntry>,
    empty: Vec<PathBuf>,
    shred: Vec<PathBuf>,
    armed: Option<String>,
    note: Option<String>,
    job: Job,
    duplicate_slot: Slot<Vec<DuplicateGroup>>,
    large_slot: Slot<Vec<FileEntry>>,
    empty_slot: Slot<Vec<PathBuf>>,
    shred_slot: Slot<storage::ShredReport>,
    picker_slot: Slot<PathBuf>,
    picker: Option<Picker>,
}

impl Storage {
    pub fn new() -> Self {
        Self {
            tab: StorageTab::Duplicates,
            roots: vec![PathBuf::from("C:\\")],
            drives: storage::drives(),
            duplicates: Vec::new(),
            large: Vec::new(),
            empty: Vec::new(),
            shred: Vec::new(),
            armed: None,
            note: None,
            job: Job::new(),
            duplicate_slot: Arc::new(Mutex::new(None)),
            large_slot: Arc::new(Mutex::new(None)),
            empty_slot: Arc::new(Mutex::new(None)),
            shred_slot: Arc::new(Mutex::new(None)),
            picker_slot: Arc::new(Mutex::new(None)),
            picker: None,
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_running()
    }

    pub fn poll(&mut self) {
        if self.busy() {
            return;
        }
        if let Some(path) = self
            .picker_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        {
            match self.picker.take() {
                Some(Picker::Root) if !self.roots.contains(&path) => {
                    self.roots.push(path);
                }
                Some(Picker::Shred) if !self.shred.contains(&path) => {
                    self.shred.push(path);
                }
                Some(_) | None => {}
            }
        }
        if let Some(groups) = self
            .duplicate_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        {
            let wasted: u64 = groups.iter().map(|group| group.wasted).sum();
            self.note = Some(format!(
                "{} em {}",
                voidcore::sys::format_bytes(wasted),
                voidcore::sys::plural(groups.len() as u64, t::GROUP_ONE, t::GROUP_MANY)
            ));
            self.duplicates = groups;
            self.armed = None;
        }
        if let Some(files) = self.large_slot.lock().ok().and_then(|mut slot| slot.take()) {
            let total: u64 = files.iter().map(|file| file.bytes).sum();
            self.note = Some(format!(
                "{} · {}",
                voidcore::sys::plural(files.len() as u64, t::FILE_ONE, t::FILE_MANY),
                voidcore::sys::format_bytes(total)
            ));
            self.large = files;
            self.armed = None;
        }
        if let Some(dirs) = self.empty_slot.lock().ok().and_then(|mut slot| slot.take()) {
            self.note = Some(voidcore::sys::plural(
                dirs.len() as u64,
                t::EMPTY_ONE,
                t::EMPTY_MANY,
            ));
            self.empty = dirs;
        }
        if let Some(report) = self.shred_slot.lock().ok().and_then(|mut slot| slot.take()) {
            self.note = Some(format!(
                "{} {} · {} {}",
                report.files,
                t::SHRED_FILES,
                voidcore::sys::format_bytes(report.bytes),
                t::SHRED_BYTES
            ));
            if report.files > 0 {
                self.shred.clear();
            }
        }
    }

    fn run<F>(&mut self, work: F)
    where
        F: FnOnce(&voidcore::job::Reporter) + Send + 'static,
    {
        self.job.reset();
        self.job.run(work);
    }

    fn scan_duplicates(&mut self) {
        let roots = self.roots.clone();
        let slot = Arc::clone(&self.duplicate_slot);
        self.run(move |reporter| {
            let cancel = reporter.cancel_flag();
            let groups = storage::find_duplicates(&roots, 1024 * 1024, reporter, &cancel);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(groups);
            }
        });
    }

    fn scan_large(&mut self) {
        let roots = self.roots.clone();
        let slot = Arc::clone(&self.large_slot);
        self.run(move |reporter| {
            let cancel = reporter.cancel_flag();
            let files = storage::find_large(&roots, 200 * 1024 * 1024, 200, reporter, &cancel);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(files);
            }
        });
    }

    fn scan_empty(&mut self) {
        let roots = self.roots.clone();
        let slot = Arc::clone(&self.empty_slot);
        self.run(move |reporter| {
            let cancel = reporter.cancel_flag();
            let dirs = storage::find_empty_dirs(&roots, reporter, &cancel);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(dirs);
            }
        });
    }

    fn run_shred(&mut self) {
        let targets = self.shred.clone();
        let slot = Arc::clone(&self.shred_slot);
        self.run(move |reporter| {
            let cancel = reporter.cancel_flag();
            let report = storage::shred(&targets, 3, reporter, &cancel);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(report);
            }
        });
    }

    fn pick(&mut self, picker: Picker) {
        self.picker = Some(picker);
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
        if crate::app::action_pill(ui, palette, t::ACTION_SCAN, true, !busy).clicked() {
            match self.tab {
                StorageTab::Duplicates => self.scan_duplicates(),
                StorageTab::Large => self.scan_large(),
                StorageTab::Empty => self.scan_empty(),
                StorageTab::Shredder => {}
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
        common::page(ui, palette, t::SCREEN_STORAGE, t::STORAGE_SUBTITLE);
        self.drives_card(ui, palette);
        common::gap(ui, 10.0);
        self.roots_card(ui, palette);
        common::gap(ui, 12.0);
        self.tabs(ui, palette);
        common::gap(ui, 12.0);

        if common::job_card(ui, palette, &self.job.snapshot()) {
            common::gap(ui, 10.0);
        }
        if let Some(note) = self.note.clone() {
            common::status_card(ui, palette, &note, palette.accent);
            common::gap(ui, 10.0);
        }

        match self.tab {
            StorageTab::Duplicates => self.duplicates_body(ui, palette),
            StorageTab::Large => self.large_body(ui, palette),
            StorageTab::Empty => self.empty_body(ui, palette),
            StorageTab::Shredder => self.shredder_body(ui, palette),
        }
    }

    fn drives_card(&self, ui: &mut egui::Ui, palette: &Palette) {
        common::card(ui, palette, |ui| {
            for (index, (mount, free, total)) in self.drives.iter().enumerate() {
                if index > 0 {
                    ui.add_space(10.0);
                }
                ui.horizontal(|ui| {
                    theme::text(ui, mount.clone(), theme::medium(13.5), palette.text);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::text(
                            ui,
                            format!("{} {}", voidcore::sys::format_bytes(*free), t::FREE_OF),
                            theme::tabular(Weight::Regular, 12.0),
                            palette.secondary,
                        );
                    });
                });
                let used = total.saturating_sub(*free);
                let ratio = if *total == 0 {
                    0.0
                } else {
                    used as f32 / *total as f32
                };
                let color = if ratio > 0.9 {
                    palette.danger
                } else if ratio > 0.75 {
                    palette.warning
                } else {
                    palette.accent
                };
                ui.add_space(4.0);
                common::bar(ui, palette, ratio, color);
            }
        });
    }

    fn roots_card(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        common::card(ui, palette, |ui| {
            ui.horizontal(|ui| {
                theme::text(ui, t::STORAGE_ROOTS, theme::medium(14.0), palette.text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::text(ui, t::STORAGE_ROOTS_HINT, theme::regular(12.0), palette.dim);
                });
            });
            ui.add_space(6.0);
            let mut remove = None;
            ui.horizontal_wrapped(|ui| {
                for (index, root) in self.roots.iter().enumerate() {
                    let label = common::file_label(root);
                    if theme::soft_button(ui, palette, None, &label, true).clicked() {
                        remove = Some(index);
                    }
                }
                if theme::soft_button(ui, palette, None, t::ACTION_ADD_FOLDER, false).clicked() {
                    self.pick(Picker::Root);
                }
            });
            if let Some(index) = remove {
                self.roots.remove(index);
            }
        });
    }

    fn tabs(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.horizontal(|ui| {
            for tab in StorageTab::ALL {
                if widgets::filter_chip(ui, palette, tab.label(), self.tab == tab).clicked() {
                    self.tab = tab;
                    self.armed = None;
                }
            }
        });
    }

    fn duplicates_body(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.horizontal(|ui| {
            if common::button(ui, palette, t::ACTION_FIND_DUPLICATES, true).clicked() {
                self.scan_duplicates();
            }
            if !self.duplicates.is_empty() {
                let wasted: u64 = self.duplicates.iter().map(|group| group.wasted).sum();
                common::badge(
                    ui,
                    palette,
                    &format!(
                        "{} em {}",
                        voidcore::sys::format_bytes(wasted),
                        voidcore::sys::plural(
                            self.duplicates.len() as u64,
                            t::GROUP_ONE,
                            t::GROUP_MANY
                        )
                    ),
                    palette.warning,
                );
            }
        });
        common::gap(ui, 10.0);

        if self.duplicates.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Copy,
                t::DUPLICATES_EMPTY_TITLE,
                t::DUPLICATES_EMPTY_BODY,
            );
            return;
        }

        let mut delete: Option<usize> = None;
        common::card(ui, palette, |ui| {
            for (index, group) in self.duplicates.iter().enumerate() {
                if index > 0 {
                    ui.add_space(8.0);
                }
                let key = format!("dup-{}", group.hash);
                let armed = self.armed.as_deref() == Some(key.as_str());
                common::row(ui, palette, 60.0, Sense::hover(), |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 190.0).max(120.0));
                            theme::text(
                                ui,
                                format!(
                                    "{} · {} {}",
                                    voidcore::sys::plural(
                                        group.files.len() as u64,
                                        t::FILE_ONE,
                                        t::FILE_MANY
                                    ),
                                    voidcore::sys::format_bytes(group.bytes_each),
                                    t::EACH
                                ),
                                theme::medium(13.5),
                                palette.text,
                            );
                            theme::text(
                                ui,
                                common::shorten_path(&group.files[0].to_string_lossy(), 90),
                                theme::regular(11.5),
                                palette.secondary,
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let label = if armed {
                                t::ACTION_CONFIRM_DELETE
                            } else {
                                t::ACTION_DELETE_COPIES
                            };
                            if theme::soft_button(ui, palette, None, label, armed).clicked() {
                                delete = Some(index);
                            }
                        });
                    });
                });
            }
        });

        if let Some(index) = delete {
            let key = format!("dup-{}", self.duplicates[index].hash);
            if self.armed.as_deref() == Some(key.as_str()) {
                let group = self.duplicates[index].clone();
                let mut removed = 0u64;
                for path in group.files.iter().skip(1) {
                    if std::fs::remove_file(path).is_ok() {
                        removed += 1;
                    }
                }
                self.duplicates.retain(|item| item.hash != group.hash);
                self.armed = None;
                self.note = Some(format!(
                    "{} {} · {}",
                    removed,
                    t::COPIES_REMOVED,
                    voidcore::sys::format_bytes(group.bytes_each * removed)
                ));
            } else {
                self.armed = Some(key);
                self.note = Some(t::CONFIRM_COPIES.to_owned());
            }
        }
    }

    fn large_body(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.horizontal(|ui| {
            if common::button(ui, palette, t::ACTION_FIND_LARGE, true).clicked() {
                self.scan_large();
            }
        });
        common::gap(ui, 10.0);

        if self.large.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::File,
                t::LARGE_EMPTY_TITLE,
                t::LARGE_EMPTY_BODY,
            );
            return;
        }

        let mut delete: Option<usize> = None;
        common::card(ui, palette, |ui| {
            for (index, file) in self.large.iter().enumerate() {
                if index > 0 {
                    ui.add_space(6.0);
                }
                let armed = self.armed.as_deref() == Some(format!("large-{index}").as_str());
                common::row(ui, palette, 58.0, Sense::hover(), |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 190.0).max(120.0));
                            theme::text(
                                ui,
                                common::file_label(&file.path),
                                theme::medium(13.5),
                                palette.text,
                            );
                            theme::text(
                                ui,
                                common::shorten_path(&file.path.to_string_lossy(), 96),
                                theme::regular(11.5),
                                palette.secondary,
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::soft_button(
                                ui,
                                palette,
                                None,
                                if armed {
                                    t::ACTION_CONFIRM
                                } else {
                                    t::ACTION_DELETE
                                },
                                armed,
                            )
                            .clicked()
                            {
                                delete = Some(index);
                            }
                            theme::text(
                                ui,
                                voidcore::sys::format_bytes(file.bytes),
                                theme::tabular(Weight::Medium, 12.5),
                                palette.text,
                            );
                        });
                    });
                });
            }
        });

        if let Some(index) = delete {
            let key = format!("large-{index}");
            if self.armed.as_deref() == Some(key.as_str()) {
                let file = self.large[index].clone();
                match std::fs::remove_file(&file.path) {
                    Ok(()) => {
                        self.large.retain(|item| item.path != file.path);
                        self.note =
                            Some(format!("{} {}", common::file_label(&file.path), t::REMOVED));
                    }
                    Err(err) => self.note = Some(format!("{}: {err}", t::FAILED)),
                }
                self.armed = None;
            } else {
                self.armed = Some(key);
                self.note = Some(t::CONFIRM_PERMANENT.to_owned());
            }
        }
    }

    fn empty_body(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.horizontal(|ui| {
            if common::button(ui, palette, t::ACTION_FIND_EMPTY, true).clicked() {
                self.scan_empty();
            }
            if !self.empty.is_empty()
                && common::button(
                    ui,
                    palette,
                    &format!(
                        "{} {}",
                        t::ACTION_REMOVE,
                        voidcore::sys::plural(self.empty.len() as u64, t::EMPTY_ONE, t::EMPTY_MANY)
                    ),
                    false,
                )
                .clicked()
            {
                let (removed, _) = storage::delete_empty_dirs(&self.empty);
                self.empty.clear();
                self.note = Some(format!("{} {} {}", removed, t::EMPTY_ONE, t::REMOVED));
            }
        });
        common::gap(ui, 10.0);

        if self.empty.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Folder,
                t::EMPTY_EMPTY_TITLE,
                t::EMPTY_EMPTY_BODY,
            );
            return;
        }

        common::card(ui, palette, |ui| {
            for (index, dir) in self.empty.iter().take(300).enumerate() {
                if index > 0 {
                    ui.add_space(6.0);
                }
                theme::text(
                    ui,
                    common::shorten_path(&dir.to_string_lossy(), 110),
                    theme::regular(12.0),
                    palette.secondary,
                );
            }
        });
    }

    fn shredder_body(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.horizontal(|ui| {
            let armed = self.armed.as_deref() == Some("shred");
            if common::button(
                ui,
                palette,
                if armed {
                    t::ACTION_CONFIRM_SHRED
                } else {
                    t::ACTION_SHRED
                },
                !armed,
            )
            .clicked()
            {
                if armed {
                    self.armed = None;
                    self.run_shred();
                } else {
                    self.armed = Some("shred".into());
                    self.note = Some(t::SHRED_HINT.to_owned());
                }
            }
            if theme::soft_button(ui, palette, None, t::ACTION_ADD_FOLDER, false).clicked() {
                self.pick(Picker::Shred);
            }
        });
        common::gap(ui, 10.0);

        if self.shred.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Trash,
                t::SHRED_EMPTY_TITLE,
                t::SHRED_EMPTY_BODY,
            );
            return;
        }

        let mut remove = None;
        common::card(ui, palette, |ui| {
            for (index, path) in self.shred.iter().enumerate() {
                if index > 0 {
                    ui.add_space(6.0);
                }
                common::row(ui, palette, 48.0, Sense::hover(), |ui| {
                    ui.horizontal(|ui| {
                        theme::text(
                            ui,
                            common::shorten_path(&path.to_string_lossy(), 100),
                            theme::regular(12.0),
                            palette.secondary,
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::soft_button(ui, palette, None, t::ACTION_REMOVE_ITEM, false)
                                .clicked()
                            {
                                remove = Some(index);
                            }
                        });
                    });
                });
            }
        });
        if let Some(index) = remove {
            self.shred.remove(index);
        }

        common::gap(ui, 10.0);
        theme::text(ui, t::SHRED_FOOTNOTE, theme::regular(12.0), palette.dim);
    }
}

/// Cor de destaque do cartão de armazenamento.
#[allow(dead_code)]
fn accent(palette: &Palette) -> Color32 {
    palette.accent
}
