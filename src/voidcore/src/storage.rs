// idioma: Rust 2021, arquivo: storage.rs, runtime: Windows 11, alvo: voidcore
//! Armazenamento: duplicados, arquivos grandes, pastas vazias e triturador seguro.

use crate::job::Reporter;
use crate::sys;
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub path: PathBuf,
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct DuplicateGroup {
    pub hash: String,
    pub bytes_each: u64,
    pub files: Vec<PathBuf>,
    pub wasted: u64,
}

#[derive(Clone, Debug, Default)]
pub struct ShredReport {
    pub files: u64,
    pub bytes: u64,
    pub errors: Vec<String>,
}

fn collect_files(roots: &[PathBuf], cancel: &AtomicBool) -> Vec<(u64, PathBuf)> {
    let mut out = Vec::new();
    for root in roots {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if root.is_file() {
            if let Ok(meta) = root.metadata() {
                out.push((meta.len(), root.clone()));
            }
            continue;
        }
        for entry in walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                out.push((meta.len(), entry.path().to_path_buf()));
            }
            if out.len() > 400_000 {
                return out;
            }
        }
    }
    out
}

fn hash_file(path: &Path, limit: Option<u64>) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut remaining = limit.unwrap_or(u64::MAX);
    loop {
        if remaining == 0 {
            break;
        }
        let want = buffer.len().min(remaining as usize);
        let read = file.read(&mut buffer[..want]).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        remaining = remaining.saturating_sub(read as u64);
    }
    Some(format!("{:x}", hasher.finalize()))
}

/// Duplicados reais: tamanho → hash do cabeçalho → hash completo.
pub fn find_duplicates(
    roots: &[PathBuf],
    min_size: u64,
    reporter: &Reporter,
    cancel: &AtomicBool,
) -> Vec<DuplicateGroup> {
    reporter.set(0.02, "Enumerando arquivos");
    let files = collect_files(roots, cancel);
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for (size, path) in files {
        if size < min_size.max(1) {
            continue;
        }
        by_size.entry(size).or_default().push(path);
    }

    let candidates: Vec<(u64, Vec<PathBuf>)> = by_size
        .into_iter()
        .filter(|(_, paths)| paths.len() > 1)
        .collect();
    let total = candidates.len().max(1);
    let mut groups = Vec::new();

    for (index, (size, paths)) in candidates.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        reporter.step(index, total, format!("Comparando {} arquivo(s)", paths.len()));
        let heads: Vec<(String, PathBuf)> = paths
            .par_iter()
            .filter_map(|path| hash_file(path, Some(64 * 1024)).map(|hash| (hash, path.clone())))
            .collect();
        let mut by_head: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for (head, path) in heads {
            by_head.entry(head).or_default().push(path);
        }
        for (_head, mut same_head) in by_head {
            if same_head.len() < 2 || cancel.load(Ordering::Relaxed) {
                continue;
            }
            let full: Vec<(String, PathBuf)> = same_head
                .par_iter()
                .filter_map(|path| hash_file(path, None).map(|hash| (hash, path.clone())))
                .collect();
            let mut by_full: HashMap<String, Vec<PathBuf>> = HashMap::new();
            for (hash, path) in full {
                by_full.entry(hash).or_default().push(path);
            }
            for (hash, mut paths) in by_full {
                if paths.len() < 2 {
                    continue;
                }
                paths.sort();
                let wasted = size.saturating_mul(paths.len() as u64 - 1);
                groups.push(DuplicateGroup {
                    hash,
                    bytes_each: size,
                    files: paths,
                    wasted,
                });
            }
            same_head.clear();
        }
    }

    groups.sort_by(|a, b| b.wasted.cmp(&a.wasted));
    reporter.set(1.0, format!("{} grupo(s) duplicado(s)", groups.len()));
    groups
}

pub fn find_large(
    roots: &[PathBuf],
    min_bytes: u64,
    limit: usize,
    reporter: &Reporter,
    cancel: &AtomicBool,
) -> Vec<FileEntry> {
    reporter.set(0.05, "Enumerando arquivos");
    let files = collect_files(roots, cancel);
    let mut entries: Vec<FileEntry> = files
        .into_iter()
        .filter(|(size, _)| *size >= min_bytes)
        .map(|(bytes, path)| FileEntry { path, bytes })
        .collect();
    entries.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    entries.truncate(limit.max(1));
    reporter.set(1.0, format!("{} arquivo(s) grande(s)", entries.len()));
    entries
}

