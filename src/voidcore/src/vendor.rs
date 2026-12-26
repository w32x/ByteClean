// idioma: Rust 2021, arquivo: vendor.rs, runtime: Windows 11, alvo: voidcore
//! Expurgo de software do fabricante que o painel de programas não remove inteiro.
//!
//! O Lenovo Vantage é o caso modelo: registra um serviço marcado como "Critical
//! Service", instala 30+ add-ins, grava dados com ACL travada em ProgramData e
//! espalha nove chaves entre HKLM e HKCU. Desinstalar pelo painel deixa o
//! serviço, as chaves e metade das pastas para trás.
//!
//! Aqui o conjunto inteiro sai numa passada: processos, serviço, chaves,
//! pastas com takeown quando a ACL nega, tarefas agendadas e atalhos. O
//! relatório é medido no fim, não estimado: o que sobrou aparece em
//! `leftovers`.

use crate::job::Reporter;
use crate::sys::{self, Hive};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use walkdir::WalkDir;

/// Serviço registrado pelo pacote VantageService.
pub const VANTAGE_SERVICE: &str = "LenovoVantageService";

const VANTAGE_KEYS_HKLM: &[&str] = &[
    "SOFTWARE\\Lenovo\\VantageService",
    "SOFTWARE\\WOW6432Node\\Lenovo\\VantageService",
    "SOFTWARE\\WOW6432Node\\Lenovo\\SystemUpdateAddin",
];

const VANTAGE_KEYS_HKCU: &[&str] = &[
    "SOFTWARE\\Lenovo\\VantageService",
    "SOFTWARE\\Lenovo\\LenovoSecurityAddin",
    "SOFTWARE\\Lenovo\\SmartEngine",
];

#[derive(Clone, Debug, Default)]
pub struct VantageReport {
    pub service_removed: bool,
    pub processes_stopped: u64,
    pub bytes: u64,
    pub dirs_removed: u64,
    pub keys_removed: u64,
    pub tasks_removed: u64,
    pub links_removed: u64,
    /// Tudo que continuou no disco ou no registro depois do expurgo.
    pub leftovers: Vec<String>,
    pub errors: Vec<String>,
    pub backup_dir: String,
}

impl VantageReport {
    pub fn clean(&self) -> bool {
        self.leftovers.is_empty() && self.errors.is_empty()
    }
}

fn service_key() -> String {
    format!("SYSTEM\\CurrentControlSet\\Services\\{VANTAGE_SERVICE}")
}

fn env_dir(key: &str, fallback: &str) -> PathBuf {
    std::env::var_os(key)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(fallback))
}

/// Pastas que o pacote cria. Só entram as que existem — o catálogo não inventa
/// caminho para inflar relatório.
fn vantage_dirs() -> Vec<PathBuf> {
    let pf = env_dir("ProgramFiles", "C:\\Program Files");
    let pf86 = env_dir("ProgramFiles(x86)", "C:\\Program Files (x86)");
    let pd = sys::program_data();
    let local = sys::local_app_data();
    let roaming = sys::roaming_app_data();
    let mut out: Vec<PathBuf> = Vec::new();
    for path in [
        pf86.join("Lenovo\\VantageService"),
        pf.join("Lenovo\\VantageService"),
        pf86.join("Lenovo\\Vantage"),
        pd.join("Lenovo\\VantageService"),
        pd.join("Lenovo\\Vantage"),
        pd.join("Lenovo\\Addins"),
        pd.join("Lenovo\\Settings"),
        pd.join("Lenovo\\WebApps"),
        local.join("Lenovo\\VantageService"),
        roaming.join("Lenovo\\VantageService"),
    ] {
        if path.exists() {
            out.push(path);
        }
    }
    out
}

/// `true` quando ainda há qualquer vestígio do Vantage: serviço, chave ou pasta.
pub fn vantage_present() -> bool {
    if sys::key_exists(Hive::LocalMachine, &service_key()) {
        return true;
    }
    if VANTAGE_KEYS_HKLM
        .iter()
        .any(|key| sys::key_exists(Hive::LocalMachine, key))
    {
        return true;
    }
    if VANTAGE_KEYS_HKCU
        .iter()
        .any(|key| sys::key_exists(Hive::CurrentUser, key))
    {
        return true;
    }
    !vantage_dirs().is_empty()
}

/// Nome de tarefa agendada pertence ao Vantage.
fn task_is_vantage(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("lenovo") && lower.contains("vantage")
}

