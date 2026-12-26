// idioma: Rust 2021, arquivo: registry.rs, runtime: Windows 11, alvo: voidcore
//! Limpador de registro conservador: só aponta chaves órfãs verificáveis.
//! Toda remoção exporta a chave para `.reg` antes de tocar em qualquer coisa.

use crate::job::Reporter;
use crate::sys::{self, Hive};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(windows)]
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
#[cfg(windows)]
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteTreeW, RegEnumKeyExW, RegOpenKeyExW, HKEY, KEY_READ,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RegistryIssue {
    pub id: String,
    pub hive: String,
    pub key: String,
    pub value_name: String,
    pub category: String,
    pub issue: String,
    pub detail: String,
    pub severity: u8,
    /// `true` apaga a chave inteira; `false` apaga só o valor.
    #[serde(default)]
    pub delete_key: bool,
    /// Nasce desmarcado na interface: categoria que apaga chave COM inteira só
    /// depois de o usuário olhar.
    #[serde(default)]
    pub default_off: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct Journal {
    session: String,
    entries: Vec<JournalEntry>,
}

#[derive(Serialize, Deserialize, Clone)]
struct JournalEntry {
    key: String,
    hive: String,
    backup: String,
}

fn enum_subkeys(hive: Hive, key: &str) -> Vec<String> {
    #[cfg(windows)]
    unsafe {
        let mut out = Vec::new();
        let mut handle: HKEY = std::ptr::null_mut();
        let key_w = sys::wide(key);
        if RegOpenKeyExW(hive.raw(), key_w.as_ptr(), 0, KEY_READ, &mut handle) != ERROR_SUCCESS
        {
            return out;
        }
        let mut index: u32 = 0;
        loop {
            let mut buffer = vec![0u16; 512];
            let mut len: u32 = buffer.len() as u32;
            let status = RegEnumKeyExW(
                handle,
                index,
                buffer.as_mut_ptr(),
                &mut len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if status != ERROR_SUCCESS {
                break;
            }
            out.push(sys::to_string_lossy_utf16(&buffer[..len as usize]));
            index += 1;
            if index > 20_000 {
                break;
            }
        }
        RegCloseKey(handle);
        out
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, key);
        Vec::new()
    }
}

fn extract_executable(command: &str) -> Option<String> {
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
    if let Some(pos) = lower.find(".dll") {
        return Some(expanded[..pos + 4].to_string());
    }
    let first = expanded.split_whitespace().next()?.to_string();
    Some(first)
}

fn path_exists_loose(path_text: &str) -> bool {
    let path = Path::new(path_text);
    if path.exists() {
        return true;
    }
    // caminhos de sistema relativos sem letra
    if path_text.starts_with("System32\\") || path_text.starts_with("SysWOW64\\") {
        return sys::windows_dir().join(path_text).exists();
    }
    if path_text.contains('%') {
        return Path::new(&sys::expand_env(path_text)).exists();
    }
    false
}

fn has_path_sep(text: &str) -> bool {
    text.contains('\\') || text.contains('/')
}

/// Remove o sufixo numérico de recurso usado em TypeLib e EventMessageFile:
/// `C:\Windows\System32\vbscript.dll\2` → `C:\Windows\System32\vbscript.dll`.
fn strip_resource_suffix(path: &str) -> &str {
    let mut current = path;
    loop {
        let Some(pos) = current.rfind('\\') else {
            return current;
        };
        let tail = &current[pos + 1..];
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            current = &current[..pos];
        } else {
            return current;
        }
    }
}

fn is_absolute(path_text: &str) -> bool {
    let bytes = path_text.as_bytes();
    bytes.len() > 2 && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/')
}

/// Extrai o `{GUID}` de um texto e devolve em minúsculas.
fn canonical_clsid(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let start = trimmed.find('{')?;
    let rest = &trimmed[start..];
    let end = rest.find('}')?;
    if end < 30 {
        return None;
    }
    Some(rest[..=end].to_lowercase())
}

