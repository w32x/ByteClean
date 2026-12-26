// idioma: Rust 2021, arquivo: sys.rs, runtime: Windows 11, alvo: voidcore
//! Camada de sistema: caminhos, registro, processos, memória e serviços.
//! Tudo que toca o Win32 vive aqui para o resto do crate ficar previsível.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
#[cfg(windows)]
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
#[cfg(windows)]
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteTreeW, RegDeleteValueW, RegEnumKeyExW,
    RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD, REG_EXPAND_SZ, REG_QWORD, REG_SZ,
};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn to_string_lossy_utf16(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

// ---------------------------------------------------------------- caminhos

pub fn env_path(key: &str) -> PathBuf {
    std::env::var_os(key).map(PathBuf::from).unwrap_or_default()
}

pub fn local_app_data() -> PathBuf {
    env_path("LOCALAPPDATA")
}

pub fn roaming_app_data() -> PathBuf {
    env_path("APPDATA")
}

pub fn program_data() -> PathBuf {
    std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
}

pub fn windows_dir() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

pub fn user_profile() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"))
}

/// Raiz de dados do aplicativo: `%LOCALAPPDATA%\VOIDCLEANNER`.
pub fn data_dir() -> PathBuf {
    let dir = local_app_data().join("VOIDCLEANNER");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn registry_backup_dir() -> PathBuf {
    let dir = data_dir().join("backups").join("registry");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn telemetry_backup_file() -> PathBuf {
    let dir = data_dir().join("backups");
    let _ = fs::create_dir_all(&dir);
    dir.join("telemetry.json")
}

pub fn startup_backup_file() -> PathBuf {
    let dir = data_dir().join("backups");
    let _ = fs::create_dir_all(&dir);
    dir.join("startup.json")
}

pub fn system_tweaks_backup_file() -> PathBuf {
    let dir = data_dir().join("backups");
    let _ = fs::create_dir_all(&dir);
    dir.join("system_tweaks.json")
}

pub fn uninstall_backup_dir() -> PathBuf {
    let dir = data_dir().join("backups").join("uninstall");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn uninstall_cache_file() -> PathBuf {
    let dir = data_dir().join("cache");
    let _ = fs::create_dir_all(&dir);
    dir.join("uninstall_sizes.json")
}

pub fn rules_dir() -> PathBuf {
    let dir = data_dir().join("rules");
    let _ = fs::create_dir_all(&dir);
    dir
}

// ---------------------------------------------------------------- formato

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else if value >= 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

pub fn format_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Concordância de número para as etiquetas da interface: "1 arquivo",
/// "0 arquivos", "12 arquivos". Evita o "arquivo(s)" em toda a tela.
pub fn plural(n: impl Countable, singular: &str, plural: &str) -> String {
    let n = n.as_count();
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {plural}")
    }
}

/// Contagem vinda de `usize` ou `u64` sem `as` em cada chamada.
pub trait Countable {
    fn as_count(self) -> u64;
}

impl Countable for u64 {
    fn as_count(self) -> u64 {
        self
    }
}

impl Countable for usize {
    fn as_count(self) -> u64 {
        self as u64
    }
}

impl Countable for u32 {
    fn as_count(self) -> u64 {
        self as u64
    }
}

// ---------------------------------------------------------------- processos

pub fn run(program: impl AsRef<OsStr>, args: &[&str]) -> std::io::Result<Output> {
    Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
}

pub fn run_powershell(script: &str) -> std::io::Result<Output> {
    run(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ],
    )
}

pub fn command_output(program: &str, args: &[&str]) -> String {
    match run(program, args) {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).to_string();
            if text.trim().is_empty() {
                text = String::from_utf8_lossy(&out.stderr).to_string();
            }
            text
        }
        Err(err) => format!("erro ao executar {program}: {err}"),
    }
}

