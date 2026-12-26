// idioma: Rust 2021, arquivo: uninstall.rs, runtime: Windows 11, alvo: voidcore
//! Desinstalador de programas: enumeração das chaves Uninstall, execução do comando
//! nativo do instalador (com troca de /I por /X em MSI) e remoção forçada com
//! varredura de sobras — registro, pastas de instalação e atalhos.

use crate::job::Reporter;
use crate::sys::{self, Hive};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

const ROOT_LOCAL: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
const ROOT_WOW: &str = "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
const ROOT_USER: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppKind {
    Desktop,
    Msi,
    Store,
}

impl AppKind {
    pub fn label(self) -> &'static str {
        match self {
            AppKind::Desktop => "desktop",
            AppKind::Msi => "MSI",
            AppKind::Store => "Store",
        }
    }
}

#[derive(Clone, Debug)]
pub struct InstalledApp {
    pub id: String,
    pub hive: Hive,
    pub key: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    /// Já formatada em DD/MM/AAAA; vazia quando o instalador não grava.
    pub install_date: String,
    pub size_bytes: u64,
    pub kind: AppKind,
    pub install_location: String,
    pub uninstall_string: String,
    pub quiet_uninstall: String,
    pub display_icon: String,
    pub url: String,
}

impl InstalledApp {
    pub fn hive_label(&self) -> &'static str {
        match self.hive {
            Hive::CurrentUser => "HKCU",
            Hive::LocalMachine => "HKLM",
        }
    }

    /// Chave completa legível, como o Geek mostra no menu "Registro".
    pub fn registry_path(&self) -> String {
        format!("{}\\{}", self.hive.prefix(), self.key)
    }

    pub fn location_path(&self) -> Option<PathBuf> {
        if self.install_location.is_empty() {
            None
        } else {
            Some(PathBuf::from(&self.install_location))
        }
    }
}

// ---------------------------------------------------------------- leitura

fn hive_tag(hive: Hive) -> &'static str {
    match hive {
        Hive::CurrentUser => "hkcu",
        Hive::LocalMachine => "hklm",
    }
}

fn value_string(map: &BTreeMap<String, sys::RegValue>, name: &str) -> String {
    map.get(&name.to_lowercase())
        .and_then(|value| value.as_string())
        .map(|text| text.trim().trim_matches('\0').trim().to_string())
        .unwrap_or_default()
}

fn value_dword(map: &BTreeMap<String, sys::RegValue>, name: &str) -> Option<u32> {
    map.get(&name.to_lowercase())
        .and_then(|value| value.as_dword())
}

fn expand(text: &str) -> String {
    let expanded = sys::expand_env(text);
    expanded.trim().trim_matches('"').trim().to_string()
}

fn format_date(raw: &str) -> String {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 8 {
        return raw.to_string();
    }
    format!("{}/{}/{}", &digits[6..8], &digits[4..6], &digits[0..4])
}