fn stop_processes() -> u64 {
    let script = "Get-Process -ErrorAction SilentlyContinue \
        | Where-Object { $_.ProcessName -like 'LenovoVantage*' } \
        | ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue; 1 } \
        | Measure-Object | Select-Object -ExpandProperty Count";
    sys::run_powershell_utf8(script)
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

/// Remove a árvore; se a ACL negar, toma posse e libera antes de tentar de novo.
/// O `Settings` do Vantage é o caso real: nega herança e o remove_dir_all
/// devolve acesso negado mesmo para administrador.
fn remove_dir_tree(path: &Path) -> bool {
    if std::fs::remove_dir_all(path).is_ok() {
        return true;
    }
    let arg = path.to_string_lossy().to_string();
    let _ = sys::run("takeown.exe", &["/F", &arg, "/R", "/D", "Y"]);
    let _ = sys::run(
        "icacls.exe",
        &[&arg, "/grant", "*S-1-5-32-544:F", "/T", "/C", "/Q"],
    );
    std::fs::remove_dir_all(path).is_ok()
}

fn remove_tasks() -> u64 {
    let Ok(out) = sys::run("schtasks.exe", &["/Query", "/FO", "CSV", "/NH"]) else {
        return 0;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut removed = 0;
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with('"') {
            continue;
        }
        let name = line
            .trim_start_matches('"')
            .split("\",\"")
            .next()
            .unwrap_or("")
            .trim_end_matches('"');
        if !task_is_vantage(name) {
            continue;
        }
        let ok = sys::run("schtasks.exe", &["/Delete", "/TN", name, "/F"])
            .map(|out| out.status.success())
            .unwrap_or(false);
        if ok {
            removed += 1;
        }
    }
    removed
}

fn link_is_vantage(path: &Path) -> bool {
    let is_link = path
        .extension()
        .map(|ext| ext.eq_ignore_ascii_case("lnk"))
        .unwrap_or(false);
    if !is_link {
        return false;
    }
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let trimmed = name.trim().to_string();
    // "Lenovo Vantage" no nome, ou o atalho chamado só "Vantage". Um app
    // qualquer com "vantage" no meio do nome não é alvo.
    (trimmed == "vantage") || (trimmed.contains("vantage") && trimmed.contains("lenovo"))
}

fn remove_links() -> u64 {
    let program_data = sys::program_data();
    let roaming = sys::roaming_app_data();
    let profile = sys::user_profile();
    let public = env_dir("PUBLIC", "C:\\Users\\Public");
    let roots = [
        program_data.join("Microsoft\\Windows\\Start Menu\\Programs"),
        roaming.join("Microsoft\\Windows\\Start Menu\\Programs"),
        public.join("Desktop"),
        profile.join("Desktop"),
    ];
    let mut removed = 0;
    for root in roots {
        if !root.exists() {
            continue;
        }
        for entry in WalkDir::new(&root)
            .max_depth(4)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() || !link_is_vantage(entry.path()) {
                continue;
            }
            if std::fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// Apaga a pasta pai `Lenovo` quando ficou vazia — sem varrer o que não é nosso.
fn prune_empty_parent(path: &Path) {
    if !path.is_dir() {
        return;
    }
    let empty = std::fs::read_dir(path)
        .map(|mut read| read.next().is_none())
        .unwrap_or(false);
    if empty {
        let _ = std::fs::remove_dir(path);
    }
}

pub fn remove_vantage(reporter: &Reporter, cancel: &AtomicBool) -> VantageReport {
    let mut report = VantageReport::default();
    let backup = sys::data_dir()
        .join("backups\\vendor")
        .join(epoch_secs().to_string());
    let _ = std::fs::create_dir_all(&backup);
    report.backup_dir = backup.to_string_lossy().to_string();

    reporter.set(0.04, "Encerrando processos do Vantage");
    report.processes_stopped = stop_processes();

    reporter.set(0.10, "Parando o serviço LenovoVantageService");
    let _ = sys::export_key(
        Hive::LocalMachine,
        &service_key(),
        &backup.join("servico.reg"),
    );
    let _ = sys::run("sc.exe", &["stop", VANTAGE_SERVICE]);
    let _ = sys::stop_service_wait(VANTAGE_SERVICE, 20_000);
    let _ = sys::run("sc.exe", &["delete", VANTAGE_SERVICE]);
    let _ = sys::delete_tree(Hive::LocalMachine, &service_key());
    report.service_removed = !sys::key_exists(Hive::LocalMachine, &service_key());
    if !report.service_removed {
        report
            .errors
            .push("serviço LenovoVantageService ainda registrado".into());
    }

    let keys: Vec<(Hive, &str)> = VANTAGE_KEYS_HKLM
        .iter()
        .map(|key| (Hive::LocalMachine, *key))
        .chain(VANTAGE_KEYS_HKCU.iter().map(|key| (Hive::CurrentUser, *key)))
        .collect();

    reporter.set(0.18, "Exportando as chaves do Vantage");
    for (index, (hive, key)) in keys.iter().enumerate() {
        if !sys::key_exists(*hive, key) {
            continue;
        }
        let file = backup.join(format!("chave_{index}.reg"));
        let _ = sys::export_key(*hive, key, &file);
    }

    let dirs = vantage_dirs();
    let total = (dirs.len() + keys.len()).max(1);
    let mut done = 0usize;

    for dir in &dirs {
        if cancel.load(Ordering::Relaxed) {
            report.errors.push("cancelado antes de terminar".into());
            break;
        }
        done += 1;
        reporter.step(done, total, format!("Apagando {}", short_path(dir)));
        let (bytes, _) = sys::dir_size(dir, cancel);
        if remove_dir_tree(dir) {
            report.bytes = report.bytes.saturating_add(bytes);
            report.dirs_removed += 1;
        } else {
            report.errors.push(format!("{}: ficou no disco", dir.display()));
        }
    }

    reporter.set(0.62, "Removendo as chaves do Vantage");
    for (hive, key) in &keys {
        done += 1;
        reporter.step(done, total, format!("Removendo {}", key));
        if !sys::key_exists(*hive, key) {
            continue;
        }
        if sys::delete_tree(*hive, key) && !sys::key_exists(*hive, key) {
            report.keys_removed += 1;
        } else {
            report
                .errors
                .push(format!("{}\\{key}: não removida", hive.prefix()));
        }
    }

    reporter.set(0.80, "Removendo tarefas agendadas");
    report.tasks_removed = remove_tasks();

    reporter.set(0.88, "Removendo atalhos");
    report.links_removed = remove_links();

    // Pastas pai só saem se ficaram vazias — o que não é do Vantage fica.
    let pf = env_dir("ProgramFiles", "C:\\Program Files");
    let pf86 = env_dir("ProgramFiles(x86)", "C:\\Program Files (x86)");
    let pd = sys::program_data();
    let local = sys::local_app_data();
    for parent in [
        pf86.join("Lenovo"),
        pf.join("Lenovo"),
        pd.join("Lenovo"),
        local.join("Lenovo"),
    ] {
        prune_empty_parent(&parent);
    }

    reporter.set(0.94, "Verificando o que sobrou");
    if sys::key_exists(Hive::LocalMachine, &service_key()) {
        report
            .leftovers
            .push("serviço LenovoVantageService".into());
    }
    for dir in vantage_dirs() {
        report.leftovers.push(dir.to_string_lossy().to_string());
    }
    for (hive, key) in &keys {
        if sys::key_exists(*hive, key) {
            report
                .leftovers
                .push(format!("{}\\{key}", hive.prefix()));
        }
    }

    reporter.set(
        1.0,
        format!(
            "Vantage: {} pastas, {} chaves, {} atalhos",
            report.dirs_removed, report.keys_removed, report.links_removed
        ),
    );
    report
}

fn short_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    match text.rfind('\\') {
        Some(_) => {
            let parts: Vec<&str> = text.split('\\').collect();
            if parts.len() > 2 {
                format!("...\\{}", parts[parts.len() - 2..].join("\\"))
            } else {
                text.to_string()
            }
        }
        None => text.to_string(),
    }
}

fn epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tarefa_do_vantage_reconhecida() {
        assert!(task_is_vantage("\\Lenovo\\Lenovo Vantage\\Atualizações"));
        assert!(task_is_vantage("LenovoVantageService"));
        assert!(!task_is_vantage("\\Microsoft\\Windows\\Defrag\\ScheduledDefrag"));
        assert!(!task_is_vantage("Lenovo\\System Update"));
    }

    #[test]
    fn atalho_de_outro_programa_fica_fora() {
        assert!(link_is_vantage(Path::new("C:\\x\\Lenovo Vantage.lnk")));
        assert!(!link_is_vantage(Path::new("C:\\x\\Lenovo Vantage.exe")));
        assert!(!link_is_vantage(Path::new("C:\\x\\Vantage Point.lnk")));
    }
}