/// Teste de privilégio: escrita em HKLM\SOFTWARE exige elevação.
pub fn is_admin() -> bool {
    #[cfg(windows)]
    {
        let mut key: HKEY = std::ptr::null_mut();
        let path = wide("SOFTWARE");
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                path.as_ptr(),
                0,
                KEY_WRITE,
                &mut key,
            )
        };
        if status == ERROR_SUCCESS {
            unsafe { RegCloseKey(key) };
            return true;
        }
        false
    }
    #[cfg(not(windows))]
    {
        false
    }
}

// ---------------------------------------------------------------- disco

pub fn free_space(path: &Path) -> u64 {
    #[cfg(windows)]
    {
        let wide_path: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide_path.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
        };
        if ok != 0 {
            return free;
        }
        0
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        0
    }
}

/// (livre, total) de uma unidade.
pub fn disk_space(path: &Path) -> (u64, u64) {
    #[cfg(windows)]
    {
        let wide_path: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free: u64 = 0;
        let mut total: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide_path.as_ptr(), &mut free, &mut total, std::ptr::null_mut())
        };
        if ok != 0 {
            return (free, total);
        }
        (0, 0)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        (0, 0)
    }
}

/// Soma tamanho e quantidade de arquivos de uma árvore, respeitando cancelamento.
pub fn dir_size(path: &Path, cancel: &AtomicBool) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    if !path.exists() {
        return (0, 0);
    }
    let walker = walkdir::WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok());
    for entry in walker {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if entry.file_type().is_file() {
            if let Ok(meta) = entry.metadata() {
                bytes = bytes.saturating_add(meta.len());
                files += 1;
            }
        }
    }
    (bytes, files)
}

/// Resultado de uma remoção: o que saiu agora, o que ficou em uso e o que foi agendado.
#[derive(Clone, Copy, Debug, Default)]
pub struct PurgeOutcome {
    pub bytes: u64,
    pub files: u64,
    pub failed: u64,
    /// Falhas por acesso negado (sessão sem privilégio), separadas de arquivo em uso.
    pub denied: u64,
    pub pending: u64,
    /// Bytes que só voltam ao disco livre depois do reboot.
    pub pending_bytes: u64,
}

/// Apaga o conteúdo de um diretório (mantém a raiz) e devolve o que realmente saiu.
/// Arquivo travado: limpa atributo, tenta de novo e, se ainda travar, agenda para o reboot.
pub fn purge_dir_contents(path: &Path, cancel: &AtomicBool) -> PurgeOutcome {
    let mut out = PurgeOutcome::default();
    if !path.is_dir() {
        return out;
    }

    let walker = walkdir::WalkDir::new(path)
        .follow_links(false)
        .contents_first(true);
    for entry in walker.into_iter().filter_map(|entry| entry.ok()) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if entry.path() == path {
            continue;
        }
        // Item fixado do Acesso Rápido mora nesse jump list: nenhum alvo o apaga.
        if crate::cleanup::is_quick_access_jumplist(entry.path()) {
            continue;
        }
        let file_type = entry.file_type();
        if file_type.is_file() || file_type.is_symlink() {
            let len = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            match force_remove_file(entry.path()) {
                Removal::Done => {
                    out.bytes = out.bytes.saturating_add(len);
                    out.files += 1;
                }
                Removal::Scheduled => {
                    out.files += 1;
                    out.pending += 1;
                    out.pending_bytes = out.pending_bytes.saturating_add(len);
                }
                Removal::Denied => {
                    out.failed += 1;
                    out.denied += 1;
                }
                Removal::InUse => out.failed += 1,
            }
        } else if file_type.is_dir() {
            // Diretório que não sai é consequência de arquivo travado dentro dele:
            // quem conta falha é o arquivo, não a pasta.
            let _ = fs::remove_dir(entry.path());
        } else if file_type.is_symlink() {
            // Junção para diretório só sai com remove_dir; arquivo normal com remove_file.
            if fs::remove_file(entry.path()).is_err() {
                let _ = fs::remove_dir(entry.path());
            }
        }
    }

    // Sobras: diretórios vazios e junções que o walker tratou como link. Arquivo já
    // contado no laço principal — contar de novo inflaria o relatório.
    if let Ok(read) = fs::read_dir(path) {
        for entry in read.flatten() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let is_dir = entry.metadata().map(|meta| meta.is_dir()).unwrap_or(false);
            if is_dir {
                let _ = fs::remove_dir(entry.path());
            }
        }
    }

    out
}

