// idioma: Rust 2021, arquivo: startup.rs, runtime: Windows 11, alvo: voidcore
//! Gerenciador de inicialização: Run keys, pastas Startup e tarefas de logon.
//!
//! Desativar segue o mecanismo do próprio Windows: o marcador binário em
//! `Explorer\StartupApproved` recebe `03`. Nada é apagado do Run — o Gerenciador
//! de Tarefas do Windows mostra o mesmo estado, e religar é escrever `02`.

use crate::sys::{self, Hive};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartupSource {
    HkcuRun,
    HklmRun,
    HklmRun32,
    UserFolder,
    CommonFolder,
    ScheduledTask,
}

impl StartupSource {
    pub fn label(self) -> &'static str {
        match self {
            StartupSource::HkcuRun => "HKCU · Run",
            StartupSource::HklmRun => "HKLM · Run",
            StartupSource::HklmRun32 => "HKLM · Run (32 bits)",
            StartupSource::UserFolder => "Pasta Startup (usuário)",
            StartupSource::CommonFolder => "Pasta Startup (todos)",
            StartupSource::ScheduledTask => "Tarefa de logon",
        }
    }

    fn registry(self) -> Option<(Hive, &'static str)> {
        match self {
            StartupSource::HkcuRun => Some((
                Hive::CurrentUser,
                "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            )),
            StartupSource::HklmRun => Some((
                Hive::LocalMachine,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run",
            )),
            StartupSource::HklmRun32 => Some((
                Hive::LocalMachine,
                "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run",
            )),
            _ => None,
        }
    }

    /// Chave do marcador `StartupApproved` correspondente.
    fn approved(self) -> Option<(Hive, &'static str)> {
        match self {
            StartupSource::HkcuRun => Some((
                Hive::CurrentUser,
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run",
            )),
            StartupSource::HklmRun => Some((
                Hive::LocalMachine,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run",
            )),
            StartupSource::HklmRun32 => Some((
                Hive::LocalMachine,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run32",
            )),
            StartupSource::UserFolder => Some((
                Hive::CurrentUser,
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\StartupFolder",
            )),
            StartupSource::CommonFolder => Some((
                Hive::LocalMachine,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\StartupFolder",
            )),
            StartupSource::ScheduledTask => None,
        }
    }

    fn folder(self) -> Option<PathBuf> {
        match self {
            StartupSource::UserFolder => Some(
                sys::roaming_app_data()
                    .join("Microsoft\\Windows\\Start Menu\\Programs\\Startup"),
            ),
            StartupSource::CommonFolder => Some(
                sys::program_data().join("Microsoft\\Windows\\Start Menu\\Programs\\Startup"),
            ),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StartupItem {
    pub source: StartupSource,
    pub name: String,
    pub command: String,
    pub enabled: bool,
    pub kind: u32,
    pub data_hex: String,
    pub file_path: Option<String>,
    pub disabled_path: Option<String>,
    /// O que a entrada aponta não existe mais em disco.
    #[serde(default)]
    pub stale: bool,
    /// Pasta da tarefa agendada, quando a origem é `ScheduledTask`.
    #[serde(default)]
    pub task_path: Option<String>,
}

impl StartupItem {
    pub fn approved_label(&self) -> &'static str {
        if self.stale {
            "programa ausente"
        } else if self.enabled {
            "ativo"
        } else {
            "inativo"
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct DisabledStore {
    items: Vec<StartupItem>,
}

fn store_path() -> PathBuf {
    sys::startup_backup_file()
}

fn load_store() -> DisabledStore {
    std::fs::read_to_string(store_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_store(store: &DisabledStore) -> bool {
    if let Some(parent) = store_path().parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    serde_json::to_string_pretty(store)
        .map(|text| std::fs::write(store_path(), text).is_ok())
        .unwrap_or(false)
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

/// O primeiro byte do marcador é o estado: 02 e 06 ligam, 03 e 07 desligam.
fn approved_disabled(data: &[u8]) -> Option<bool> {
    let first = *data.first()?;
    match first {
        0x02 | 0x06 | 0x00 => Some(false),
        0x03 | 0x07 | 0x01 => Some(true),
        _ => None,
    }
}

fn approved_marker(disabled: bool) -> sys::RegValue {
    let mut data = vec![0u8; 12];
    data[0] = if disabled { 0x03 } else { 0x02 };
    sys::RegValue { kind: 3, data }
}

fn set_approved(item: &StartupItem, disabled: bool) -> bool {
    let Some((hive, key)) = item.source.approved() else {
        return true;
    };
    if !sys::key_exists(hive, key) && !sys::create_key(hive, key) {
        return false;
    }
    sys::write_value(hive, key, &item.name, &approved_marker(disabled))
}

fn is_approved_disabled(item: &StartupItem) -> Option<bool> {
    let (hive, key) = item.source.approved()?;
    let value = sys::read_value(hive, key, &item.name)?;
    approved_disabled(&value.data)
}

/// Caminho que o comando executa, para saber se o alvo ainda existe.
fn command_target(command: &str) -> Option<String> {
    let expanded = sys::expand_env(command.trim());
    if expanded.is_empty() {
        return None;
    }
    if let Some(rest) = expanded.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return Some(rest[..end].to_string());
        }
    }
    let lower = expanded.to_lowercase();
    if let Some(pos) = lower.find(".exe") {
        return Some(expanded[..pos + 4].to_string());
    }
    Some(expanded.split_whitespace().next()?.to_string())
}

fn target_missing(command: &str) -> bool {
    let Some(target) = command_target(command) else {
        return false;
    };
    if !target.contains('\\') && !target.contains('/') {
        // resolvido pelo PATH: não dá para afirmar que sumiu
        return false;
    }
    !Path::new(&target).exists()
}

#[derive(serde::Deserialize)]
struct LogonTask {
    #[serde(default, rename = "Path")]
    path: String,
    #[serde(default, rename = "Name")]
    name: String,
    #[serde(default, rename = "State")]
    state: String,
    #[serde(default, rename = "Exec")]
    exec: String,
    #[serde(default, rename = "Args")]
    args: String,
}

/// Tarefas agendadas com gatilho de logon, fora das tarefas do próprio Windows.
fn logon_tasks() -> Vec<LogonTask> {
    let script = "Get-ScheduledTask -ErrorAction SilentlyContinue | \
        Where-Object { $_.TaskPath -notlike '\\Microsoft\\Windows\\*' -and \
        ($_.Triggers.CimClass.CimClassName -contains 'MSFT_TaskLogonTrigger') } | \
        ForEach-Object { $a = $_.Actions | Where-Object { $_.Execute } | Select-Object -First 1; \
        [pscustomobject]@{ Path = $_.TaskPath; Name = $_.TaskName; State = [string]$_.State; \
        Exec = [string]$a.Execute; Args = [string]$a.Arguments } } | \
        ConvertTo-Json -Depth 3 -Compress";
    let Some(json) = sys::run_powershell_utf8(script) else {
        return Vec::new();
    };
    if let Ok(rows) = serde_json::from_str::<Vec<LogonTask>>(&json) {
        return rows;
    }
    match serde_json::from_str::<LogonTask>(&json) {
        Ok(row) => vec![row],
        Err(_) => Vec::new(),
    }
}

fn task_script(verb: &str, path: &str, name: &str) -> Option<std::process::Output> {
    let safe = |text: &str| {
        !text.is_empty()
            && text.chars().all(|c| {
                c.is_alphanumeric()
                    || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')' | '{' | '}' | ',' | '\\' | '/')
            })
    };
    if !safe(path) || !safe(name) {
        return None;
    }
    let script = format!(
        "{verb} -TaskPath '{}' -TaskName '{}' -Confirm:$false",
        path.replace('\'', "''"),
        name.replace('\'', "''")
    );
    sys::run_powershell(&script).ok()
}

pub fn list() -> Vec<StartupItem> {
    let mut items = Vec::new();
    for source in [
        StartupSource::HkcuRun,
        StartupSource::HklmRun,
        StartupSource::HklmRun32,
    ] {
        let Some((hive, key)) = source.registry() else {
            continue;
        };
        for (name, value) in sys::enum_values(hive, key) {
            let command = value.as_string().unwrap_or_default();
            if command.is_empty() {
                continue;
            }
            items.push(StartupItem {
                source,
                name,
                command,
                enabled: true,
                kind: value.kind,
                data_hex: hex_encode(&value.data),
                file_path: None,
                disabled_path: None,
                stale: false,
                task_path: None,
            });
        }
    }
    for source in [StartupSource::UserFolder, StartupSource::CommonFolder] {
        let Some(dir) = source.folder() else {
            continue;
        };
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.eq_ignore_ascii_case("desktop.ini") || name.starts_with('.') {
                continue;
            }
            items.push(StartupItem {
                source,
                name: name.clone(),
                command: path.to_string_lossy().to_string(),
                enabled: true,
                kind: 0,
                data_hex: String::new(),
                file_path: Some(path.to_string_lossy().to_string()),
                disabled_path: None,
                stale: false,
                task_path: None,
            });
        }
    }

    for task in logon_tasks() {
        if task.name.is_empty() || task.path.is_empty() {
            continue;
        }
        let command = if task.args.trim().is_empty() {
            task.exec.trim().to_string()
        } else {
            format!("{} {}", task.exec.trim(), task.args.trim())
        };
        let stale = target_missing(&command);
        items.push(StartupItem {
            source: StartupSource::ScheduledTask,
            name: task.name,
            command,
            enabled: !task.state.eq_ignore_ascii_case("Disabled"),
            kind: 0,
            data_hex: String::new(),
            file_path: None,
            disabled_path: None,
            stale,
            task_path: Some(task.path),
        });
    }

    // O marcador do Windows manda: se diz desligado, está desligado mesmo que o
    // valor do Run continue no lugar.
    for item in items.iter_mut() {
        if let Some(disabled) = is_approved_disabled(item) {
            item.enabled = !disabled;
        }
        if item.stale || item.file_path.as_deref().map(|path| !Path::new(path).exists()).unwrap_or(false) {
            item.stale = true;
        } else if item.source == StartupSource::ScheduledTask {
            item.stale = target_missing(&item.command);
        } else if item.source != StartupSource::UserFolder
            && item.source != StartupSource::CommonFolder
        {
            item.stale = target_missing(&item.command);
        }
    }

    // Entradas que nós desativamos e que já não aparecem na varredura continuam
    // listadas como inativas, para poderem voltar.
    let store = load_store();
    for stored in store.items {
        if !items
            .iter()
            .any(|i| i.name == stored.name && i.source == stored.source)
        {
            items.push(StartupItem {
                enabled: false,
                ..stored
            });
        }
    }

    items.sort_by(|a, b| {
        b.enabled
            .cmp(&a.enabled)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    items
}

pub fn disable(item: &StartupItem) -> bool {
    if !item.enabled {
        return true;
    }
    let mut stored = item.clone();
    stored.enabled = false;

    match item.source {
        StartupSource::ScheduledTask => {
            let Some(path) = item.task_path.as_deref() else {
                return false;
            };
            match task_script("Disable-ScheduledTask", path, &item.name) {
                Some(out) if out.status.success() => {}
                _ => return false,
            }
        }
        StartupSource::UserFolder | StartupSource::CommonFolder => {
            let Some(path_text) = &item.file_path else {
                return false;
            };
            let path = PathBuf::from(path_text);
            let dir = sys::data_dir().join("startup_disabled");
            let _ = std::fs::create_dir_all(&dir);
            let target = dir.join(&item.name);
            if std::fs::rename(&path, &target).is_err() {
                return false;
            }
            stored.disabled_path = Some(target.to_string_lossy().to_string());
            set_approved(item, true);
        }
        _ => {
            // Marcador do Windows; o valor do Run fica onde está.
            if !set_approved(item, true) {
                return false;
            }
            stored.disabled_path = None;
        }
    }

    let mut store = load_store();
    store
        .items
        .retain(|i| !(i.name == item.name && i.source == item.source));
    store.items.push(stored);
    save_store(&store)
}

pub fn enable(item: &StartupItem) -> bool {
    if item.enabled {
        return true;
    }
    let mut store = load_store();
    let stored = store
        .items
        .iter()
        .find(|i| i.name == item.name && i.source == item.source)
        .cloned();

    match item.source {
        StartupSource::ScheduledTask => {
            let Some(path) = item.task_path.as_deref() else {
                return false;
            };
            match task_script("Enable-ScheduledTask", path, &item.name) {
                Some(out) if out.status.success() => {}
                _ => return false,
            }
        }
        StartupSource::UserFolder | StartupSource::CommonFolder => {
            let Some(entry) = stored else {
                return false;
            };
            let (Some(disabled), Some(original)) = (&entry.disabled_path, &entry.file_path) else {
                return false;
            };
            if std::fs::rename(disabled, original).is_err() {
                return false;
            }
            set_approved(item, false);
        }
        _ => {
            let Some((hive, key)) = item.source.registry() else {
                return false;
            };
            // Versões antigas apagavam o valor: se sumiu, volta do backup.
            if sys::read_value(hive, key, &item.name).is_none() {
                let Some(entry) = stored else {
                    return false;
                };
                let Some(data) = hex_decode(&entry.data_hex) else {
                    return false;
                };
                let value = sys::RegValue {
                    kind: entry.kind,
                    data,
                };
                if !sys::key_exists(hive, key) {
                    sys::create_key(hive, key);
                }
                if !sys::write_value(hive, key, &entry.name, &value) {
                    return false;
                }
            }
            if !set_approved(item, false) {
                return false;
            }
        }
    }

    if let Some(pos) = store
        .items
        .iter()
        .position(|i| i.name == item.name && i.source == item.source)
    {
        store.items.remove(pos);
        save_store(&store)
    } else {
        true
    }
}

/// Remove a entrada de vez: valor do Run, atalho da pasta Startup ou tarefa.
pub fn delete(item: &StartupItem) -> bool {
    let removed = match item.source {
        StartupSource::ScheduledTask => {
            let Some(path) = item.task_path.as_deref() else {
                return false;
            };
            match task_script("Unregister-ScheduledTask", path, &item.name) {
                Some(out) => out.status.success(),
                None => false,
            }
        }
        StartupSource::UserFolder | StartupSource::CommonFolder => {
            let mut ok = true;
            if let Some(path) = &item.file_path {
                let path = PathBuf::from(path);
                if path.exists() {
                    ok = std::fs::remove_file(&path).is_ok();
                }
            }
            if let Some(disabled) = &item.disabled_path {
                let path = PathBuf::from(disabled);
                if path.exists() {
                    let _ = std::fs::remove_file(&path);
                }
            }
            ok
        }
        _ => {
            let Some((hive, key)) = item.source.registry() else {
                return false;
            };
            sys::delete_value(hive, key, &item.name)
        }
    };

    if let Some((hive, key)) = item.source.approved() {
        let _ = sys::delete_value(hive, key, &item.name);
    }

    let mut store = load_store();
    store
        .items
        .retain(|i| !(i.name == item.name && i.source == item.source));
    save_store(&store);
    removed
}

pub fn disable_all() -> usize {
    let items = list();
    let mut count = 0;
    for item in items.iter().filter(|i| i.enabled) {
        if disable(item) {
            count += 1;
        }
    }
    count
}

pub fn enable_all() -> usize {
    let items = list();
    let mut count = 0;
    for item in items.iter().filter(|i| !i.enabled) {
        if enable(item) {
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marcador_desliga_e_liga() {
        let off = approved_marker(true);
        let on = approved_marker(false);
        assert_eq!(off.data[0], 0x03);
        assert_eq!(on.data[0], 0x02);
        assert_eq!(approved_disabled(&off.data), Some(true));
        assert_eq!(approved_disabled(&on.data), Some(false));
    }

    #[test]
    fn alvo_do_comando_sai_do_texto() {
        assert_eq!(
            command_target("\"C:\\Apps\\Um App\\app.exe\" --minimized").as_deref(),
            Some("C:\\Apps\\Um App\\app.exe")
        );
        assert_eq!(
            command_target("C:\\Apps\\app.exe --flag").as_deref(),
            Some("C:\\Apps\\app.exe")
        );
        assert!(target_missing("C:\\Apps\\que-nao-existe-app.exe"));
        assert!(!target_missing("app"));
    }
}
