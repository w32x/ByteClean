// idioma: Rust 2021, arquivo: uninstall_list.rs, runtime: Windows 11, alvo: voidcore
//! Enumeração real: a lista precisa sair sem duplicatas e com nome em todas as
//! entradas. Nada é desinstalado aqui.

use std::collections::HashSet;
use std::sync::atomic::AtomicBool;

#[test]
fn lista_programas_instalados() {
    let cancel = AtomicBool::new(false);
    let started = std::time::Instant::now();
    let (apps, errors) = voidcore::uninstall::list(&cancel);
    println!(
        "{} programa(s) em {:?} · avisos: {:?}",
        apps.len(),
        started.elapsed(),
        errors
    );
    for app in apps.iter().take(12) {
        println!(
            "{:<44} {:<22} {:>10} {}",
            app.name.chars().take(42).collect::<String>(),
            app.publisher.chars().take(20).collect::<String>(),
            voidcore::sys::format_bytes(app.size_bytes),
            app.kind.label()
        );
    }
    assert!(apps.len() > 5, "poucas entradas: {}", apps.len());
    assert!(apps.iter().all(|app| !app.name.is_empty()));

    let mut ids = HashSet::new();
    for app in &apps {
        assert!(ids.insert(app.id.clone()), "id repetido: {}", app.id);
    }
    assert!(
        apps.iter().any(|app| !app.uninstall_string.is_empty()),
        "nenhuma entrada com comando de desinstalação"
    );
}
