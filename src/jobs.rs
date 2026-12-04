//! 오래 걸리는 외부 명령(`claude plugin …` 등)을 화면을 멈추지 않고 돌린다.

use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobState {
    Running,
    Done,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Job {
    pub label: String,
    pub argv: Vec<String>,
    pub state: JobState,
    /// stdout + stderr
    pub output: String,
    pub started: Instant,
}

impl Job {
    pub fn command_line(&self) -> String {
        self.argv.join(" ")
    }
}

type Finished = (usize, Result<std::process::Output, String>);

pub struct Jobs {
    list: Vec<Job>,
    tx: Sender<Finished>,
    rx: Receiver<Finished>,
}

impl Default for Jobs {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            list: Vec::new(),
            tx,
            rx,
        }
    }
}

impl Jobs {
    pub fn spawn(&mut self, label: impl Into<String>, argv: Vec<String>) -> usize {
        let id = self.list.len();
        self.list.push(Job {
            label: label.into(),
            argv: argv.clone(),
            state: JobState::Running,
            output: String::new(),
            started: Instant::now(),
        });
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = match argv.split_first() {
                Some((cmd, args)) => Command::new(cmd)
                    .args(args)
                    .output()
                    .map_err(|e| e.to_string()),
                None => Err("빈 명령".into()),
            };
            let _ = tx.send((id, result));
        });
        id
    }

    /// 끝난 작업을 반영하고, 이번에 끝난 작업들을 돌려준다.
    pub fn poll(&mut self) -> Vec<Job> {
        let mut finished = Vec::new();
        while let Ok((id, result)) = self.rx.try_recv() {
            let Some(job) = self.list.get_mut(id) else {
                continue;
            };
            match result {
                Ok(out) => {
                    job.output = format!(
                        "{}{}",
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    );
                    job.state = if out.status.success() {
                        JobState::Done
                    } else {
                        JobState::Failed(out.status.to_string())
                    };
                }
                Err(e) => job.state = JobState::Failed(e),
            }
            finished.push(job.clone());
        }
        finished
    }

    pub fn running(&self) -> usize {
        self.list
            .iter()
            .filter(|j| j.state == JobState::Running)
            .count()
    }

    pub fn list(&self) -> &[Job] {
        &self.list
    }
}
