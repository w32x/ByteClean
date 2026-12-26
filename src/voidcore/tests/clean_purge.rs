// idioma: Rust 2021, arquivo: clean_purge.rs, runtime: Windows 11, alvo: voidcore
//! Limpeza de ponta a ponta num alvo falso: mede, apaga e confere o que sobrou.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::Duration;
use voidcore::cleanup::{self, CleanCategory, CleanItem};
use voidcore::job::Job;

fn build_target(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("voidcleaner_clean_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).expect("criar alvo");
    std::fs::write(dir.join("grande.bin"), vec![7u8; 1024 * 1024]).expect("arquivo grande");
    std::fs::write(dir.join("sub\\pequeno.txt"), b"conteudo").expect("arquivo pequeno");
    // Readonly é o bloqueio mais comum: a limpeza precisa limpar o atributo.
    let readonly = dir.join("sub\\travado.dat");
    std::fs::write(&readonly, vec![3u8; 64 * 1024]).expect("arquivo readonly");
    let mut perms = std::fs::metadata(&readonly).expect("meta").permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&readonly, perms).expect("readonly");
    dir
}

fn item_for(dir: &PathBuf) -> CleanItem {
    let cancel = AtomicBool::new(false);
    let (bytes, files) = voidcore::sys::dir_size(dir, &cancel);
    assert!(bytes >= 1024 * 1024, "o alvo de teste não foi medido");
    CleanItem {
        target_id: "teste".to_string(),
        name: "Alvo de teste".to_string(),
        detail: String::new(),
        category: CleanCategory::Temp,
        bytes,
        files,
        paths: vec![dir.clone()],
        traces: Vec::new(),
        empty_recycle_bin: false,
    }
}

#[test]
fn limpa_e_confere_o_que_sobrou() {
    let dir = build_target("purge");
    let item = item_for(&dir);

    let job = Job::new();
    let (tx, rx) = mpsc::channel();
    job.run(move |reporter| {
        let cancel = AtomicBool::new(false);
        let report = cleanup::clean(&[item], reporter, &cancel);
        let _ = tx.send(report);
    });
    let report = rx
        .recv_timeout(Duration::from_secs(60))
        .expect("a limpeza não terminou");

    println!(
        "liberado={} arquivos={} falhas={} sem_permissao={} restante={}",
        report.bytes, report.files, report.failed, report.denied, report.remaining_bytes
    );
    assert!(report.failed == 0, "arquivo travado no alvo de teste");
    assert!(report.pending == 0, "nada deveria ir para o boot");
    assert!(report.bytes >= 1024 * 1024, "o espaço liberado não foi contado");
    assert_eq!(report.remaining_bytes, 0, "sobrou arquivo no alvo");
    assert_eq!(report.remaining_files, 0, "sobrou arquivo no alvo");
    let left: Vec<_> = std::fs::read_dir(&dir)
        .map(|read| read.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "pasta não ficou vazia: {left:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn alvo_inexistente_nao_inventa_numero() {
    let dir = std::env::temp_dir().join("voidcleaner_clean_ausente");
    let _ = std::fs::remove_dir_all(&dir);
    let item = CleanItem {
        target_id: "ausente".to_string(),
        name: "Ausente".to_string(),
        detail: String::new(),
        category: CleanCategory::Temp,
        bytes: 0,
        files: 0,
        paths: vec![dir],
        traces: Vec::new(),
        empty_recycle_bin: false,
    };
    let job = Job::new();
    let (tx, rx) = mpsc::channel();
    job.run(move |reporter| {
        let cancel = AtomicBool::new(false);
        let report = cleanup::clean(&[item], reporter, &cancel);
        let _ = tx.send(report);
    });
    let report = rx
        .recv_timeout(Duration::from_secs(30))
        .expect("a limpeza não terminou");
    assert_eq!(report.bytes, 0);
    assert_eq!(report.remaining_bytes, 0);
    assert_eq!(report.failed, 0);
}