/// As quatro views onde um CLSID pode estar registrado.
fn clsid_roots() -> [(Hive, &'static str); 4] {
    [
        (Hive::LocalMachine, "SOFTWARE\\Classes\\CLSID"),
        (Hive::LocalMachine, "SOFTWARE\\Classes\\WOW6432Node\\CLSID"),
        (Hive::CurrentUser, "Software\\Classes\\CLSID"),
        (Hive::CurrentUser, "Software\\Classes\\WOW6432Node\\CLSID"),
    ]
}

fn clsid_exists(clsid: &str) -> bool {
    clsid_roots()
        .iter()
        .any(|(hive, root)| sys::key_exists(*hive, &format!("{root}\\{clsid}")))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClsidState {
    Healthy,
    MissingDll,
    NoInproc,
}

/// Um CLSID só é saudável quando alguma view resolve para DLL existente ou
/// quando existe servidor fora de processo.
fn clsid_state(clsid: &str) -> ClsidState {
    let mut saw_inproc = false;
    for (hive, root) in clsid_roots() {
        let base = format!("{root}\\{clsid}");
        if sys::key_exists(hive, &format!("{base}\\LocalServer32")) {
            return ClsidState::Healthy;
        }
        if let Some(dll) = sys::read_string(hive, &format!("{base}\\InprocServer32"), "") {
            saw_inproc = true;
            let path = dll.trim().trim_matches('"');
            if !path.is_empty() && path_exists_loose(path) {
                return ClsidState::Healthy;
            }
        }
    }
    if saw_inproc {
        ClsidState::MissingDll
    } else {
        ClsidState::NoInproc
    }
}

/// Coletor com atalhos para não repetir dez campos em cada achado.
struct Sink {
    issues: Vec<RegistryIssue>,
    counter: usize,
}

impl Sink {
    #[allow(clippy::too_many_arguments)]
    fn item(
        &mut self,
        prefix: &str,
        hive: Hive,
        key: String,
        value_name: String,
        category: &str,
        issue: &str,
        detail: String,
        severity: u8,
        delete_key: bool,
        default_off: bool,
    ) {
        self.counter += 1;
        self.issues.push(RegistryIssue {
            id: format!("{prefix}-{}", self.counter),
            hive: hive.prefix().to_string(),
            key,
            value_name,
            category: category.to_string(),
            issue: issue.to_string(),
            detail,
            severity,
            delete_key,
            default_off,
        });
    }

    /// Apaga só o valor dentro da chave.
    #[allow(clippy::too_many_arguments)]
    fn value(
        &mut self,
        prefix: &str,
        hive: Hive,
        key: &str,
        value_name: &str,
        category: &str,
        issue: &str,
        detail: String,
        severity: u8,
        default_off: bool,
    ) {
        self.item(
            prefix,
            hive,
            key.to_string(),
            value_name.to_string(),
            category,
            issue,
            detail,
            severity,
            false,
            default_off,
        );
    }

    /// Apaga a chave inteira.
    #[allow(clippy::too_many_arguments)]
    fn key(
        &mut self,
        prefix: &str,
        hive: Hive,
        key: String,
        value_name: &str,
        category: &str,
        issue: &str,
        detail: String,
        severity: u8,
        default_off: bool,
    ) {
        self.item(
            prefix,
            hive,
            key,
            value_name.to_string(),
            category,
            issue,
            detail,
            severity,
            true,
            default_off,
        );
    }
}

fn powershell_utf8_json(script: &str) -> Option<String> {
    sys::run_powershell_utf8(script)
}

/// Só letras, números, espaço e os separadores que aparecem em nomes de tarefa.
fn task_text_is_safe(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|c| {
            c.is_alphanumeric()
                || matches!(
                    c,
                    ' ' | '-' | '_' | '.' | '(' | ')' | '{' | '}' | ',' | '\\' | '/'
                )
        })
}

fn escape_single(text: &str) -> String {
    text.replace('\'', "''")
}

#[derive(serde::Deserialize)]
struct TaskRow {
    #[serde(default, rename = "Path")]
    path: String,
    #[serde(default, rename = "Name")]
    name: String,
    #[serde(default, rename = "Exec")]
    exec: String,
    #[serde(default, rename = "Args")]
    args: String,
}

fn scheduled_tasks() -> Vec<TaskRow> {
    let script = "Get-ScheduledTask -ErrorAction SilentlyContinue | \
        ForEach-Object { $a = $_.Actions | Where-Object { $_.Execute } | Select-Object -First 1; \
        [pscustomobject]@{ Path = $_.TaskPath; Name = $_.TaskName; \
        Exec = [string]$a.Execute; Args = [string]$a.Arguments } } | \
        ConvertTo-Json -Depth 3 -Compress";
    let Some(json) = powershell_utf8_json(script) else {
        return Vec::new();
    };
    if let Ok(rows) = serde_json::from_str::<Vec<TaskRow>>(&json) {
        return rows;
    }
    match serde_json::from_str::<TaskRow>(&json) {
        Ok(row) => vec![row],
        Err(_) => Vec::new(),
    }
}

fn delete_scheduled_task(path: &str, name: &str) -> bool {
    if !task_text_is_safe(path) || !task_text_is_safe(name) {
        return false;
    }
    let script = format!(
        "Unregister-ScheduledTask -TaskPath '{}' -TaskName '{}' -Confirm:$false",
        escape_single(path),
        escape_single(name)
    );
    sys::run_powershell(&script)
        .map(|out| out.status.success())
        .unwrap_or(false)
}

fn export_scheduled_task(path: &str, name: &str, target: &Path) -> bool {
    if !task_text_is_safe(path) || !task_text_is_safe(name) {
        return false;
    }
    let script = format!(
        "Export-ScheduledTask -TaskPath '{}' -TaskName '{}' | Set-Content -LiteralPath '{}' -Encoding UTF8",
        escape_single(path),
        escape_single(name),
        escape_single(&target.to_string_lossy())
    );
    sys::run_powershell(&script)
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// Categorias de órfãos do registro. Cada uma exige evidência de que o alvo
/// existiu e sumiu — nada é marcado por "acho que não uso".
fn scan_extra(sink: &mut Sink, reporter: &Reporter, cancel: &AtomicBool) {
    const TOTAL: usize = 18;

    // 6 — fontes registradas
    reporter.step(6, TOTAL, "Verificando fontes registradas");
    let fonts_key = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts";
    for (name, value) in sys::enum_values(Hive::LocalMachine, fonts_key) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Some(file) = value.as_string() else {
            continue;
        };
        let file = file.trim().to_string();
        if file.is_empty() || file.starts_with('%') {
            continue;
        }
        let path = if has_path_sep(&file) {
            PathBuf::from(&file)
        } else {
            sys::windows_dir().join("Fonts").join(&file)
        };
        if !path.exists() {
            sink.value(
                "font",
                Hive::LocalMachine,
                fonts_key,
                &name,
                "Fontes",
                "Arquivo de fonte ausente",
                format!("{name} -> {}", path.display()),
                1,
                false,
            );
        }
    }

    // 7 — MuiCache de programas que já não existem
    reporter.step(7, TOTAL, "Verificando cache de nomes de aplicativos");
    let mui = "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\Shell\\MuiCache";
    for (name, _) in sys::enum_values(Hive::CurrentUser, mui) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Some(dot) = name.rfind('.') else {
            continue;
        };
        if dot == 0 {
            continue;
        }
        let stem = &name[..dot];
        if !stem.to_lowercase().ends_with(".exe") || stem.starts_with('%') {
            continue;
        }
        if has_path_sep(stem) && !path_exists_loose(stem) {
            sink.value(
                "mui",
                Hive::CurrentUser,
                mui,
                &name,
                "Cache de aplicativos",
                "Aplicativo do MuiCache ausente",
                stem.to_string(),
                1,
                false,
            );
        }
    }

    // 8 — regras de firewall para programas ausentes
    reporter.step(8, TOTAL, "Verificando regras de firewall");
    let firewall = "SYSTEM\\CurrentControlSet\\Services\\SharedAccess\\Parameters\\FirewallPolicy\\FirewallRules";
    for (name, value) in sys::enum_values(Hive::LocalMachine, firewall) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Some(data) = value.as_string() else {
            continue;
        };
        let app = data
            .split('|')
            .find_map(|field| field.strip_prefix("App="))
            .unwrap_or("")
            .trim()
            .trim_matches('"');
        if app.is_empty() || app.starts_with('%') || !has_path_sep(app) {
            continue;
        }
        if !path_exists_loose(app) {
            sink.value(
                "firewall",
                Hive::LocalMachine,
                firewall,
                &name,
                "Firewall",
                "Regra aponta para programa ausente",
                format!("{} -> {app}", if name.is_empty() { "(regra sem nome)" } else { &name }),
                1,
                false,
            );
        }
    }

    // 9 — referências do Windows Installer
    reporter.step(9, TOTAL, "Verificando referências do Windows Installer");
    let installer = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Installer\\Folders";
    for (name, _) in sys::enum_values(Hive::LocalMachine, installer) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        if name.len() <= 3 || name.starts_with('%') || !has_path_sep(&name) {
            continue;
        }
        if !Path::new(&name).exists() {
            sink.value(
                "installer",
                Hive::LocalMachine,
                installer,
                &name,
                "Windows Installer",
                "Pasta de instalação registrada não existe",
                name.clone(),
                1,
                false,
            );
        }
    }

    // 10 — CLSID com servidor em processo morto (teto de 50)
    reporter.step(10, TOTAL, "Verificando servidores COM em processo");
    let clsid_root = "SOFTWARE\\Classes\\CLSID";
    let mut clsid_hits = 0usize;
    for sub in enum_subkeys(Hive::LocalMachine, clsid_root) {
        if cancel.load(Ordering::Relaxed) || clsid_hits >= 50 {
            break;
        }
        let Some(clsid) = canonical_clsid(&sub) else {
            continue;
        };
        let inproc = format!("{clsid_root}\\{sub}\\InprocServer32");
        let Some(dll) = sys::read_string(Hive::LocalMachine, &inproc, "") else {
            continue;
        };
        let raw = dll.trim().trim_matches('"');
        if raw.is_empty() || raw.starts_with('%') || !has_path_sep(raw) {
            continue;
        }
        let path = strip_resource_suffix(raw).to_string();
        if path_exists_loose(&path) || clsid_state(&clsid) == ClsidState::Healthy {
            continue;
        }
        clsid_hits += 1;
        sink.key(
            "clsid",
            Hive::LocalMachine,
            format!("{clsid_root}\\{sub}"),
            "",
            "Referências COM",
            "Servidor COM aponta para DLL ausente",
            format!("{clsid} -> {path}"),
            2,
            true,
        );
    }

    // 11 — TypeLib win32 órfã (teto de 30)
    reporter.step(11, TOTAL, "Verificando bibliotecas de tipo");
    let typelib = "SOFTWARE\\Classes\\TypeLib";
    let mut tlb_hits = 0usize;
    'typelib: for guid in enum_subkeys(Hive::LocalMachine, typelib) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let guid_key = format!("{typelib}\\{guid}");
        for version in enum_subkeys(Hive::LocalMachine, &guid_key) {
            let version_key = format!("{guid_key}\\{version}");
            for lcid in enum_subkeys(Hive::LocalMachine, &version_key) {
                if cancel.load(Ordering::Relaxed) || tlb_hits >= 30 {
                    break 'typelib;
                }
                let platform = format!("{version_key}\\{lcid}\\win32");
                if !sys::key_exists(Hive::LocalMachine, &platform) {
                    continue;
                }
                let Some(dll) = sys::read_string(Hive::LocalMachine, &platform, "") else {
                    continue;
                };
                let raw = dll.trim().trim_matches('"').to_string();
                if raw.is_empty() || raw.starts_with('%') || !has_path_sep(&raw) {
                    continue;
                }
                let path = strip_resource_suffix(&raw).to_string();
                if path_exists_loose(&path) {
                    continue;
                }
                tlb_hits += 1;
                sink.key(
                    "typelib",
                    Hive::LocalMachine,
                    platform,
                    "",
                    "Bibliotecas de tipo",
                    "TypeLib win32 aponta para arquivo ausente",
                    path,
                    1,
                    true,
                );
            }
        }
    }

    // 12 e 13 — camadas de compatibilidade
    reporter.step(12, TOTAL, "Verificando camadas de compatibilidade");
    for (hive, layers) in [
        (
            Hive::LocalMachine,
            "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Layers",
        ),
        (
            Hive::CurrentUser,
            "Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Layers",
        ),
    ] {
        for (name, _) in sys::enum_values(hive, layers) {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let Some(dot) = name.rfind('.') else {
                continue;
            };
            let ext = &name[dot + 1..];
            if ext.len() < 2 || ext.len() > 4 || !has_path_sep(&name) || name.starts_with('%') {
                continue;
            }
            if !path_exists_loose(&name) {
                sink.value(
                    "appcompat",
                    hive,
                    layers,
                    &name,
                    "Compatibilidade",
                    "Camada de compatibilidade órfã",
                    name.clone(),
                    1,
                    false,
                );
            }
        }
    }

    // 14 — serviços apontando para executável ausente (teto de 40)
    reporter.step(13, TOTAL, "Verificando serviços");
    let services = "SYSTEM\\CurrentControlSet\\Services";
    let mut svc_hits = 0usize;
    for name in enum_subkeys(Hive::LocalMachine, services) {
        if cancel.load(Ordering::Relaxed) || svc_hits >= 40 {
            break;
        }
        let key = format!("{services}\\{name}");
        let Some(raw) = sys::read_string(Hive::LocalMachine, &key, "ImagePath") else {
            continue;
        };
        let Some(exe) = extract_executable(&raw) else {
            continue;
        };
        let low = exe.to_lowercase();
        if low.starts_with("\\systemroot")
            || low.starts_with("c:\\windows")
            || low.starts_with("\\??\\")
            || low.contains("\\microsoft\\")
            || low.contains("\\windows\\")
            || exe.contains('%')
            || !is_absolute(&exe)
        {
            continue;
        }
        if !path_exists_loose(&exe) {
            svc_hits += 1;
            sink.key(
                "service",
                Hive::LocalMachine,
                key,
                "",
                "Serviços",
                "Serviço aponta para executável ausente",
                format!("{name} -> {exe}"),
                2,
                true,
            );
        }
    }

    // 15 — MIME com CLSID órfão
    reporter.step(14, TOTAL, "Verificando tipos MIME");
    let mime = "SOFTWARE\\Classes\\MIME\\Database\\Content Type";
    for sub in enum_subkeys(Hive::LocalMachine, mime) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let key = format!("{mime}\\{sub}");
        let Some(clsid) = sys::read_string(Hive::LocalMachine, &key, "CLSID") else {
            continue;
        };
        let Some(guid) = canonical_clsid(&clsid) else {
            continue;
        };
        if !clsid_exists(&guid) {
            sink.value(
                "mime",
                Hive::LocalMachine,
                &key,
                "CLSID",
                "Tipos MIME",
                "Tipo MIME aponta para CLSID inexistente",
                format!("{sub} -> {guid}"),
                1,
                true,
            );
        }
    }

    // 16 — AutoPlay com ProgID órfão
    reporter.step(15, TOTAL, "Verificando AutoPlay");
    let autoplay = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\AutoplayHandlers\\Handlers";
    for sub in enum_subkeys(Hive::LocalMachine, autoplay) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let key = format!("{autoplay}\\{sub}");
        let Some(prog) = sys::read_string(Hive::LocalMachine, &key, "ProgID") else {
            continue;
        };
        let prog = prog.trim().to_string();
        if prog.is_empty() {
            continue;
        }
        if !sys::key_exists(
            Hive::LocalMachine,
            &format!("SOFTWARE\\Classes\\{prog}"),
        ) {
            sink.key(
                "autoplay",
                Hive::LocalMachine,
                key,
                "",
                "AutoPlay",
                "Handler de AutoPlay aponta para ProgID inexistente",
                format!("{sub} -> {prog}"),
                1,
                true,
            );
        }
    }

    // 17 — clientes registrados órfãos
    reporter.step(16, TOTAL, "Verificando clientes registrados");
    for (hive, root) in [
        (Hive::LocalMachine, "SOFTWARE\\Clients"),
        (Hive::LocalMachine, "SOFTWARE\\WOW6432Node\\Clients"),
        (Hive::CurrentUser, "Software\\Clients"),
    ] {
        for (kind, label) in [
            ("StartMenuInternet", "navegador"),
            ("Mail", "cliente de e-mail"),
            ("Media", "player de mídia"),
            ("News", "leitor de notícias"),
            ("Calendar", "calendário"),
        ] {
            let base = format!("{root}\\{kind}");
            for sub in enum_subkeys(hive, &base) {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let low = sub.to_lowercase();
                if low.contains("microsoft") || low.contains("windows") || low == "outlook" {
                    continue;
                }
                let key = format!("{base}\\{sub}");
                let Some(cmd) =
                    sys::read_string(hive, &format!("{key}\\shell\\open\\command"), "")
                else {
                    continue;
                };
                let Some(exe) = extract_executable(&cmd) else {
                    continue;
                };
                if exe.starts_with('%') || !has_path_sep(&exe) {
                    continue;
                }
                if !path_exists_loose(&exe) {
                    sink.key(
                        "client",
                        hive,
                        key,
                        "",
                        "Clientes registrados",
                        "Cliente registrado aponta para programa ausente",
                        format!("{sub} ({label}) -> {exe}"),
                        1,
                        false,
                    );
                }
            }
        }
    }

    // 18 — Browser Helper Objects órfãos
    reporter.step(17, TOTAL, "Verificando objetos de navegador");
    for root in [
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Browser Helper Objects",
        "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Browser Helper Objects",
    ] {
        for sub in enum_subkeys(Hive::LocalMachine, root) {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let Some(guid) = canonical_clsid(&sub) else {
                continue;
            };
            let broken = if !clsid_exists(&guid) {
                true
            } else {
                clsid_state(&guid) != ClsidState::Healthy
            };
            if broken {
                sink.key(
                    "bho",
                    Hive::LocalMachine,
                    format!("{root}\\{sub}"),
                    "",
                    "Objetos de navegador",
                    "Objeto de navegador sem servidor registrado",
                    guid,
                    1,
                    true,
                );
            }
        }
    }

    // 19 — fontes de log de eventos órfãs
    reporter.step(18, TOTAL, "Verificando fontes de log de eventos");
    let eventlog = "SYSTEM\\CurrentControlSet\\Services\\EventLog\\Application";
    for sub in enum_subkeys(Hive::LocalMachine, eventlog) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let low = sub.to_lowercase();
        if low.starts_with("microsoft")
            || low.starts_with("windows")
            || low.starts_with(".net")
            || matches!(
                low.as_str(),
                "application" | "application error" | "application hang" | "eventlog" | "vssetup"
            )
        {
            continue;
        }
        let key = format!("{eventlog}\\{sub}");
        if sys::read_string(Hive::LocalMachine, &key, "PrimaryModule").is_some() {
            continue;
        }
        let Some(files) = sys::read_string(Hive::LocalMachine, &key, "EventMessageFile") else {
            continue;
        };
        if files.contains('%') {
            continue;
        }
        let mut checked = false;
        let mut alive = false;
        for part in files.split([';', ',']) {
            let path = strip_resource_suffix(part.trim().trim_matches('"'));
            if path.is_empty() || path.starts_with('%') || !has_path_sep(path) {
                continue;
            }
            checked = true;
            if Path::new(path).exists() {
                alive = true;
                break;
            }
        }
        if checked && !alive {
            sink.key(
                "eventlog",
                Hive::LocalMachine,
                key,
                "",
                "Log de eventos",
                "Fonte de log sem arquivo de mensagens",
                sub,
                1,
                true,
            );
        }
    }
}

