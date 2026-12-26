// idioma: Rust 2021, arquivo: scanner.rs, runtime: Windows 11, alvo: voidcore
//! Scanner de malware: regras YARA + heurística de PE, scripts e indicadores.

use crate::job::Reporter;
use crate::sys;
use crate::yara::{self, Rule, Severity};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
const READ_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Finding {
    pub path: String,
    pub rule: String,
    pub severity: Severity,
    pub description: String,
    pub details: Vec<String>,
    pub score: u32,
}

#[derive(Clone, Debug, Default)]
pub struct ScanStats {
    pub files: u64,
    pub bytes: u64,
    pub skipped: u64,
}

#[derive(Clone, Debug, Default)]
pub struct ScanReport {
    pub findings: Vec<Finding>,
    pub stats: ScanStats,
    pub errors: Vec<String>,
    pub rules_loaded: usize,
    pub cancelled: bool,
}

impl ScanReport {
    pub fn worst(&self) -> Severity {
        self.findings
            .iter()
            .map(|f| f.severity)
            .max_by_key(|s| match s {
                Severity::Low => 0,
                Severity::Medium => 1,
                Severity::High => 2,
                Severity::Critical => 3,
            })
            .unwrap_or(Severity::Low)
    }
}

pub const DEFAULT_RULES: &str = include_str!("../rules/default.yar");

pub fn ensure_default_rules() -> PathBuf {
    let dir = sys::rules_dir();
    let path = dir.join("default.yar");
    if !path.exists() {
        let _ = std::fs::write(&path, DEFAULT_RULES);
    }
    path
}

pub fn load_all_rules() -> (Vec<Rule>, Vec<String>) {
    ensure_default_rules();
    let (rules, errors) = yara::load_rules(&sys::rules_dir());
    (rules, errors)
}

fn is_skippable(path: &Path) -> bool {
    let text = path.to_string_lossy().to_lowercase();
    [
        "\\windows\\winsxs\\",
        "\\windows\\servicing\\",
        "\\system volume information\\",
        "\\$recycle.bin\\",
        "\\windows\\assembly\\",
        "\\windows\\installer\\",
    ]
    .iter()
    .any(|token| text.contains(token))
}

fn should_scan_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower.ends_with(".tmp") || lower.ends_with(".log") {
        return false;
    }
    true
}

pub fn scan_targets(
    targets: &[PathBuf],
    reporter: &Reporter,
    cancel: &AtomicBool,
) -> ScanReport {
    let (rules, rule_errors) = load_all_rules();
    let mut report = ScanReport {
        rules_loaded: rules.len(),
        errors: rule_errors,
        ..Default::default()
    };

    let mut files: Vec<PathBuf> = Vec::new();
    for target in targets {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        if target.is_file() {
            files.push(target.clone());
        } else if target.is_dir() {
            reporter.set(0.02, format!("Enumerando {}", target.display()));
            for entry in walkdir::WalkDir::new(target)
                .follow_links(false)
                .into_iter()
                .filter_entry(|e| !is_skippable(e.path()))
            {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(entry) = entry else { continue };
                if !entry.file_type().is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if !should_scan_name(&name) {
                    continue;
                }
                files.push(entry.path().to_path_buf());
                if files.len() >= 200_000 {
                    report
                        .errors
                        .push("limite de 200.000 arquivos atingido".into());
                    break;
                }
            }
        }
    }

    let total = files.len().max(1);
    let mut seen: HashSet<String> = HashSet::new();

    for (index, path) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        if index % 24 == 0 {
            reporter.step(
                index,
                total,
                format!("Analisando {}", path.file_name().unwrap_or_default().to_string_lossy()),
            );
        }
        let Ok(meta) = std::fs::metadata(path) else {
            report.stats.skipped += 1;
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if meta.len() > MAX_FILE_BYTES {
            report.stats.skipped += 1;
            continue;
        }
        let Ok(data) = std::fs::read(path) else {
            report.stats.skipped += 1;
            continue;
        };
        report.stats.files += 1;
        report.stats.bytes = report.stats.bytes.saturating_add(meta.len());

        let sample = if data.len() > READ_LIMIT {
            &data[..READ_LIMIT]
        } else {
            &data[..]
        };

        for result in yara::scan_buffer(&rules, sample) {
            let key = format!("{}|{}", path.display(), result.rule);
            if seen.insert(key) {
                report.findings.push(Finding {
                    path: path.to_string_lossy().to_string(),
                    rule: result.rule.clone(),
                    severity: result.severity,
                    description: result.description.clone(),
                    details: result.matches.clone(),
                    score: severity_score(result.severity),
                });
            }
        }

        for finding in heuristics(path, &data) {
            let key = format!("{}|{}", path.display(), finding.rule);
            if seen.insert(key) {
                report.findings.push(finding);
            }
        }
    }

    report.findings.sort_by(|a, b| b.score.cmp(&a.score));
    reporter.set(1.0, format!("{} achado(s)", report.findings.len()));
    report
}

