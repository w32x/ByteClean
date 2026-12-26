// idioma: Rust 2021, arquivo: cleanup.rs, runtime: Windows 11, alvo: voidcore
//! Catálogo de alvos de limpeza, varredura de tamanho e execução com cancelamento.

use crate::job::Reporter;
use crate::sys::{self, Hive};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanCategory {
    Temp,
    Browser,
    Logs,
    Update,
    Privacy,
    Cache,
    Dev,
    System,
}

impl CleanCategory {
    pub fn label(self) -> &'static str {
        match self {
            CleanCategory::Temp => "Temporários",
            CleanCategory::Browser => "Navegadores",
            CleanCategory::Logs => "Logs e relatórios",
            CleanCategory::Update => "Windows Update",
            CleanCategory::Privacy => "Rastros de privacidade",
            CleanCategory::Cache => "Caches de aplicativos",
            CleanCategory::Dev => "Caches de desenvolvimento",
            CleanCategory::System => "Sistema e unidades",
        }
    }
}

#[derive(Clone, Debug)]
pub struct RegTrace {
    pub hive: Hive,
    pub key: String,
    pub name: String,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct CleanTarget {
    pub id: &'static str,
    pub name: &'static str,
    pub detail: &'static str,
    pub category: CleanCategory,
    pub paths: Vec<PathBuf>,
    pub traces: Vec<RegTrace>,
    pub empty_recycle_bin: bool,
}

#[derive(Clone, Debug)]
pub struct CleanItem {
    pub target_id: String,
    pub name: String,
    pub detail: String,
    pub category: CleanCategory,
    pub bytes: u64,
    pub files: u64,
    pub paths: Vec<PathBuf>,
    pub traces: Vec<RegTrace>,
    pub empty_recycle_bin: bool,
}

impl CleanItem {
    pub fn is_empty(&self) -> bool {
        self.bytes == 0 && self.files == 0 && self.traces.is_empty()
    }
}

#[derive(Clone, Debug, Default)]
pub struct CleanReport {
    /// Espaço que saiu do disco agora.
    pub bytes: u64,
    pub files: u64,
    pub traces: u64,
    /// Arquivos que continuaram travados depois de limpar atributo e tentar de novo.
    pub failed: u64,
    /// Desses, quantos falharam por falta de permissão (sessão sem administrador).
    pub denied: u64,
    /// Arquivos que só somem no próximo boot (MoveFileEx DELAY_UNTIL_REBOOT).
    pub pending: u64,
    /// Bytes que voltam ao disco livre só depois do reboot.
    pub pending_bytes: u64,
    /// O que sobrou de verdade nos alvos depois da limpeza (medido, não estimado).
    pub remaining_bytes: u64,
    pub remaining_files: u64,
    pub errors: Vec<String>,
}

fn push_unique(paths: &mut Vec<PathBuf>, path: PathBuf) {
    if path.exists() && !paths.iter().any(|p| p == &path) {
        paths.push(path);
    }
}

fn browser_profiles(root: &std::path::Path, sub: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in read.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name == "Default" || name.starts_with("Profile") || name == "Guest Profile" {
            let candidate = dir.join(sub);
            if candidate.exists() {
                out.push(candidate);
            }
        }
    }
    out
}

fn chromium_cache_paths(base: PathBuf) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for rel in [
        "Cache\\Cache_Data",
        "Cache",
        "Code Cache\\js",
        "Code Cache\\wasm",
        "GPUCache",
        "Service Worker\\CacheStorage",
        "Service Worker\\ScriptCache",
        "DawnGraphiteCache",
        "DawnWebGPUCache",
        "GrShaderCache",
    ] {
        for profile in browser_profiles(&base, rel) {
            push_unique(&mut out, profile);
        }
        let direct = base.join(rel);
        if direct.exists() {
            push_unique(&mut out, direct);
        }
    }
    out
}

/// Cache de app Electron: a mesma lista de diretórios em qualquer cliente.
fn electron_cache_paths(base: PathBuf) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for rel in [
        "Cache",
        "Code Cache",
        "GPUCache",
        "DawnGraphiteCache",
        "DawnWebGPUCache",
        "GrShaderCache",
        "ShaderCache",
        "Service Worker\\CacheStorage",
        "logs",
    ] {
        let direct = base.join(rel);
        if direct.exists() {
            push_unique(&mut out, direct);
        }
    }
    out
}

/// Temporários de apps UWP/Store: `TempState` e `AC\Temp` de cada pacote.
fn uwp_temp_paths(packages: PathBuf) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(&packages) else {
        return out;
    };
    for entry in read.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        for rel in ["TempState", "AC\\Temp"] {
            let candidate = dir.join(rel);
            if candidate.exists() {
                out.push(candidate);
            }
        }
    }
    out
}

/// Caminhos de `$RECYCLE.BIN` nas unidades locais. A API do shell esvazia de fato;
/// os caminhos existem para medir o tamanho e limpar resíduos que a API deixa.
fn recycle_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in sys::local_drives(false) {
        push_unique(&mut out, root.join("$RECYCLE.BIN"));
    }
    out
}

/// Arquivos de um diretório cujo nome começa por `prefix` (ex.: `MPLog-`).
fn files_with_prefix(dir: &std::path::Path, prefix: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.starts_with(prefix) {
            out.push(path);
        }
    }
    out
}

/// Jump list do Acesso Rápido: é ele que guarda os itens fixados do Explorador
/// (Lixeira, pastas, atalhos). Apagar o arquivo desfixa tudo de uma vez.
const QUICK_ACCESS_JUMPLIST: &str = "f01b4d95cf55d32a.automaticDestinations-ms";

/// Conteúdo recente que pode sair sem derrubar o Acesso Rápido: os `.lnk` da raiz,
/// as jump lists por aplicativo (menos a do Acesso Rápido) e as custom destinations.
/// A pasta `Recent` nunca é purgada inteira — o arquivo do Acesso Rápido mora dentro.
fn recent_paths(recent: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(recent) else {
        return out;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_lnk = path
            .extension()
            .map(|ext| ext.to_string_lossy().eq_ignore_ascii_case("lnk"))
            .unwrap_or(false);
        if is_lnk {
            out.push(path);
        }
    }
    for dir_name in ["AutomaticDestinations", "CustomDestinations"] {
        let Ok(read) = std::fs::read_dir(recent.join(dir_name)) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if is_quick_access_jumplist(&path) {
                continue;
            }
            out.push(path);
        }
    }
    out
}

/// `true` para o jump list do Acesso Rápido — o único arquivo que a limpeza nunca toca.
pub fn is_quick_access_jumplist(path: &std::path::Path) -> bool {
    path.file_name()
        .map(|name| name.to_string_lossy().eq_ignore_ascii_case(QUICK_ACCESS_JUMPLIST))
        .unwrap_or(false)
}

/// Subpastas imediatas de `dir` (ex.: versões instaladas do Acrobat).
fn child_dirs(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.push(path);
        }
    }
    out
}

/// Empilha várias subpastas de uma base, só as que existem.
fn sub_paths(out: &mut Vec<PathBuf>, base: &std::path::Path, rels: &[&str]) {
    for rel in rels {
        push_unique(out, base.join(rel));
    }
}

/// Subpastas de cada filho imediato de `dir` (ex.: `JetBrains\*\caches`).
fn child_sub_dirs(dir: &std::path::Path, rel: &str) -> Vec<PathBuf> {
    child_dirs(dir)
        .into_iter()
        .map(|child| child.join(rel))
        .filter(|path| path.exists())
        .collect()
}

/// Toolchain que compilou este binário, embutida pelo build.rs do voidcore.
/// O limpador nunca oferece a ferramenta que ele mesmo usa.
const BUILD_TOOLCHAIN: &str = match option_env!("VOIDCLEANER_BUILD_TOOLCHAIN") {
    Some(name) => name,
    None => "",
};

/// Compara o nome da pasta em `~/.rustup/toolchains` com a toolchain pedida.
/// "1.98.0" e "stable" cobrem qualquer host daquela versão; nome com host casa exato.
fn toolchain_matches(dir_name: &str, spec: &str) -> bool {
    let spec = spec.trim().trim_matches('"');
    if spec.is_empty() || dir_name.is_empty() {
        return false;
    }
    if dir_name.eq_ignore_ascii_case(spec) {
        return true;
    }
    let has_host = spec.contains("-x86_64")
        || spec.contains("-aarch64")
        || spec.contains("-i686");
    if !has_host && dir_name.len() > spec.len() {
        let (head, tail) = dir_name.split_at(spec.len());
        return head.eq_ignore_ascii_case(spec) && tail.starts_with('-');
    }
    false
}