/// Lê uma chave de desinstalação. `None` quando é componente de sistema, update
/// ou não tem nome — o mesmo filtro que o Geek aplica na lista.
fn read_entry(hive: Hive, root: &str, key: &str) -> Option<InstalledApp> {
    let path = format!("{root}\\{key}");
    let values: BTreeMap<String, sys::RegValue> = sys::enum_values(hive, &path)
        .into_iter()
        .map(|(name, value)| (name.to_lowercase(), value))
        .collect();
    if values.is_empty() {
        return None;
    }
    let name = value_string(&values, "DisplayName");
    if name.is_empty() {
        return None;
    }
    if value_dword(&values, "SystemComponent") == Some(1) {
        return None;
    }
    if !value_string(&values, "ParentKeyName").is_empty() {
        return None;
    }
    let release = value_string(&values, "ReleaseType").to_lowercase();
    if release.contains("update") || release.contains("hotfix") {
        return None;
    }

    let uninstall = expand(&value_string(&values, "UninstallString"));
    let quiet = expand(&value_string(&values, "QuietUninstallString"));
    let msi_flag = value_dword(&values, "WindowsInstaller") == Some(1)
        || uninstall.to_lowercase().contains("msiexec");
    let product_code = if msi_flag && key.starts_with('{') {
        Some(key.to_string())
    } else {
        None
    };
    let mut uninstall = uninstall;
    if uninstall.is_empty() {
        if let Some(code) = &product_code {
            uninstall = format!("MsiExec.exe /X{code}");
        }
    }

    let estimated = value_dword(&values, "EstimatedSize").unwrap_or(0) as u64;
    Some(InstalledApp {
        id: format!("{}|{}", hive_tag(hive), key.to_lowercase()),
        hive,
        key: key.to_string(),
        name,
        version: value_string(&values, "DisplayVersion"),
        publisher: value_string(&values, "Publisher"),
        install_date: format_date(&value_string(&values, "InstallDate")),
        size_bytes: estimated.saturating_mul(1024),
        kind: if msi_flag { AppKind::Msi } else { AppKind::Desktop },
        install_location: expand(&value_string(&values, "InstallLocation")),
        uninstall_string: uninstall,
        quiet_uninstall: quiet,
        display_icon: expand(&value_string(&values, "DisplayIcon")),
        url: value_string(&values, "URLInfoAbout"),
    })
}

/// Todas as raízes de desinstalação, na ordem em que o Geek varre.
fn uninstall_roots() -> [(Hive, &'static str); 3] {
    [
        (Hive::LocalMachine, ROOT_LOCAL),
        (Hive::LocalMachine, ROOT_WOW),
        (Hive::CurrentUser, ROOT_USER),
    ]
}

// ---------------------------------------------------------------- tamanho

#[derive(Serialize, Deserialize, Default)]
struct SizeCache {
    entries: BTreeMap<String, u64>,
}

fn cache_key(app: &InstalledApp) -> String {
    format!("{}|{}|{}", app.id, app.version, app.install_date)
}

fn load_cache() -> SizeCache {
    std::fs::read_to_string(sys::uninstall_cache_file())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_cache(cache: &SizeCache) {
    if let Ok(text) = serde_json::to_string(cache) {
        let _ = std::fs::write(sys::uninstall_cache_file(), text);
    }
}

/// Mede a pasta com orçamento de tempo e arquivos. Instalações gigantes ficam
/// com tamanho zero (a interface mostra "—") em vez de travar a listagem.
fn folder_size(path: &Path, cancel: &AtomicBool, budget: Duration) -> u64 {
    let started = Instant::now();
    let mut bytes = 0u64;
    let mut files = 0u64;
    for entry in WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        files += 1;
        if entry.file_type().is_file() {
            if let Ok(meta) = entry.metadata() {
                bytes += meta.len();
            }
        }
        if files % 2_000 == 0 && (started.elapsed() > budget || files > 120_000) {
            return 0;
        }
    }
    bytes
}

// ---------------------------------------------------------------- listagem

/// Lista os programas instalados. Chaves duplicadas entre 32/64 bits são
/// colapsadas pelo par nome + comando de desinstalação.
pub fn list(cancel: &AtomicBool) -> (Vec<InstalledApp>, Vec<String>) {
    let mut errors = Vec::new();
    let mut apps: Vec<InstalledApp> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for (hive, root) in uninstall_roots() {
        if !sys::key_exists(hive, root) {
            continue;
        }
        for key in sys::enum_keys(hive, root) {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            let Some(app) = read_entry(hive, root, &key) else {
                continue;
            };
            let dedupe = format!(
                "{}|{}",
                app.name.to_lowercase(),
                app.uninstall_string.to_lowercase()
            );
            if !seen.insert(dedupe) {
                continue;
            }
            apps.push(app);
        }
    }

    let mut cache = load_cache();
    let mut cache_dirty = false;
    for app in apps.iter_mut() {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        if app.size_bytes > 0 {
            continue;
        }
        let key = cache_key(app);
        if let Some(size) = cache.entries.get(&key) {
            app.size_bytes = *size;
            continue;
        }
        let Some(location) = app.location_path() else {
            continue;
        };
        if !location.is_dir() {
            continue;
        }
        let measured = folder_size(&location, cancel, Duration::from_secs(4));
        if measured > 0 {
            app.size_bytes = measured;
            cache.entries.insert(key, measured);
            cache_dirty = true;
        }
    }
    if cache_dirty {
        save_cache(&cache);
    }

    apps.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.version.cmp(&b.version))
    });

    if apps.is_empty() && errors.is_empty() {
        errors.push("nenhuma entrada de desinstalação encontrada".to_string());
    }
    (apps, errors)
}