pub fn find_empty_dirs(
    roots: &[PathBuf],
    reporter: &Reporter,
    cancel: &AtomicBool,
) -> Vec<PathBuf> {
    let mut empty = Vec::new();
    let total = roots.len().max(1);
    for (index, root) in roots.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        reporter.step(index, total, format!("Varrendo {}", root.display()));
        for entry in walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if !entry.file_type().is_dir() || entry.depth() == 0 {
                continue;
            }
            let is_empty = std::fs::read_dir(entry.path())
                .map(|mut read| read.next().is_none())
                .unwrap_or(false);
            if is_empty {
                empty.push(entry.path().to_path_buf());
            }
        }
    }
    reporter.set(1.0, format!("{} pasta(s) vazia(s)", empty.len()));
    empty
}

/// Remove de baixo para cima, confirmando que ainda estão vazias.
pub fn delete_empty_dirs(dirs: &[PathBuf]) -> (usize, u64) {
    let mut sorted = dirs.to_vec();
    sorted.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    let mut removed = 0usize;
    let mut bytes = 0u64;
    for dir in sorted {
        let is_empty = std::fs::read_dir(&dir)
            .map(|mut read| read.next().is_none())
            .unwrap_or(false);
        if is_empty && std::fs::remove_dir(&dir).is_ok() {
            removed += 1;
            bytes = bytes.saturating_add(0);
        }
    }
    (removed, bytes)
}

fn next_random(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

fn overwrite_file(path: &Path, passes: u8, state: &mut u64) -> std::io::Result<u64> {
    let meta = std::fs::metadata(path)?;
    let len = meta.len();
    if len == 0 {
        return Ok(0);
    }
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    let mut buffer = vec![0u8; 1024 * 1024];
    for pass in 0..passes {
        file.seek(SeekFrom::Start(0))?;
        let mut remaining = len;
        while remaining > 0 {
            let chunk = buffer.len().min(remaining as usize);
            match pass % 3 {
                0 => {
                    for slot in buffer[..chunk].iter_mut() {
                        *slot = (next_random(state) & 0xFF) as u8;
                    }
                }
                1 => {
                    for slot in buffer[..chunk].iter_mut() {
                        *slot = 0x00;
                    }
                }
                _ => {
                    for slot in buffer[..chunk].iter_mut() {
                        *slot = 0xFF;
                    }
                }
            }
            file.write_all(&buffer[..chunk])?;
            remaining -= chunk as u64;
        }
        file.flush()?;
        file.sync_all()?;
    }
    file.set_len(0)?;
    file.sync_all()?;
    drop(file);

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let random_name = format!("{:016x}.void", next_random(state));
    let renamed = parent.join(random_name);
    let final_path = match std::fs::rename(path, &renamed) {
        Ok(_) => renamed,
        Err(_) => path.to_path_buf(),
    };
    std::fs::remove_file(&final_path)?;
    Ok(len)
}

#[cfg(windows)]
fn clear_readonly(path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        windows_sys::Win32::Storage::FileSystem::SetFileAttributesW(wide.as_ptr(), 0x80);
    }
}

#[cfg(not(windows))]
fn clear_readonly(_path: &Path) {}

/// Tritura arquivos e pastas: sobrescreve, sincroniza, renomeia e apaga.
pub fn shred(paths: &[PathBuf], passes: u8, reporter: &Reporter, cancel: &AtomicBool) -> ShredReport {
    let mut report = ShredReport::default();
    let mut state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64 | 1)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mut files: Vec<PathBuf> = Vec::new();
    for path in paths {
        if path.is_dir() {
            for entry in walkdir::WalkDir::new(path)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if entry.file_type().is_file() {
                    files.push(entry.path().to_path_buf());
                }
            }
        } else if path.is_file() {
            files.push(path.clone());
        }
    }
    let total = files.len().max(1);
    for (index, file) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        reporter.step(
            index,
            total,
            format!("Triturando {}", file.file_name().unwrap_or_default().to_string_lossy()),
        );
        clear_readonly(file);
        match overwrite_file(file, passes.clamp(1, 7), &mut state) {
            Ok(bytes) => {
                report.files += 1;
                report.bytes = report.bytes.saturating_add(bytes);
            }
            Err(err) => report.errors.push(format!("{}: {err}", file.display())),
        }
    }
    for path in paths {
        if path.is_dir() {
            let _ = std::fs::remove_dir_all(path);
        }
    }
    reporter.set(1.0, format!("{} arquivo(s) destruído(s)", report.files));
    report
}

/// Espaço por unidade, para o painel de armazenamento.
pub fn drives() -> Vec<(String, u64, u64)> {
    let mut out = Vec::new();
    for letter in b'C'..=b'Z' {
        let root = format!("{}:\\", letter as char);
        let path = PathBuf::from(&root);
        if !path.exists() {
            continue;
        }
        let (free, total) = sys::disk_space(&path);
        if total > 0 {
            out.push((root, free, total));
        }
    }
    out
}
