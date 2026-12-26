// idioma: Rust 2021, arquivo: hardware.rs, runtime: Windows 11, alvo: voidcore
//! Monitor de hardware em tempo real (CPU, RAM, discos, rede e processos).

use std::collections::HashMap;
use sysinfo::{Disks, Networks, ProcessesToUpdate, System};

#[derive(Clone, Debug, Default)]
pub struct CoreLoad {
    pub index: usize,
    pub usage: f32,
    pub frequency_mhz: u64,
}

#[derive(Clone, Debug, Default)]
pub struct ProcessLoad {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub memory: u64,
}

#[derive(Clone, Debug, Default)]
pub struct DiskLoad {
    pub name: String,
    pub mount: String,
    pub total: u64,
    pub available: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub cpu_usage: f32,
    pub cpu_name: String,
    pub cores: Vec<CoreLoad>,
    pub total_memory: u64,
    pub used_memory: u64,
    pub available_memory: u64,
    pub total_swap: u64,
    pub used_swap: u64,
    pub uptime_secs: u64,
    pub disks: Vec<DiskLoad>,
    pub download_bps: f64,
    pub upload_bps: f64,
    pub processes: Vec<ProcessLoad>,
}

impl Snapshot {
    pub fn memory_percent(&self) -> f32 {
        if self.total_memory == 0 {
            0.0
        } else {
            (self.used_memory as f64 / self.total_memory as f64 * 100.0) as f32
        }
    }
}

pub struct Sampler {
    system: System,
    networks: Networks,
    disks: Disks,
    last_received: u64,
    last_transmitted: u64,
    last_sample_ms: u128,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Self {
        let mut system = System::new_all().expect("sysinfo indisponível");
        system.refresh_all();
        let networks = Networks::new_with_refreshed_list().expect("redes indisponíveis");
        let (rx, tx) = total_network(&networks);
        Self {
            system,
            networks,
            disks: Disks::new_with_refreshed_list().expect("discos indisponíveis"),
            last_received: rx,
            last_transmitted: tx,
            last_sample_ms: now_ms(),
        }
    }

    pub fn sample(&mut self) -> Snapshot {
        self.system
            .refresh_cpu_usage();
        self.system.refresh_memory();
        self.system
            .refresh_processes(ProcessesToUpdate::All, true);
        self.disks.refresh(true);
        self.networks.refresh(true);

        let cores = self
            .system
            .cpus()
            .iter()
            .enumerate()
            .map(|(index, cpu)| CoreLoad {
                index,
                usage: cpu.usage(),
                frequency_mhz: cpu.frequency(),
            })
            .collect();

        let cpu_name = self
            .system
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .unwrap_or_else(|| "CPU".to_string());

        let disks = self
            .disks
            .iter()
            .map(|disk| DiskLoad {
                name: disk.name().to_string_lossy().to_string(),
                mount: disk.mount_point().to_string_lossy().to_string(),
                total: disk.total_space(),
                available: disk.available_space(),
            })
            .collect();

        let (rx, tx) = total_network(&self.networks);
        let now = now_ms();
        let elapsed = ((now.saturating_sub(self.last_sample_ms)) as f64 / 1000.0).max(0.001);
        let download = (rx.saturating_sub(self.last_received)) as f64 / elapsed;
        let upload = (tx.saturating_sub(self.last_transmitted)) as f64 / elapsed;
        self.last_received = rx;
        self.last_transmitted = tx;
        self.last_sample_ms = now;

        let mut processes: Vec<ProcessLoad> = self
            .system
            .processes()
            .iter()
            .map(|(pid, process)| ProcessLoad {
                pid: pid.as_u32(),
                name: process.name().to_string_lossy().to_string(),
                cpu: process.cpu_usage(),
                memory: process.memory(),
            })
            .collect();
        processes.sort_by(|a, b| {
            b.cpu
                .partial_cmp(&a.cpu)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.memory.cmp(&a.memory))
        });
        processes.truncate(8);

        Snapshot {
            cpu_usage: self.system.global_cpu_usage(),
            cpu_name,
            cores,
            total_memory: self.system.total_memory(),
            used_memory: self.system.used_memory(),
            available_memory: self.system.available_memory(),
            total_swap: self.system.total_swap(),
            used_swap: self.system.used_swap(),
            uptime_secs: System::uptime().unwrap_or(0),
            disks,
            download_bps: download,
            upload_bps: upload,
            processes,
        }
    }
}

fn total_network(networks: &Networks) -> (u64, u64) {
    let mut rx = 0u64;
    let mut tx = 0u64;
    for (_name, data) in networks.iter() {
        rx = rx.saturating_add(data.total_received());
        tx = tx.saturating_add(data.total_transmitted());
    }
    (rx, tx)
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Resumo dos processos agrupado por nome, útil para o painel.
pub fn top_consumers(processes: &[ProcessLoad]) -> HashMap<String, (f32, u64)> {
    let mut map: HashMap<String, (f32, u64)> = HashMap::new();
    for process in processes {
        let entry = map.entry(process.name.clone()).or_insert((0.0, 0));
        entry.0 += process.cpu;
        entry.1 = entry.1.saturating_add(process.memory);
    }
    map
}

pub fn format_rate(bytes_per_second: f64) -> String {
    let value = bytes_per_second.max(0.0);
    if value < 1024.0 {
        format!("{value:.0} B/s")
    } else if value < 1024.0 * 1024.0 {
        let kb = value / 1024.0;
        if kb >= 100.0 {
            format!("{kb:.0} KB/s")
        } else {
            format!("{kb:.1} KB/s")
        }
    } else {
        let mb = value / (1024.0 * 1024.0);
        if mb >= 100.0 {
            format!("{mb:.0} MB/s")
        } else {
            format!("{mb:.1} MB/s")
        }
    }
}

pub fn format_uptime(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3600;
    let minutes = (seconds % 3600) / 60;
    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else {
        format!("{hours}h {minutes}m")
    }
}

