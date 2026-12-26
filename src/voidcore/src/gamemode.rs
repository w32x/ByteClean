// idioma: Rust 2021, arquivo: gamemode.rs, runtime: Windows 11, alvo: voidcore
//! Modo Jogo: aplica ajustes temporários e guarda o estado original para reverter.

use crate::job::Reporter;
use crate::sys::{self, Hive};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ServiceSnapshot {
    name: String,
    start_type: u32,
    was_running: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct Snapshot {
    services: Vec<ServiceSnapshot>,
    power_plan: Option<String>,
    game_dvr: Option<u32>,
    app_capture: Option<u32>,
    timer_resolution: bool,
    purge_done: bool,
}

fn slot() -> &'static Mutex<Option<Snapshot>> {
    static SLOT: OnceLock<Mutex<Option<Snapshot>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

const GAME_SERVICES: [&str; 3] = ["DiagTrack", "SysMain", "WSearch"];

fn active_power_plan() -> Option<String> {
    let text = sys::command_output("powercfg.exe", &["/getactivescheme"]);
    let start = text.find("GUID:")?;
    let rest = &text[start + 5..];
    let guid = rest.split_whitespace().next()?.trim();
    Some(guid.trim_end_matches(')').to_string())
}

pub fn is_active() -> bool {
    slot().lock().map(|s| s.is_some()).unwrap_or(false)
}

pub fn status_line() -> String {
    if is_active() {
        "Ativo · ajustes temporários aplicados".to_string()
    } else {
        "Inativo".to_string()
    }
}

#[cfg(windows)]
fn set_timer_resolution(enable: bool) -> bool {
    type NtSetTimerResolutionFn = unsafe extern "system" fn(u32, u8, *mut u32) -> i32;
    unsafe {
        let ntdll = windows_sys::Win32::System::LibraryLoader::LoadLibraryW(sys::wide("ntdll.dll").as_ptr());
        if ntdll.is_null() {
            return false;
        }
        let proc = windows_sys::Win32::System::LibraryLoader::GetProcAddress(
            ntdll,
            c"NtSetTimerResolution".as_ptr() as *const u8,
        );
        if proc.is_none() {
            return false;
        }
        let func: NtSetTimerResolutionFn = std::mem::transmute(proc);
        let mut actual: u32 = 0;
        // 5000 unidades de 100ns = 0,5 ms
        func(5000, if enable { 1 } else { 0 }, &mut actual) >= 0
    }
}

#[cfg(not(windows))]
fn set_timer_resolution(_enable: bool) -> bool {
    false
}

pub fn activate(reporter: &Reporter) -> Result<(), String> {
    if is_active() {
        return Ok(());
    }
    let mut snap = Snapshot::default();

    reporter.set(0.1, "Parando serviços de segundo plano");
    for (index, service) in GAME_SERVICES.iter().enumerate() {
        let start_type = sys::service_start_type(service).unwrap_or(3);
        let state = sys::service_state(service);
        let was_running = state.contains("RUNNING");
        if was_running {
            sys::service_control(service, "stop");
        }
        snap.services.push(ServiceSnapshot {
            name: service.to_string(),
            start_type,
            was_running,
        });
        reporter.set(
            0.1 + 0.2 * (index as f32 / GAME_SERVICES.len() as f32),
            format!("Serviço {service} ajustado"),
        );
    }

    reporter.set(0.4, "Aplicando plano de energia de alto desempenho");
    if let Some(previous) = active_power_plan() {
        snap.power_plan = Some(previous);
        sys::run(
            "powercfg.exe",
            &["/setactive", "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"],
        )
        .ok();
    }

    reporter.set(0.55, "Desligando captura em segundo plano");
    snap.game_dvr = sys::read_dword(Hive::CurrentUser, "System\\GameConfigStore", "GameDVR_Enabled");
    sys::write_dword(Hive::CurrentUser, "System\\GameConfigStore", "GameDVR_Enabled", 0);
    snap.app_capture = sys::read_dword(
        Hive::CurrentUser,
        "Software\\Microsoft\\Windows\\CurrentVersion\\GameDVR",
        "AppCaptureEnabled",
    );
    sys::write_dword(
        Hive::CurrentUser,
        "Software\\Microsoft\\Windows\\CurrentVersion\\GameDVR",
        "AppCaptureEnabled",
        0,
    );

    reporter.set(0.7, "Liberando memória em cache");
    let purged = sys::purge_standby_list();
    sys::empty_working_sets();
    snap.purge_done = purged;

    reporter.set(0.9, "Ajustando resolução do timer");
    snap.timer_resolution = set_timer_resolution(true);

    if let Ok(mut guard) = slot().lock() {
        *guard = Some(snap);
    }
    reporter.set(1.0, "Modo Jogo ativo");
    Ok(())
}

pub fn deactivate(reporter: &Reporter) -> Result<(), String> {
    let snapshot = slot()
        .lock()
        .map_err(|_| "estado do modo jogo corrompido".to_string())?
        .take();
    let Some(snap) = snapshot else {
        return Ok(());
    };

    reporter.set(0.1, "Restaurando serviços");
    for (index, service) in snap.services.iter().enumerate() {
        sys::service_set_start_type(&service.name, service.start_type);
        if service.was_running {
            sys::service_control(&service.name, "start");
        }
        reporter.set(
            0.1 + 0.3 * (index as f32 / snap.services.len().max(1) as f32),
            format!("Serviço {} restaurado", service.name),
        );
    }

    reporter.set(0.5, "Restaurando plano de energia");
    if let Some(plan) = &snap.power_plan {
        sys::run("powercfg.exe", &["/setactive", plan]).ok();
    }

    reporter.set(0.7, "Restaurando captura do Game Bar");
    if let Some(value) = snap.game_dvr {
        sys::write_dword(
            Hive::CurrentUser,
            "System\\GameConfigStore",
            "GameDVR_Enabled",
            value,
        );
    }
    if let Some(value) = snap.app_capture {
        sys::write_dword(
            Hive::CurrentUser,
            "Software\\Microsoft\\Windows\\CurrentVersion\\GameDVR",
            "AppCaptureEnabled",
            value,
        );
    }

    if snap.timer_resolution {
        set_timer_resolution(false);
    }

    reporter.set(1.0, "Modo Jogo desativado");
    Ok(())
}

/// Libera memória avulsa, sem entrar no modo jogo completo.
pub fn purge_memory() -> (bool, bool) {
    let standby = sys::purge_standby_list();
    let working = sys::empty_working_sets();
    (standby, working)
}