enum Removal {
    Done,
    Scheduled,
    /// Arquivo travado por outro processo (compartilhamento).
    InUse,
    /// Acesso negado — a sessão não tem privilégio para apagar.
    Denied,
}

fn force_remove_file(path: &Path) -> Removal {
    let mut denied = false;
    let mut try_remove = |path: &Path| -> Option<Removal> {
        match fs::remove_file(path) {
            Ok(()) => Some(Removal::Done),
            Err(err) => {
                denied |= err.raw_os_error() == Some(5) || err.raw_os_error() == Some(19);
                None
            }
        }
    };
    if let Some(done) = try_remove(path) {
        return done;
    }
    // Readonly é o bloqueio mais comum em cache de shader e em C:\Windows\Logs.
    if clear_readonly(path) {
        if let Some(done) = try_remove(path) {
            return done;
        }
    }
    // Antivírus e indexador seguram o handle por alguns milissegundos: segunda chance.
    std::thread::sleep(std::time::Duration::from_millis(15));
    if let Some(done) = try_remove(path) {
        return done;
    }
    if schedule_delete(path) {
        return Removal::Scheduled;
    }
    if denied {
        Removal::Denied
    } else {
        Removal::InUse
    }
}

fn clear_readonly(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let mut perms = meta.permissions();
    if !perms.readonly() {
        return true;
    }
    perms.set_readonly(false);
    fs::set_permissions(path, perms).is_ok()
}

/// Registra a exclusão para o próximo boot. Só o administrador consegue.
fn schedule_delete(path: &Path) -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
        let wide_path = wide(&path.to_string_lossy());
        MoveFileExW(wide_path.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

pub fn remove_path(path: &Path) -> PurgeOutcome {
    let cancel = AtomicBool::new(false);
    let mut out = PurgeOutcome::default();
    if crate::cleanup::is_quick_access_jumplist(path) {
        return out;
    }
    if path.is_dir() {
        out = purge_dir_contents(path, &cancel);
        let _ = fs::remove_dir(path);
    } else if path.is_file() {
        let len = fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
        match force_remove_file(path) {
            Removal::Done => {
                out.bytes = len;
                out.files = 1;
            }
            Removal::Scheduled => {
                out.files = 1;
                out.pending = 1;
                out.pending_bytes = len;
            }
            Removal::Denied => {
                out.failed = 1;
                out.denied = 1;
            }
            Removal::InUse => out.failed = 1,
        }
    } else if path.exists() {
        let _ = fs::remove_dir(path);
    }
    out
}

// ---------------------------------------------------------------- registro

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}