/// Tarefas agendadas: executável ausente e atualizadores de terceiros órfãos.
fn scan_tasks(sink: &mut Sink, reporter: &Reporter, cancel: &AtomicBool) {
    const TOTAL: usize = 2;
    const UPDATERS: [&str; 5] = [
        "Adobe Acrobat Update",
        "Adobe Flash Player",
        "JavaUpdateSched",
        "GoogleUpdate",
        "CCleaner",
    ];

    let tasks = scheduled_tasks();
    reporter.step(1, TOTAL, "Verificando tarefas agendadas");

    let mut seen: Vec<String> = Vec::new();
    for task in tasks {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        if task.name.is_empty() || task.exec.trim().is_empty() {
            continue;
        }
        let exec_text = if task.args.trim().is_empty() {
            task.exec.trim().to_string()
        } else {
            format!("{} {}", task.exec.trim(), task.args.trim())
        };
        let low = exec_text.to_lowercase();
        if low.starts_with("com handler") || low.starts_with('%') {
            continue;
        }
        let Some(exe) = extract_executable(&exec_text) else {
            continue;
        };
        if !has_path_sep(&exe) || exe.to_lowercase().starts_with("c:\\windows\\") {
            continue;
        }
        if path_exists_loose(&exe) {
            continue;
        }
        let dedupe = format!("{}\\{}", task.path, task.name);
        if seen.contains(&dedupe) {
            continue;
        }
        seen.push(dedupe);
        let updater = UPDATERS
            .iter()
            .find(|pattern| task.name.to_lowercase().contains(&pattern.to_lowercase()));
        let (issue, category) = match updater {
            Some(_) => ("Atualizador de terceiro órfão", "Atualizadores"),
            None => ("Tarefa aponta para programa ausente", "Tarefas agendadas"),
        };
        sink.item(
            "task",
            Hive::LocalMachine,
            task.path.clone(),
            task.name.clone(),
            category,
            issue,
            format!("{}{} -> {exe}", task.path, task.name),
            1,
            true,
            false,
        );
    }

    reporter.step(2, TOTAL, "Tarefas verificadas");
}


