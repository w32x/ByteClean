// idioma: Rust 2021, arquivo: lib.rs, runtime: Windows 11, alvo: voidcore
pub mod bloatware;
pub mod cleanup;
pub mod ctxmenu;
pub mod gamebar;
pub mod gamemode;
pub mod hardware;
pub mod job;
pub mod net;
pub mod registry;
pub mod scanner;
pub mod startapps;
pub mod startup;
pub mod storage;
pub mod sys;
pub mod task;
pub mod telemetry;
pub mod tweaks;
pub mod uninstall;
pub mod updates;
pub mod vendor;
pub mod yara;

/// Resumo do ambiente, usado pelo cabeçalho da interface.
pub fn environment_banner() -> String {
    let admin = if sys::is_admin() {
        "administrador"
    } else {
        "usuário padrão"
    };
    format!("Windows 11 · {admin}")
}
