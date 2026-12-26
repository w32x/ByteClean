// idioma: Rust 2021, arquivo: gamebar.rs, runtime: Windows 11, alvo: voidcore
//! Neutraliza o protocolo `ms-gamebar` quando ele fica órfão.
//!
//! Depois que o Xbox Game Bar é removido, `HKCU\Software\Classes\ms-gamebar`
//! sobrevive com `URL Protocol` mas sem `shell\open\command`. Cada jogo que
//! chama o overlay recebe o dialog "Obter um aplicativo para abrir este link".
//! A neutralização registra um comando que engole a chamada e termina na hora.
//! O comando anterior é gravado em
//! `%LOCALAPPDATA%\VOIDCLEANNER\backups\gamebar\protocol.json` antes da escrita.

use crate::job::Reporter;
use crate::sys::{self, Hive};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

const PROTOCOL_KEY: &str = "Software\\Classes\\ms-gamebar";
const COMMAND_KEY: &str = "Software\\Classes\\ms-gamebar\\shell\\open\\command";
const NOOP_NAME: &str = "gamebar-noop.vbs";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameBarState {
    /// A chave do protocolo não existe — nada a suprimir.
    Absent,
    /// Existe `URL Protocol`, mas não existe handler: o prompt aparece.
    Orphaned,
    /// Handler próprio registrado: a chamada é engolida sem janela.
    Neutralized,
    /// Existe handler de outro aplicativo — o prompt não aparece.
    Bound,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Backup {
    previous_command: Option<String>,
}

fn backup_path() -> PathBuf {
    sys::data_dir().join("backups").join("gamebar").join("protocol.json")
}

fn noop_path() -> PathBuf {
    sys::data_dir().join(NOOP_NAME)
}

fn read_command() -> Option<String> {
    sys::read_string(Hive::CurrentUser, COMMAND_KEY, "")
}

fn classify(registered: bool, command: Option<&str>) -> GameBarState {
    if !registered {
        return GameBarState::Absent;
    }
    match command {
        Some(text) if text.contains(NOOP_NAME) => GameBarState::Neutralized,
        Some(_) => GameBarState::Bound,
        None => GameBarState::Orphaned,
    }
}

/// Leitura barata o bastante para cada quadro da interface.
pub fn state() -> GameBarState {
    classify(
        sys::key_exists(Hive::CurrentUser, PROTOCOL_KEY),
        read_command().as_deref(),
    )
}

pub fn has_backup() -> bool {
    backup_path().exists()
}

/// Escreve o handler silencioso. Idempotente: o backup só é gravado na primeira
/// aplicação, para não perder o valor original numa segunda chamada.
pub fn neutralize(reporter: &Reporter) -> Result<(), String> {
    reporter.set(0.1, "Lendo estado do protocolo");
    let previous = read_command();
    if !has_backup() {
        let path = backup_path();
        let parent = path.parent().ok_or("caminho de backup inválido")?;
        fs::create_dir_all(parent).map_err(|e| format!("backup: {e}"))?;
        let json = serde_json::to_string_pretty(&Backup {
            previous_command: previous.clone(),
        })
        .map_err(|e| format!("backup: {e}"))?;
        fs::write(&path, json).map_err(|e| format!("backup: {e}"))?;
        reporter.log(format!("backup em {}", path.display()));
    }

    reporter.set(0.35, "Gravando stub silencioso");
    let stub = noop_path();
    fs::write(&stub, "WScript.Quit\r\n").map_err(|e| format!("stub: {e}"))?;

    reporter.set(0.6, "Registrando handler");
    if !sys::create_key(Hive::CurrentUser, PROTOCOL_KEY)
        || !sys::create_key(Hive::CurrentUser, COMMAND_KEY)
    {
        return Err("falha ao criar as chaves do protocolo".to_string());
    }
    sys::write_string(Hive::CurrentUser, PROTOCOL_KEY, "URL Protocol", "");
    let command = format!("wscript.exe \"{}\" \"%1\"", stub.display());
    if !sys::write_string(Hive::CurrentUser, COMMAND_KEY, "", &command) {
        return Err("falha ao escrever o comando do protocolo".to_string());
    }

    reporter.set(1.0, "Prompt do Game Bar suprimido");
    Ok(())
}

/// Devolve o comando anterior. Se não havia backup, apaga só o valor criado —
/// a chave `URL Protocol` permanece como estava antes da neutralização.
pub fn revert(reporter: &Reporter) -> Result<(), String> {
    reporter.set(0.2, "Lendo backup do protocolo");
    let previous = fs::read_to_string(backup_path())
        .ok()
        .and_then(|text| serde_json::from_str::<Backup>(&text).ok())
        .and_then(|backup| backup.previous_command);

    reporter.set(0.5, "Restaurando comando original");
    let ok = match previous {
        Some(command) => sys::write_string(Hive::CurrentUser, COMMAND_KEY, "", &command),
        None => sys::delete_value(Hive::CurrentUser, COMMAND_KEY, ""),
    };
    if !ok {
        return Err("falha ao restaurar o comando do protocolo".to_string());
    }

    let _ = fs::remove_file(noop_path());
    let _ = fs::remove_file(backup_path());
    reporter.set(1.0, "Protocolo restaurado");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{classify, Backup, GameBarState, NOOP_NAME};

    #[test]
    fn classifica_os_quatro_estados_do_protocolo() {
        let noop = format!("wscript.exe \"C:\\AppData\\{NOOP_NAME}\" \"%1\"");
        assert_eq!(classify(false, None), GameBarState::Absent);
        assert_eq!(classify(false, Some(&noop)), GameBarState::Absent);
        assert_eq!(classify(true, None), GameBarState::Orphaned);
        assert_eq!(classify(true, Some(&noop)), GameBarState::Neutralized);
        assert_eq!(classify(true, Some("C:\\App\\GameBar.exe")), GameBarState::Bound);
    }

    #[test]
    fn backup_guarda_e_devolve_o_comando_original() {
        let original = Backup {
            previous_command: Some("C:\\App\\GameBar.exe \"%1\"".to_string()),
        };
        let json = serde_json::to_string(&original).unwrap();
        let lido: Backup = serde_json::from_str(&json).unwrap();
        assert_eq!(lido.previous_command, original.previous_command);

        let vazio = Backup::default();
        let json = serde_json::to_string(&vazio).unwrap();
        let lido: Backup = serde_json::from_str(&json).unwrap();
        assert!(lido.previous_command.is_none());
    }
}