// ---------------------------------------------------------------- comando

/// Separa executável e argumentos de um `UninstallString`, respeitando aspas e
/// caminhos com espaço que vêm sem aspas.
fn split_command(command: &str) -> (String, Vec<String>) {
    let text = command.trim();
    if text.is_empty() {
        return (String::new(), Vec::new());
    }
    if let Some(rest) = text.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            let program = rest[..end].to_string();
            let args = tokenize(&rest[end + 1..]);
            return (program, args);
        }
    }
    let lower = text.to_lowercase();
    if let Some(pos) = lower.find(".exe") {
        let cut = pos + 4;
        if cut == text.len() || text.as_bytes()[cut].is_ascii_whitespace() {
            let program = text[..cut].to_string();
            let args = tokenize(&text[cut..]);
            return (program, args);
        }
    }
    let mut parts = text.splitn(2, char::is_whitespace);
    let program = parts.next().unwrap_or_default().to_string();
    let args = parts.next().map(tokenize).unwrap_or_default();
    (program, args)
}

fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in text.trim().chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Converte a linha de manutenção do MSI (`/I`) na de desinstalação (`/X`).
fn msi_switch(args: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        let lower = arg.to_lowercase();
        if lower.starts_with("/i{") {
            out.push(format!("/X{}", &arg[2..]));
        } else if lower == "/i" || lower == "-i" {
            out.push(if lower.starts_with('-') {
                "-X".to_string()
            } else {
                "/X".to_string()
            });
        } else {
            out.push(arg);
        }
    }
    out
}

fn is_msi_command(program: &str) -> bool {
    Path::new(program)
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase() == "msiexec.exe")
        .unwrap_or(false)
}

#[derive(Clone, Debug)]
pub struct UninstallReport {
    pub command: String,
    pub exit_code: Option<i32>,
    pub removed: bool,
    pub message: String,
}

