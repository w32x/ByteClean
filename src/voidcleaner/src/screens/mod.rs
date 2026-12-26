// idioma: Rust 2024, arquivo: mod.rs, runtime: desktop (egui), alvo: voidcleaner
//! As telas. Cada uma guarda o próprio estado e roda o trabalho pesado em
//! thread própria, ligada no mesmo motor (`voidcore`).

pub mod cleaner;
pub mod common;
pub mod network;
pub mod performance;
pub mod privacy;
pub mod programs;
pub mod security;
pub mod storage;
pub mod tweaks;
pub mod updates;

pub use cleaner::Cleaner;
pub use network::Network;
pub use performance::Performance;
pub use privacy::Privacy;
pub use programs::Programs;
pub use security::Security;
pub use storage::Storage;
pub use tweaks::Tweaks;
pub use updates::Updates;
