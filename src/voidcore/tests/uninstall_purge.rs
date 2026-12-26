// idioma: Rust 2021, arquivo: uninstall_purge.rs, runtime: Windows 11, alvo: voidcore
//! Remoção forçada de ponta a ponta num programa falso: varre, exporta o backup e
//! apaga a chave e a pasta. Nenhum programa real é tocado.

use std::sync::mpsc;
use std::time::Duration;
use voidcore::job::Job;
use voidcore::sys::{self, Hive};
use voidcore::uninstall;

const KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\VOIDCLEANNER_TESTE";
const RUN_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "VOIDCLEANNERTESTE";
const APP_NAME: &str = "VOIDCLEANNER Teste de Remoção";

fn fake_app() -> voidcore::uninstall::InstalledApp {
    let location = sys::local_app_data().join("VoidCleanerTestApp");
    let _ = std::fs::create_dir_all(location.join("sub"));
    let _ = std::fs::write(location.join("dados.bin"), vec![0u8; 4096]);
    let _ = std::fs::write(location.join("sub\\config.ini"), b"[teste]\nvalor=1\n");
    voidcore::uninstall::InstalledApp {
        id: format!("hkcu|{}", KEY.to_lowercase()),
        hive: Hive::CurrentUser,
        key: KEY.to_string(),
        name: APP_NAME.to_string(),
        version: "1.0.0".to_string(),
        publisher: "VOIDCLEANNER".to_string(),
        install_date: "19/11/2026".to_string(),
        size_bytes: 4096,
        kind: voidcore::uninstall::AppKind::Desktop,
        install_location: location.to_string_lossy().to_string(),
        uninstall_string: "C:\\nao\\existe\\uninstall.exe".to_string(),
        quiet_uninstall: String::new(),
        display_icon: String::new(),
        url: String::new(),
    }
}

fn cleanup() {
    let _ = sys::delete_tree(Hive::CurrentUser, KEY);
    let _ = sys::delete_value(Hive::CurrentUser, RUN_KEY, RUN_VALUE);
    let _ = std::fs::remove_dir_all(sys::local_app_data().join("VoidCleanerTestApp"));
}

#[test]
fn varre_e_remove_programa_falso() {
    cleanup();
    let app = fake_app();
    assert!(
        sys::create_key(Hive::CurrentUser, KEY),
        "não foi possível criar a chave de teste"
    );
    assert!(sys::write_string(
        Hive::CurrentUser,
        KEY,
        "DisplayName",
        APP_NAME
    ));
    assert!(sys::write_string(
        Hive::CurrentUser,
        KEY,
        "InstallLocation",
        &app.install_location
    ));
    assert!(sys::write_string(
        Hive::CurrentUser,
        KEY,
        "UninstallString",
        &app.uninstall_string
    ));
    // Uma entrada de inicialização apontando para a pasta entra no expurgo.
    let run_target = format!("{}\\app.exe --startup", app.install_location);
    assert!(sys::write_string(
        Hive::CurrentUser,
        RUN_KEY,
        RUN_VALUE,
        &run_target
    ));

    // A lista precisa enxergar a entrada criada.
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let (apps, _) = uninstall::list(&cancel);
    assert!(
        apps.iter().any(|item| item.name == APP_NAME),
        "a entrada de teste não apareceu na listagem"
    );

    let traces = uninstall::scan_traces(&app);
    println!(
        "sobras: {} chave(s), {} pasta(s), {} atalho(s), {} inicialização(ões)",
        traces.keys.len(),
        traces.dirs.len(),
        traces.shortcuts.len(),
        traces.run_values.len()
    );
    assert!(traces.keys.iter().any(|(_, key)| key == KEY));
    assert!(!traces.dirs.is_empty(), "a pasta de instalação não foi vista");
    assert!(
        traces.run_values.iter().any(|(_, key, name)| {
            key == RUN_KEY && name == RUN_VALUE
        }),
        "a entrada de inicialização não foi vista"
    );

    let job = Job::new();
    let (tx, rx) = mpsc::channel();
    let app_for_job = app.clone();
    let traces_for_job = traces.clone();
    job.run(move |reporter| {
        let report = uninstall::purge(&app_for_job, &traces_for_job, reporter);
        let _ = tx.send(report);
    });
    let report = rx
        .recv_timeout(Duration::from_secs(120))
        .expect("a remoção não terminou");

    println!(
        "chaves={} pastas={} arquivos={} falhas={} backup={}",
        report.keys, report.dirs, report.files, report.failed, report.backup_dir
    );
    assert!(report.keys >= 1, "a chave não foi removida");
    assert!(report.dirs >= 1, "a pasta não foi removida");
    assert!(!sys::key_exists(Hive::CurrentUser, KEY), "chave permaneceu");
    assert_eq!(report.run_values, 1, "a inicialização não foi removida");
    assert!(
        sys::read_string(Hive::CurrentUser, RUN_KEY, RUN_VALUE).is_none(),
        "valor de Run permaneceu"
    );
    assert!(
        !sys::local_app_data().join("VoidCleanerTestApp").exists(),
        "pasta permaneceu"
    );

    let backup = std::path::PathBuf::from(&report.backup_dir);
    assert!(backup.join("manifest.json").exists(), "manifesto ausente");
    let reg_files = std::fs::read_dir(&backup)
        .map(|read| {
            read.flatten()
                .filter(|entry| {
                    entry
                        .path()
                        .extension()
                        .map(|ext| ext.eq_ignore_ascii_case("reg"))
                        .unwrap_or(false)
                })
                .count()
        })
        .unwrap_or(0);
    assert!(reg_files >= 1, "nenhum .reg exportado em {backup:?}");

    cleanup();
}
