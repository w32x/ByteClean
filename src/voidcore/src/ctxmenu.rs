// idioma: Rust 2021, arquivo: ctxmenu.rs, runtime: Windows 11, alvo: voidcore
//! Limpador do menu de contexto do Explorador.
//!
//! Lê as extensões de shell registradas em seis escopos (arquivos, pastas, plano de
//! fundo, unidades…) nas duas colmeias, lista o que cada uma faz e permite desativar
//! sem apagar — o mesmo mecanismo que o próprio Windows usa:
//!   - verbo de shell  → valor `LegacyDisable` na chave do verbo;
//!   - handler shellex → subchave renomeada com `-` na frente.
//! Toda alteração exporta as chaves para `.reg` antes de tocar no registro.

use crate::sys::{self, Hive};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CtxKind {
    Verb,
    Handler,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CtxScope {
    AllFiles,
    Directory,
    Background,
    Folder,
    Drive,
    AllObjects,
}

impl CtxScope {
    pub fn label(self) -> &'static str {
        match self {
            CtxScope::AllFiles => "Todos os arquivos",
            CtxScope::Directory => "Pastas",
            CtxScope::Background => "Plano de fundo da pasta",
            CtxScope::Folder => "Atalhos de pasta",
            CtxScope::Drive => "Unidades",
            CtxScope::AllObjects => "Todos os objetos",
        }
    }

    fn segment(self) -> &'static str {
        match self {
            CtxScope::AllFiles => "*",
            CtxScope::Directory => "Directory",
            CtxScope::Background => "Directory\\Background",
            CtxScope::Folder => "Folder",
            CtxScope::Drive => "Drive",
            CtxScope::AllObjects => "AllFilesystemObjects",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CtxAction {
    Disable,
    Enable,
    Delete,
}

#[derive(Clone, Debug)]
pub struct CtxEntry {
    pub id: String,
    pub kind: CtxKind,
    pub hive: Hive,
    /// Caminho completo da chave na forma ativa.
    pub key: String,
    pub name: String,
    pub label: String,
    pub scope: CtxScope,
    pub clsid: Option<String>,
    pub dll: Option<String>,
    pub command: Option<String>,
    pub disabled: bool,
    pub protected: bool,
}

impl CtxEntry {
    pub fn kind_label(&self) -> &'static str {
        match self.kind {
            CtxKind::Verb => "verbo",
            CtxKind::Handler => "handler",
        }
    }

    /// Caminho da chave desativada (handlers usam o prefixo `-`).
    fn disabled_key(&self) -> String {
        match self.kind {
            CtxKind::Verb => self.key.clone(),
            CtxKind::Handler => {
                let parent = parent_key(&self.key);
                format!("{parent}\\-{}", self.name)
            }
        }
    }
}

fn parent_key(key: &str) -> String {
    match key.rfind('\\') {
        Some(pos) => key[..pos].to_string(),
        None => key.to_string(),
    }
}

fn make_id(key: &str, name: &str, suffix: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(key.as_bytes());
    hasher.update(b"|");
    hasher.update(name.as_bytes());
    hasher.update(b"|");
    hasher.update(suffix.as_bytes());
    let digest = hasher.finalize();
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

const PROTECTED_VERBS: &[&str] = &[
    "open",
    "edit",
    "print",
    "printto",
    "runas",
    "opennewwindow",
    "opennewprocess",
    "opennewtab",
    "find",
    "explore",
    "cmd",
    "properties",
    "cut",
    "copy",
    "paste",
    "link",
    "rename",
    "delete",
    "sendto",
    "pintohome",
    "pintotaskbar",
    "unpinfromtaskbar",
    "pintostartscreen",
    "unpinfromstartscreen",
];

const PROTECTED_CLSIDS: &[&str] = &[
    "{09a47860-11b0-4da5-afa5-26d86198a780}",
    "{cb3d0f55-bc2c-4c1a-85ed-23ed75b5106b}",
    "{bb64f8a7-bee7-4e1a-ab8d-7d8273f7fdb6}",
    "{09799afb-ad67-11d1-abcd-00c04fc30936}",
    "{7ba4c740-9e81-11cf-99d3-00aa004ae837}",
    "{a470f8cf-a1e8-4f65-8335-227475aa5c46}",
    "{f81e9010-6ea4-11ce-a7ff-00aa003ca9f6}",
    "{888dca60-fc0a-11cf-8f0f-00c04fd7d062}",
    "{f39a0dc0-9cc8-11d0-a599-00c04fd64433}",
    "{e82a2d71-5b2f-43a0-97b8-81be15854de8}",
    "{40dd6e20-7c17-11ce-a804-00aa003ca9f6}",
    "{eccdf543-45cc-11ce-b9bf-0080c87cdba6}",
    "{00021500-0000-0000-c000-000000000046}",
    "{b41db860-8ee4-11d2-9906-e49fadc173ca}",
];

fn canonical_clsid(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut value = trimmed.to_lowercase();
    if !value.starts_with('{') {
        value.insert(0, '{');
    }
    if !value.ends_with('}') {
        value.push('}');
    }
    value
}

fn is_protected_clsid(clsid: &str) -> bool {
    let target = canonical_clsid(clsid);
    PROTECTED_CLSIDS.iter().any(|known| *known == target)
}

fn is_protected_verb(name: &str) -> bool {
    let low = name.trim().to_lowercase();
    PROTECTED_VERBS.iter().any(|known| *known == low)
}

/// Extrai o primeiro `{GUID}` de um texto.
fn extract_clsid(raw: &str) -> Option<String> {
    let start = raw.find('{')?;
    let rest = &raw[start..];
    let end = rest.find('}')?;
    if end < 30 {
        return None;
    }
    Some(rest[..=end].to_string())
}

/// Nome amigável do CLSID e a DLL registrada em `InprocServer32`.
fn resolve_clsid(clsid: &str) -> (Option<String>, Option<String>) {
    let key = format!("SOFTWARE\\Classes\\CLSID\\{clsid}");
    let friendly = sys::read_string(Hive::LocalMachine, &key, "")
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty() && !text.starts_with('@'));
    let dll = sys::read_string(Hive::LocalMachine, &format!("{key}\\InprocServer32"), "")
        .map(|text| text.trim().trim_matches('"').to_string())
        .filter(|text| !text.is_empty());
    (friendly, dll)
}

fn scopes() -> Vec<(Hive, &'static str)> {
    vec![
        (Hive::LocalMachine, "SOFTWARE\\Classes"),
        (Hive::CurrentUser, "Software\\Classes"),
    ]
}

/// Varre todos os escopos e devolve verbos e handlers com seus rótulos.
pub fn scan() -> Vec<CtxEntry> {
    let mut entries = Vec::new();

    for (hive, base) in scopes() {
        for scope in [
            CtxScope::AllFiles,
            CtxScope::Directory,
            CtxScope::Background,
            CtxScope::Folder,
            CtxScope::Drive,
            CtxScope::AllObjects,
        ] {
            let root = format!("{base}\\{}", scope.segment());

            // ---- verbos
            let shell = format!("{root}\\shell");
            for name in sys::enum_keys(hive, &shell) {
                let key = format!("{shell}\\{name}");
                let mui = sys::read_string(hive, &key, "MUIVerb").unwrap_or_default();
                let default = sys::read_string(hive, &key, "").unwrap_or_default();
                let label = if !mui.is_empty() && !mui.starts_with('@') {
                    mui
                } else if !default.is_empty() {
                    default
                } else {
                    name.clone()
                };
                let command = sys::read_string(hive, &format!("{key}\\command"), "");
                entries.push(CtxEntry {
                    id: make_id(&key, &name, "verb"),
                    kind: CtxKind::Verb,
                    hive,
                    key,
                    label,
                    protected: is_protected_verb(&name),
                    disabled: false,
                    name,
                    scope,
                    clsid: None,
                    dll: None,
                    command,
                });
            }

            // ---- handlers shellex
            let shellex = format!("{root}\\shellex\\ContextMenuHandlers");
            for on_disk in sys::enum_keys(hive, &shellex) {
                let disabled = on_disk.starts_with('-');
                let logical = if disabled {
                    on_disk[1..].to_string()
                } else {
                    on_disk.clone()
                };
                if logical.is_empty() {
                    continue;
                }
                let key = format!("{shellex}\\{logical}");
                let subkey_clsid = extract_clsid(&on_disk);
                let default_clsid = extract_clsid(&sys::read_string(hive, &key, "").unwrap_or_default());
                let clsid = subkey_clsid.or(default_clsid);
                let (friendly, dll) = match &clsid {
                    Some(id) => resolve_clsid(id),
                    None => (None, None),
                };
                entries.push(CtxEntry {
                    id: make_id(&key, &on_disk, "handler"),
                    kind: CtxKind::Handler,
                    hive,
                    key,
                    label: friendly.unwrap_or_else(|| logical.clone()),
                    protected: clsid.as_deref().map(is_protected_clsid).unwrap_or(false),
                    disabled,
                    name: logical,
                    scope,
                    clsid,
                    dll,
                    command: None,
                });
            }
        }
    }

    entries.sort_by(|a, b| {
        a.scope
            .label()
            .cmp(b.scope.label())
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    entries
}

fn backup_dir() -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dir = sys::data_dir().join("backups").join("ctxmenu").join(stamp.to_string());
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn export_key(hive: Hive, key: &str, dir: &Path, file: &str) -> bool {
    let target = dir.join(format!("{file}.reg"));
    let full = format!("{}\\{key}", hive.prefix());
    sys::run(
        "reg.exe",
        &["export", &full, &target.to_string_lossy(), "/y"],
    )
    .map(|out| out.status.success())
    .unwrap_or(false)
}

/// Exporta as chaves que a ação vai tocar. Devolve o diretório do backup.
fn backup(entries: &[CtxEntry]) -> Option<PathBuf> {
    let dir = backup_dir();
    let mut lines = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let file = format!("{index:02}_{}", entry.name.replace(['\\', '/', ' '], "_"));
        let key = if entry.disabled {
            entry.disabled_key()
        } else {
            entry.key.clone()
        };
        let ok = export_key(entry.hive, &key, &dir, &file);
        lines.push(format!(
            "{{\"key\":\"{}\",\"name\":\"{}\",\"exported\":{}}}",
            key.replace('\\', "\\\\"),
            entry.name.replace('"', "'"),
            ok
        ));
    }
    let manifest = format!("[\n  {}\n]\n", lines.join(",\n  "));
    let _ = std::fs::write(dir.join("manifest.json"), manifest);
    Some(dir)
}

/// Executa uma ação numa entrada. O backup é feito antes de qualquer escrita.
pub fn apply(entry: &CtxEntry, action: CtxAction) -> Result<(), String> {
    if entry.protected && action != CtxAction::Enable {
        return Err("entrada protegida: o Windows precisa dela".into());
    }
    backup(std::slice::from_ref(entry));

    match (entry.kind, action) {
        (CtxKind::Verb, CtxAction::Disable) => {
            if sys::write_value(
                entry.hive,
                &entry.key,
                "LegacyDisable",
                &sys::string_value(""),
            ) {
                Ok(())
            } else {
                Err("não foi possível escrever LegacyDisable".into())
            }
        }
        (CtxKind::Verb, CtxAction::Enable) => {
            if sys::key_exists(entry.hive, &entry.key) {
                let _ = sys::delete_value(entry.hive, &entry.key, "LegacyDisable");
                Ok(())
            } else {
                Err("chave do verbo não existe mais".into())
            }
        }
        (CtxKind::Verb, CtxAction::Delete) => {
            if sys::delete_tree(entry.hive, &entry.key) {
                Ok(())
            } else {
                Err("não foi possível apagar a chave".into())
            }
        }
        (CtxKind::Handler, CtxAction::Disable) => {
            if entry.disabled {
                return Ok(());
            }
            let target = entry.disabled_key();
            copy_tree(entry.hive, &entry.key, &target)?;
            delete_key(entry.hive, &entry.key)
        }
        (CtxKind::Handler, CtxAction::Enable) => {
            if !entry.disabled {
                return Ok(());
            }
            let from = entry.disabled_key();
            copy_tree(entry.hive, &from, &entry.key)?;
            delete_key(entry.hive, &from)
        }
        (CtxKind::Handler, CtxAction::Delete) => {
            let key = if entry.disabled {
                entry.disabled_key()
            } else {
                entry.key.clone()
            };
            delete_key(entry.hive, &key)
        }
    }
}

fn copy_tree(hive: Hive, from: &str, to: &str) -> Result<(), String> {
    let source = format!("{}\\{from}", hive.prefix());
    let target = format!("{}\\{to}", hive.prefix());
    let ok = sys::run("reg.exe", &["copy", &source, &target, "/s", "/f"])
        .map(|out| out.status.success())
        .unwrap_or(false);
    if ok {
        Ok(())
    } else {
        Err("não foi possível copiar a subchave".into())
    }
}

fn delete_key(hive: Hive, key: &str) -> Result<(), String> {
    if sys::delete_tree(hive, key) {
        return Ok(());
    }
    let full = format!("{}\\{key}", hive.prefix());
    let ok = sys::run("reg.exe", &["delete", &full, "/f"])
        .map(|out| out.status.success())
        .unwrap_or(false);
    if ok {
        Ok(())
    } else {
        Err("não foi possível apagar a chave".into())
    }
}

// ------------------------------------------------------------ menu clássico
//
// O Windows 11 troca o menu de contexto por um painel novo (WinUI) e deixa o
// menu antigo — o do Windows 10, com todas as entradas de uma vez — atrás de um
// CLSID vazio: quando `InprocServer32` existe em HKCU\Software\Classes\CLSID,
// o shell volta ao menu clássico. Criar a chave troca; apagar volta ao novo.

/// CLSID do pacote de menu moderno do Windows 11.
const MODERN_MENU_CLSID: &str = "{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}";

fn modern_menu_key() -> String {
    format!("Software\\Classes\\CLSID\\{MODERN_MENU_CLSID}")
}

fn classic_menu_key() -> String {
    format!("Software\\Classes\\CLSID\\{MODERN_MENU_CLSID}\\InprocServer32")
}

/// `true` quando o Explorer está no menu clássico (chave de override presente).
pub fn classic_menu_active() -> bool {
    sys::key_exists(Hive::CurrentUser, &classic_menu_key())
}

/// Troca entre menu clássico (`true`) e o menu novo do Windows 11 (`false`).
/// Só mexe no registro; o Explorer precisa ser reiniciado para o shell reler.
pub fn set_classic_menu(classic: bool) -> Result<(), String> {
    if classic {
        if !sys::key_exists(Hive::CurrentUser, &classic_menu_key())
            && !sys::create_key(Hive::CurrentUser, &classic_menu_key())
        {
            return Err("não foi possível criar a chave do menu clássico".into());
        }
        if sys::write_value(
            Hive::CurrentUser,
            &classic_menu_key(),
            "",
            &sys::string_value(""),
        ) {
            Ok(())
        } else {
            Err("não foi possível gravar o valor vazio do InprocServer32".into())
        }
    } else if sys::key_exists(Hive::CurrentUser, &modern_menu_key()) {
        if sys::delete_tree(Hive::CurrentUser, &modern_menu_key()) {
            Ok(())
        } else {
            Err("não foi possível apagar a chave do menu clássico".into())
        }
    } else {
        Ok(())
    }
}

// ------------------------------------------------- finalizar tarefa na barra
//
// O Windows 11 esconde "Finalizar tarefa" do menu do ícone na barra de tarefas
// atrás do mesmo toggle de "Para desenvolvedores" do app Configurações. O shell
// lê um DWORD em TaskbarDeveloperSettings; não existe verbo de shell para isso,
// é política do próprio taskbar. Ligado, o botão direito em qualquer ícone
// ganha a entrada que mata o processo sem abrir o Gerenciador de Tarefas.

const TASKBAR_DEV_KEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\\TaskbarDeveloperSettings";

const TASKBAR_END_TASK_VALUE: &str = "TaskbarEndTask";

/// `true` quando "Finalizar tarefa" está no menu da barra de tarefas.
pub fn taskbar_end_task_active() -> bool {
    sys::read_dword(
        Hive::CurrentUser,
        TASKBAR_DEV_KEY,
        TASKBAR_END_TASK_VALUE,
    ) == Some(1)
}

/// Liga (`true`) ou desliga (`false`) a entrada "Finalizar tarefa" no botão
/// direito dos ícones da barra. Só registro; o Explorer relê ao reiniciar.
pub fn set_taskbar_end_task(enabled: bool) -> Result<(), String> {
    if !sys::key_exists(Hive::CurrentUser, TASKBAR_DEV_KEY)
        && !sys::create_key(Hive::CurrentUser, TASKBAR_DEV_KEY)
    {
        return Err("não foi possível criar a chave TaskbarDeveloperSettings".into());
    }
    if sys::write_dword(
        Hive::CurrentUser,
        TASKBAR_DEV_KEY,
        TASKBAR_END_TASK_VALUE,
        if enabled { 1 } else { 0 },
    ) {
        Ok(())
    } else {
        Err("não foi possível gravar TaskbarEndTask".into())
    }
}

/// Fecha e reabre o Explorer: o shell só relê o registro no boot do processo.
pub fn restart_explorer() -> bool {
    let _ = sys::run("taskkill.exe", &["/F", "/IM", "explorer.exe"]);
    std::thread::sleep(std::time::Duration::from_millis(900));
    // Se o Windows não ressuscitar o shell sozinho, sobe de novo.
    let _ = sys::run("cmd.exe", &["/C", "start", "", "explorer.exe"]);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clsid_extraido_do_nome_ou_do_valor() {
        assert_eq!(
            extract_clsid("{CB3D0F55-BC2C-4C1A-85ED-23ED75B5106B}").as_deref(),
            Some("{CB3D0F55-BC2C-4C1A-85ED-23ED75B5106B}")
        );
        assert_eq!(extract_clsid("C:\\x\\y.dll"), None);
        assert!(is_protected_clsid("{cb3d0f55-bc2c-4c1a-85ed-23ed75b5106b}"));
        assert!(!is_protected_clsid("{11111111-2222-3333-4444-555555555555}"));
    }

    #[test]
    fn verbo_core_fica_protegido() {
        assert!(is_protected_verb("Open"));
        assert!(is_protected_verb(" printto "));
        assert!(!is_protected_verb("7-Zip"));
    }

    #[test]
    fn chave_desativada_de_handler_leva_prefixo() {
        let entry = CtxEntry {
            id: "x".into(),
            kind: CtxKind::Handler,
            hive: Hive::LocalMachine,
            key: "SOFTWARE\\Classes\\*\\shellex\\ContextMenuHandlers\\Teste".into(),
            name: "Teste".into(),
            label: "Teste".into(),
            scope: CtxScope::AllFiles,
            clsid: None,
            dll: None,
            command: None,
            disabled: false,
            protected: false,
        };
        assert!(entry
            .disabled_key()
            .ends_with("ContextMenuHandlers\\-Teste"));
    }
}