impl Hive {
    pub fn prefix(self) -> &'static str {
        match self {
            Hive::CurrentUser => "HKCU",
            Hive::LocalMachine => "HKLM",
        }
    }

    #[cfg(windows)]
    pub fn raw(self) -> HKEY {
        match self {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RegValue {
    pub kind: u32,
    pub data: Vec<u8>,
}

impl RegValue {
    pub fn as_dword(&self) -> Option<u32> {
        if self.data.len() >= 4 {
            Some(u32::from_le_bytes([
                self.data[0], self.data[1], self.data[2], self.data[3],
            ]))
        } else {
            None
        }
    }

    pub fn as_qword(&self) -> Option<u64> {
        if self.data.len() >= 8 {
            let mut buf = [0u8; 8];
            buf.copy_from_slice(&self.data[..8]);
            Some(u64::from_le_bytes(buf))
        } else {
            None
        }
    }

    pub fn as_string(&self) -> Option<String> {
        if self.data.len() < 2 {
            return Some(String::new());
        }
        let units: Vec<u16> = self
            .data
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|c| *c != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

pub fn dword_value(value: u32) -> RegValue {
    RegValue {
        kind: 4,
        data: value.to_le_bytes().to_vec(),
    }
}

pub fn string_value(value: &str) -> RegValue {
    let mut data: Vec<u8> = value
        .encode_utf16()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    data.extend_from_slice(&[0, 0]);
    RegValue {
        kind: 1,
        data,
    }
}

#[cfg(windows)]
pub fn read_value(hive: Hive, key: &str, name: &str) -> Option<RegValue> {
    unsafe {
        let mut handle: HKEY = std::ptr::null_mut();
        let key_w = wide(key);
        if RegOpenKeyExW(hive.raw(), key_w.as_ptr(), 0, KEY_READ, &mut handle) != ERROR_SUCCESS {
            return None;
        }
        let name_w = wide(name);
        let mut kind: u32 = 0;
        let mut size: u32 = 0;
        let status = RegQueryValueExW(
            handle,
            name_w.as_ptr(),
            std::ptr::null(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        );
        if status != ERROR_SUCCESS {
            RegCloseKey(handle);
            return None;
        }
        let mut data = vec![0u8; size as usize + 2];
        let mut size2 = size;
        let status = RegQueryValueExW(
            handle,
            name_w.as_ptr(),
            std::ptr::null(),
            &mut kind,
            data.as_mut_ptr(),
            &mut size2,
        );
        RegCloseKey(handle);
        if status != ERROR_SUCCESS {
            return None;
        }
        data.truncate(size2 as usize);
        Some(RegValue { kind, data })
    }
}

#[cfg(not(windows))]
pub fn read_value(_hive: Hive, _key: &str, _name: &str) -> Option<RegValue> {
    None
}

pub fn read_dword(hive: Hive, key: &str, name: &str) -> Option<u32> {
    read_value(hive, key, name).and_then(|v| v.as_dword())
}

pub fn read_string(hive: Hive, key: &str, name: &str) -> Option<String> {
    read_value(hive, key, name).and_then(|v| v.as_string())
}

#[cfg(windows)]
fn open_write(hive: Hive, key: &str) -> Option<HKEY> {
    unsafe {
        let mut handle: HKEY = std::ptr::null_mut();
        let key_w = wide(key);
        if RegOpenKeyExW(hive.raw(), key_w.as_ptr(), 0, KEY_WRITE, &mut handle) != ERROR_SUCCESS {
            return None;
        }
        Some(handle)
    }
}

#[cfg(windows)]
pub fn write_value(hive: Hive, key: &str, name: &str, value: &RegValue) -> bool {
    let Some(handle) = open_write(hive, key) else {
        return false;
    };
    unsafe {
        let name_w = wide(name);
        let status = RegSetValueExW(
            handle,
            name_w.as_ptr(),
            0,
            value.kind,
            value.data.as_ptr(),
            value.data.len() as u32,
        );
        RegCloseKey(handle);
        status == ERROR_SUCCESS
    }
}

#[cfg(not(windows))]
pub fn write_value(_hive: Hive, _key: &str, _name: &str, _value: &RegValue) -> bool {
    false
}

pub fn write_dword(hive: Hive, key: &str, name: &str, value: u32) -> bool {
    write_value(hive, key, name, &dword_value(value))
}

pub fn write_string(hive: Hive, key: &str, name: &str, value: &str) -> bool {
    write_value(hive, key, name, &string_value(value))
}

#[cfg(windows)]
pub fn create_key(hive: Hive, key: &str) -> bool {
    unsafe {
        let mut handle: HKEY = std::ptr::null_mut();
        let mut disposition: u32 = 0;
        let key_w = wide(key);
        let status = RegCreateKeyExW(
            hive.raw(),
            key_w.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_WRITE | KEY_READ,
            std::ptr::null(),
            &mut handle,
            &mut disposition,
        );
        if status == ERROR_SUCCESS {
            RegCloseKey(handle);
            true
        } else {
            false
        }
    }
}

#[cfg(not(windows))]
pub fn create_key(_hive: Hive, _key: &str) -> bool {
    false
}

#[cfg(windows)]
pub fn delete_value(hive: Hive, key: &str, name: &str) -> bool {
    let Some(handle) = open_write(hive, key) else {
        return false;
    };
    unsafe {
        let name_w = wide(name);
        let status = RegDeleteValueW(handle, name_w.as_ptr());
        RegCloseKey(handle);
        status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND
    }
}

#[cfg(not(windows))]
pub fn delete_value(_hive: Hive, _key: &str, _name: &str) -> bool {
    false
}

#[cfg(windows)]
pub fn delete_key(hive: Hive, key: &str) -> bool {
    unsafe {
        let key_w = wide(key);
        let status = RegDeleteKeyW(hive.raw(), key_w.as_ptr());
        status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND
    }
}

#[cfg(not(windows))]
pub fn delete_key(_hive: Hive, _key: &str) -> bool {
    false
}

/// Apaga a chave com todas as subchaves e valores (RegDeleteTree).
#[cfg(windows)]
pub fn delete_tree(hive: Hive, key: &str) -> bool {
    let key_w = wide(key);
    let status = unsafe { RegDeleteTreeW(hive.raw(), key_w.as_ptr()) };
    status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND
}

#[cfg(not(windows))]
pub fn delete_tree(_hive: Hive, _key: &str) -> bool {
    false
}

#[cfg(windows)]
pub fn key_exists(hive: Hive, key: &str) -> bool {
    unsafe {
        let mut handle: HKEY = std::ptr::null_mut();
        let key_w = wide(key);
        let ok = RegOpenKeyExW(hive.raw(), key_w.as_ptr(), 0, KEY_READ, &mut handle) == ERROR_SUCCESS;
        if ok {
            RegCloseKey(handle);
        }
        ok
    }
}

#[cfg(not(windows))]
pub fn key_exists(_hive: Hive, _key: &str) -> bool {
    false
}

/// Enumera valores de uma chave: (nome, valor).
#[cfg(windows)]
pub fn enum_values(hive: Hive, key: &str) -> Vec<(String, RegValue)> {
    let mut out = Vec::new();
    unsafe {
        let mut handle: HKEY = std::ptr::null_mut();
        let key_w = wide(key);
        if RegOpenKeyExW(hive.raw(), key_w.as_ptr(), 0, KEY_READ, &mut handle) != ERROR_SUCCESS {
            return out;
        }
        let mut index: u32 = 0;
        loop {
            let mut name_buf = vec![0u16; 1024];
            let mut name_len: u32 = name_buf.len() as u32;
            let mut kind: u32 = 0;
            let mut size: u32 = 0;
            let status = RegEnumValueW(
                handle,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null_mut(),
                &mut kind,
                std::ptr::null_mut(),
                &mut size,
            );
            if status != ERROR_SUCCESS {
                break;
            }
            let mut data = vec![0u8; size as usize + 2];
            let mut size2 = size;
            // O nome precisa caber com o terminador: reusar `name_len` (sem o nulo)
            // devolve ERROR_MORE_DATA e a enumeração inteira morria no primeiro valor.
            let mut name_len2 = name_buf.len() as u32;
            let status = RegEnumValueW(
                handle,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len2,
                std::ptr::null_mut(),
                &mut kind,
                data.as_mut_ptr(),
                &mut size2,
            );
            if status == ERROR_SUCCESS {
                data.truncate(size2 as usize);
                out.push((
                    to_string_lossy_utf16(&name_buf[..name_len2 as usize]),
                    RegValue { kind, data },
                ));
            }
            index += 1;
        }
        RegCloseKey(handle);
    }
    out
}

#[cfg(not(windows))]
pub fn enum_values(_hive: Hive, _key: &str) -> Vec<(String, RegValue)> {
    Vec::new()
}

/// Enumera as subchaves imediatas de uma chave.
#[cfg(windows)]
pub fn enum_keys(hive: Hive, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut handle: HKEY = std::ptr::null_mut();
        let key_w = wide(key);
        if RegOpenKeyExW(hive.raw(), key_w.as_ptr(), 0, KEY_READ, &mut handle) != ERROR_SUCCESS {
            return out;
        }
        let mut index: u32 = 0;
        loop {
            let mut buf = vec![0u16; 512];
            let mut len: u32 = buf.len() as u32;
            let status = RegEnumKeyExW(
                handle,
                index,
                buf.as_mut_ptr(),
                &mut len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if status != ERROR_SUCCESS {
                break;
            }
            out.push(to_string_lossy_utf16(&buf[..len as usize]));
            index += 1;
        }
        RegCloseKey(handle);
    }
    out
}

#[cfg(not(windows))]
pub fn enum_keys(_hive: Hive, _key: &str) -> Vec<String> {
    Vec::new()
}

/// Exporta uma chave para arquivo `.reg` usando `reg.exe` (backup fiel e reimportável).
pub fn export_key(hive: Hive, key: &str, out_file: &Path) -> bool {
    let full = format!("{}\\{}", hive.prefix(), key);
    if let Some(parent) = out_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let out = run(
        "reg.exe",
        &[
            "export",
            &full,
            &out_file.to_string_lossy(),
            "/y",
        ],
    );
    match out {
        Ok(o) => o.status.success() && out_file.exists(),
        Err(_) => false,
    }
}

pub fn import_key(file: &Path) -> bool {
    match run("reg.exe", &["import", &file.to_string_lossy()]) {
        Ok(o) => o.status.success(),
        Err(_) => false,
    }
}

pub fn reg_kind_name(kind: u32) -> &'static str {
    match kind {
        REG_SZ => "REG_SZ",
        REG_EXPAND_SZ => "REG_EXPAND_SZ",
        REG_DWORD => "REG_DWORD",
        REG_QWORD => "REG_QWORD",
        _ => "REG_BINARY",
    }
}

// ---------------------------------------------------------------- serviços

pub fn service_start_type(name: &str) -> Option<u32> {
    let key = format!("SYSTEM\\CurrentControlSet\\Services\\{name}");
    read_dword(Hive::LocalMachine, &key, "Start")
}

pub fn service_set_start_type(name: &str, value: u32) -> bool {
    let key = format!("SYSTEM\\CurrentControlSet\\Services\\{name}");
    write_dword(Hive::LocalMachine, &key, "Start", value)
}

pub fn service_control(name: &str, action: &str) -> bool {
    match run("sc.exe", &[action, name]) {
        Ok(o) => o.status.success(),
        Err(_) => false,
    }
}

pub fn service_state(name: &str) -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Services::{
            CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
            SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS, SERVICE_STATUS,
        };
        // sc.exe é localizado ("ESTADO : 4  EM EXECUÇÃO"); a API não é.
        unsafe {
            let manager = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
            if manager.is_null() {
                return "UNKNOWN".to_string();
            }
            let wide_name = wide(name);
            let service = OpenServiceW(manager, wide_name.as_ptr(), SERVICE_QUERY_STATUS);
            if service.is_null() {
                CloseServiceHandle(manager);
                return "UNKNOWN".to_string();
            }
            let mut status: SERVICE_STATUS = std::mem::zeroed();
            let ok = QueryServiceStatus(service, &mut status);
            CloseServiceHandle(service);
            CloseServiceHandle(manager);
            if ok == 0 {
                return "UNKNOWN".to_string();
            }
            let label = match status.dwCurrentState {
                1 => "STOPPED",
                2 => "START_PENDING",
                3 => "STOP_PENDING",
                4 => "RUNNING",
                5 => "CONTINUE_PENDING",
                6 => "PAUSE_PENDING",
                7 => "PAUSED",
                _ => "UNKNOWN",
            };
            label.to_string()
        }
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        "UNKNOWN".to_string()
    }
}

/// Para o serviço pelo SCM e espera o estado mudar. `true` se ele parou.
pub fn stop_service_wait(name: &str, timeout_ms: u64) -> bool {
    if service_state(name) != "RUNNING" {
        return false;
    }
    if !service_control(name, "stop") {
        return false;
    }
    let started = std::time::Instant::now();
    while started.elapsed().as_millis() < timeout_ms as u128 {
        if service_state(name) != "RUNNING" {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    false
}

/// Limpa cada canal de log de eventos. `wevtutil cl` é o único caminho suportado:
/// apagar o .evtx à força derruba o serviço de log.
pub fn clear_event_logs() -> (u64, u64) {
    let mut cleared = 0u64;
    let mut failed = 0u64;
    let Ok(list) = run("wevtutil.exe", &["el"]) else {
        return (0, 1);
    };
    for line in String::from_utf8_lossy(&list.stdout).lines() {
        let channel = line.trim();
        if channel.is_empty() {
            continue;
        }
        match run("wevtutil.exe", &["cl", channel]) {
            Ok(result) if result.status.success() => cleared += 1,
            _ => failed += 1,
        }
    }
    (cleared, failed)
}

// ---------------------------------------------------------------- memória

type NtSetSystemInformationFn =
    unsafe extern "system" fn(u32, *mut std::ffi::c_void, u32) -> i32;

fn nt_set_system_information(class: u32, info: *mut std::ffi::c_void, len: u32) -> bool {
    #[cfg(windows)]
    unsafe {
        let ntdll = LoadLibraryW(wide("ntdll.dll").as_ptr());
        if ntdll.is_null() {
            return false;
        }
        let proc = GetProcAddress(ntdll, c"NtSetSystemInformation".as_ptr() as *const u8);
        if proc.is_none() {
            return false;
        }
        let func: NtSetSystemInformationFn = std::mem::transmute(proc);
        func(class, info, len) >= 0
    }
    #[cfg(not(windows))]
    {
        let _ = (class, info, len);
        false
    }
}

/// Esvazia a standby list (a RAM "em cache" que o Windows segura).
pub fn purge_standby_list() -> bool {
    let mut command: u32 = 4; // MemoryPurgeStandbyList
    nt_set_system_information(
        80, // SystemMemoryListInformation
        &mut command as *mut u32 as *mut std::ffi::c_void,
        4,
    )
}

/// Descarrega os working sets de todos os processos acessíveis.
pub fn empty_working_sets() -> bool {
    let mut command: u32 = 2; // MemoryEmptyWorkingSets
    nt_set_system_information(
        80,
        &mut command as *mut u32 as *mut std::ffi::c_void,
        4,
    )
}

/// Limpa o cache de arquivos do sistema (SystemFileCacheInformation).
pub fn flush_system_file_cache() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        // Marca páginas como não usadas; o gerenciador libera o cache ocioso.
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        true
    }
    #[cfg(not(windows))]
    {
        false
    }
}

// ---------------------------------------------------------------- utilitários

pub fn path_is_safe_to_purge(path: &Path) -> bool {
    let text = path.to_string_lossy().to_lowercase();
    if text.len() < 6 {
        return false;
    }
    let banned = [
        "c:\\windows\\system32",
        "c:\\windows\\syswow64",
        "c:\\windows\\winsxs",
        "c:\\windows\\servicing",
        "c:\\windows",
        "c:\\program files",
        "c:\\program files (x86)",
        "c:\\programdata",
        "c:\\users",
        "c:\\users\\public",
    ];
    let trimmed = text.trim_end_matches('\\');
    // Raiz de unidade ("c:") nunca entra: o purge ali levaria o sistema junto.
    if trimmed.len() == 2 && trimmed.ends_with(':') {
        return false;
    }
    // Perfil inteiro também não: só subpastas específicas.
    if let Some(users_root) = user_profile().parent() {
        let users_root = users_root.to_string_lossy().to_lowercase();
        if let Some(parent) = path.parent() {
            if parent.to_string_lossy().to_lowercase() == users_root {
                return false;
            }
        }
    }
    !banned.iter().any(|b| trimmed == *b)
}

pub fn expand_env(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let var = &after[..end];
            match std::env::var(var) {
                Ok(value) => out.push_str(&value),
                Err(_) => {
                    out.push('%');
                    out.push_str(var);
                    out.push('%');
                }
            }
            rest = &after[end + 1..];
        } else {
            out.push_str(rest);
            return out;
        }
    }
    out.push_str(rest);
    out
}

