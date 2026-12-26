// idioma: Rust 2021, arquivo: task.rs, runtime: Windows 11, alvo: voidcore
//! Painel de tarefas concorrentes.
//!
//! Cada ação longa entra numa *lane* (Atualizações, Desinstalação, Limpeza…). Lanes
//! diferentes rodam ao mesmo tempo, cada uma na própria thread; dentro da mesma lane
//! as tarefas entram em fila, porque duas instalações simultâneas do mesmo domínio
//! brigam por trava de sistema. Nada disso toca no thread da UI: a tela só lê
//! `views()` e desenha.

use crate::job::{Job, Reporter};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

type Work = Box<dyn FnOnce(&Reporter) + Send + 'static>;
type Shared = Arc<(Mutex<Hub>, Condvar)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskState {
    Queued,
    Running,
    Done,
    Cancelled,
    Failed,
}

impl TaskState {
    pub fn label(&self) -> &'static str {
        match self {
            TaskState::Queued => "na fila",
            TaskState::Running => "rodando",
            TaskState::Done => "concluída",
            TaskState::Cancelled => "cancelada",
            TaskState::Failed => "falhou",
        }
    }
}

/// Retrato de uma tarefa para a interface.
#[derive(Clone, Debug)]
pub struct TaskView {
    pub id: u64,
    pub lane: String,
    pub title: String,
    pub state: TaskState,
    pub progress: f32,
    pub message: String,
    pub queued: usize,
    pub elapsed: Duration,
}

impl TaskView {
    pub fn active(&self) -> bool {
        matches!(self.state, TaskState::Running | TaskState::Queued)
    }
}

struct Queued {
    id: u64,
    title: String,
    work: Work,
}

struct Current {
    id: u64,
    title: String,
    job: Job,
    started: Instant,
}

struct Lane {
    name: String,
    queue: VecDeque<Queued>,
    current: Option<Current>,
    worker: bool,
}

struct Finished {
    id: u64,
    lane: String,
    title: String,
    state: TaskState,
    message: String,
    elapsed: Duration,
}

#[derive(Default)]
struct Hub {
    next_id: u64,
    lanes: Vec<Lane>,
    finished: Vec<Finished>,
}

impl Hub {
    fn lane_mut(&mut self, name: &str) -> &mut Lane {
        if let Some(index) = self.lanes.iter().position(|lane| lane.name == name) {
            return &mut self.lanes[index];
        }
        self.lanes.push(Lane {
            name: name.to_string(),
            queue: VecDeque::new(),
            current: None,
            worker: false,
        });
        self.lanes.last_mut().expect("lane recém-criada")
    }
}

#[derive(Clone)]
pub struct TaskHub {
    shared: Shared,
}

impl Default for TaskHub {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskHub {
    pub fn new() -> Self {
        Self {
            shared: Arc::new((Mutex::new(Hub::default()), Condvar::new())),
        }
    }

    /// Enfileira a tarefa na lane e devolve o id. Se a lane estiver livre, a
    /// execução começa na hora; se não, espera a vez sem travar quem chamou.
    pub fn submit<F>(&self, lane: &str, title: impl Into<String>, work: F) -> u64
    where
        F: FnOnce(&Reporter) + Send + 'static,
    {
        let (lock, cv) = &*self.shared;
        let (id, start_worker) = {
            let mut hub = lock.lock().unwrap_or_else(|e| e.into_inner());
            hub.next_id += 1;
            let id = hub.next_id;
            let lane_ref = hub.lane_mut(lane);
            lane_ref.queue.push_back(Queued {
                id,
                title: title.into(),
                work: Box::new(work),
            });
            let start = !lane_ref.worker;
            if start {
                hub.lane_mut(lane).worker = true;
            }
            (id, start)
        };
        if start_worker {
            let shared = self.shared.clone();
            let name = lane.to_string();
            let _ = std::thread::Builder::new()
                .name(format!("voidcleaner-{name}"))
                .spawn(move || worker(shared, name));
        }
        cv.notify_all();
        id
    }

    /// Retrato de todas as lanes: a tarefa corrente (se houver) e o tamanho da fila.
    pub fn views(&self) -> Vec<TaskView> {
        let (lock, _) = &*self.shared;
        let hub = lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        for lane in &hub.lanes {
            if let Some(current) = &lane.current {
                let snapshot = current.job.snapshot();
                out.push(TaskView {
                    id: current.id,
                    lane: lane.name.clone(),
                    title: current.title.clone(),
                    state: if snapshot.running {
                        TaskState::Running
                    } else if snapshot.error.is_some() {
                        TaskState::Failed
                    } else if snapshot.cancelled {
                        TaskState::Cancelled
                    } else {
                        TaskState::Done
                    },
                    progress: snapshot.progress,
                    message: snapshot.message.clone(),
                    queued: lane.queue.len(),
                    elapsed: current.started.elapsed(),
                });
            } else {
                for item in &lane.queue {
                    out.push(TaskView {
                        id: item.id,
                        lane: lane.name.clone(),
                        title: item.title.clone(),
                        state: TaskState::Queued,
                        progress: 0.0,
                        message: String::new(),
                        queued: lane.queue.len(),
                        elapsed: Duration::ZERO,
                    });
                }
            }
        }
        for fin in &hub.finished {
            out.push(TaskView {
                id: fin.id,
                lane: fin.lane.clone(),
                title: fin.title.clone(),
                state: fin.state.clone(),
                progress: 1.0,
                message: fin.message.clone(),
                queued: 0,
                elapsed: fin.elapsed,
            });
        }
        out
    }