fn severity_score(severity: Severity) -> u32 {
    match severity {
        Severity::Low => 10,
        Severity::Medium => 30,
        Severity::High => 60,
        Severity::Critical => 90,
    }
}

// ------------------------------------------------------------------ PE

#[derive(Clone, Debug)]
struct Section {
    name: String,
    virtual_address: u32,
    virtual_size: u32,
    raw_ptr: u32,
    raw_size: u32,
    characteristics: u32,
}

#[derive(Clone, Debug, Default)]
struct PeInfo {
    sections: Vec<Section>,
    imports: Vec<String>,
    timestamp: u32,
    has_signature: bool,
    overlay_bytes: u64,
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_u64(data: &[u8], offset: usize) -> Option<u64> {
    let bytes = data.get(offset..offset + 8)?;
    let mut buf = [0u8; 8];
    buf.copy_from_slice(bytes);
    Some(u64::from_le_bytes(buf))
}

fn c_string(data: &[u8], offset: usize) -> Option<String> {
    if offset >= data.len() {
        return None;
    }
    let end = data[offset..]
        .iter()
        .position(|b| *b == 0)
        .map(|p| offset + p)
        .unwrap_or(data.len());
    let slice = &data[offset..end];
    if slice.is_empty() || slice.len() > 256 {
        return None;
    }
    Some(String::from_utf8_lossy(slice).to_string())
}

fn parse_pe(data: &[u8]) -> Option<PeInfo> {
    if data.len() < 0x40 || &data[0..2] != b"MZ" {
        return None;
    }
    let lfanew = read_u32(data, 0x3C)? as usize;
    if data.get(lfanew..lfanew + 4)? != b"PE\0\0" {
        return None;
    }
    let coff = lfanew + 4;
    let nsections = read_u16(data, coff + 2)? as usize;
    let timestamp = read_u32(data, coff + 4)?;
    let size_optional = read_u16(data, coff + 16)? as usize;
    let optional = coff + 20;
    let magic = read_u16(data, optional)?;
    let (dir_offset, count_offset) = if magic == 0x20b {
        (optional + 112, optional + 108)
    } else {
        (optional + 96, optional + 92)
    };
    let num_dirs = read_u32(data, count_offset).unwrap_or(0) as usize;

    let section_table = optional + size_optional;
    let mut sections = Vec::new();
    for index in 0..nsections.min(96) {
        let base = section_table + index * 40;
        if base + 40 > data.len() {
            break;
        }
        let name_bytes = &data[base..base + 8];
        let end = name_bytes.iter().position(|b| *b == 0).unwrap_or(8);
        sections.push(Section {
            name: String::from_utf8_lossy(&name_bytes[..end]).to_string(),
            virtual_size: read_u32(data, base + 8)?,
            virtual_address: read_u32(data, base + 12)?,
            raw_size: read_u32(data, base + 16)?,
            raw_ptr: read_u32(data, base + 20)?,
            characteristics: read_u32(data, base + 36)?,
        });
    }

    let rva_to_offset = |rva: u32| -> Option<usize> {
        for section in &sections {
            let start = section.virtual_address;
            let size = section.virtual_size.max(section.raw_size);
            if rva >= start && rva < start.saturating_add(size) {
                let delta = rva - start;
                if delta < section.raw_size {
                    return Some(section.raw_ptr as usize + delta as usize);
                }
            }
        }
        if (rva as usize) < data.len() {
            Some(rva as usize)
        } else {
            None
        }
    };

    let import_rva = if num_dirs > 1 {
        read_u32(data, dir_offset + 8).unwrap_or(0)
    } else {
        0
    };
    let signature_size = if num_dirs > 4 {
        read_u32(data, dir_offset + 4 * 8 + 4).unwrap_or(0)
    } else {
        0
    };

    let mut imports = Vec::new();
    if import_rva != 0 {
        if let Some(mut cursor) = rva_to_offset(import_rva) {
            for _ in 0..256 {
                let Some(name_rva) = read_u32(data, cursor + 12) else {
                    break;
                };
                let Some(first_thunk) = read_u32(data, cursor + 16) else {
                    break;
                };
                let Some(original_thunk) = read_u32(data, cursor) else {
                    break;
                };
                if name_rva == 0 && first_thunk == 0 {
                    break;
                }
                if let Some(name_offset) = rva_to_offset(name_rva) {
                    if let Some(dll) = c_string(data, name_offset) {
                        imports.push(dll.to_lowercase());
                    }
                }
                let thunk_rva = if original_thunk != 0 {
                    original_thunk
                } else {
                    first_thunk
                };
                if let Some(thunk_offset) = rva_to_offset(thunk_rva) {
                    let is_64 = magic == 0x20b;
                    for slot in 0..512 {
                        let offset = thunk_offset + slot * if is_64 { 8 } else { 4 };
                        let value = if is_64 {
                            read_u64(data, offset).unwrap_or(0)
                        } else {
                            read_u32(data, offset).unwrap_or(0) as u64
                        };
                        if value == 0 {
                            break;
                        }
                        let ordinal_flag = if is_64 {
                            0x8000_0000_0000_0000
                        } else {
                            0x8000_0000
                        };
                        if value & ordinal_flag != 0 {
                            continue;
                        }
                        let name_rva = (value & 0x7FFF_FFFF) as u32;
                        if let Some(offset) = rva_to_offset(name_rva) {
                            if let Some(name) = c_string(data, offset + 2) {
                                imports.push(name.to_lowercase());
                            }
                        }
                    }
                }
                cursor += 20;
            }
        }
    }

    let raw_end = sections
        .iter()
        .map(|s| s.raw_ptr as u64 + s.raw_size as u64)
        .max()
        .unwrap_or(0);
    let overlay = (data.len() as u64).saturating_sub(raw_end);

    Some(PeInfo {
        sections,
        imports,
        timestamp,
        has_signature: signature_size > 0,
        overlay_bytes: overlay,
    })
}

fn entropy(bytes: &[u8]) -> f64 {
    if bytes.is_empty() {
        return 0.0;
    }
    let mut counts = [0u64; 256];
    for byte in bytes {
        counts[*byte as usize] += 1;
    }
    let len = bytes.len() as f64;
    let mut value = 0.0;
    for count in counts {
        if count > 0 {
            let p = count as f64 / len;
            value -= p * p.log2();
        }
    }
    value
}

fn has_all(imports: &[String], names: &[&str]) -> bool {
    names.iter().all(|name| imports.iter().any(|i| i == name))
}

fn heuristics(path: &Path, data: &[u8]) -> Vec<Finding> {
    let mut findings = Vec::new();
    let path_text = path.to_string_lossy().to_string();
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let lower_name = file_name.to_lowercase();
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    let mut push = |rule: &str, severity: Severity, description: &str, details: Vec<String>| {
        findings.push(Finding {
            path: path_text.clone(),
            rule: rule.to_string(),
            severity,
            description: description.to_string(),
            details,
            score: severity_score(severity),
        });
    };

    // extensão dupla: documento que na verdade é executável
    let double_ext = [
        ".pdf.exe", ".jpg.exe", ".jpeg.exe", ".png.exe", ".doc.exe", ".docx.exe",
        ".xls.exe", ".txt.exe", ".mp4.exe", ".zip.exe",
    ];
    if double_ext.iter().any(|ext| lower_name.ends_with(ext)) {
        push(
            "Heuristica.ExtensaoDupla",
            Severity::High,
            "Executável disfarçado de documento",
            vec![format!("nome: {file_name}")],
        );
    }

    // assinatura PE
    if data.len() > 2 && &data[0..2] == b"MZ" {
        if let Some(pe) = parse_pe(data) {
            let full_entropy = entropy(&data[..data.len().min(1024 * 1024)]);
            let packed_sections: Vec<&Section> = pe
                .sections
                .iter()
                .filter(|s| {
                    if s.raw_ptr as usize >= data.len() {
                        return false;
                    }
                    let end = (s.raw_ptr as usize + s.raw_size as usize).min(data.len());
                    let raw = &data[s.raw_ptr as usize..end];
                    s.raw_size > 0 && entropy(raw) > 7.2
                })
                .collect();

            if !packed_sections.is_empty() || full_entropy > 7.35 {
                let names: Vec<String> = packed_sections
                    .iter()
                    .map(|s| format!("{} (entropia alta)", s.name))
                    .collect();
                push(
                    "Heuristica.PE.Empacotado",
                    Severity::Medium,
                    "Binário empacotado ou criptografado",
                    if names.is_empty() {
                        vec![format!("entropia global {full_entropy:.2}")]
                    } else {
                        names
                    },
                );
            }

            let suspicious_names = ["upx0", "upx1", "upx2", ".aspack", ".packed", "mpress1", ".themida"];
            let packed_by_name: Vec<String> = pe
                .sections
                .iter()
                .filter(|s| {
                    let lower = s.name.to_lowercase();
                    suspicious_names.iter().any(|n| lower.contains(n))
                })
                .map(|s| s.name.clone())
                .collect();
            if !packed_by_name.is_empty() {
                push(
                    "Heuristica.PE.PackerConhecido",
                    Severity::High,
                    "Seção de packer conhecido",
                    packed_by_name,
                );
            }

            let wx_sections: Vec<String> = pe
                .sections
                .iter()
                .filter(|s| s.characteristics & 0x2000_0000 != 0 && s.characteristics & 0x8000_0000 != 0)
                .map(|s| s.name.clone())
                .collect();
            if !wx_sections.is_empty() {
                push(
                    "Heuristica.PE.SecaoRWX",
                    Severity::High,
                    "Seção gravável e executável (shellcode)",
                    wx_sections,
                );
            }

            if pe.imports.len() <= 4 && data.len() > 64 * 1024 {
                push(
                    "Heuristica.PE.ImportacaoMinima",
                    Severity::Medium,
                    "Pouquíssimas importações em binário grande",
                    vec![format!("{} importações", pe.imports.len())],
                );
            }

            let injection = has_all(
                &pe.imports,
                &["virtualallocex", "writeprocessmemory", "createremotethread"],
            );
            if injection {
                push(
                    "Heuristica.PE.InjecaoRemota",
                    Severity::Critical,
                    "Combinação clássica de injeção de código",
                    vec!["VirtualAllocEx + WriteProcessMemory + CreateRemoteThread".into()],
                );
            }

            let keylogger = has_all(&pe.imports, &["setwindowshookexa", "getasynckeystate"]);
            if keylogger || has_all(&pe.imports, &["setwindowshookexw", "getasynckeystate"]) {
                push(
                    "Heuristica.PE.Keylogger",
                    Severity::Critical,
                    "Gancho de teclado com leitura de estado de teclas",
                    vec!["SetWindowsHookEx + GetAsyncKeyState".into()],
                );
            }

            let downloader = has_all(&pe.imports, &["urldownloadtofilea", "winexec"]);
            if downloader || has_all(&pe.imports, &["urldownloadtofilew", "winexec"]) {
                push(
                    "Heuristica.PE.Downloader",
                    Severity::High,
                    "Download e execução direta",
                    vec!["URLDownloadToFile + WinExec".into()],
                );
            }

            let anti_debug = has_all(
                &pe.imports,
                &["isdebuggerpresent", "checkremotedebuggerpresent"],
            );
            if anti_debug {
                push(
                    "Heuristica.PE.AntiDebug",
                    Severity::Medium,
                    "Verificações de depuração",
                    vec!["IsDebuggerPresent + CheckRemoteDebuggerPresent".into()],
                );
            }

            let credential = has_all(&pe.imports, &["minidumpwritedump", "openprocess"]);
            if credential {
                push(
                    "Heuristica.PE.Credencial",
                    Severity::Critical,
                    "Padrão de dump de credenciais (LSASS)",
                    vec!["MiniDumpWriteDump + OpenProcess".into()],
                );
            }

            if pe.overlay_bytes > 1024 * 1024 && full_entropy > 7.2 {
                push(
                    "Heuristica.PE.Overlay",
                    Severity::Medium,
                    "Grande anexo no fim do PE (payload embutido)",
                    vec![format!("{} bytes de overlay", pe.overlay_bytes)],
                );
            }

            if pe.timestamp == 0 {
                push(
                    "Heuristica.PE.TimestampZero",
                    Severity::Low,
                    "Timestamp de compilação zerado",
                    Vec::new(),
                );
            }
        } else {
            push(
                "Heuristica.PE.CabecalhoInvalido",
                Severity::Medium,
                "Assinatura MZ com cabeçalho PE inválido",
                Vec::new(),
            );
        }
    }

    // scripts
    let script_ext = ["ps1", "bat", "cmd", "vbs", "vbe", "js", "jse", "hta", "wsf"];
    if script_ext.contains(&extension.as_str()) || extension.is_empty() {
        let text = String::from_utf8_lossy(&data[..data.len().min(512 * 1024)]).to_lowercase();
        let mut hits = Vec::new();
        for (needle, label) in [
            ("-enc", "parâmetro -EncodedCommand"),
            ("frombase64string", "decodificação base64"),
            ("iex(", "Invoke-Expression"),
            ("invoke-expression", "Invoke-Expression"),
            ("downloadstring", "DownloadString"),
            ("downloadfile", "DownloadFile"),
            ("net.webclient", "WebClient"),
            ("wscript.shell", "WScript.Shell"),
            ("mshta ", "mshta"),
            ("certutil -urlcache", "certutil -urlcache"),
            ("bitsadmin", "bitsadmin"),
            ("schtasks /create", "schtasks /create"),
            ("reg add", "reg add"),
            ("vssadmin delete shadows", "exclusão de shadow copies"),
            ("cipher /w", "cipher /w"),
            ("-windowstyle hidden", "execução oculta"),
        ] {
            if text.contains(needle) {
                hits.push(label.to_string());
            }
        }
        if hits.len() >= 2 {
            push(
                "Heuristica.Script.CadeiaSuspeita",
                Severity::High,
                "Script com múltiplos indicadores de execução maliciosa",
                hits,
            );
        } else if hits.len() == 1 {
            push(
                "Heuristica.Script.Indicador",
                Severity::Low,
                "Indicador isolado em script",
                hits,
            );
        }
    }

    // extensão perigosa em diretório de usuário
    if matches!(extension.as_str(), "exe" | "scr" | "pif" | "com") {
        let lower_path = path_text.to_lowercase();
        let in_temp = lower_path.contains("\\temp\\") || lower_path.contains("\\downloads\\");
        if in_temp && !pe_is_signed(data) {
            push(
                "Heuristica.ExecutavelEmTemp",
                Severity::Medium,
                "Executável sem assinatura em pasta de download/temporária",
                vec![path_text.clone()],
            );
        }
    }

    findings
}

fn pe_is_signed(data: &[u8]) -> bool {
    parse_pe(data).map(|pe| pe.has_signature).unwrap_or(false)
}