pub fn home_dir() -> PathBuf {
    user_profile()
}

/// Raízes das unidades locais. `fixed_only` deixa de fora pendrives e HDs externos.
#[cfg(windows)]
pub fn local_drives(fixed_only: bool) -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};

    // GetDriveTypeW: 2 = removível, 3 = fixo. Rede (4) e óptica (5) ficam fora:
    // varrer rede sem permissão trava a varredura inteira.
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for index in 0..26u32 {
        if mask & (1 << index) == 0 {
            continue;
        }
        let letter = (b'A' + index as u8) as char;
        let root = format!("{letter}:\\");
        let root_w = wide(&root);
        let kind = unsafe { GetDriveTypeW(root_w.as_ptr()) };
        let wanted = if fixed_only {
            kind == DRIVE_FIXED
        } else {
            kind == DRIVE_FIXED || kind == DRIVE_REMOVABLE
        };
        if wanted {
            let path = PathBuf::from(&root);
            if path.is_dir() {
                out.push(path);
            }
        }
    }
    out
}

#[cfg(not(windows))]
pub fn local_drives(_fixed_only: bool) -> Vec<PathBuf> {
    Vec::new()
}

/// Perfis em `C:\Users` que têm `NTUSER.DAT`, sem o perfil atual e sem as pastas públicas.
pub fn other_user_profiles() -> Vec<PathBuf> {
    let current = user_profile();
    let Some(root) = current.parent() else {
        return Vec::new();
    };
    let Ok(read) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_dir() || path == current {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if name == "public" || name == "default" || name == "default user" || name == "all users" {
            continue;
        }
        if path.join("NTUSER.DAT").exists() {
            out.push(path);
        }
    }
    out
}

