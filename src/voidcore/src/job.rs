// idioma: Rust 2021, arquivo: job.rs, runtime: Windows 11, alvo: voidcore
//! Executor de tarefas em background com progresso, log e cancelamento.
//! A UI nunca bloqueia: ela lê snapshots e desenha.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default)]
pub struct JobSnapshot {
    pub running: bool,
    pub done: bool,
    pub cancelled: bool,
    pub progress: f32,
    pub message: String,
    pub log: Vec<String>,
    pub error: Option<String>,
}

struct Inner {
    running: bool,
    done: bool,
    progress: f32,
    message: String,
    log: Vec<String>,
    error: Option<String>,
}

#[derive(Clone)]
pub struct Job {
    inner: Arc<Mutex<Inner>>,
    cancel: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct Reporter {
    inner: Arc<Mutex<Inner>>,
    cancel: Arc<AtomicBool>,
}

impl Reporter {
    pub fn set(&self, progress: f32, message: impl Into<String>) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.progress = progress.clamp(0.0, 1.0);
            inner.message = message.into();
        }
    }

    pub fn step(&self, done: usize, total: usize, message: impl Into<String>) {
        let pct = if total == 0 {
            0.0
        } else {
            done as f32 / total as f32
        };
        self.set(pct, message);
    }

    pub fn log(&self, message: impl Into<String>) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.log.push(message.into());
            if inner.log.len() > 400 {
                inner.log.remove(0);
            }
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Bandeira compartilhada para rotinas que recebem `&AtomicBool`.
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }
}

impl Default for Job {
    fn default() -> Self {
        Self::new()
    }
}

impl Job {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                running: false,
                done: false,
                progress: 0.0,
                message: String::new(),
                log: Vec::new(),
                error: None,
            })),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn snapshot(&self) -> JobSnapshot {
        let Ok(inner) = self.inner.lock() else {
            return JobSnapshot::default();
        };
        JobSnapshot {
            running: inner.running,
            done: inner.done,
            cancelled: self.cancel.load(Ordering::Relaxed) && !inner.running,
            progress: inner.progress,
            message: inner.message.clone(),
            log: inner.log.clone(),
            error: inner.error.clone(),
        }
    }

    pub fn is_running(&self) -> bool {
        self.inner
            .lock()
            .map(|inner| inner.running)
            .unwrap_or(false)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Ok(mut inner) = self.inner.lock() {
            inner.message = "cancelando…".to_string();
        }
    }

    pub fn reset(&self) {
        if self.is_running() {
            return;
        }
        self.cancel.store(false, Ordering::Relaxed);
        if let Ok(mut inner) = self.inner.lock() {
            inner.running = false;
            inner.done = false;
            inner.progress = 0.0;
            inner.message.clear();
            inner.log.clear();
            inner.error = None;
        }
    }

    /// Roda a tarefa numa thread própria. Ignora chamada se já houver tarefa viva.
    pub fn run<F>(&self, work: F)
    where
        F: FnOnce(&Reporter) + Send + 'static,
    {
        if self.is_running() {
            return;
        }
        self.cancel.store(false, Ordering::Relaxed);
        if let Ok(mut inner) = self.inner.lock() {
            inner.running = true;
            inner.done = false;
            inner.progress = 0.0;
            inner.message = "iniciando…".to_string();
            inner.log.clear();
            inner.error = None;
        }
        let inner = self.inner.clone();
        let cancel = self.cancel.clone();
        let reporter = Reporter {
            inner: inner.clone(),
            cancel: cancel.clone(),
        };
        let started = std::thread::Builder::new()
            .name("byteclean-job".into())
            .spawn(move || {
                // Um panic aqui não pode deixar o job marcado como "rodando" para
                // sempre — a UI ficaria surda a qualquer comando novo daquela seção.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    work(&reporter);
                }));
                if let Ok(mut inner) = inner.lock() {
                    inner.running = false;
                    inner.done = true;
                    if result.is_err() {
                        inner.error = Some("a tarefa falhou no meio".to_string());
                        inner.message = "falhou".to_string();
                    } else if cancel.load(Ordering::Relaxed) {
                        inner.message = "cancelado".to_string();
                    } else if inner.progress >= 1.0 {
                        inner.progress = 1.0;
                    }
                }
            });
        // Se o sistema recusar a thread, o job não pode ficar preso em
        // "rodando": a interface ficaria surda a qualquer ação nova.
        if started.is_err() {
            if let Ok(mut state) = self.inner.lock() {
                state.running = false;
                state.done = true;
                state.error = Some("não foi possível iniciar a tarefa".to_string());
            }
        }
    }
}
