// idioma: Rust 2021, arquivo: build.rs, runtime: Windows 11, alvo: voidcleaner
//! Manifesto que obriga o Windows a elevar o ByteClean antes de abrir a janela
//! (BYTECLEAN_TESTE_SEM_ADMIN=1 gera uma copia asInvoker so para captura
//! visual), e o icone do executavel (assets/icon.ico), o mesmo da janela.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=BYTECLEAN_TESTE_SEM_ADMIN");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    // O build normal pede elevacao. Uma copia de teste visual pode sair sem
    // UAC com BYTECLEAN_TESTE_SEM_ADMIN=1.
    let elevacao = if env::var("BYTECLEAN_TESTE_SEM_ADMIN").is_ok() {
        "asInvoker"
    } else {
        "requireAdministrator"
    };
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let manifesto = out.join("byteclean.manifest");
    let rc = out.join("byteclean.rc");
    let icone = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join("icon.ico");
    fs::write(&manifesto, MANIFESTO.replace("{{ELEVACAO}}", elevacao)).expect("gravar manifesto");
    let manifest_path = manifesto.to_string_lossy().replace('\\', "/");
    let icone_path = icone.to_string_lossy().replace('\\', "/");
    fs::write(
        &rc,
        format!("1 24 \"{manifest_path}\"\n1 ICON \"{icone_path}\"\n"),
    )
    .expect("gravar rc");
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_required()
        .expect("nao foi possivel embutir manifesto e icone");
}

const MANIFESTO: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="ByteClean" version="1.0.0.0" processorArchitecture="*"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="{{ELEVACAO}}" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;
