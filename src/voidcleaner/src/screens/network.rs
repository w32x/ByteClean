// idioma: Rust 2024, arquivo: network.rs, runtime: desktop (egui), alvo: voidcleaner
//
// Rede: cache DNS, ARP, DHCP, Winsock, TCP/IP e perfis Wi-Fi salvos. Tudo é
// estado que o Windows reconstrói; nenhuma regra ou senha é alterada.

use std::sync::{Arc, Mutex};

use egui::Sense;

use crate::screens::common;
use crate::strings as t;
use crate::theme::{self, Icon, Palette};
use crate::ui::widgets;
use voidcore::job::Job;
use voidcore::net::{self, WifiProfile};

type Slot<T> = Arc<Mutex<Option<T>>>;

pub struct Network {
    wifi: Vec<WifiProfile>,
    wifi_ready: bool,
    log: Vec<String>,
    note: Option<String>,
    job: Job,
    wifi_slot: Slot<Vec<WifiProfile>>,
    result_slot: Slot<(bool, String)>,
}

impl Network {
    pub fn new() -> Self {
        let mut this = Self {
            wifi: Vec::new(),
            wifi_ready: false,
            log: Vec::new(),
            note: None,
            job: Job::new(),
            wifi_slot: Arc::new(Mutex::new(None)),
            result_slot: Arc::new(Mutex::new(None)),
        };
        this.load_wifi();
        this
    }

    pub fn busy(&self) -> bool {
        self.job.is_running()
    }

    pub fn poll(&mut self) {
        if self.busy() {
            return;
        }
        if let Some(profiles) = self.wifi_slot.lock().ok().and_then(|mut slot| slot.take()) {
            self.wifi = profiles;
            self.wifi_ready = true;
        }
        if let Some((ok, label)) = self
            .result_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        {
            self.log.push(format!(
                "{} · {}",
                label,
                if ok { t::DONE } else { t::FAILED }
            ));
            self.note = Some(format!(
                "{} · {}",
                label,
                if ok { t::DONE } else { t::FAILED }
            ));
        }
    }

    fn load_wifi(&mut self) {
        let slot = Arc::clone(&self.wifi_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            reporter.set(0.3, t::WIFI_READING);
            let profiles = net::wifi_profiles();
            reporter.set(1.0, t::WIFI_READ);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(profiles);
            }
        });
    }

    fn run_net<F>(&mut self, label: &'static str, work: F)
    where
        F: FnOnce() -> bool + Send + 'static,
    {
        let slot = Arc::clone(&self.result_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            reporter.set(0.3, label);
            let ok = work();
            reporter.set(1.0, label);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((ok, label.to_owned()));
            }
        });
    }

    fn forget(&mut self, name: String) {
        let slot = Arc::clone(&self.result_slot);
        self.job.reset();
        self.job.run(move |reporter| {
            reporter.set(0.4, t::WIFI_FORGETTING);
            let ok = net::delete_wifi_profile(&name);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((ok, format!("{} {}", t::WIFI_FORGOT, name)));
            }
        });
    }

    pub fn header_actions(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let busy = self.busy();
        if crate::app::action_pill(ui, palette, t::ACTION_REFRESH, true, !busy).clicked() {
            self.load_wifi();
        }
        if busy {
            ui.add_space(6.0);
            if crate::app::action_pill(ui, palette, t::ACTION_CANCEL, false, true).clicked() {
                self.job.cancel();
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        common::page(ui, palette, t::SCREEN_NETWORK, t::NETWORK_SUBTITLE);
        if common::job_card(ui, palette, &self.job.snapshot()) {
            common::gap(ui, 10.0);
        }
        if let Some(note) = self.note.clone() {
            common::status_card(ui, palette, &note, palette.accent);
            common::gap(ui, 10.0);
        }

        theme::section_title(ui, palette, t::NETWORK_CLEAN);
        common::card(ui, palette, |ui| {
            let mut run: Option<&'static str> = None;
            if common::action_row(
                ui,
                palette,
                t::NET_DNS,
                t::NET_DNS_DETAIL,
                t::ACTION_CLEAN,
                false,
            ) {
                run = Some("dns");
            }
            if common::action_row(
                ui,
                palette,
                t::NET_ARP,
                t::NET_ARP_DETAIL,
                t::ACTION_CLEAN,
                false,
            ) {
                run = Some("arp");
            }
            if common::action_row(
                ui,
                palette,
                t::NET_DHCP,
                t::NET_DHCP_DETAIL,
                t::ACTION_RENEW,
                false,
            ) {
                run = Some("dhcp");
            }
            if common::action_row(
                ui,
                palette,
                t::NET_WINSOCK,
                t::NET_WINSOCK_DETAIL,
                t::ACTION_RESTART,
                false,
            ) {
                run = Some("winsock");
            }
            if common::action_row(
                ui,
                palette,
                t::NET_TCPIP,
                t::NET_TCPIP_DETAIL,
                t::ACTION_RESTART,
                false,
            ) {
                run = Some("tcpip");
            }
            match run {
                Some("dns") => self.run_net(t::NET_DNS, net::flush_dns),
                Some("arp") => self.run_net(t::NET_ARP, net::clear_arp),
                Some("dhcp") => self.run_net(t::NET_DHCP, net::renew_dhcp),
                Some("winsock") => self.run_net(t::NET_WINSOCK, net::reset_winsock),
                Some("tcpip") => self.run_net(t::NET_TCPIP, net::reset_tcpip),
                _ => {}
            }
        });

        common::gap(ui, 12.0);
        theme::section_title(
            ui,
            palette,
            &format!("{} · {}", t::WIFI_PROFILES, self.wifi.len()),
        );
        if !self.wifi_ready && self.wifi.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Globe,
                t::WIFI_READING_TITLE,
                t::WIFI_READING_BODY,
            );
        } else if self.wifi.is_empty() {
            widgets::empty_state(
                ui,
                palette,
                Icon::Globe,
                t::WIFI_EMPTY_TITLE,
                t::WIFI_EMPTY_BODY,
            );
        } else {
            let mut forget: Option<usize> = None;
            common::card(ui, palette, |ui| {
                for (index, profile) in self.wifi.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(4.0);
                    }
                    common::row(ui, palette, 50.0, Sense::hover(), |ui| {
                        ui.horizontal(|ui| {
                            theme::text(ui, &profile.name, theme::medium(13.5), palette.text);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if theme::soft_button(
                                        ui,
                                        palette,
                                        None,
                                        t::ACTION_FORGET,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        forget = Some(index);
                                    }
                                },
                            );
                        });
                    });
                }
            });
            if let Some(index) = forget {
                let name = self.wifi[index].name.clone();
                self.forget(name);
            }
        }

        common::gap(ui, 12.0);
        theme::section_title(ui, palette, t::NET_LOG);
        if self.log.is_empty() {
            theme::text(ui, t::NET_LOG_EMPTY, theme::regular(12.0), palette.dim);
            return;
        }
        common::card(ui, palette, |ui| {
            for line in &self.log {
                theme::text(ui, line.clone(), theme::regular(12.0), palette.secondary);
            }
        });
    }
}