/// Executa o desinstalador nativo e espera o processo mais os filhos. A remoção
/// é confirmada pela ausência da chave no registro — o código de saída não basta.
pub fn uninstall(app: &InstalledApp, reporter: &Reporter) -> UninstallReport {
    // Entrada sem comando interativo ainda pode ter um quiet uninstall.
    let mut command_text = if app.uninstall_string.trim().is_empty() {
        app.quiet_uninstall.clone()
    } else {
        app.uninstall_string.clone()
    };
    if command_text.is_empty() {
        return UninstallReport {
            command: String::new(),
            exit_code: None,
            removed: false,
            message: "esta entrada não tem comando de desinstalação — use a remoção forçada"
                .to_string(),
        };
    }
    let (program, args) = split_command(&command_text);
    if program.is_empty() {
        return UninstallReport {
            command: command_text,
            exit_code: None,
            removed: false,
            message: "comando de desinstalação vazio ou ilegível".to_string(),
        };
    }
    let args = if is_msi_command(&program) {
        msi_switch(args)
    } else {
        args
    };
    command_text = if args.is_empty() {
        program.clone()
    } else {
        format!("{program} {}", args.join(" "))
    };
    reporter.set(0.15, format!("Executando {command_text}"));

    let exists = Path::new(&program).exists()
        || program.to_lowercase().ends_with("msiexec.exe")
        || program.to_lowercase().ends_with("rundll32.exe");
    if !exists {
        return UninstallReport {
            command: command_text,
            exit_code: None,
            removed: false,
            message: format!("o desinstalador não existe mais em {program}"),
        };
    }

    let mut command = std::process::Command::new(&program);
    command.args(&args);
    if let Some(location) = app.location_path() {
        if location.is_dir() {
            command.current_dir(location);
        }
    }
    let spawned = command.spawn();
    let mut exit_code = None;
    match spawned {
        Ok(mut child) => {
            let pid = child.id();
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        exit_code = status.code();
                        break;
                    }
                    Ok(None) => {
                        if reporter.is_cancelled() {
                            let _ = child.kill();
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(300));
                    }
                    Err(_) => break,
                }
            }
            reporter.set(0.7, "Aguardando processos do desinstalador");
            wait_children(pid, reporter, Instant::now() + Duration::from_secs(180));
        }
        Err(err) => {
            return UninstallReport {
                command: command_text,
                exit_code: None,
                removed: false,
                message: format!("não foi possível iniciar o desinstalador: {err}"),
            }
        }
    }

    reporter.set(0.9, "Conferindo o registro");
    let mut removed = !sys::key_exists(app.hive, &app.key);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !removed && Instant::now() < deadline && !reporter.is_cancelled() {
        std::thread::sleep(Duration::from_millis(700));
        removed = !sys::key_exists(app.hive, &app.key);
    }

    let message = if removed {
        "removido · a entrada saiu do registro".to_string()
    } else if exit_code == Some(0) || exit_code.is_none() {
        "o desinstalador terminou, mas a entrada continua no registro — use a remoção forçada para varrer as sobras".to_string()
    } else {
        format!(
            "o desinstalador saiu com código {} e a entrada continua no registro",
            exit_code.unwrap_or(-1)
        )
    };
    UninstallReport {
        command: command_text,
        exit_code,
        removed,
        message,
    }
}

#[cfg(windows)]
fn child_pids(parent: u32) -> Vec<u32> {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot.is_null() || snapshot == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                if entry.th32ParentProcessID == parent {
                    out.push(entry.th32ProcessID);
                }
                entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        windows_sys::Win32::Foundation::CloseHandle(snapshot);
    }
    out
}

#[cfg(not(windows))]
fn child_pids(_parent: u32) -> Vec<u32> {
    Vec::new()
}