    /// Só o que ainda precisa de atenção (rodando ou esperando).
    pub fn active(&self) -> Vec<TaskView> {
        self.views().into_iter().filter(TaskView::active).collect()
    }

    pub fn any_active(&self) -> bool {
        let (lock, _) = &*self.shared;
        let hub = lock.lock().unwrap_or_else(|e| e.into_inner());
        hub.lanes
            .iter()
            .any(|lane| lane.current.is_some() || !lane.queue.is_empty())
    }

    pub fn lane_view(&self, lane: &str) -> Option<TaskView> {
        self.views()
            .into_iter()
            .find(|view| view.lane == lane && view.state == TaskState::Running)
    }

    pub fn lane_busy(&self, lane: &str) -> bool {
        let (lock, _) = &*self.shared;
        let hub = lock.lock().unwrap_or_else(|e| e.into_inner());
        hub.lanes
            .iter()
            .any(|item| item.name == lane && (item.current.is_some() || !item.queue.is_empty()))
    }

    /// Cancela uma tarefa: a corrente recebe o sinal, a que está na fila sai dela.
    pub fn cancel(&self, id: u64) {
        let (lock, _) = &*self.shared;
        let mut hub = lock.lock().unwrap_or_else(|e| e.into_inner());
        for lane in hub.lanes.iter_mut() {
            lane.queue.retain(|item| item.id != id);
            if let Some(current) = &lane.current {
                if current.id == id {
                    current.job.cancel();
                }
            }
        }
    }

    pub fn cancel_lane(&self, lane: &str) {
        let (lock, _) = &*self.shared;
        let mut hub = lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(item) = hub.lanes.iter_mut().find(|item| item.name == lane) {
            item.queue.clear();
            if let Some(current) = &item.current {
                current.job.cancel();
            }
        }
    }

    /// Esquece as tarefas já terminadas (a lane corrente continua).
    pub fn dismiss_finished(&self) {
        let (lock, _) = &*self.shared;
        let mut hub = lock.lock().unwrap_or_else(|e| e.into_inner());
        hub.finished.clear();
    }
}

fn worker(shared: Shared, lane: String) {
    loop {
        let next = {
            let (lock, _) = &*shared;
            let mut hub = lock.lock().unwrap_or_else(|e| e.into_inner());
            let Some(index) = hub.lanes.iter().position(|item| item.name == lane) else {
                return;
            };
            if hub.lanes[index].queue.is_empty() {
                // Fila vazia: a thread morre e volta a nascer no próximo submit.
                hub.lanes[index].worker = false;
                return;
            }
            let item = hub.lanes[index]
                .queue
                .pop_front()
                .expect("fila conferida acima");
            let job = Job::new();
            hub.lanes[index].current = Some(Current {
                id: item.id,
                title: item.title,
                job: job.clone(),
                started: Instant::now(),
            });
            (job, item.work)
        };

        let (job, work) = next;
        job.run(move |reporter| work(reporter));
        // O Job usa thread própria; a lane só espera o desfecho para puxar o
        // próximo item. 40 ms é o suficiente para a barra de progresso respirar.
        while job.is_running() {
            std::thread::sleep(Duration::from_millis(40));
        }

        let snapshot = job.snapshot();
        let (lock, _) = &*shared;
        let mut hub = lock.lock().unwrap_or_else(|e| e.into_inner());
        let Some(index) = hub.lanes.iter().position(|item| item.name == lane) else {
            return;
        };
        let (id, title, elapsed) = match hub.lanes[index].current.take() {
            Some(current) => (current.id, current.title, current.started.elapsed()),
            None => continue,
        };
        let state = if snapshot.error.is_some() {
            TaskState::Failed
        } else if snapshot.cancelled {
            TaskState::Cancelled
        } else {
            TaskState::Done
        };
        hub.finished.push(Finished {
            id,
            lane: lane.clone(),
            title,
            state,
            message: snapshot.message,
            elapsed,
        });
        if hub.finished.len() > 10 {
            hub.finished.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fila_da_mesma_lane_e_sequencial() {
        let hub = TaskHub::new();
        let order = Arc::new(Mutex::new(Vec::new()));
        for index in 0..3 {
            let order = order.clone();
            hub.submit("teste", format!("item {index}"), move |_| {
                std::thread::sleep(Duration::from_millis(30));
                order.lock().unwrap().push(index);
            });
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while hub.any_active() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(*order.lock().unwrap(), vec![0, 1, 2]);
    }

    #[test]
    fn lanes_diferentes_rodam_juntas() {
        let hub = TaskHub::new();
        let started = Arc::new(Mutex::new(Vec::new()));
        for lane in ["a", "b"] {
            let started = started.clone();
            let name = lane.to_string();
            hub.submit(lane, name.clone(), move |_| {
                started.lock().unwrap().push(name);
                std::thread::sleep(Duration::from_millis(150));
            });
        }
        std::thread::sleep(Duration::from_millis(60));
        // as duas começaram antes de qualquer uma terminar
        assert_eq!(started.lock().unwrap().len(), 2);
    }
}