pub fn scan(reporter: &Reporter, cancel: &AtomicBool) -> Vec<RegistryIssue> {
    let mut issues = Vec::new();
    let mut counter = 0usize;

    let uninstall_roots = [
        (
            Hive::LocalMachine,
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
        (
            Hive::LocalMachine,
            "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
        (
            Hive::CurrentUser,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
    ];

    let total_steps = 6;
    for (step, (hive, root)) in uninstall_roots.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        reporter.step(
            step,
            total_steps,
            format!("Verificando desinstaladores em {}", hive.prefix()),
        );
        for sub in enum_subkeys(*hive, root) {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let full = format!("{root}\\{sub}");
            let Some(display) = sys::read_string(*hive, &full, "DisplayName") else {
                continue;
            };
            let uninstall = sys::read_string(*hive, &full, "UninstallString")
                .or_else(|| sys::read_string(*hive, &full, "QuietUninstallString"));
            let install_location = sys::read_string(*hive, &full, "InstallLocation");
            let has_msi = sys::read_string(*hive, &full, "DisplayVersion").is_some()
                && uninstall
                    .as_deref()
                    .map(|u| u.to_lowercase().contains("msiexec"))
                    .unwrap_or(false);

            if let Some(cmd) = &uninstall {
                if let Some(exe) = extract_executable(cmd) {
                    if !path_exists_loose(&exe) && !has_msi {
                        counter += 1;
                        issues.push(RegistryIssue {
                            id: format!("uninstall-{counter}"),
                            hive: hive.prefix().to_string(),
                            key: full.clone(),
                            value_name: "UninstallString".into(),
                            category: "Desinstaladores".into(),
                            issue: "Desinstalador ausente".into(),
                            detail: format!("{display} -> {exe}"),
                            severity: 1,
                            delete_key: true,
                            default_off: false,
                        });
                    }
                }
            } else if let Some(location) = &install_location {
                let trimmed = location.trim();
                if !trimmed.is_empty() && !path_exists_loose(trimmed) {
                    counter += 1;
                    issues.push(RegistryIssue {
                        id: format!("uninstall-{counter}"),
                        hive: hive.prefix().to_string(),
                        key: full.clone(),
                        value_name: "InstallLocation".into(),
                        category: "Desinstaladores".into(),
                        issue: "Pasta de instalação ausente".into(),
                        detail: format!("{display} -> {trimmed}"),
                        severity: 2,
                        delete_key: true,
                        default_off: false,
                    });
                }
            }
        }
    }

    if cancel.load(Ordering::Relaxed) {
        return issues;
    }

    // Run keys com comando quebrado
    reporter.step(3, total_steps, "Verificando inicialização automática");
    for (hive, key) in [
        (
            Hive::CurrentUser,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
        ),
        (
            Hive::CurrentUser,
            "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
        ),
        (
            Hive::LocalMachine,
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run",
        ),
        (
            Hive::LocalMachine,
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
        ),
        (
            Hive::LocalMachine,
            "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run",
        ),
    ] {
        for (name, value) in sys::enum_values(hive, key) {
            let Some(command) = value.as_string() else {
                continue;
            };
            if let Some(exe) = extract_executable(&command) {
                if !path_exists_loose(&exe) {
                    counter += 1;
                    issues.push(RegistryIssue {
                        id: format!("run-{counter}"),
                        hive: hive.prefix().to_string(),
                        key: key.to_string(),
                        value_name: name.clone(),
                        category: "Inicialização".into(),
                        issue: "Programa de inicialização ausente".into(),
                        detail: format!("{name} -> {exe}"),
                        severity: 2,
                        delete_key: false,
                        default_off: false,
                    });
                }
            }
        }
    }

    if cancel.load(Ordering::Relaxed) {
        return issues;
    }

    // App Paths quebrados
    reporter.step(4, total_steps, "Verificando App Paths");
    for root in [
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths",
        "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\App Paths",
    ] {
        for sub in enum_subkeys(Hive::LocalMachine, root) {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let full = format!("{root}\\{sub}");
            if let Some(target) = sys::read_string(Hive::LocalMachine, &full, "") {
                if !target.trim().is_empty() && !path_exists_loose(&target) {
                    counter += 1;
                    issues.push(RegistryIssue {
                        id: format!("apppath-{counter}"),
                        hive: "HKLM".into(),
                        key: full,
                        value_name: String::new(),
                        category: "App Paths".into(),
                        issue: "Caminho de aplicativo inválido".into(),
                        detail: format!("{sub} -> {target}"),
                        severity: 1,
                        delete_key: true,
                        default_off: false,
                    });
                }
            }
        }
    }

    if cancel.load(Ordering::Relaxed) {
        return issues;
    }

    // SharedDLLs apontando para arquivos inexistentes
    reporter.step(5, total_steps, "Verificando DLLs compartilhadas");
    let shared = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\SharedDLLs";
    for (name, _) in sys::enum_values(Hive::LocalMachine, shared) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if name.is_empty() || !name.to_lowercase().ends_with(".dll") {
            continue;
        }
        if !Path::new(&name).exists() {
            counter += 1;
            issues.push(RegistryIssue {
                id: format!("shared-{counter}"),
                hive: "HKLM".into(),
                key: shared.to_string(),
                value_name: name.clone(),
                category: "DLLs compartilhadas".into(),
                issue: "Referência a DLL inexistente".into(),
                detail: name,
                severity: 1,
                delete_key: false,
                default_off: false,
            });
        }
    }

    // Categorias de órfãos extras, incluindo tarefas agendadas.
    let mut sink = Sink { issues, counter };
    if !cancel.load(Ordering::Relaxed) {
        scan_extra(&mut sink, reporter, cancel);
    }
    if !cancel.load(Ordering::Relaxed) {
        scan_tasks(&mut sink, reporter, cancel);
    }
    let issues = sink.issues;

    reporter.set(1.0, format!("{} problema(s) no registro", issues.len()));
    issues
}

fn journal_path() -> PathBuf {
    sys::registry_backup_dir().join("journal.json")
}

fn load_journal() -> Journal {
    std::fs::read_to_string(journal_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn session_id() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{now}")
}

#[derive(Clone, Debug, Default)]
pub struct CleanupResult {
    pub removed: usize,
    pub backed_up: usize,
    pub session_dir: Option<PathBuf>,
    pub errors: Vec<String>,
}

/// Exporta cada chave para .reg e remove somente as chaves listadas.
pub fn clean(issues: &[RegistryIssue], reporter: &Reporter) -> CleanupResult {
    let mut result = CleanupResult::default();
    let session = session_id();
    let dir = sys::registry_backup_dir().join(&session);
    let _ = std::fs::create_dir_all(&dir);
    let mut journal = load_journal();
    journal.session = session.clone();

    let total = issues.len().max(1);
    let mut seen_keys: Vec<String> = Vec::new();
    for (index, issue) in issues.iter().enumerate() {
        reporter.step(index, total, format!("Corrigindo {}", issue.issue));
        let hive = if issue.hive == "HKLM" {
            Hive::LocalMachine
        } else {
            Hive::CurrentUser
        };
        let dedupe = format!("{}\\{}", issue.hive, issue.key);
        if !seen_keys.contains(&dedupe) {
            let is_task = issue.category == "Tarefas agendadas" || issue.category == "Atualizadores";
            let file = if is_task {
                dir.join(format!("task-{index}.xml"))
            } else {
                dir.join(format!("key-{index}.reg"))
            };
            let exported = if is_task {
                export_scheduled_task(&issue.key, &issue.value_name, &file)
            } else {
                sys::export_key(hive, &issue.key, &file)
            };
            if exported {
                journal.entries.push(JournalEntry {
                    key: issue.key.clone(),
                    hive: issue.hive.clone(),
                    backup: file.to_string_lossy().to_string(),
                });
                result.backed_up += 1;
            }
            seen_keys.push(dedupe);
        }

        let ok = if issue.category == "Tarefas agendadas" || issue.category == "Atualizadores" {
            delete_scheduled_task(&issue.key, &issue.value_name)
        } else if issue.delete_key {
            delete_tree(hive, &issue.key)
        } else {
            sys::delete_value(hive, &issue.key, &issue.value_name)
        };
        if ok {
            result.removed += 1;
        } else {
            result
                .errors
                .push(format!("{}: {}", issue.key, issue.issue));
        }
    }

    let _ = std::fs::write(
        journal_path(),
        serde_json::to_string_pretty(&journal).unwrap_or_default(),
    );
    result.session_dir = Some(dir);
    reporter.set(1.0, format!("{} chave(s) corrigida(s)", result.removed));
    result
}

fn delete_tree(hive: Hive, key: &str) -> bool {
    #[cfg(windows)]
    unsafe {
        let key_w = sys::wide(key);
        let status = RegDeleteTreeW(hive.raw(), key_w.as_ptr());
        status == ERROR_SUCCESS
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, key);
        false
    }
}

fn restore_scheduled_task(xml: &Path) -> bool {
    if !xml.exists() {
        return false;
    }
    let script = format!(
        "Register-ScheduledTask -Xml (Get-Content -LiteralPath '{}' -Raw) -Force | Out-Null",
        escape_single(&xml.to_string_lossy())
    );
    sys::run_powershell(&script)
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// Reimporta todos os backups da última sessão.
pub fn restore_last() -> (usize, usize) {
    let journal = load_journal();
    let mut ok = 0;
    let mut fail = 0;
    for entry in journal.entries {
        let path = PathBuf::from(entry.backup);
        let restored = if path.extension().map(|e| e == "xml").unwrap_or(false) {
            restore_scheduled_task(&path)
        } else {
            path.exists() && sys::import_key(&path)
        };
        if restored {
            ok += 1;
        } else {
            fail += 1;
        }
    }
    (ok, fail)
}

pub fn backup_count() -> usize {
    load_journal().entries.len()
}
