// idioma: Rust 2021, arquivo: build.rs, runtime: Windows 11, alvo: voidcore
//! Embute a toolchain que compilou o binário.
//!
//! O catálogo de limpeza oferece as toolchains do rustup que estão fora de uso, mas
//! nunca pode oferecer a ferramenta que compilou o próprio limpador — o próximo build
//! do usuário quebraria. `RUSTUP_TOOLCHAIN` é definido pelo rustup em toda invocação
//! de cargo, inclusive quando a versão vem de um `rust-toolchain.toml`.

use std::env;

fn main() {
    println!("cargo:rerun-if-env-changed=RUSTUP_TOOLCHAIN");
    println!("cargo:rerun-if-env-changed=RUSTC");

    let toolchain = env::var("RUSTUP_TOOLCHAIN").unwrap_or_default();
    println!("cargo:rustc-env=VOIDCLEANER_BUILD_TOOLCHAIN={toolchain}");
}
