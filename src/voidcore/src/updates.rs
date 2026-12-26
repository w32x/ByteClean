// idioma: Rust 2021, arquivo: updates.rs, runtime: Windows 11, alvo: voidcore
//! Atualizações em lote: winget para programas, pnputil para drivers.

use crate::job::Reporter;
use crate::sys;

#[derive(Clone, Debug, Default)]
pub struct Upgrade {
    pub name: String,
    pub id: String,
    pub current: String,
    pub available: String,
    pub source: String,
}

#[derive(Clone, Debug, Default)]
pub struct DriverInfo {
    pub published: String,
    pub original: String,
    pub provider: String,
    pub class: String,
    pub version: String,
}

/// Presença do winget no PATH.
///
/// Isto sobe um processo (`winget --version`). A tela de Atualizações desenha a
/// cada notificação, então a resposta fica presa no primeiro resultado: sem o
/// cache, cada quadro gerava um winget novo e a máquina engasgava.
pub fn winget_available() -> bool {
    static CACHE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHE.get_or_init(|| {
        sys::run("winget.exe", &["--version"])
            .map(|out| out.status.success())
            .unwrap_or(false)
    })
}

fn clean_lines(text: &str) -> Vec<String> {
    text.split(['\r', '\n'])
        .map(|line| line.trim_end().to_string())
        .filter(|line| !line.trim().is_empty())
        .collect()
}

fn parse_table(text: &str) -> Vec<Upgrade> {
    let lines = clean_lines(text);
    let header_index = lines.iter().position(|line| {
        line.contains("Name") && line.contains("Id") && line.contains("Available")
    });
    let Some(header_index) = header_index else {
        return parse_table_fallback(&lines);
    };
    let header = &lines[header_index];
    let id_col = header.find("Id").unwrap_or(0);
    let version_col = header.find("Version").unwrap_or(id_col);
    let available_col = header.find("Available").unwrap_or(version_col);
    let source_col = header.find("Source").unwrap_or(header.len());

    let mut upgrades = Vec::new();
    for line in lines.iter().skip(header_index + 1) {
        if line.chars().all(|c| c == '-' || c == ' ') || line.len() < available_col {
            continue;
        }
        let slice = |start: usize, end: usize| -> String {
            let start = start.min(line.len());
            let end = end.min(line.len()).max(start);
            line[start..end].trim().to_string()
        };
        let name = slice(0, id_col);
        let id = slice(id_col, version_col);
        let current = slice(version_col, available_col);
        let available = slice(available_col, source_col);
        let source = slice(source_col, line.len());
        if id.is_empty() || available.is_empty() || name.contains("upgrade") {
            continue;
        }
        if id.split_whitespace().count() > 1 {
            continue;
        }
        upgrades.push(Upgrade {
            name,
            id,
            current,
            available,
            source,
        });
    }
    upgrades
}

fn parse_table_fallback(lines: &[String]) -> Vec<Upgrade> {
    let mut upgrades = Vec::new();
    for line in lines {
        if !line.contains("  ") {
            continue;
        }
        let parts: Vec<String> = line
            .split("  ")
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect();
        if parts.len() >= 4 && parts[1].contains('.') {
            upgrades.push(Upgrade {
                name: parts[0].clone(),
                id: parts[1].clone(),
                current: parts[2].clone(),
                available: parts[3].clone(),
                source: parts.get(4).cloned().unwrap_or_default(),
            });
        }
    }
    upgrades
}