fn rustup_default_toolchain(profile: &std::path::Path) -> Option<String> {
    rustup_setting(profile, "default_toolchain")
}

fn rustup_default_host(profile: &std::path::Path) -> Option<String> {
    rustup_setting(profile, "default_host_tuple")
}

fn rustup_setting(profile: &std::path::Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(profile.join(".rustup\\settings.toml")).ok()?;
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(key) else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = rest.trim().trim_matches('"').trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

/// Lê o canal de um `rust-toolchain.toml` ou do formato antigo de uma linha.
fn parse_channel(text: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("channel") {
            if let Some(rest) = rest.trim_start().strip_prefix('=') {
                let value = rest.trim().trim_matches('"').trim();
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    let first = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))?;
    if !first.contains('[') && !first.contains('=') {
        return Some(first.to_string());
    }
    None
}

fn collect_project_pins(dir: &std::path::Path, depth: usize, out: &mut Vec<String>) {
    if depth > 3 {
        return;
    }
    for name in ["rust-toolchain.toml", "rust-toolchain"] {
        let Ok(text) = std::fs::read_to_string(dir.join(name)) else {
            continue;
        };
        if let Some(spec) = parse_channel(&text) {
            if !out.iter().any(|known| known.eq_ignore_ascii_case(&spec)) {
                out.push(spec);
            }
        }
    }
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let heavy = matches!(
            name.as_str(),
            "target"
                | "versions"
                | "node_modules"
                | ".git"
                | ".cargo"
                | "dist"
                | "build"
                | "obj"
                | ".next"
                | "venv"
                | ".venv"
                | "site-packages"
        );
        if !heavy {
            collect_project_pins(&path, depth + 1, out);
        }
    }
}

/// Toolchains exigidas por projetos do usuário (`rust-toolchain.toml` na Área de
/// Trabalho e em Documentos). Apagar a versão que outro projeto fixa quebra o build dele.
fn pinned_project_toolchains(profile: &std::path::Path) -> Vec<String> {
    let mut found = Vec::new();
    for root in [profile.join("Desktop"), profile.join("Documents")] {
        collect_project_pins(&root, 0, &mut found);
    }
    // `channel = "1.98.0"` sem host vale para o host padrão do rustup — é essa a
    // pasta que o projeto usa. A variante de outro host continua livre para limpar.
    let host = rustup_default_host(profile);
    let mut out = Vec::new();
    for spec in found {
        let spec = match (&host, spec.contains("-x86_64") || spec.contains("-aarch64")) {
            (Some(host), false) => format!("{spec}-{host}"),
            _ => spec,
        };
        if !out.iter().any(|known: &String| known.eq_ignore_ascii_case(&spec)) {
            out.push(spec);
        }
    }
    out
}

/// Toolchains que não podem ser apagadas: a que compilou este app, a pedida no
/// ambiente, a padrão do rustup e as fixadas por projetos. Apagar qualquer uma
/// delas quebra o cargo da máquina.
fn protected_toolchains(profile: &std::path::Path) -> Vec<String> {
    let mut specs: Vec<String> = Vec::new();
    let from_env = std::env::var("RUSTUP_TOOLCHAIN").unwrap_or_default();
    let from_rustup = rustup_default_toolchain(profile).unwrap_or_default();
    let pinned = pinned_project_toolchains(profile);
    for spec in [BUILD_TOOLCHAIN.to_string(), from_env, from_rustup]
        .into_iter()
        .chain(pinned)
    {
        let spec = spec.trim().to_string();
        if !spec.is_empty() && !specs.iter().any(|s| s.eq_ignore_ascii_case(&spec)) {
            specs.push(spec);
        }
    }
    specs
}

/// Toolchains instaladas que estão livres, mais os nomes das que ficaram de fora.
fn rust_toolchains(profile: &std::path::Path) -> (Vec<PathBuf>, Vec<String>) {
    let protected = protected_toolchains(profile);
    let mut paths = Vec::new();
    let mut kept = Vec::new();
    for dir in child_dirs(&profile.join(".rustup\\toolchains")) {
        let name = dir
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if protected.iter().any(|spec| toolchain_matches(&name, spec)) {
            kept.push(name);
        } else {
            paths.push(dir);
        }
    }
    (paths, kept)
}

fn rust_toolchain_note(profile: &std::path::Path) -> String {
    let (paths, kept) = rust_toolchains(profile);
    let mut text = format!(
        "{} toolchain(s) do rustup sem uso — reinstale com rustup toolchain install",
        paths.len()
    );
    if !kept.is_empty() {
        text.push_str(&format!(" · fora do alvo: {}", kept.join(", ")));
    }
    text
}