fn wait_children(parent: u32, reporter: &Reporter, deadline: Instant) {
    loop {
        if Instant::now() > deadline || reporter.is_cancelled() {
            return;
        }
        if child_pids(parent).is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

// ---------------------------------------------------------------- sobras

#[derive(Clone, Debug, Default)]
pub struct Traces {
    pub keys: Vec<(Hive, String)>,
    pub dirs: Vec<PathBuf>,
    pub shortcuts: Vec<PathBuf>,
    /// Valores de Run/RunOnce que apontam para a pasta do programa.
    pub run_values: Vec<(Hive, String, String)>,
    /// Serviços cujo ImagePath vive dentro da pasta do programa.
    pub services: Vec<String>,
}

impl Traces {
    pub fn total(&self) -> usize {
        self.keys.len()
            + self.dirs.len()
            + self.shortcuts.len()
            + self.run_values.len()
            + self.services.len()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

fn norm(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn candidate_folders(app: &InstalledApp) -> Vec<PathBuf> {
    let wanted = norm(&app.name);
    if wanted.len() < 4 {
        return Vec::new();
    }
    let mut bases = vec![
        sys::local_app_data(),
        sys::roaming_app_data(),
        sys::program_data(),
        sys::user_profile().join("AppData\\LocalLow"),
    ];
    // Pasta de programa também deixa pasta em Program Files quando o instalador
    // não limpa nada — mesmo nome normalizado, nada de aproximação.
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(path) = std::env::var(var) {
            bases.push(PathBuf::from(path));
        }
    }
    let mut out = Vec::new();
    for base in bases {
        let Ok(read) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if norm(&name) == wanted {
                out.push(path);
            }
        }
    }
    out
}

fn startup_roots() -> [(Hive, &'static str); 3] {
    [
        (
            Hive::CurrentUser,
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run",
        ),
        (
            Hive::LocalMachine,
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run",
        ),
        (
            Hive::LocalMachine,
            "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run",
        ),
    ]
}

/// Valores de inicialização cujo comando aponta para dentro da pasta do programa.
fn run_value_traces(location: &str) -> Vec<(Hive, String, String)> {
    let needle = location.to_lowercase();
    let mut out = Vec::new();
    if needle.len() < 4 {
        return out;
    }
    for (hive, root) in startup_roots() {
        if !sys::key_exists(hive, root) {
            continue;
        }
        for (name, value) in sys::enum_values(hive, root) {
            let Some(data) = value.as_string() else {
                continue;
            };
            let expanded = sys::expand_env(&data).to_lowercase();
            if expanded.contains(&needle) {
                out.push((hive, root.to_string(), name));
            }
        }
    }
    out
}

/// Serviços cujo binário mora na pasta do programa.
fn service_traces(location: &str) -> Vec<String> {
    let needle = location.to_lowercase();
    let mut out = Vec::new();
    if needle.len() < 4 {
        return out;
    }
    let root = "SYSTEM\\CurrentControlSet\\Services";
    for key in sys::enum_keys(Hive::LocalMachine, root) {
        let path = format!("{root}\\{key}");
        let Some(image) = sys::read_string(Hive::LocalMachine, &path, "ImagePath") else {
            continue;
        };
        let expanded = sys::expand_env(image.trim_matches('"')).to_lowercase();
        if expanded.contains(&needle) {
            out.push(key);
        }
    }
    out
}

fn shortcut_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let profile = sys::user_profile();
    out.push(profile.join("Desktop"));
    out.push(sys::program_data().join("Microsoft\\Windows\\Start Menu\\Programs"));
    out.push(
        sys::roaming_app_data().join("Microsoft\\Windows\\Start Menu\\Programs"),
    );
    if let Some(public) = profile.parent() {
        out.push(public.join("Public\\Desktop"));
    }
    out
}

fn lnk_matches(path: &Path, location: &str) -> bool {
    if location.len() < 4 {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let needle = location.to_lowercase();
    if bytes.len() < 8 {
        return false;
    }
    // Caminho em ASCII dentro do shell link (ANSI).
    if let Ok(text) = std::str::from_utf8(&bytes) {
        if text.to_lowercase().contains(&needle) {
            return true;
        }
    }
    // Caminho em UTF-16LE — é o formato normal dos alvos.
    let wide: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let decoded = String::from_utf16_lossy(&wide).to_lowercase();
    decoded.contains(&needle)
}

/// Varre o que sobrou de um programa: chaves de desinstalação com o mesmo nome,
/// pasta de instalação, pastas em AppData e atalhos que apontam para lá.
pub fn scan_traces(app: &InstalledApp) -> Traces {
    let mut traces = Traces::default();
    let wanted = app.name.to_lowercase();
    let app_leaf = app
        .key
        .rsplit('\\')
        .next()
        .unwrap_or(&app.key)
        .to_string();

    if sys::key_exists(app.hive, &app.key) {
        traces.keys.push((app.hive, app.key.clone()));
    }
    for (hive, root) in uninstall_roots() {
        if !sys::key_exists(hive, root) {
            continue;
        }
        for key in sys::enum_keys(hive, root) {
            if hive == app.hive && key.eq_ignore_ascii_case(&app_leaf) {
                continue;
            }
            let path = format!("{root}\\{key}");
            let display = sys::read_string(hive, &path, "DisplayName")
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            let already = traces.keys.iter().any(|(seen, name)| {
                *seen == hive && name.rsplit('\\').next().unwrap_or(name).eq_ignore_ascii_case(&key)
            });
            if display == wanted && !already {
                traces.keys.push((hive, key));
            }
        }
    }

    if let Some(location) = app.location_path() {
        if location.is_dir() && sys::path_is_safe_to_purge(&location) {
            traces.dirs.push(location);
        }
    }
    for folder in candidate_folders(app) {
        if !traces.dirs.iter().any(|dir| dir == &folder) && sys::path_is_safe_to_purge(&folder) {
            traces.dirs.push(folder);
        }
    }

    if !app.install_location.is_empty() {
        for dir in shortcut_dirs() {
            collect_lnks(&dir, &app.install_location, &mut traces.shortcuts);
        }
    }
    let (dirs, shortcuts) = dedupe_paths(traces.dirs, traces.shortcuts);
    traces.dirs = dirs;
    traces.shortcuts = shortcuts;

    if !app.install_location.is_empty() {
        traces.run_values = run_value_traces(&app.install_location);
        traces.services = service_traces(&app.install_location);
    }
    traces
}

fn dedupe_paths(
    dirs: Vec<PathBuf>,
    shortcuts: Vec<PathBuf>,
) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut seen_dirs = HashSet::new();
    let dirs = dirs
        .into_iter()
        .filter(|path| seen_dirs.insert(path.to_string_lossy().to_lowercase()))
        .collect();
    let mut seen_lnk = HashSet::new();
    let shortcuts = shortcuts
        .into_iter()
        .filter(|path| seen_lnk.insert(path.to_string_lossy().to_lowercase()))
        .collect();
    (dirs, shortcuts)
}

fn collect_lnks(dir: &Path, location: &str, out: &mut Vec<PathBuf>) {
    if !dir.is_dir() {
        return;
    }
    for entry in WalkDir::new(dir)
        .max_depth(4)
        .into_iter()
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .map(|ext| ext.to_string_lossy().eq_ignore_ascii_case("lnk"))
                .unwrap_or(false)
            && lnk_matches(path, location)
        {
            out.push(path.to_path_buf());
        }
    }
}

// ---------------------------------------------------------------- remoção

#[derive(Clone, Debug, Default)]
pub struct PurgeReport {
    pub keys: usize,
    pub dirs: usize,
    pub files: u64,
    pub shortcuts: usize,
    pub run_values: usize,
    pub services: usize,
    pub stopped: usize,
    pub failed: usize,
    pub pending: u64,
    pub backup_dir: String,
    pub log: Vec<String>,
}

#[derive(Serialize)]
struct BackupManifest {
    app: String,
    version: String,
    publisher: String,
    registry: String,
    install_location: String,
    exported_at: u64,
    keys: Vec<String>,
    dirs: Vec<String>,
    shortcuts: Vec<String>,
    run_values: Vec<String>,
    services: Vec<String>,
}

fn epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn safe_file_name(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.len() > 48 {
        clean.chars().take(48).collect()
    } else if clean.is_empty() {
        "programa".to_string()
    } else {
        clean
    }
}

#[cfg(windows)]
fn clear_readonly(path: &Path) {
    use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_NORMAL};
    let wide = sys::wide(&path.to_string_lossy());
    unsafe {
        SetFileAttributesW(wide.as_ptr(), FILE_ATTRIBUTE_NORMAL);
    }
}

#[cfg(not(windows))]
fn clear_readonly(_path: &Path) {}

#[cfg(windows)]
fn schedule_delete(path: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
    let wide = sys::wide(&path.to_string_lossy());
    unsafe { MoveFileExW(wide.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT) != 0 }
}

#[cfg(not(windows))]
fn schedule_delete(_path: &Path) -> bool {
    false
}

/// Apaga a árvore de baixo para cima. Arquivo travado é agendado para o próximo
/// boot via MoveFileEx, como o Geek faz com ERROR_SHARING_VIOLATION.
fn delete_tree(path: &Path) -> (u64, u64, u64) {
    let mut files = 0u64;
    let mut failed = 0u64;
    let mut pending = 0u64;
    if !path.exists() {
        return (0, 0, 0);
    }
    let walker = WalkDir::new(path)
        .contents_first(true)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok);
    for entry in walker {
        let target = entry.path();
        clear_readonly(target);
        let result = if entry.file_type().is_dir() {
            std::fs::remove_dir(target)
        } else {
            std::fs::remove_file(target)
        };
        match result {
            Ok(()) => {
                if !entry.file_type().is_dir() {
                    files += 1;
                }
            }
            Err(_) => {
                if !entry.file_type().is_dir() && schedule_delete(target) {
                    pending += 1;
                } else {
                    failed += 1;
                }
            }
        }
    }
    (files, failed, pending)
}

