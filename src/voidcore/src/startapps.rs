// idioma: Rust 2021, arquivo: startapps.rs, runtime: Windows 11, alvo: voidcore
//! Remove "Introdução" e "Backup do Windows" da lista Todas as apps do Iniciar.
//!
//! As duas entradas não são pacotes isolados: vivem como elementos <Application>
//! dentro de MicrosoftWindows.Client.CBS. A remoção dois lados:
//!   1. manifesto do pacote (patcheado e re-registrado);
//!   2. resíduo no StateRepository-Machine.srd (banco SQLite do AppRepository).
//! Antes de qualquer escrita, manifesto e banco são copiados para
//! %LOCALAPPDATA%\VOIDCLEANNER\backups\startapps\<epoch>\.

use crate::job::Reporter;
use crate::sys;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const FAMILY: &str = "MicrosoftWindows.Client.CBS_cw5n1h2txyewy";
const TARGETS: [&str; 2] = ["WebExperienceHost", "WindowsBackup"];
const AUMIDS: &str =
    "'MicrosoftWindows.Client.CBS_cw5n1h2txyewy!WebExperienceHost','MicrosoftWindows.Client.CBS_cw5n1h2txyewy!WindowsBackup'";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StartAppsReport {
    pub manifest_changed: bool,
    pub residue_removed: usize,
    pub backup: String,
    pub reboot_required: bool,
    pub errors: Vec<String>,
}

fn package_dir() -> PathBuf {
    sys::windows_dir().join("SystemApps").join(FAMILY)
}

fn manifest_path() -> PathBuf {
    package_dir().join("AppxManifest.xml")
}

fn state_repo_path() -> PathBuf {
    sys::program_data()
        .join("Microsoft")
        .join("Windows")
        .join("AppRepository")
        .join("StateRepository-Machine.srd")
}

fn backup_root() -> PathBuf {
    sys::data_dir().join("backups").join("startapps")
}

fn session_dir() -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    backup_root().join(format!("{stamp}"))
}

/// Presença lida direto do manifesto — barato o bastante para cada quadro da UI.
pub fn entries_present() -> bool {
    let Ok(text) = fs::read_to_string(manifest_path()) else {
        return false;
    };
    strip_applications(&text).1 > 0
}

pub fn has_backup() -> bool {
    let Ok(entries) = fs::read_dir(backup_root()) else {
        return false;
    };
    entries.flatten().any(|entry| entry.path().join("AppxManifest.xml").exists())
}

/// Remove os elementos <Application> de cada alvo, fechando no </Application>
/// seguinte. Devolve o XML alterado e quantos elementos saíram.
fn strip_applications(xml: &str) -> (String, usize) {
    let mut out = xml.to_string();
    let mut removed = 0;
    for target in TARGETS {
        let marker = format!("<Application Id=\"{target}\"");
        while let Some(start) = out.find(&marker) {
            let Some(relative_end) = out[start..].find("</Application>") else {
                break;
            };
            let end = start + relative_end + "</Application>".len();
            out.replace_range(start..end, "");
            removed += 1;
        }
    }
    (out, removed)
}

fn take_ownership(path: &Path) {
    let text = path.to_string_lossy().to_string();
    let _ = sys::run("takeown.exe", &["/F", &text, "/A"]);
    let _ = sys::run("icacls.exe", &[&text, "/grant", "*S-1-5-32-544:F"]);
}

fn restore_owner(path: &Path) {
    let text = path.to_string_lossy().to_string();
    let _ = sys::run("icacls.exe", &[&text, "/setowner", "NT SERVICE\\TrustedInstaller"]);
}

fn register_manifest(path: &Path) -> bool {
    let script = format!(
        "Add-AppxPackage -DisableDevelopmentMode -Register '{}' -ForceApplicationShutdown",
        path.display()
    );
    sys::run_powershell(&script)
        .map(|out| out.status.success())
        .unwrap_or(false)
}