pub fn list_upgrades(reporter: &Reporter) -> (Vec<Upgrade>, Vec<String>) {
    reporter.set(0.2, "Consultando winget");
    let mut errors = Vec::new();
    let output = sys::run(
        "winget.exe",
        &[
            "upgrade",
            "--include-unknown",
            "--accept-source-agreements",
            "--disable-interactivity",
        ],
    );
    match output {
        Ok(out) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let upgrades = parse_table(&text);
            if upgrades.is_empty() {
                errors.push("nenhuma atualização pendente (ou saída não reconhecida)".into());
            }
            reporter.set(1.0, format!("{} atualização(ões)", upgrades.len()));
            (upgrades, errors)
        }
        Err(err) => {
            errors.push(format!("winget indisponível: {err}"));
            (Vec::new(), errors)
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct UpgradeReport {
    pub ok: bool,
    pub log: String,
}

pub fn upgrade_one(id: &str, reporter: &Reporter) -> UpgradeReport {
    reporter.set(0.3, format!("Atualizando {id}"));
    let output = sys::run(
        "winget.exe",
        &[
            "upgrade",
            "--id",
            id,
            "--exact",
            "--silent",
            "--include-unknown",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--disable-interactivity",
        ],
    );
    match output {
        Ok(out) => {
            reporter.set(1.0, format!("{id} processado"));
            UpgradeReport {
                ok: out.status.success(),
                log: format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ),
            }
        }
        Err(err) => {
            reporter.set(1.0, "falhou");
            UpgradeReport {
                ok: false,
                log: format!("{err}"),
            }
        }
    }
}

pub fn upgrade_all(reporter: &Reporter) -> UpgradeReport {
    reporter.set(0.1, "Atualizando tudo pelo winget");
    let output = sys::run(
        "winget.exe",
        &[
            "upgrade",
            "--all",
            "--include-unknown",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--disable-interactivity",
        ],
    );
    match output {
        Ok(out) => {
            reporter.set(1.0, "Lote concluído");
            UpgradeReport {
                ok: out.status.success(),
                log: format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ),
            }
        }
        Err(err) => {
            reporter.set(1.0, "falhou");
            UpgradeReport {
                ok: false,
                log: format!("{err}"),
            }
        }
    }
}

pub fn list_drivers() -> Vec<DriverInfo> {
    let text = sys::command_output("pnputil.exe", &["/enum-drivers"]);
    let mut drivers = Vec::new();
    let mut current = DriverInfo::default();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("Published Name:") {
            if !current.published.is_empty() {
                drivers.push(current.clone());
            }
            current = DriverInfo::default();
            current.published = field(line);
        } else if line.starts_with("Original Name:") {
            current.original = field(line);
        } else if line.starts_with("Provider Name:") {
            current.provider = field(line);
        } else if line.starts_with("Class Name:") {
            current.class = field(line);
        } else if line.starts_with("Driver Version:") {
            current.version = field(line);
        }
    }
    if !current.published.is_empty() {
        drivers.push(current);
    }
    drivers.sort_by(|a, b| a.provider.to_lowercase().cmp(&b.provider.to_lowercase()));
    drivers
}

fn field(line: &str) -> String {
    line.split_once(':')
        .map(|(_, value)| value.trim().to_string())
        .unwrap_or_default()
}

pub fn scan_drivers(reporter: &Reporter) -> (bool, String) {
    reporter.set(0.3, "Procurando drivers");
    match sys::run("pnputil.exe", &["/scan-devices"]) {
        Ok(out) => {
            reporter.set(1.0, "Varredura de drivers concluída");
            (
                out.status.success(),
                format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ),
            )
        }
        Err(err) => {
            reporter.set(1.0, "falhou");
            (false, format!("{err}"))
        }
    }
}

/// Dispositivos com problema, lidos de `pnputil /enum-devices /problem`.
pub fn problem_devices() -> Vec<String> {
    let text = sys::command_output("pnputil.exe", &["/enum-devices", "/problem"]);
    let mut out = Vec::new();
    let mut instance = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("Instance ID:") {
            instance = field(line);
        } else if line.starts_with("Problem Code:") {
            let code = field(line);
            if !instance.is_empty() {
                out.push(format!("{instance} · código {code}"));
                instance.clear();
            }
        }
    }
    out
}