/// Lista dinâmica de alvos: percorre perfis de navegador instalados.
pub fn targets() -> Vec<CleanTarget> {
    let local = sys::local_app_data();
    let roaming = sys::roaming_app_data();
    let win = sys::windows_dir();
    let profile = sys::user_profile();
    let mut list = Vec::new();

    // ---- temporários
    let mut temp_paths = Vec::new();
    push_unique(&mut temp_paths, std::env::temp_dir());
    push_unique(&mut temp_paths, win.join("Temp"));
    push_unique(&mut temp_paths, local.join("Temp"));
    push_unique(&mut temp_paths, profile.join("AppData\\Local\\Temp"));
    list.push(CleanTarget {
        id: "temp",
        name: "Arquivos temporários",
        detail: "Pastas TEMP do usuário e do sistema",
        category: CleanCategory::Temp,
        paths: temp_paths,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });

    list.push(CleanTarget {
        id: "recycle",
        name: "Lixeira",
        detail: "Todo o conteúdo de $RECYCLE.BIN em todas as unidades locais",
        category: CleanCategory::Temp,
        paths: recycle_paths(),
        traces: Vec::new(),
        empty_recycle_bin: true,
    });

    // ---- sistema e unidades
    let mut system = Vec::new();
    let system_drive = win.parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\"));
    let program_data = std::env::var("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("C:\\ProgramData"));

    for root in sys::local_drives(true) {
        push_unique(&mut system, root.join(".cache"));
        push_unique(&mut system, root.join("Temp"));
        push_unique(&mut system, root.join("tmp"));
        push_unique(&mut system, root.join("$WinREAgent"));
        push_unique(&mut system, root.join("PerfLogs"));
    }
    if system_drive.join(".cache").exists() {
        push_unique(&mut system, system_drive.join(".cache"));
    }
    push_unique(&mut system, program_data.join("Temp"));
    // Microsoft\Search\Data nao entra: apagar o catalogo do indexador derruba
    // a busca do Menu Iniciar e os atalhos deixam de aparecer em "Todos os apps".
    push_unique(&mut system, program_data.join("Microsoft\\Windows\\Caches"));
    push_unique(&mut system, program_data.join("Microsoft\\Diagnosis\\ETLLogs"));
    push_unique(&mut system, program_data.join("USOShared\\Logs"));
    push_unique(&mut system, program_data.join("USOPrivate\\UpdateStore\\Logs"));
    push_unique(&mut system, program_data.join("Cloudflare\\crash_reports"));
    push_unique(&mut system, win.join("debug"));
    push_unique(&mut system, win.join("System32\\LogFiles"));
    push_unique(&mut system, win.join("Logs\\MeasuredBoot"));
    push_unique(&mut system, win.join("Logs\\NetSetup"));
    push_unique(&mut system, win.join("Logs\\Telephony"));
    push_unique(
        &mut system,
        win.join("ServiceProfiles\\LocalService\\AppData\\Local\\Temp"),
    );
    push_unique(
        &mut system,
        win.join("ServiceProfiles\\NetworkService\\AppData\\Local\\Temp"),
    );
    push_unique(&mut system, win.join("SoftwareDistribution\\DataStore\\Logs"));
    push_unique(&mut system, win.join("assembly\\temp"));
    push_unique(
        &mut system,
        win.join("Microsoft.NET\\Framework64\\v4.0.30319\\Temporary ASP.NET Files"),
    );
    push_unique(
        &mut system,
        win.join("Microsoft.NET\\Framework\\v4.0.30319\\Temporary ASP.NET Files"),
    );
    push_unique(&mut system, win.join("memory.dmp"));
    push_unique(&mut system, win.join("WindowsUpdate.log"));
    list.push(CleanTarget {
        id: "system",
        name: "Sistema e unidades",
        detail: "Raiz das unidades, logs do Windows, ETL de diagnóstico e dumps de kernel",
        category: CleanCategory::System,
        paths: system,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });

    // ---- imagens nativas do .NET (o runtime recompila sob demanda)
    let mut native = Vec::new();
    for dir in child_dirs(&win.join("assembly")) {
        let name = dir
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.starts_with("NativeImages_") {
            push_unique(&mut native, dir);
        }
    }
    if !native.is_empty() {
        list.push(CleanTarget {
            id: "nativeimages",
            name: "Imagens nativas do .NET",
            detail: "assembly\\NativeImages_* — o runtime recompila sob demanda; o GAC fica intacto",
            category: CleanCategory::System,
            paths: native,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // ---- add-ins baixados pelo Lenovo Vantage
    let mut lenovo = Vec::new();
    push_unique(&mut lenovo, program_data.join("Lenovo\\Vantage\\Addins"));
    if !lenovo.is_empty() {
        list.push(CleanTarget {
            id: "lenovo-addins",
            name: "Add-ins do Lenovo Vantage",
            detail: "pacotes baixados pelo Vantage — voltam ao abrir o app; o serviço pode segurar arquivos até o boot",
            category: CleanCategory::System,
            paths: lenovo,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // ---- logs de eventos: arquivo .evtx não se apaga, se limpa
    let winevt = win.join("System32\\winevt\\Logs");
    if winevt.is_dir() {
        list.push(CleanTarget {
            id: "eventlog",
            name: "Logs de eventos do Windows",
            detail: "wevtutil cl em cada canal — os arquivos .evtx continuam no lugar",
            category: CleanCategory::Logs,
            paths: vec![winevt],
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // ---- perfis de outros usuários da máquina
    let mut others = Vec::new();
    for home in sys::other_user_profiles() {
        push_unique(&mut others, home.join("AppData\\Local\\Temp"));
        push_unique(&mut others, home.join("AppData\\Local\\Microsoft\\Windows\\INetCache"));
        push_unique(&mut others, home.join("AppData\\Local\\Microsoft\\Windows\\WER"));
        push_unique(&mut others, home.join("AppData\\Local\\CrashDumps"));
        push_unique(&mut others, home.join(".cache"));
        push_unique(&mut others, home.join("AppData\\Local\\pip\\Cache"));
        push_unique(&mut others, home.join("AppData\\Local\\npm-cache"));
    }
    if !others.is_empty() {
        list.push(CleanTarget {
            id: "userprofiles",
            name: "Outros perfis de usuário",
            detail: "TEMP, cache de internet, WER e caches de desenvolvimento dos demais perfis",
            category: CleanCategory::System,
            paths: others,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // ---- navegadores
    let mut chrome = Vec::new();
    let mut edge = Vec::new();
    let mut brave = Vec::new();
    let mut vivaldi = Vec::new();
    let mut opera = Vec::new();

    for path in chromium_cache_paths(local.join("Google\\Chrome\\User Data")) {
        push_unique(&mut chrome, path);
    }
    for path in chromium_cache_paths(local.join("Microsoft\\Edge\\User Data")) {
        push_unique(&mut edge, path);
    }
    for path in chromium_cache_paths(local.join("BraveSoftware\\Brave-Browser\\User Data")) {
        push_unique(&mut brave, path);
    }
    for path in chromium_cache_paths(local.join("Vivaldi\\User Data")) {
        push_unique(&mut vivaldi, path);
    }

    push_unique(&mut opera, roaming.join("Opera Software\\Opera Stable\\Cache"));
    push_unique(&mut opera, roaming.join("Opera Software\\Opera GX Stable\\Cache"));

    list.push(CleanTarget {
        id: "chrome",
        name: "Google Chrome",
        detail: "Cache, code cache e shaders de todos os perfis",
        category: CleanCategory::Browser,
        paths: chrome,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });
    list.push(CleanTarget {
        id: "edge",
        name: "Microsoft Edge",
        detail: "Cache, code cache e shaders de todos os perfis",
        category: CleanCategory::Browser,
        paths: edge,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });
    list.push(CleanTarget {
        id: "brave",
        name: "Brave",
        detail: "Cache de perfis do Brave",
        category: CleanCategory::Browser,
        paths: brave,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });
    list.push(CleanTarget {
        id: "vivaldi",
        name: "Vivaldi",
        detail: "Cache de perfis do Vivaldi",
        category: CleanCategory::Browser,
        paths: vivaldi,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });
    list.push(CleanTarget {
        id: "opera",
        name: "Opera",
        detail: "Cache do Opera e Opera GX",
        category: CleanCategory::Browser,
        paths: opera,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });

    // ---- Firefox: cache de rede e de inicialização, por perfil.
    // O resto do perfil (histórico, senhas, abas, extensões) não é tocado.
    let mut firefox = Vec::new();
    let firefox_profiles = local.join("Mozilla\\Firefox\\Profiles");
    for path in child_sub_dirs(&firefox_profiles, "cache2") {
        push_unique(&mut firefox, path);
    }
    for path in child_sub_dirs(&firefox_profiles, "startupCache") {
        push_unique(&mut firefox, path);
    }
    if !firefox.is_empty() {
        list.push(CleanTarget {
            id: "firefox",
            name: "Firefox",
            detail: "cache2 e startupCache de todos os perfis — histórico, senhas e abas ficam",
            category: CleanCategory::Browser,
            paths: firefox,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // ---- logs
    let mut logs = Vec::new();
    push_unique(&mut logs, win.join("Logs\\CBS"));
    push_unique(&mut logs, win.join("Logs\\DISM"));
    push_unique(&mut logs, win.join("Logs\\WindowsUpdate"));
    push_unique(&mut logs, win.join("Logs\\MoSetup"));
    push_unique(&mut logs, win.join("Logs\\SIH"));
    push_unique(&mut logs, local.join("Microsoft\\Windows\\WER\\ReportArchive"));
    push_unique(&mut logs, local.join("Microsoft\\Windows\\WER\\ReportQueue"));
    push_unique(&mut logs, local.join("Microsoft\\Windows\\WER\\Temp"));
    push_unique(&mut logs, local.join("CrashDumps"));
    push_unique(&mut logs, win.join("Minidump"));
    push_unique(&mut logs, win.join("Prefetch"));
    push_unique(&mut logs, win.join("SystemTemp"));
    push_unique(&mut logs, win.join("Logs\\WinREAgent"));
    push_unique(&mut logs, win.join("Logs\\waasmedic"));
    push_unique(&mut logs, win.join("Logs\\MoSetup"));
    push_unique(&mut logs, local.join("Microsoft\\Office\\16.0\\OfficeFileCache"));
    push_unique(&mut logs, local.join("Microsoft\\Office\\OffDiag"));
    push_unique(&mut logs, roaming.join("Microsoft\\Office\\Recent"));
    push_unique(&mut logs, profile.join(".python_history"));
    push_unique(&mut logs, roaming.join("Microsoft\\Teams\\logs.txt"));
    list.push(CleanTarget {
        id: "logs",
        name: "Logs e relatórios de erro",
        detail: "CBS, DISM, Windows Update, WER e minidumps",
        category: CleanCategory::Logs,
        paths: logs,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });

    // ---- Windows Defender: histórico de varredura e logs de plataforma
    let mut defender = Vec::new();
    let defender_data = program_data.join("Microsoft\\Windows Defender");
    push_unique(
        &mut defender,
        defender_data.join("Scans\\History\\Results\\Quick"),
    );
    push_unique(
        &mut defender,
        defender_data.join("Scans\\History\\Results\\Resource"),
    );
    push_unique(&mut defender, defender_data.join("Scans\\History\\Service"));
    for file in files_with_prefix(&defender_data.join("Support"), "MPLog-") {
        push_unique(&mut defender, file);
    }
    push_unique(&mut defender, win.join("Temp\\MpCmdRun.log"));
    push_unique(&mut defender, win.join("Temp\\MpSigStub.log"));
    list.push(CleanTarget {
        id: "defender",
        name: "Windows Defender",
        detail: "Histórico de varreduras e logs de plataforma — a quarentena fica intacta",
        category: CleanCategory::Logs,
        paths: defender,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });

    // ---- windows update
    let mut update = Vec::new();
    push_unique(&mut update, win.join("SoftwareDistribution\\Download"));
    push_unique(&mut update, win.join("SoftwareDistribution\\DeliveryOptimization"));
    push_unique(&mut update, win.join("SoftwareDistribution\\DataStore"));
    push_unique(
        &mut update,
        win.join("ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization"),
    );
    push_unique(&mut update, local.join("Microsoft\\Windows\\DeliveryOptimization\\Cache"));
    list.push(CleanTarget {
        id: "update",
        name: "Sobras do Windows Update",
        detail: "Pacotes, entrega otimizada e o banco do DataStore — o wuauserv para durante a limpeza e volta depois",
        category: CleanCategory::Update,
        paths: update,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });

    // ---- privacidade
    let mut privacy = Vec::new();
    // `Recent` entra arquivo por arquivo: purgar a pasta inteira leva junto o jump
    // list do Acesso Rápido e o usuário perde os itens fixados (Lixeira inclusive).
    for path in recent_paths(&roaming.join("Microsoft\\Windows\\Recent")) {
        push_unique(&mut privacy, path);
    }
    push_unique(
        &mut privacy,
        roaming.join("Microsoft\\Windows\\PowerShell\\PSReadLine\\ConsoleHost_history.txt"),
    );
    push_unique(&mut privacy, local.join("Microsoft\\Windows\\Explorer\\thumbcache_32.db"));
    push_unique(&mut privacy, local.join("Microsoft\\Windows\\Explorer\\thumbcache_96.db"));
    push_unique(&mut privacy, local.join("Microsoft\\Windows\\Explorer\\thumbcache_256.db"));
    push_unique(&mut privacy, local.join("Microsoft\\Windows\\Explorer\\thumbcache_1024.db"));
    push_unique(&mut privacy, local.join("Microsoft\\Windows\\Explorer\\thumbcache_idx.db"));
    push_unique(&mut privacy, local.join("Microsoft\\Windows\\Explorer\\iconcache_32.db"));
    push_unique(&mut privacy, local.join("Microsoft\\Windows\\Explorer\\iconcache_96.db"));
    push_unique(&mut privacy, local.join("Microsoft\\Windows\\Explorer\\iconcache_256.db"));
    push_unique(&mut privacy, local.join("Microsoft\\Windows\\Explorer\\iconcache_idx.db"));
    list.push(CleanTarget {
        id: "privacy",
        name: "Rastros de privacidade",
        detail: "Itens recentes, jump lists, histórico do PowerShell e miniaturas",
        category: CleanCategory::Privacy,
        paths: privacy,
        traces: vec![
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\RunMRU".into(),
                name: "MRUList".into(),
                label: "Histórico do Executar".into(),
            },
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\TypedPaths".into(),
                name: "url1".into(),
                label: "Caminhos digitados".into(),
            },
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\Microsoft\\Windows\\CurrentVersion\\Search\\RecentSearches".into(),
                name: "".into(),
                label: "Buscas recentes".into(),
            },
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\ComDlg32\\LastVisitedPidlMRU"
                    .into(),
                name: "".into(),
                label: "Últimas pastas dos diálogos de abrir/salvar".into(),
            },
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\ComDlg32\\OpenSavePidlMRU"
                    .into(),
                name: "".into(),
                label: "Arquivos abertos e salvos recentemente".into(),
            },
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\WordWheelQuery".into(),
                name: "".into(),
                label: "Termos digitados na busca do Explorador".into(),
            },
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\Microsoft\\Search Assistant\\ACMru".into(),
                name: "".into(),
                label: "Buscas antigas do Assistente de Pesquisa".into(),
            },
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\RecentDocs".into(),
                name: "".into(),
                label: "Documentos recentes do shell".into(),
            },
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\Microsoft\\Windows\\Shell\\BagMRU".into(),
                name: "".into(),
                label: "Shell bags (pastas visitadas)".into(),
            },
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\Microsoft\\Windows\\ShellNoRoam\\BagMRU".into(),
                name: "".into(),
                label: "Shell bags sem roaming".into(),
            },
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\WinRAR\\ArcHistory".into(),
                name: "".into(),
                label: "Histórico de arquivos do WinRAR".into(),
            },
            RegTrace {
                hive: Hive::CurrentUser,
                key: "Software\\Microsoft\\Windows\\CurrentVersion\\Applets\\Wordpad\\Recent File List"
                    .into(),
                name: "".into(),
                label: "Arquivos recentes do WordPad".into(),
            },
        ],
        empty_recycle_bin: false,
    });

    // ---- caches de aplicativos
    let mut cache = Vec::new();
    push_unique(&mut cache, local.join("D3DSCache"));
    push_unique(&mut cache, local.join("AMD\\DxCache"));
    push_unique(&mut cache, local.join("AMD\\DxcCache"));
    push_unique(&mut cache, local.join("AMD\\VkCache"));
    push_unique(&mut cache, local.join("AMD\\GLCache"));
    push_unique(&mut cache, local.join("NVIDIA\\DXCache"));
    push_unique(&mut cache, local.join("NVIDIA\\GLCache"));
    push_unique(&mut cache, local.join("NVIDIA\\ComputeCache"));
    push_unique(&mut cache, local.join("Microsoft\\Windows\\INetCache"));
    push_unique(&mut cache, local.join("Microsoft\\Windows\\WebCache"));
    push_unique(&mut cache, local.join("Microsoft\\Windows\\Caches"));
    push_unique(&mut cache, local.join("Microsoft\\Windows\\History"));
    push_unique(&mut cache, local.join("Microsoft\\Windows\\Temporary Internet Files"));
    push_unique(&mut cache, local.join("Microsoft\\Windows\\AppCache"));
    for path in uwp_temp_paths(local.join("Packages")) {
        push_unique(&mut cache, path);
    }
    push_unique(&mut cache, local.join("Packages\\Microsoft.WindowsStore_8wekyb3d8bbwe\\LocalCache"));
    push_unique(&mut cache, local.join("Packages\\Microsoft.Windows.Photos_8wekyb3d8bbwe\\LocalCache"));
    for path in electron_cache_paths(roaming.join("discord")) {
        push_unique(&mut cache, path);
    }
    for path in electron_cache_paths(local.join("Discord")) {
        push_unique(&mut cache, path);
    }
    for path in electron_cache_paths(roaming.join("Slack")) {
        push_unique(&mut cache, path);
    }
    for path in electron_cache_paths(local.join("Microsoft\\Teams")) {
        push_unique(&mut cache, path);
    }
    for path in electron_cache_paths(roaming.join("Microsoft\\Teams")) {
        push_unique(&mut cache, path);
    }
    for path in electron_cache_paths(roaming.join("Code")) {
        push_unique(&mut cache, path);
    }
    push_unique(&mut cache, roaming.join("Code\\CachedData"));
    push_unique(&mut cache, roaming.join("Code\\CachedExtensionVSIXs"));
    push_unique(&mut cache, local.join("Spotify\\Storage"));
    push_unique(&mut cache, roaming.join("Spotify\\Data"));
    push_unique(&mut cache, local.join("Steam\\htmlcache"));
    push_unique(&mut cache, local.join("Steam\\appcache"));
    push_unique(&mut cache, local.join("Battle.net\\Cache"));
    push_unique(&mut cache, local.join("EpicGamesLauncher\\Saved\\webcache"));
    push_unique(&mut cache, roaming.join("Zoom\\logs"));
    push_unique(&mut cache, roaming.join("obs-studio\\logs"));
    // Caches de webviews Electron instalados nesta máquina.
    for path in electron_cache_paths(roaming.join("ai.opencode.desktop")) {
        push_unique(&mut cache, path);
    }
    push_unique(&mut cache, roaming.join("ai.opencode.desktop\\compile-cache"));
    push_unique(&mut cache, roaming.join("com.recomplauncher.app\\cache"));
    push_unique(&mut cache, roaming.join("Nuvio\\updates"));
    push_unique(&mut cache, local.join("Microsoft\\Windows\\Explorer"));
    push_unique(&mut cache, local.join("Microsoft\\Windows\\Notifications"));
    for path in chromium_cache_paths(local.join("Microsoft\\EdgeWebView")) {
        push_unique(&mut cache, path);
    }
    for version in child_dirs(&local.join("Adobe\\Acrobat")) {
        push_unique(&mut cache, version.join("Cache"));
    }
    push_unique(&mut cache, roaming.join("Sun\\Java\\Deployment\\cache"));
    push_unique(
        &mut cache,
        profile.join("AppData\\LocalLow\\Sun\\Java\\Deployment\\cache"),
    );
    push_unique(&mut cache, local.join("Docker\\log"));
    push_unique(&mut cache, roaming.join("Docker\\log"));
    for file in files_with_prefix(&roaming.join("TeamViewer"), "TeamViewer") {
        push_unique(&mut cache, file);
    }
    push_unique(&mut cache, profile.join(".claude\\cache"));
    push_unique(&mut cache, profile.join(".claude\\downloads"));
    push_unique(&mut cache, profile.join(".claude\\logs"));
    push_unique(&mut cache, profile.join(".claude\\shell-snapshots"));
    push_unique(&mut cache, profile.join(".claude\\plugins\\cache"));
    push_unique(&mut cache, local.join("Microsoft\\EdgeUpdate\\Download"));
    push_unique(&mut cache, local.join("Google\\Update\\Download"));

    // Clientes Electron que usam o mesmo layout de cache.
    for base in [
        roaming.join("Cursor"),
        roaming.join("Windsurf"),
        roaming.join("Notion"),
        roaming.join("obsidian"),
        roaming.join("WhatsApp"),
        roaming.join("Bitwarden"),
        roaming.join("1Password"),
        roaming.join("Signal"),
        roaming.join("Postman"),
        roaming.join("Figma"),
        roaming.join("GitHub Desktop"),
        roaming.join("Insomnia"),
        roaming.join("Termius"),
        roaming.join("Ledger Live"),
        roaming.join("CurseForge"),
        roaming.join("G HUB"),
        roaming.join("Claude"),
        roaming.join("discordptb"),
        roaming.join("discordcanary"),
        local.join("Zed"),
        local.join("LM-Studio"),
        local.join("CapCut"),
    ] {
        for path in electron_cache_paths(base) {
            push_unique(&mut cache, path);
        }
    }

    // Apps com layout próprio.
    sub_paths(
        &mut cache,
        &roaming.join("Zoom\\data"),
        &["Cache", "GPUCache", "logs"],
    );
    push_unique(&mut cache, roaming.join("Zoom\\logs"));
    sub_paths(
        &mut cache,
        &roaming.join("Telegram Desktop\\tdata"),
        &["user_data", "emoji"],
    );
    for path in child_sub_dirs(&local.join("JetBrains"), "caches") {
        push_unique(&mut cache, path);
    }
    sub_paths(
        &mut cache,
        &roaming.join("obs-studio"),
        &["logs", "profiler_data"],
    );
    push_unique(&mut cache, local.join("Adobe\\AcroCef\\Cache"));
    push_unique(&mut cache, roaming.join("Adobe\\Common\\Media Cache Files"));
    push_unique(&mut cache, roaming.join("Adobe\\Common\\Media Cache"));
    for path in child_sub_dirs(&local.join("Microsoft\\VisualStudio"), "ComponentModelCache") {
        push_unique(&mut cache, path);
    }
    push_unique(&mut cache, local.join("Unity\\cache"));
    for path in child_sub_dirs(&local.join("Thunderbird\\Profiles"), "cache2") {
        push_unique(&mut cache, path);
    }
    push_unique(&mut cache, local.join("Google\\GoogleEarth\\Cache"));
    push_unique(&mut cache, local.join("inkscape\\cache"));
    push_unique(&mut cache, local.join("krita\\cache"));
    push_unique(&mut cache, roaming.join("FileZilla\\cache"));
    push_unique(&mut cache, local.join("fontconfig\\cache"));
    push_unique(&mut cache, roaming.join(".purple\\icons"));
    push_unique(&mut cache, local.join("Transmission\\cache"));
    push_unique(&mut cache, local.join("qBittorrent\\logs"));
    push_unique(&mut cache, roaming.join("HandBrake\\logs"));
    sub_paths(&mut cache, &roaming.join("Kodi"), &["cache", "userdata\\Thumbnails"]);
    push_unique(&mut cache, roaming.join("vlc\\art_cache"));
    for path in child_sub_dirs(&roaming.join("LibreOffice"), "cache") {
        push_unique(&mut cache, path);
    }
    for path in child_sub_dirs(&roaming.join("Blender Foundation\\Blender"), "cache") {
        push_unique(&mut cache, path);
    }
    push_unique(&mut cache, local.join("Microsoft\\vscode-cpptools\\ipch"));
    push_unique(&mut cache, local.join("CapCut\\User Data\\Log"));
    sub_paths(
        &mut cache,
        &roaming.join("Blackmagic Design\\DaVinci Resolve\\Support"),
        &["logs", "CrashDumps"],
    );
    // Ollama: só os logs. A pasta de modelos fica intacta.
    for prefix in ["server", "app", "upgrade"] {
        for file in files_with_prefix(&local.join("Ollama"), prefix) {
            if file
                .extension()
                .map(|ext| ext.eq_ignore_ascii_case("log"))
                .unwrap_or(false)
            {
                push_unique(&mut cache, file);
            }
        }
    }

    list.push(CleanTarget {
        id: "appcache",
        name: "Caches de aplicativos",
        detail: "Shaders de GPU, Store, Discord, Teams, Slack, VS Code, Cursor, Notion, Claude, WhatsApp, Steam, Battle.net, Epic, Adobe, Zoom, Telegram, JetBrains, Office, Java, Docker e minicaches do Explorer",
        category: CleanCategory::Cache,
        paths: cache,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });

    // ---- pacotes baixados pelo WinGet
    // `WinGet\Packages` guarda os pacotes portáteis instalados pelo winget.
    // Apagar remove o app portátil junto; o winget baixa de novo no próximo
    // `winget install`. Os instaladores (.msi/.exe) do mesmo diretório são lixo
    // puro e é o grosso do espaço.
    let mut winget = Vec::new();
    push_unique(&mut winget, local.join("Microsoft\\WinGet\\Packages"));
    if !winget.is_empty() {
        list.push(CleanTarget {
            id: "winget-packages",
            name: "Pacotes do WinGet",
            detail: "Instaladores e pacotes portáteis baixados pelo winget — os apps portáteis instalados por ele saem junto e voltam no próximo install",
            category: CleanCategory::Cache,
            paths: winget,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // ---- cache do Nuvio
    let mut nuvio = Vec::new();
    push_unique(&mut nuvio, local.join("Nuvio\\Cache"));
    if !nuvio.is_empty() {
        list.push(CleanTarget {
            id: "nuvio",
            name: "Cache do Nuvio",
            detail: "Cache do Nuvio — recriado na próxima abertura",
            category: CleanCategory::Cache,
            paths: nuvio,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // ---- instaladores que os atualizadores deixam para trás
    let mut obsidian = Vec::new();
    push_unique(&mut obsidian, local.join("obsidian-updater"));
    if !obsidian.is_empty() {
        list.push(CleanTarget {
            id: "obsidian-updater",
            name: "Atualizador do Obsidian",
            detail: "Instaladores baixados pelo updater do Obsidian — o próprio updater já não apaga depois de instalar",
            category: CleanCategory::Cache,
            paths: obsidian,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    let mut twitch = Vec::new();
    push_unique(&mut twitch, local.join("twitch-retold-updater"));
    if !twitch.is_empty() {
        list.push(CleanTarget {
            id: "twitch-retold-updater",
            name: "Atualizador do Twitch Retold",
            detail: "Instaladores baixados pelo updater do Twitch Retold",
            category: CleanCategory::Cache,
            paths: twitch,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // ---- caches de desenvolvimento
    let mut dev = Vec::new();
    push_unique(&mut dev, local.join("npm-cache"));
    push_unique(&mut dev, local.join("pip\\Cache"));
    push_unique(&mut dev, local.join("Yarn\\Cache"));
    push_unique(&mut dev, local.join("pnpm\\store"));
    push_unique(&mut dev, roaming.join("NuGet\\Cache"));
    push_unique(&mut dev, local.join("Temp\\chocolatey"));
    push_unique(&mut dev, profile.join(".cache"));
    push_unique(&mut dev, profile.join(".gradle\\caches"));
    push_unique(&mut dev, profile.join(".cargo\\registry\\cache"));
    push_unique(&mut dev, profile.join(".rustup\\downloads"));
    push_unique(&mut dev, local.join("go-build"));
    push_unique(&mut dev, profile.join("go\\pkg\\mod\\cache"));
    push_unique(&mut dev, profile.join(".gradle\\daemon"));
    push_unique(&mut dev, profile.join(".m2\\repository"));
    push_unique(&mut dev, profile.join("scoop\\cache"));
    push_unique(&mut dev, local.join("deno"));
    push_unique(&mut dev, local.join("Mozilla\\sccache\\cache"));
    push_unique(&mut dev, profile.join(".bun\\install\\cache"));
    push_unique(&mut dev, local.join("node-gyp\\Cache"));
    push_unique(&mut dev, local.join("electron-builder\\Cache"));
    push_unique(&mut dev, local.join("electron\\Cache"));
    push_unique(&mut dev, local.join("ffmpeg-static-nodejs\\Cache"));
    push_unique(&mut dev, local.join("NuGet\\plugins-cache"));
    push_unique(&mut dev, local.join("pnpm-cache"));
    push_unique(&mut dev, local.join("pnpm-store"));
    push_unique(&mut dev, profile.join(".pnpm-store"));
    push_unique(&mut dev, profile.join(".codex\\cache"));
    push_unique(&mut dev, profile.join(".codex\\tmp"));
    list.push(CleanTarget {
        id: "devcache",
        name: "Caches de desenvolvimento",
        detail: "npm, pip, Yarn, pnpm, NuGet, chocolatey, Gradle, Maven, Go, Cargo, rustup, scoop, Deno, Bun, sccache, electron-builder e Codex",
        category: CleanCategory::Dev,
        paths: dev,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });

    // ---- toolchains Rust instaladas e fora de uso
    let (toolchains, kept) = rust_toolchains(&profile);
    if !toolchains.is_empty() {
        list.push(CleanTarget {
            id: "rustups",
            name: "Toolchains Rust não usadas",
            detail: if kept.is_empty() {
                "Toolchains do rustup sem uso — reinstale com rustup toolchain install"
            } else {
                "Toolchains do rustup sem uso — a que compila este app, a padrão e as fixadas por projetos ficam fora"
            },
            category: CleanCategory::Dev,
            paths: toolchains,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // Fontes extraídas de crates (~/.cargo/registry/src) e o índice ficam fora
    // do catálogo: apagá-los quebra o build de qualquer projeto Rust local até o
    // próximo `cargo fetch`. O único alvo de Cargo aqui é o cache de .crate.

    // ---- pacotes globais do npm
    let mut npm = Vec::new();
    push_unique(&mut npm, roaming.join("npm\\node_modules"));
    if !npm.is_empty() {
        list.push(CleanTarget {
            id: "npm-global",
            name: "Pacotes globais do npm",
            detail: "node_modules globais — reinstale com npm i -g <pacote>",
            category: CleanCategory::Dev,
            paths: npm,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // ---- caches de toolchains e analisadores
    let mut tools = Vec::new();
    push_unique(&mut tools, local.join("zig"));
    push_unique(&mut tools, local.join("vcpkg\\archives"));
    push_unique(&mut tools, local.join("Jedi"));
    push_unique(&mut tools, local.join("ghidra\\packed-db-cache"));
    push_unique(&mut tools, local.join("node\\corepack"));
    push_unique(&mut tools, local.join("swc"));
    if !tools.is_empty() {
        list.push(CleanTarget {
            id: "toolcache",
            name: "Caches de toolchains e analisadores",
            detail: "Zig, vcpkg, Jedi, Ghidra, corepack e SWC — todos recompõem no próximo uso",
            category: CleanCategory::Dev,
            paths: tools,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // ---- caches de webview e de apps instalados
    let mut webviews = Vec::new();
    push_unique(
        &mut webviews,
        local.join("Windhawk\\UIMainData\\EBWebView\\Default\\Cache"),
    );
    push_unique(&mut webviews, roaming.join("reacut\\Cache"));
    push_unique(
        &mut webviews,
        win.join("SystemApps\\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\\Cortana.UI\\cache"),
    );
    // Webview de projeto na Área de Trabalho: cache2 e o cache por site do Cache API.
    let project_webview = profile.join("Desktop\\TRAMPO\\SCRIPTS\\ROBO\\WEBVIEW");
    push_unique(&mut webviews, project_webview.join("cache2"));
    for site in child_dirs(&project_webview.join("storage\\default")) {
        push_unique(&mut webviews, site.join("cache"));
    }
    if !webviews.is_empty() {
        list.push(CleanTarget {
            id: "webviewcache",
            name: "Caches de webview",
            detail: "Windhawk, reacut, Cortana e o webview do robô — cache do motor, não os dados do site",
            category: CleanCategory::Cache,
            paths: webviews,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    // ---- relatórios de falha e dumps
    let mut crashes = Vec::new();
    push_unique(&mut crashes, win.join("LiveKernelReports"));
    push_unique(&mut crashes, win.join("Panther"));
    push_unique(&mut crashes, win.join("PCHEALTH\\ERRORREP"));
    push_unique(&mut crashes, local.join("Microsoft\\Windows\\WER"));
    push_unique(&mut crashes, program_data.join("Microsoft\\Windows\\WER"));
    list.push(CleanTarget {
        id: "crashes",
        name: "Relatórios de falha e dumps",
        detail: "LiveKernelReports, WER de máquina e de usuário, logs de instalação do Windows",
        category: CleanCategory::Logs,
        paths: crashes,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });

    // ---- caches do próprio Windows que ficam fora do diretório Temp
    // O FontCache do LocalService fica de fora: apagar os .dat com o serviço
    // rodando quebra o DirectWrite e o próximo app gráfico não abre — foi
    // exatamente o que aconteceu aqui. O Windows recria esse cache sozinho.
    let mut syscache = Vec::new();
    push_unique(&mut syscache, win.join("tracing"));
    push_unique(
        &mut syscache,
        win.join("ServiceProfiles\\LocalService\\AppData\\LocalLow\\Microsoft\\CryptnetUrlCache"),
    );
    push_unique(
        &mut syscache,
        win.join("ServiceProfiles\\NetworkService\\AppData\\LocalLow\\Microsoft\\CryptnetUrlCache"),
    );
    push_unique(
        &mut syscache,
        win.join("System32\\config\\systemprofile\\AppData\\LocalLow\\Microsoft\\CryptnetUrlCache"),
    );
    push_unique(
        &mut syscache,
        win.join("ServiceProfiles\\LocalService\\AppData\\Local\\Microsoft\\Windows\\qWave"),
    );
    push_unique(
        &mut syscache,
        win.join("ServiceProfiles\\LocalService\\AppData\\Local\\PeerNetworking"),
    );
    push_unique(&mut syscache, win.join("Performance\\WinSAT\\DataStore"));
    push_unique(&mut syscache, win.join("AppCompat\\Programs"));
    push_unique(&mut syscache, win.join("System32\\energy-report.html"));
    push_unique(&mut syscache, program_data.join("Microsoft\\RAC\\PublishedData"));
    push_unique(
        &mut syscache,
        program_data.join("Microsoft\\Windows\\DeviceMetadataCache"),
    );
    push_unique(
        &mut syscache,
        program_data.join("Microsoft\\Search\\Data\\Applications\\Windows\\GatherLogs"),
    );
    push_unique(
        &mut syscache,
        program_data.join("Microsoft\\Windows\\Power Efficiency Diagnostics"),
    );
    push_unique(&mut syscache, program_data.join("Microsoft\\Windows\\RUXIM"));
    push_unique(&mut syscache, local.join("Microsoft\\CLR_v4.0\\UsageLogs"));
    push_unique(&mut syscache, local.join("Microsoft\\CLR_v4.0_32\\UsageLogs"));
    push_unique(
        &mut syscache,
        local.join("Microsoft\\Terminal Server Client\\Cache"),
    );
    push_unique(&mut syscache, local.join("ElevatedDiagnostics"));
    list.push(CleanTarget {
        id: "syscache",
        name: "Caches de serviço do Windows",
        detail: "DeviceMetadataCache, CryptnetUrlCache, qWave, PeerNetworking, RAC, GatherLogs, WinSAT, RUXIM, logs de uso do .NET e cache do RDP",
        category: CleanCategory::System,
        paths: syscache,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });

    // ---- launchers de jogos
    let mut games = Vec::new();
    let pf86 = std::env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Program Files (x86)"));
    let steam = pf86.join("Steam");
    sub_paths(&mut games, &steam, &["logs", "dumps", "appcache\\httpcache"]);
    sub_paths(
        &mut games,
        &local.join("Steam\\htmlcache\\Default"),
        &["Cache", "Code Cache", "GPUCache"],
    );
    push_unique(&mut games, local.join("Steam\\htmlcache\\GrShaderCache"));
    push_unique(&mut games, local.join("Steam\\htmlcache\\ShaderCache"));
    let epic = local.join("EpicGamesLauncher");
    sub_paths(
        &mut games,
        &epic,
        &[
            "Saved\\webcache",
            "Saved\\webcache_4430",
            "Saved\\Logs",
            "Intermediate",
        ],
    );
    push_unique(
        &mut games,
        program_data.join("Epic\\EpicGamesLauncher\\VaultCache"),
    );
    sub_paths(
        &mut games,
        &local.join("Electronic Arts\\EA Desktop"),
        &["Logs", "IGOCache"],
    );
    push_unique(&mut games, local.join("EADesktop\\cache"));
    push_unique(&mut games, local.join("Origin\\cache"));
    sub_paths(
        &mut games,
        &local.join("Ubisoft Game Launcher"),
        &["cache", "logs"],
    );
    push_unique(&mut games, local.join("GOG.com\\Galaxy\\webcache"));
    sub_paths(
        &mut games,
        &program_data.join("GOG.com\\Galaxy"),
        &["logs", "webcache"],
    );
    push_unique(&mut games, local.join("Blizzard Entertainment\\Battle.net\\Logs"));
    push_unique(&mut games, roaming.join("Battle.net\\Logs"));
    push_unique(&mut games, local.join("Riot Games\\Riot Client\\Logs"));
    sub_paths(
        &mut games,
        &local.join("Rockstar Games\\Launcher"),
        &["cache", "logs"],
    );
    push_unique(&mut games, roaming.join("itch\\Cache\\Cache_Data"));
    push_unique(&mut games, roaming.join("itch\\logs"));
    sub_paths(
        &mut games,
        &roaming.join(".minecraft"),
        &["logs", "crash-reports", "webcache2"],
    );
    push_unique(&mut games, local.join("Roblox\\logs"));
    sub_paths(
        &mut games,
        &local.join("Overwolf"),
        &["Log", "BrowserCache"],
    );
    sub_paths(
        &mut games,
        &local.join("VALORANT\\Saved"),
        &["Logs", "Crashes"],
    );
    sub_paths(
        &mut games,
        &local.join("FortniteGame\\Saved"),
        &["Logs", "Crashes"],
    );
    push_unique(&mut games, local.join("Amazon Games\\Data\\Logs"));
    push_unique(&mut games, local.join("Amazon Games\\App\\CEFCache"));
    list.push(CleanTarget {
        id: "games",
        name: "Logs e caches de launchers de jogos",
        detail: "Steam, Epic, EA, Ubisoft, GOG, Battle.net, Riot, Rockstar, itch, Minecraft, Roblox, Overwolf, Valorant, Fortnite e Amazon Games",
        category: CleanCategory::Cache,
        paths: games,
        traces: Vec::new(),
        empty_recycle_bin: false,
    });

    // ---- outros navegadores Chromium
    for (id, name, base) in [
        (
            "arc",
            "Arc",
            local.join("Arc\\User Data"),
        ),
        (
            "chromium",
            "Chromium",
            local.join("Chromium\\User Data"),
        ),
        (
            "thorium",
            "Thorium",
            local.join("Thorium\\User Data"),
        ),
        (
            "supermium",
            "Supermium",
            local.join("Supermium\\User Data"),
        ),
        (
            "helium",
            "Helium",
            local.join("imput\\Helium\\User Data"),
        ),
        (
            "cromite",
            "Cromite",
            local.join("Cromite\\User Data"),
        ),
        (
            "catsxp",
            "CatsXP",
            local.join("ArcSoft\\CatsXP\\User Data"),
        ),
    ] {
        let paths = chromium_cache_paths(base);
        if paths.is_empty() {
            continue;
        }
        list.push(CleanTarget {
            id,
            name,
            detail: "Cache, code cache e shaders de todos os perfis",
            category: CleanCategory::Browser,
            paths,
            traces: Vec::new(),
            empty_recycle_bin: false,
        });
    }

    list
}

/// Varre os alvos e devolve itens com tamanho real. Um item por alvo.
/// Compacta o store de componentes do Windows (WinSxS) com o caminho que a
/// Microsoft suporta.
///
/// O WinSxS não é uma pasta de cache: é um store de hardlinks administrado pelo
/// Windows, e apagar arquivos à mão quebra atualização e reparo. A limpeza
/// suportada é `Dism /StartComponentCleanup /ResetBase`, que descarta as versões
/// antigas dos componentes e deixa as atuais intactas.
///
/// O número devolvido é espaço livre ganho na unidade do Windows medido antes e
/// depois — o ganho real costuma aparecer ao longo da manutenção, não no
/// instante em que o DISM termina.
pub fn dism_reset_base(reporter: &Reporter, cancel: &AtomicBool) -> Result<u64, String> {
    if !sys::is_admin() {
        return Err("DISM exige uma sessão com administrador".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelado".into());
    }
    let win = sys::windows_dir();
    let before = sys::free_space(&win);
    reporter.set(0.10, "DISM abrindo o store de componentes");
    let output = sys::run(
        "Dism.exe",
        &[
            "/Online",
            "/Cleanup-Image",
            "/StartComponentCleanup",
            "/ResetBase",
        ],
    )
    .map_err(|err| format!("não foi possível iniciar o DISM: {err}"))?;

    let text = String::from_utf8_lossy(&output.stdout).to_string();
    let tail: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    for line in tail.iter().rev().take(6).rev() {
        reporter.log(line.clone());
    }
    if !output.status.success() {
        let last = tail.last().cloned().unwrap_or_else(|| {
            format!(
                "código {}",
                output.status.code().unwrap_or(-1)
            )
        });
        return Err(format!("DISM falhou: {last}"));
    }
    reporter.set(0.90, "DISM terminou · medindo o espaço livre");
    Ok(sys::free_space(&win).saturating_sub(before))
}

pub fn scan(reporter: &Reporter, cancel: &AtomicBool) -> Vec<CleanItem> {
    let targets = targets();
    let total = targets.len().max(1);
    let mut items = Vec::with_capacity(targets.len());

    for (index, target) in targets.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        reporter.step(index, total, format!("Analisando {}", target.name));
        let mut bytes = 0u64;
        let mut files = 0u64;
        let mut live_paths = Vec::new();
        for path in &target.paths {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let (b, f) = sys::dir_size(path, cancel);
            if b > 0 || f > 0 {
                bytes = bytes.saturating_add(b);
                files += f;
                live_paths.push(path.clone());
            }
        }
        let mut traces = Vec::new();
        for trace in &target.traces {
            let exists = if trace.name.is_empty() {
                !sys::enum_values(trace.hive, &trace.key).is_empty()
            } else {
                sys::read_value(trace.hive, &trace.key, &trace.name).is_some()
            };
            if exists {
                traces.push(trace.clone());
            }
        }
        let recycle_bytes = if target.empty_recycle_bin {
            recycle_bin_size(cancel)
        } else {
            (0u64, 0u64)
        };
        if recycle_bytes.0 > 0 {
            bytes = bytes.saturating_add(recycle_bytes.0);
            files += recycle_bytes.1;
        }
        items.push(CleanItem {
            target_id: target.id.to_string(),
            name: target.name.to_string(),
            detail: if target.id == "rustups" {
                rust_toolchain_note(&sys::user_profile())
            } else {
                target.detail.to_string()
            },
            category: target.category,
            bytes,
            files,
            paths: live_paths,
            traces,
            empty_recycle_bin: target.empty_recycle_bin,
        });
    }
    reporter.set(1.0, "Varredura concluída");
    items
}

fn recycle_bin_size(cancel: &AtomicBool) -> (u64, u64) {
    let mut total = (0u64, 0u64);
    for drive in b'C'..=b'Z' {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let path = PathBuf::from(format!("{}:\\$Recycle.Bin", drive as char));
        if path.exists() {
            let (b, f) = sys::dir_size(&path, cancel);
            total.0 = total.0.saturating_add(b);
            total.1 += f;
        }
    }
    total
}

/// Soma tamanho e arquivos de uma lista de caminhos.
fn measure_paths(paths: &[PathBuf], cancel: &AtomicBool) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    for path in paths {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let (b, f) = sys::dir_size(path, cancel);
        bytes = bytes.saturating_add(b);
        files += f;
    }
    (bytes, files)
}

/// Executa a limpeza dos itens escolhidos. Devolve o que foi realmente liberado.
pub fn clean(items: &[CleanItem], reporter: &Reporter, cancel: &AtomicBool) -> CleanReport {
    let mut report = CleanReport::default();
    let total = items.len().max(1);
    for (index, item) in items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        reporter.step(index, total, format!("Limpando {}", item.name));

        // .evtx pertence ao serviço de log: apagar o arquivo derruba o log.
        // O caminho suportado é limpar canal por canal com wevtutil.
        if item.target_id == "eventlog" {
            let (before, before_files) = measure_paths(&item.paths, cancel);
            let (cleared, failed) = sys::clear_event_logs();
            let (after, after_files) = measure_paths(&item.paths, cancel);
            report.bytes = report.bytes.saturating_add(before.saturating_sub(after));
            report.files += before_files.saturating_sub(after_files);
            report.traces += cleared;
            report.failed += failed;
            report.remaining_bytes = report.remaining_bytes.saturating_add(after);
            report.remaining_files += after_files;
            continue;
        }

        // O DataStore do Windows Update fica aberto pelo wuauserv. Para o serviço,
        // apaga e sobe de novo — o banco é recriado no próximo ciclo.
        let restart_update = item.target_id == "update" && sys::stop_service_wait("wuauserv", 15_000);

        for path in &item.paths {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if !sys::path_is_safe_to_purge(path) {
                report.errors.push(format!("alvo protegido: {}", path.display()));
                continue;
            }
            let outcome = if path.is_dir() {
                sys::purge_dir_contents(path, cancel)
            } else {
                sys::remove_path(path)
            };
            report.bytes = report.bytes.saturating_add(outcome.bytes);
            report.files += outcome.files;
            report.failed += outcome.failed;
            report.denied += outcome.denied;
            report.pending += outcome.pending;
            report.pending_bytes = report.pending_bytes.saturating_add(outcome.pending_bytes);
            if outcome.failed > 0 {
                let why = if outcome.denied > 0 { "sem permissão" } else { "em uso" };
                report.errors.push(format!(
                    "{}: {} arquivo(s) {}",
                    short_path(path),
                    outcome.failed,
                    why
                ));
            }
        }
        // Mede o que sobrou de fato: agendado para o boot, travado, ou reposto
        // pelo próprio app no mesmo instante. É o único número que o usuário confere.
        for path in &item.paths {
            if !path.exists() {
                continue;
            }
            let (rb, rf) = sys::dir_size(path, cancel);
            if rb > 0 || rf > 0 {
                report.remaining_bytes = report.remaining_bytes.saturating_add(rb);
                report.remaining_files += rf;
            }
        }
        for trace in &item.traces {
            if trace.name.is_empty() {
                for (name, _) in sys::enum_values(trace.hive, &trace.key) {
                    if sys::delete_value(trace.hive, &trace.key, &name) {
                        report.traces += 1;
                    }
                }
            } else if sys::delete_value(trace.hive, &trace.key, &trace.name) {
                report.traces += 1;
            }
        }
        if item.empty_recycle_bin && empty_recycle_bin() {
            report.traces += 1;
        }
        if restart_update {
            let _ = sys::service_control("wuauserv", "start");
        }
    }
    reporter.set(1.0, "Limpeza concluída");
    report
}

fn short_path(path: &std::path::Path) -> String {
    let text = path.to_string_lossy().to_string();
    let profile = sys::user_profile().to_string_lossy().to_string();
    text.replace(&profile, "~")
}

pub fn empty_recycle_bin() -> bool {
    #[cfg(windows)]
    unsafe {
        type EmptyFn = unsafe extern "system" fn(*mut std::ffi::c_void, *const u16, u32) -> i32;
        let shell = windows_sys::Win32::System::LibraryLoader::LoadLibraryW(sys::wide("shell32.dll").as_ptr());
        if shell.is_null() {
            return false;
        }
        let proc = windows_sys::Win32::System::LibraryLoader::GetProcAddress(
            shell,
            c"SHEmptyRecycleBinW".as_ptr() as *const u8,
        );
        if proc.is_none() {
            return false;
        }
        let func: EmptyFn = std::mem::transmute(proc);
        let flags: u32 = 0x1 | 0x2 | 0x4; // sem confirmação, sem UI, sem som
        func(std::ptr::null_mut(), std::ptr::null(), flags) >= 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Total agregado de uma lista de itens.
pub fn totals(items: &[CleanItem]) -> (u64, u64) {
    items.iter().fold((0u64, 0u64), |acc, item| {
        (acc.0.saturating_add(item.bytes), acc.1 + item.files)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canal_de_toolchain_no_toml_e_no_formato_antigo() {
        let toml = "[toolchain]\nchannel = \"1.98.0\"\ncomponents = [\"rustfmt\"]\n";
        assert_eq!(parse_channel(toml).as_deref(), Some("1.98.0"));
        let legacy = "nightly-2024-01-01\n";
        assert_eq!(parse_channel(legacy).as_deref(), Some("nightly-2024-01-01"));
        assert_eq!(parse_channel("# só comentário\n"), None);
    }

    #[test]
    fn toolchain_sem_host_casa_o_host_instalado() {
        assert!(toolchain_matches("1.98.0-x86_64-pc-windows-gnu", "1.98.0"));
        assert!(toolchain_matches("stable-x86_64-pc-windows-msvc", "stable"));
        // Com host no nome, só casa a variante exata: apagar o msvc não derruba o gnu.
        assert!(!toolchain_matches(
            "1.98.0-x86_64-pc-windows-msvc",
            "1.98.0-x86_64-pc-windows-gnu"
        ));
        assert!(!toolchain_matches("1.99.1-x86_64-pc-windows-gnu", "1.98.0"));
    }

    #[test]
    fn catalogo_sem_id_repetido_e_sem_alvo_que_quebra_build() {
        let targets = targets();
        let mut seen = std::collections::HashSet::new();
        for target in &targets {
            assert!(seen.insert(target.id), "id repetido: {}", target.id);
            for path in &target.paths {
                let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
                assert!(
                    !text.contains("\\registry\\src"),
                    "alvo aponta para fonte de crate: {}",
                    path.display()
                );
                assert!(
                    !text.contains("\\registry\\index"),
                    "alvo aponta para o índice de crate: {}",
                    path.display()
                );
                assert!(
                    !text.ends_with("\\fontcache"),
                    "alvo aponta para o FontCache do DirectWrite: {}",
                    path.display()
                );
                assert!(
                    !is_quick_access_jumplist(path),
                    "alvo aponta para o jump list do Acesso Rápido: {}",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn recent_nunca_inclui_o_jump_list_do_acesso_rapido() {
        let root = std::env::temp_dir().join("voidcleaner_recent_test");
        let recent = root.join("Recent");
        let automatic = recent.join("AutomaticDestinations");
        let custom = recent.join("CustomDestinations");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&automatic).unwrap();
        std::fs::create_dir_all(&custom).unwrap();

        let quick_access = automatic.join(QUICK_ACCESS_JUMPLIST);
        let app_jumplist = automatic.join("1b4dd67f29cb1962.automaticDestinations-ms");
        let custom_list = custom.join("1b4dd67f29cb1962.customDestinations-ms");
        let lnk = recent.join("arquivo.lnk");
        for file in [&quick_access, &app_jumplist, &custom_list, &lnk] {
            std::fs::write(file, b"x").unwrap();
        }

        let listed = recent_paths(&recent);
        assert!(listed.contains(&lnk), "o .lnk da raiz deve sair");
        assert!(listed.contains(&app_jumplist), "jump list de app deve sair");
        assert!(listed.contains(&custom_list), "custom destination deve sair");
        assert!(
            !listed.iter().any(|path| is_quick_access_jumplist(path)),
            "o jump list do Acesso Rápido não pode entrar na lista"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}