/// Encerra processos cujo executável mora dentro das pastas que serão apagadas.
/// Arquivo em uso é o motivo número um de pasta que sobrevive ao expurgo.
#[cfg(windows)]
fn stop_processes_in(dirs: &[PathBuf]) -> usize {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_TERMINATE,
    };

    let roots: Vec<String> = dirs
        .iter()
        .map(|dir| {
            let mut text = dir.to_string_lossy().to_lowercase().replace('/', "\\");
            while text.ends_with('\\') {
                text.pop();
            }
            text
        })
        .filter(|dir| dir.len() > 3)
        .collect();
    if roots.is_empty() {
        return 0;
    }

    let me = unsafe { GetCurrentProcessId() };
    let mut stopped = 0usize;
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
            return 0;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let pid = entry.th32ProcessID;
                if pid != me && pid > 4 {
                    if let Some(path) = process_image(pid) {
                        let path = path.to_lowercase().replace('/', "\\");
                        if roots
                            .iter()
                            .any(|root| path.starts_with(root.as_str()) && path.len() > root.len())
                        {
                            let handle = OpenProcess(
                                PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
                                0,
                                pid,
                            );
                            if !handle.is_null() {
                                if TerminateProcess(handle, 1) != 0 {
                                    stopped += 1;
                                }
                                CloseHandle(handle);
                            }
                        }
                    }
                }
                entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
    }
    stopped
}

