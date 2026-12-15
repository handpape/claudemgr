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
    /// 차례로 실행할 명령들. 하나가 실패해도 나머지는 돌리고, 작업은 실패로 남긴다.
    pub steps: Vec<Vec<String>>,
    pub state: JobState,
    /// stdout + stderr
    pub output: String,
    pub started: Instant,
}

impl Job {
    pub fn command_line(&self) -> String {
        self.steps
            .iter()
            .map(|a| a.join(" "))
            .collect::<Vec<_>>()
            .join(" && ")
    }
}

/// (작업 번호, 결과 상태, stdout + stderr)
type Finished = (usize, JobState, String);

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
        self.spawn_steps(label, vec![argv])
    }

    /// 명령 여러 개를 한 작업으로 차례로 실행한다.
    pub fn spawn_steps(&mut self, label: impl Into<String>, steps: Vec<Vec<String>>) -> usize {
        let id = self.list.len();
        self.list.push(Job {
            label: label.into(),
            steps: steps.clone(),
            state: JobState::Running,
            output: String::new(),
            started: Instant::now(),
        });
        let tx = self.tx.clone();
        thread::spawn(move || {
            let (state, output) = run_steps(&steps);
            let _ = tx.send((id, state, output));
        });
        id
    }

    /// 끝난 작업을 반영하고, 이번에 끝난 작업들을 돌려준다.
    pub fn poll(&mut self) -> Vec<Job> {
        let mut finished = Vec::new();
        while let Ok((id, state, output)) = self.rx.try_recv() {
            let Some(job) = self.list.get_mut(id) else {
                continue;
            };
            job.state = state;
            job.output = output;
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

fn run_steps(steps: &[Vec<String>]) -> (JobState, String) {
    let mut output = String::new();
    let mut failed: Option<String> = None;
    for argv in steps {
        let result = match argv.split_first() {
            Some((cmd, args)) => Command::new(cmd)
                .args(args)
                .output()
                .map_err(|e| e.to_string()),
            None => Err("빈 명령".into()),
        };
        match result {
            Ok(out) => {
                output.push_str(&String::from_utf8_lossy(&out.stdout));
                output.push_str(&String::from_utf8_lossy(&out.stderr));
                if !out.status.success() && failed.is_none() {
                    failed = Some(format!("{}: {}", argv.join(" "), out.status));
                }
            }
            Err(e) => {
                output.push_str(&format!("{}: {e}\n", argv.join(" ")));
                failed.get_or_insert(e);
            }
        }
    }
    let state = match failed {
        Some(why) => JobState::Failed(why),
        None => JobState::Done,
    };
    (state, output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(s: &str) -> Vec<String> {
        vec!["sh".into(), "-c".into(), s.into()]
    }

    #[test]
    fn steps_run_in_order_and_keep_going_after_failure() {
        let (state, out) = run_steps(&[sh("echo a"), sh("echo b; exit 3"), sh("echo c")]);
        assert_eq!(out, "a\nb\nc\n");
        assert!(
            matches!(state, JobState::Failed(why) if why.contains("exit 3") || why.contains("3"))
        );
    }

    #[test]
    fn all_ok_is_done() {
        let (state, _) = run_steps(&[sh("true"), sh("true")]);
        assert_eq!(state, JobState::Done);
    }
}
