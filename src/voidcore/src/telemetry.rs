// idioma: Rust 2021, arquivo: telemetry.rs, runtime: Windows 11, alvo: voidcore
//! Catálogo de telemetria/rastreamento do Windows com aplicação reversível.
//! Antes de tocar em qualquer valor, o original é gravado em backup JSON.

use crate::sys::{self, Hive, RegValue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TweakGroup {
    Telemetry,
    Advertising,
    Ai,
    Search,
    Activity,
    Content,
    Gaming,
    Sync,
}

impl TweakGroup {
    pub fn label(self) -> &'static str {
        match self {
            TweakGroup::Telemetry => "Telemetria",
            TweakGroup::Advertising => "Publicidade",
            TweakGroup::Ai => "Recursos de IA",
            TweakGroup::Search => "Busca e web",
            TweakGroup::Activity => "Histórico de atividade",
            TweakGroup::Content => "Conteúdo sugerido",
            TweakGroup::Gaming => "Xbox e captura",
            TweakGroup::Sync => "Sincronização",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TweakKind {
    Dword,
    String,
}

#[derive(Clone, Debug)]
pub struct Tweak {
    pub id: &'static str,
    pub name: &'static str,
    pub detail: &'static str,
    pub group: TweakGroup,
    pub hive: Hive,
    pub key: &'static str,
    pub value: &'static str,
    pub kind: TweakKind,
    pub off_dword: u32,
    pub off_string: &'static str,
    pub service: Option<&'static str>,
    pub requires_admin: bool,
}

impl Tweak {
    pub fn off_value(&self) -> RegValue {
        match self.kind {
            TweakKind::Dword => sys::dword_value(self.off_dword),
            TweakKind::String => sys::string_value(self.off_string),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Origin {
    kind: u32,
    data_hex: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct BackupFile {
    entries: BTreeMap<String, Origin>,
    services: BTreeMap<String, Origin>,
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    for pair in bytes.chunks(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

fn backup_path() -> PathBuf {
    sys::telemetry_backup_file()
}

fn load_backup() -> BackupFile {
    std::fs::read_to_string(backup_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_backup(backup: &BackupFile) -> bool {
    let path = backup_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match serde_json::to_string_pretty(backup) {
        Ok(text) => std::fs::write(path, text).is_ok(),
        Err(_) => false,
    }
}

pub fn catalog() -> Vec<Tweak> {
    const DC: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection";
    const CDM: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager";
    const POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows";
    vec![
        Tweak {
            id: "allow_telemetry",
            name: "Telemetria de diagnóstico",
            detail: "Força o nível mínimo de dados de diagnóstico enviados à Microsoft",
            group: TweakGroup::Telemetry,
            hive: Hive::LocalMachine,
            key: DC,
            value: "AllowTelemetry",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: true,
        },
        Tweak {
            id: "diagtrack_service",
            name: "Serviço DiagTrack",
            detail: "Desativa o serviço de experiências conectadas e telemetria",
            group: TweakGroup::Telemetry,
            hive: Hive::LocalMachine,
            key: "SYSTEM\\CurrentControlSet\\Services\\DiagTrack",
            value: "Start",
            kind: TweakKind::Dword,
            off_dword: 4,
            off_string: "",
            service: Some("DiagTrack"),
            requires_admin: true,
        },
        Tweak {
            id: "dmwappushservice",
            name: "Serviço de rastreamento WAP",
            detail: "Desativa o serviço dmwappushservice, usado por telemetria",
            group: TweakGroup::Telemetry,
            hive: Hive::LocalMachine,
            key: "SYSTEM\\CurrentControlSet\\Services\\dmwappushservice",
            value: "Start",
            kind: TweakKind::Dword,
            off_dword: 4,
            off_string: "",
            service: Some("dmwappushservice"),
            requires_admin: true,
        },
        Tweak {
            id: "siuf",
            name: "Solicitações de feedback",
            detail: "Impede o Windows de pedir feedback periodicamente",
            group: TweakGroup::Telemetry,
            hive: Hive::CurrentUser,
            key: "Software\\Microsoft\\Siuf\\Rules",
            value: "NumberOfSIUFInPeriod",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "advertising_id",
            name: "ID de publicidade",
            detail: "Desliga o identificador de publicidade por usuário",
            group: TweakGroup::Advertising,
            hive: Hive::CurrentUser,
            key: "Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo",
            value: "Enabled",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "tailored_experiences",
            name: "Experiências personalizadas",
            detail: "Impede o uso de dados de diagnóstico para sugestões personalizadas",
            group: TweakGroup::Advertising,
            hive: Hive::CurrentUser,
            key: "Software\\Microsoft\\Windows\\CurrentVersion\\Privacy",
            value: "TailoredExperiencesWithDiagnosticDataEnabled",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "start_suggestions",
            name: "Sugestões ocultas no Iniciar",
            detail: "Bloqueia recomendações e apps promovidos no menu Iniciar",
            group: TweakGroup::Content,
            hive: Hive::CurrentUser,
            key: CDM,
            value: "SubscribedContent-338388Enabled",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "settings_suggestions",
            name: "Sugestões em Configurações",
            detail: "Desliga cartões e dicas sugeridas dentro do app Configurações",
            group: TweakGroup::Content,
            hive: Hive::CurrentUser,
            key: CDM,
            value: "SubscribedContent-338393Enabled",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "lock_screen_spotlight",
            name: "Destaques da tela de bloqueio",
            detail: "Remove conteúdo promocional da tela de bloqueio",
            group: TweakGroup::Content,
            hive: Hive::CurrentUser,
            key: CDM,
            value: "RotatingLockScreenOverlayEnabled",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "copilot",
            name: "Windows Copilot",
            detail: "Desativa o painel de Copilot integrado ao shell",
            group: TweakGroup::Ai,
            hive: Hive::CurrentUser,
            key: "Software\\Policies\\Microsoft\\Windows\\WindowsCopilot",
            value: "TurnOffWindowsCopilot",
            kind: TweakKind::Dword,
            off_dword: 1,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "recall",
            name: "Recall (histórico de IA)",
            detail: "Impede a captura e análise de snapshots da tela",
            group: TweakGroup::Ai,
            hive: Hive::CurrentUser,
            key: "Software\\Policies\\Microsoft\\Windows\\WindowsAI",
            value: "DisableAIDataAnalysis",
            kind: TweakKind::Dword,
            off_dword: 1,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "click_to_do",
            name: "Click to Do",
            detail: "Desativa as ações contextuais de IA sobre a tela",
            group: TweakGroup::Ai,
            hive: Hive::CurrentUser,
            key: "Software\\Policies\\Microsoft\\Windows\\WindowsAI",
            value: "DisableClickToDo",
            kind: TweakKind::Dword,
            off_dword: 1,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "bing_search",
            name: "BingSearchEnabled",
            detail: "Desliga o Bing na barra de pesquisa do shell",
            group: TweakGroup::Search,
            hive: Hive::CurrentUser,
            key: "Software\\Microsoft\\Windows\\CurrentVersion\\Search",
            value: "BingSearchEnabled",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "search_highlights",
            name: "Destaques de busca",
            detail: "Remove conteúdo patrocinado nos resultados do menu Iniciar",
            group: TweakGroup::Search,
            hive: Hive::CurrentUser,
            key: "Software\\Microsoft\\Windows\\CurrentVersion\\Search",
            value: "EnableDynamicContentInWSB",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "activity_feed",
            name: "Feed de atividades",
            detail: "Impede o Windows de coletar o histórico de atividades local",
            group: TweakGroup::Activity,
            hive: Hive::LocalMachine,
            key: "SOFTWARE\\Policies\\Microsoft\\Windows\\System",
            value: "EnableActivityFeed",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: true,
        },
        Tweak {
            id: "publish_activities",
            name: "Publicar atividades",
            detail: "Bloqueia o envio de atividades para a nuvem",
            group: TweakGroup::Activity,
            hive: Hive::LocalMachine,
            key: "SOFTWARE\\Policies\\Microsoft\\Windows\\System",
            value: "PublishUserActivities",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: true,
        },
        Tweak {
            id: "upload_activities",
            name: "Enviar atividades",
            detail: "Impede o upload do histórico de atividades",
            group: TweakGroup::Activity,
            hive: Hive::LocalMachine,
            key: "SOFTWARE\\Policies\\Microsoft\\Windows\\System",
            value: "UploadUserActivities",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: true,
        },
        Tweak {
            id: "widgets",
            name: "Widgets e notícias",
            detail: "Desativa o painel de widgets do Windows",
            group: TweakGroup::Content,
            hive: Hive::LocalMachine,
            key: "SOFTWARE\\Policies\\Microsoft\\Dsh",
            value: "AllowNewsAndInterests",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: true,
        },
        Tweak {
            id: "game_dvr",
            name: "Game DVR",
            detail: "Desliga a captura em segundo plano do Xbox Game Bar",
            group: TweakGroup::Gaming,
            hive: Hive::CurrentUser,
            key: "System\\GameConfigStore",
            value: "GameDVR_Enabled",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "game_bar_tips",
            name: "Dicas do Game Bar",
            detail: "Remove dicas e atalhos promovidos pelo Game Bar",
            group: TweakGroup::Gaming,
            hive: Hive::CurrentUser,
            key: "Software\\Microsoft\\GameBar",
            value: "ShowStartupPanel",
            kind: TweakKind::Dword,
            off_dword: 0,
            off_string: "",
            service: None,
            requires_admin: false,
        },
        Tweak {
            id: "setting_sync",
            name: "Sincronização de configurações",
            detail: "Bloqueia o envio de temas, senhas e preferências para a nuvem",
            group: TweakGroup::Sync,
            hive: Hive::LocalMachine,
            key: "SOFTWARE\\Policies\\Microsoft\\Windows\\SettingSync",
            value: "DisableSettingSync",
            kind: TweakKind::Dword,
            off_dword: 2,
            off_string: "",
            service: None,
            requires_admin: true,
        },
        Tweak {
            id: "wifi_sense",
            name: "Wi-Fi Sense",
            detail: "Impede o compartilhamento automático de redes Wi-Fi",
            group: TweakGroup::Sync,
            hive: Hive::LocalMachine,
            key: POL,
            value: "WiFiSenseDisabled",
            kind: TweakKind::Dword,
            off_dword: 1,
            off_string: "",
            service: None,
            requires_admin: true,
        },
    ]
}

pub fn is_disabled(tweak: &Tweak) -> bool {
    if let Some(service) = tweak.service {
        if let Some(start) = sys::service_start_type(service) {
            if start == 4 {
                return true;
            }
        }
    }
    let Some(current) = sys::read_value(tweak.hive, tweak.key, tweak.value) else {
        return false;
    };
    match tweak.kind {
        TweakKind::Dword => current.as_dword() == Some(tweak.off_dword),
        TweakKind::String => current.as_string().as_deref() == Some(tweak.off_string),
    }
}

pub fn has_backup() -> bool {
    backup_path().exists()
}

#[derive(Clone, Debug, Default)]
pub struct ApplyReport {
    pub changed: usize,
    pub failed: Vec<String>,
}

fn apply(tweak: &Tweak, backup: &mut BackupFile) -> bool {
    let entry_key = tweak.id.to_string();
    if !backup.entries.contains_key(&entry_key) {
        if let Some(original) = sys::read_value(tweak.hive, tweak.key, tweak.value) {
            backup.entries.insert(
                entry_key,
                Origin {
                    kind: original.kind,
                    data_hex: hex_encode(&original.data),
                },
            );
        } else {
            backup.entries.insert(
                entry_key,
                Origin {
                    kind: u32::MAX,
                    data_hex: String::new(),
                },
            );
        }
    }
    if let Some(service) = tweak.service {
        if !backup.services.contains_key(service) {
            if let Some(start) = sys::service_start_type(service) {
                backup.services.insert(
                    service.to_string(),
                    Origin {
                        kind: 0,
                        data_hex: start.to_string(),
                    },
                );
            }
        }
    }

    if !sys::key_exists(tweak.hive, tweak.key) {
        sys::create_key(tweak.hive, tweak.key);
    }
    let mut ok = sys::write_value(tweak.hive, tweak.key, tweak.value, &tweak.off_value());
    if let Some(service) = tweak.service {
        ok = sys::service_set_start_type(service, 4) && ok;
        let _ = sys::service_control(service, "stop");
    }
    ok
}

pub fn apply_many(tweaks: &[Tweak]) -> ApplyReport {
    let mut backup = load_backup();
    let mut report = ApplyReport::default();
    for tweak in tweaks {
        if apply(tweak, &mut backup) {
            report.changed += 1;
        } else {
            report
                .failed
                .push(format!("{} (requer administrador?)", tweak.name));
        }
    }
    save_backup(&backup);
    report
}

pub fn revert(tweak: &Tweak) -> bool {
    let mut backup = load_backup();
    let mut ok = true;
    if let Some(origin) = backup.entries.remove(tweak.id) {
        if origin.kind == u32::MAX {
            sys::delete_value(tweak.hive, tweak.key, tweak.value);
        } else if let Some(data) = hex_decode(&origin.data_hex) {
            let value = RegValue {
                kind: origin.kind,
                data,
            };
            if !sys::key_exists(tweak.hive, tweak.key) {
                sys::create_key(tweak.hive, tweak.key);
            }
            ok = sys::write_value(tweak.hive, tweak.key, tweak.value, &value);
        }
    }
    if let Some(service) = tweak.service {
        if let Some(origin) = backup.services.remove(service) {
            if let Ok(start) = origin.data_hex.parse::<u32>() {
                sys::service_set_start_type(service, start);
                if start != 4 {
                    let _ = sys::service_control(service, "start");
                }
            }
        }
    }
    save_backup(&backup);
    ok
}

pub fn revert_all(tweaks: &[Tweak]) -> usize {
    let mut count = 0;
    for tweak in tweaks {
        if revert(tweak) {
            count += 1;
        }
    }
    count
}

pub fn backup_file() -> PathBuf {
    backup_path()
}

#[cfg(test)]
mod tests {
    #[test]
    fn privacy_catalog_has_no_location_toggle() {
        let catalog = super::catalog();
        assert!(catalog.iter().all(|tweak| tweak.id != "location"));
        assert!(catalog
            .iter()
            .all(|tweak| tweak.name != "Localização do sistema"));
    }
}
