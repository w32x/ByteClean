// idioma: Rust 2021, arquivo: tweaks_roundtrip.rs, runtime: Windows 11, alvo: voidcore
//! Ida e volta do motor de ajustes num valor HKCU real: aplica, confere o estado
//! e devolve o original pelo backup. Não toca em nada que exija elevação.

#[test]
fn aplica_e_reverte_taskbar_left() {
    use voidcore::sys::{self, Hive};
    use voidcore::tweaks;

    let items = tweaks::catalog();
    let index = items
        .iter()
        .position(|item| item.id == "taskbar_left")
        .expect("ajuste ausente");
    let item = &items[index];
    let key = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced";
    let original = sys::read_dword(Hive::CurrentUser, key, "TaskbarAl");

    assert!(tweaks::apply_one(item), "apply_one retornou falso");
    assert_eq!(sys::read_dword(Hive::CurrentUser, key, "TaskbarAl"), Some(0));
    assert!(tweaks::applied_states(&items)[index], "estado não marcou aplicado");

    assert!(tweaks::revert_one(item), "revert_one retornou falso");
    assert_eq!(
        sys::read_dword(Hive::CurrentUser, key, "TaskbarAl"),
        original,
        "revert não devolveu o valor original"
    );
}