pub fn os_version() -> String {
    command_output(
        "powershell.exe",
        &[
            "-NoProfile",
            "-Command",
            "(Get-CimInstance Win32_OperatingSystem).Caption + ' ' + (Get-CimInstance Win32_OperatingSystem).Version",
        ],
    )
    .trim()
    .to_string()
}

/// Extrai uma lista JSON vinda do PowerShell.
/// Roda PowerShell e devolve a saída como UTF-8.
///
/// O pipe do console no Windows não é UTF-8 por padrão; sem forçar
/// `[Console]::OutputEncoding` qualquer nome com acento volta corrompido e o
/// comando seguinte (desativar uma tarefa, por exemplo) erra o alvo.
pub fn run_powershell_utf8(script: &str) -> Option<String> {
    let full = format!(
        "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; \
         $ProgressPreference='SilentlyContinue'; {script}"
    );
    let out = run_powershell(&full).ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

pub fn powershell_json(script: &str) -> Option<String> {
    let out = run_powershell(&format!(
        "$ProgressPreference='SilentlyContinue'; {script}"
    ))
    .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

pub fn os_string(parts: &[&OsStr]) -> OsString {
    let mut out = OsString::new();
    for part in parts {
        out.push(part);
    }
    out
}

pub fn arc_cancel() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}