fn clear_caches() {
    let pkg_root = || {
        sys::local_app_data()
            .join("Packages")
            .join("Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy")
    };
    for suffix in ["LocalState", "TempState", "AC"] {
        let _ = fs::remove_dir_all(pkg_root().join(suffix));
    }
    let shell = sys::local_app_data()
        .join("Packages")
        .join("Microsoft.Windows.ShellExperienceHost_cw5n1h2txyewy");
    for suffix in ["LocalState", "TempState", "AC"] {
        let _ = fs::remove_dir_all(shell.join(suffix));
    }
    let _ = fs::remove_dir_all(sys::local_app_data().join("Microsoft").join("Windows").join("Caches"));
    let explorer = sys::local_app_data().join("Microsoft").join("Windows").join("Explorer");
    if let Ok(entries) = fs::read_dir(&explorer) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("iconcache") || name.starts_with("thumbcache") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

// ------------------------------------------------------------------- SQLite

fn query_ints(conn: &Connection, sql: &str) -> Vec<i64> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(sql) {
        if let Ok(rows) = stmt.query_map([], |row| row.get::<_, i64>(0)) {
            for row in rows.flatten() {
                out.push(row);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn id_list(ids: &[i64]) -> String {
    ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(",")
}

fn table_exists(conn: &Connection, table: &str) -> bool {
    conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
        [table],
        |row| row.get::<_, i64>(0),
    )
    .map(|count| count > 0)
    .unwrap_or(false)
}

fn column_exists(conn: &Connection, table: &str, column: &str) -> bool {
    let sql = format!("PRAGMA table_info([{table}])");
    let Ok(mut stmt) = conn.prepare(&sql) else {
        return false;
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
        return false;
    };
    let found = rows.flatten().any(|name| name == column);
    found
}

fn delete_where(conn: &Connection, table: &str, where_clause: &str) -> usize {
    if !table_exists(conn, table) {
        return 0;
    }
    conn.execute(&format!("DELETE FROM [{table}] WHERE {where_clause}"), [])
        .unwrap_or(0)
}

fn clean_database_copy(live: &Path, work: &Path, destination: &Path) -> Result<usize, String> {
    let _ = fs::remove_file(work);
    fs::copy(live, work).map_err(|err| format!("copiar banco: {err}"))?;
    for sidecar in ["-wal", "-shm", "-journal"] {
        let from = PathBuf::from(format!("{}{}", live.display(), sidecar));
        let to = PathBuf::from(format!("{}{}", work.display(), sidecar));
        if from.exists() {
            let _ = fs::copy(&from, &to);
        }
    }

    let conn = Connection::open(work).map_err(|err| format!("abrir copia: {err}"))?;
    let mut triggers: Vec<(String, String)> = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT name, sql FROM sqlite_master WHERE type='trigger' ORDER BY name")
            .map_err(|err| format!("ler triggers: {err}"))?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(|err| format!("ler triggers: {err}"))?;
        for row in rows.flatten() {
            triggers.push(row);
        }
    }
    for (name, _) in &triggers {
        let safe = name.replace(']', "]]");
        let _ = conn.execute_batch(&format!("DROP TRIGGER IF EXISTS [{safe}];"));
    }

    let app_rows = query_ints(
        &conn,
        &format!(
            "SELECT _ApplicationID FROM Application WHERE ApplicationUserModelId IN ({AUMIDS}) \
             OR PackageRelativeApplicationId IN ('WebExperienceHost','WindowsBackup') \
             OR Executable IN ('WebExperienceHostApp.exe','WindowsBackupClient.exe')"
        ),
    );
    let identity_rows = query_ints(
        &conn,
        &format!("SELECT _ApplicationIdentityID FROM ApplicationIdentity WHERE ApplicationUserModelId IN ({AUMIDS})"),
    );
    let tile_rows = query_ints(
        &conn,
        "SELECT _PrimaryTileID FROM PrimaryTile WHERE TileId IN ('WebExperienceHost','WindowsBackup')",
    );
    let mrt_rows = query_ints(
        &conn,
        "SELECT _MrtApplicationID FROM MrtApplication WHERE DisplayNameReference LIKE '%WebExperienceHost%' \
         OR DisplayNameReference LIKE '%WindowsBackup%' OR DisplayNameReference LIKE '%GetStarted%' \
         OR DisplayNameReference LIKE '%GetStartedAppName%' OR DisplayNameReference LIKE '%WindowsBackupHostName%' \
         OR DescriptionReference LIKE '%WebExperienceHost%' OR DescriptionReference LIKE '%WindowsBackup%'",
    );

    let mut app_ids = app_rows.clone();
    app_ids.extend(tile_rows.iter().copied());
    app_ids.extend(mrt_rows.iter().copied());
    app_ids.sort_unstable();
    app_ids.dedup();

    let mut activation_ids = query_ints(
        &conn,
        &format!("SELECT Activation FROM Application WHERE _ApplicationID IN ({})", id_list(&app_ids)),
    );
    if !app_ids.is_empty() {
        activation_ids.extend(query_ints(
            &conn,
            &format!("SELECT Activation FROM ApplicationExtension WHERE Application IN ({})", id_list(&app_ids)),
        ));
    }
    activation_ids.sort_unstable();
    activation_ids.dedup();

    let mut removed = 0;
    let identities = id_list(&identity_rows);
    let tiles = id_list(&tile_rows);
    let apps = id_list(&app_ids);
    let activations = id_list(&activation_ids);

    if !identities.is_empty() {
        for table in ["ApplicationUser", "PrimaryTileUser", "SecondaryTileUser"] {
            if column_exists(&conn, table, "ApplicationIdentity") {
                removed += delete_where(&conn, table, &format!("ApplicationIdentity IN ({identities})"));
            }
        }
    }
    if !tiles.is_empty() {
        for table in ["PrimaryTileUser", "PrimaryTileUserChangelog"] {
            for column in ["PrimaryTile", "_PrimaryTileID"] {
                if column_exists(&conn, table, column) {
                    removed += delete_where(&conn, table, &format!("{column} IN ({tiles})"));
                }
            }
        }
    }
    if !apps.is_empty() {
        for table in [
            "ApplicationContentUriRule",
            "ApplicationProperty",
            "ApplicationExtension",
            "ApplicationUser",
            "MrtApplication",
            "DefaultTile",
            "PrimaryTile",
        ] {
            if column_exists(&conn, table, "Application") {
                removed += delete_where(&conn, table, &format!("Application IN ({apps})"));
            }
        }
        removed += delete_where(&conn, "Application", &format!("_ApplicationID IN ({apps})"));
    }
    removed += delete_where(
        &conn,
        "PrimaryTile",
        "TileId IN ('WebExperienceHost','WindowsBackup')",
    );
    removed += delete_where(
        &conn,
        "MrtApplication",
        "DisplayNameReference LIKE '%WebExperienceHost%' OR DisplayNameReference LIKE '%WindowsBackup%' \
         OR DisplayNameReference LIKE '%GetStarted%' OR DisplayNameReference LIKE '%GetStartedAppName%' \
         OR DisplayNameReference LIKE '%WindowsBackupHostName%' OR DescriptionReference LIKE '%WebExperienceHost%' \
         OR DescriptionReference LIKE '%WindowsBackup%'",
    );
    if identities.is_empty() {
        removed += delete_where(
            &conn,
            "ApplicationIdentity",
            &format!("ApplicationUserModelId IN ({AUMIDS})"),
        );
    } else {
        removed += delete_where(
            &conn,
            "ApplicationIdentity",
            &format!("_ApplicationIdentityID IN ({identities})"),
        );
    }
    if !activations.is_empty() {
        if column_exists(&conn, "ApplicationExtension", "Activation") {
            removed += delete_where(&conn, "ApplicationExtension", &format!("Activation IN ({activations})"));
        }
        removed += delete_where(&conn, "Activation", &format!("_ActivationID IN ({activations})"));
    }

    for (_, sql) in &triggers {
        if !sql.trim().is_empty() {
            let _ = conn.execute_batch(sql);
        }
    }
    let integrity: String = conn
        .query_row("PRAGMA integrity_check;", [], |row| row.get(0))
        .unwrap_or_default();
    drop(conn);
    if !integrity.eq_ignore_ascii_case("ok") {
        return Err(format!("integridade do banco: {integrity}"));
    }

    let _ = fs::remove_file(destination);
    fs::copy(work, destination).map_err(|err| format!("preparar banco: {err}"))?;
    let text = destination.to_string_lossy().to_string();
    let _ = sys::run("icacls.exe", &[&text, "/grant", "*S-1-5-32-544:F"]);
    Ok(removed)
}

// ---------------------------------------------------------------- Win32 boot

#[cfg(windows)]
fn schedule_replace(source: &Path, destination: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    const REPLACE_DELAY: u32 = 0x1 | 0x4;
    unsafe {
        MoveFileExW(
            sys::wide(&source.to_string_lossy()).as_ptr(),
            sys::wide(&destination.to_string_lossy()).as_ptr(),
            REPLACE_DELAY,
        ) != 0
    }
}

#[cfg(windows)]
fn schedule_delete(path: &Path) {
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    const DELAY: u32 = 0x4;
    unsafe {
        MoveFileExW(
            sys::wide(&path.to_string_lossy()).as_ptr(),
            std::ptr::null(),
            DELAY,
        );
    }
}

#[cfg(not(windows))]
fn schedule_replace(_source: &Path, _destination: &Path) -> bool {
    false
}

#[cfg(not(windows))]
fn schedule_delete(_path: &Path) {}

// ------------------------------------------------------------------- ações

/// Aplica a remoção completa. Devolve o relatório para a UI mostrar.
pub fn remove(reporter: &Reporter) -> StartAppsReport {
    let mut report = StartAppsReport::default();
    let manifest = manifest_path();
    let repo = state_repo_path();
    let session = session_dir();
    if let Err(err) = fs::create_dir_all(&session) {
        report.errors.push(format!("backup: {err}"));
        return report;
    }
    report.backup = session.to_string_lossy().to_string();

    reporter.set(0.1, "Fazendo backup do manifesto e do banco");
    let _ = fs::copy(&manifest, session.join("AppxManifest.xml"));
    let _ = fs::copy(&repo, session.join("StateRepository-Machine.srd"));
    for sidecar in ["-wal", "-shm", "-journal"] {
        let from = PathBuf::from(format!("{}{}", repo.display(), sidecar));
        if from.exists() {
            let to = session.join(format!("StateRepository-Machine.srd{sidecar}"));
            let _ = fs::copy(&from, &to);
        }
    }

    reporter.set(0.3, "Removendo entradas do manifesto");
    let original = match fs::read_to_string(&manifest) {
        Ok(text) => text,
        Err(err) => {
            report.errors.push(format!("ler manifesto: {err}"));
            return report;
        }
    };
    let (patched, removed) = strip_applications(&original);
    if removed == 0 {
        report.errors.push("nenhuma entrada encontrada no manifesto".into());
    } else {
        take_ownership(&manifest);
        if fs::write(&manifest, patched.as_bytes()).is_err() {
            report.errors.push("escrever manifesto: acesso negado".into());
        } else if register_manifest(&manifest) {
            report.manifest_changed = true;
        } else {
            report.errors.push("re-registro do Client.CBS falhou".into());
            let _ = fs::write(&manifest, original.as_bytes());
            let _ = register_manifest(&manifest);
        }
        restore_owner(&manifest);
    }

    reporter.set(0.6, "Limpando resíduo do AppRepository");
    let work = std::env::temp_dir().join(format!(
        "voidcleaner-startapps-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    ));
    let _ = fs::create_dir_all(&work);
    let cleaned = work.join("StateRepository-Machine.cleaned.srd");
    let staged = repo.with_extension("srd.voidcleaner");
    match clean_database_copy(&repo, &cleaned, &staged) {
        Ok(count) => {
            report.residue_removed = count;
            if schedule_replace(&staged, &repo) {
                report.reboot_required = true;
                for sidecar in ["-wal", "-shm", "-journal"] {
                    let path = PathBuf::from(format!("{}{}", repo.display(), sidecar));
                    if path.exists() {
                        schedule_delete(&path);
                    }
                }
            } else {
                report
                    .errors
                    .push("agendar troca do banco falhou (sem administrador?)".into());
                let _ = fs::remove_file(&staged);
            }
        }
        Err(err) => report.errors.push(err),
    }
    let _ = fs::remove_dir_all(&work);

    reporter.set(0.9, "Limpando caches do Iniciar");
    clear_caches();
    reporter.set(1.0, "Concluído");
    report
}

/// Restaura o manifesto do backup mais recente e re-registra o pacote.
/// O banco do AppRepository não é restaurado: uma atualização do Windows pode
/// tê-lo mudado desde a limpeza.
pub fn restore(reporter: &Reporter) -> bool {
    reporter.set(0.3, "Localizando backup");
    let Ok(entries) = fs::read_dir(backup_root()) else {
        return false;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.join("AppxManifest.xml").exists())
        .collect();
    dirs.sort();
    let Some(session) = dirs.pop() else {
        return false;
    };
    let manifest = manifest_path();
    reporter.set(0.6, "Restaurando manifesto");
    take_ownership(&manifest);
    let ok = fs::copy(session.join("AppxManifest.xml"), &manifest)
        .map(|_| register_manifest(&manifest))
        .unwrap_or(false);
    restore_owner(&manifest);
    clear_caches();
    reporter.set(1.0, "Concluído");
    ok
}

#[cfg(test)]
mod tests {
    use super::strip_applications;

    #[test]
    fn remove_targets_and_keep_other_applications() {
        let xml = "<Package><Applications>\
            <Application Id=\"Outro\" Executable=\"outro.exe\"><Extensions /></Application>\
            <Application Id=\"WebExperienceHost\" Executable=\"WebExperienceHostApp.exe\"><Extensions /></Application>\
            <Application Id=\"WindowsBackup\" Executable=\"WindowsBackupClient.exe\"><Extensions /></Application>\
            </Applications></Package>";
        let (patched, count) = strip_applications(xml);
        assert_eq!(count, 2);
        assert!(patched.contains("Id=\"Outro\""));
        assert!(!patched.contains("WebExperienceHost"));
        assert!(!patched.contains("WindowsBackup"));
    }
}