#[cfg(windows)]
fn process_image(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buffer = vec![0u16; 1024];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        buffer.truncate(size as usize);
        Some(String::from_utf16_lossy(&buffer))
    }
}

#[cfg(not(windows))]
fn stop_processes_in(_dirs: &[PathBuf]) -> usize {
    0
}

/// Remove à força: exporta as chaves para `.reg`, grava um manifesto e apaga
/// registro, pastas e atalhos. O backup fica em backups/uninstall/<epoch>/.
pub fn purge(app: &InstalledApp, traces: &Traces, reporter: &Reporter) -> PurgeReport {
    let mut report = PurgeReport::default();
    let backup_dir = sys::uninstall_backup_dir().join(epoch_secs().to_string());
    let _ = std::fs::create_dir_all(&backup_dir);
    report.backup_dir = backup_dir.to_string_lossy().to_string();

    let total = traces.total().max(1);
    let mut done = 0usize;

    for (hive, key) in &traces.keys {
        done += 1;
        reporter.step(done, total, format!("Exportando {}", key));
        let file = backup_dir.join(format!(
            "chave_{}_{}.reg",
            done,
            safe_file_name(key)
        ));
        let exported = sys::export_key(*hive, key, &file);
        if !exported {
            report
                .log
                .push(format!("{}\\{}: não foi possível exportar", hive.prefix(), key));
        }
    }

    let manifest = BackupManifest {
        app: app.name.clone(),
        version: app.version.clone(),
        publisher: app.publisher.clone(),
        registry: app.registry_path(),
        install_location: app.install_location.clone(),
        exported_at: epoch_secs(),
        keys: traces
            .keys
            .iter()
            .map(|(hive, key)| format!("{}\\{}", hive.prefix(), key))
            .collect(),
        dirs: traces
            .dirs
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect(),
        shortcuts: traces
            .shortcuts
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect(),
        run_values: traces
            .run_values
            .iter()
            .map(|(hive, key, name)| format!("{}\\{}\\{}", hive.prefix(), key, name))
            .collect(),
        services: traces.services.clone(),
    };
    if let Ok(text) = serde_json::to_string_pretty(&manifest) {
        let _ = std::fs::write(backup_dir.join("manifest.json"), text);
    }

    for (hive, key) in &traces.keys {
        done += 1;
        reporter.step(done, total, format!("Removendo {}\\{}", hive.prefix(), key));
        if sys::delete_tree(*hive, key) {
            report.keys += 1;
        } else {
            report.failed += 1;
            report
                .log
                .push(format!("{}\\{}: chave não removida", hive.prefix(), key));
        }
    }

    if !traces.dirs.is_empty() {
        reporter.set(0.55, "Encerrando processos presos na pasta");
        report.stopped = stop_processes_in(&traces.dirs);
        if report.stopped > 0 {
            std::thread::sleep(Duration::from_millis(400));
        }
    }

    for service in &traces.services {
        done += 1;
        let path = format!("SYSTEM\\CurrentControlSet\\Services\\{service}");
        reporter.step(done, total, format!("Parando serviço {service}"));
        let file = backup_dir.join(format!("servico_{}_{}.reg", done, safe_file_name(service)));
        let _ = sys::export_key(Hive::LocalMachine, &path, &file);
        let _ = sys::service_control(service, "stop");
        std::thread::sleep(Duration::from_millis(200));
        if sys::delete_tree(Hive::LocalMachine, &path) {
            report.services += 1;
        } else {
            report.failed += 1;
            report.log.push(format!("serviço {service}: chave não removida"));
        }
    }

    for (hive, key, name) in &traces.run_values {
        reporter.step(done, total, format!("Removendo inicialização {name}"));
        let file = backup_dir.join(format!("run_{}_{}.reg", done, safe_file_name(key)));
        let _ = sys::export_key(*hive, key, &file);
        if sys::delete_value(*hive, key, name) {
            report.run_values += 1;
        } else {
            report.failed += 1;
            report
                .log
                .push(format!("{}\\{}\\{}: valor não removido", hive.prefix(), key, name));
        }
    }

    for dir in &traces.dirs {
        done += 1;
        reporter.step(done, total, format!("Apagando {}", dir.to_string_lossy()));
        let (files, failed, pending) = delete_tree(dir);
        report.files += files;
        report.failed += failed as usize;
        report.pending += pending;
        if dir.exists() {
            report.failed += 1;
            report
                .log
                .push(format!("{}: pasta permaneceu no disco", dir.to_string_lossy()));
        } else {
            report.dirs += 1;
        }
    }

    for shortcut in &traces.shortcuts {
        done += 1;
        reporter.step(done, total, format!("Removendo atalho {}", shortcut.to_string_lossy()));
        if std::fs::remove_file(shortcut).is_ok() {
            report.shortcuts += 1;
        } else {
            report.failed += 1;
        }
    }

    reporter.set(
        1.0,
        format!(
            "{} chave(s) · {} pasta(s) · {} serviço(s) · {} inicialização(ões)",
            report.keys, report.dirs, report.services, report.run_values
        ),
    );
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separa_comando_com_aspas() {
        let (program, args) = split_command(
            "\"C:\\Program Files\\App\\uninstall.exe\" --mode=uninstall",
        );
        assert_eq!(program, "C:\\Program Files\\App\\uninstall.exe");
        assert_eq!(args, vec!["--mode=uninstall".to_string()]);
    }

    #[test]
    fn separa_caminho_com_espaco_sem_aspas() {
        let (program, args) =
            split_command("C:\\Program Files\\App\\unins000.exe /SILENT /NORESTART");
        assert_eq!(program, "C:\\Program Files\\App\\unins000.exe");
        assert_eq!(args, vec!["/SILENT".to_string(), "/NORESTART".to_string()]);
    }

    #[test]
    fn converte_msi_de_i_para_x() {
        let args = msi_switch(vec!["/I{1234-5678}".to_string()]);
        assert_eq!(args, vec!["/X{1234-5678}".to_string()]);
        let args = msi_switch(vec!["/i".to_string(), "{ABCD}".to_string()]);
        assert_eq!(args, vec!["/X".to_string(), "{ABCD}".to_string()]);
    }

    #[test]
    fn aceita_msiexec_sem_caminho() {
        let (program, args) = split_command("MsiExec.exe /I{ABCD-EF01}");
        assert!(is_msi_command(&program));
        assert_eq!(msi_switch(args), vec!["/X{ABCD-EF01}".to_string()]);
    }
}
