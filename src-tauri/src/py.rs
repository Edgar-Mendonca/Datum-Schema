//! The scan reader worker (0.13.0): one Python process (py/worker.py), started the first time a
//! scan is read and kept running. Requests and answers are single JSON lines. The installed app
//! uses the bundled runtime (runtime.rs); a development build uses DATUM_PYTHON or the Python on
//! the PATH. A request that takes too long stops the worker; the next request starts a new one.
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Start-up loads the OCR models; a large scan takes a while to read.
const START: Duration = Duration::from_secs(120);
const REQUEST: Duration = Duration::from_secs(300);

struct Worker {
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<String>,
}

#[derive(Default)]
pub struct Py {
    worker: Option<Worker>,
    /// Python and library versions once the reader has answered.
    pub versions: Option<Value>,
    pub error: Option<String>,
}

fn paths(app: &AppHandle) -> Result<(PathBuf, PathBuf), String> {
    let python = match std::env::var_os("DATUM_PYTHON") {
        Some(p) => p.into(),
        None => crate::runtime::python(app)?.unwrap_or_else(|| (if cfg!(windows) { "python" } else { "python3" }).into()),
    };
    let script = app.path().resource_dir().ok().map(|r| r.join("py").join("worker.py")).filter(|p| p.exists()).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../py/worker.py"));
    Ok((python, script))
}

impl Py {
    fn start(&mut self, app: &AppHandle) -> Result<(), String> {
        let (python, script) = paths(app)?;
        let mut cmd = Command::new(&python);
        cmd.arg("-X").arg("utf8").arg(&script).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd.spawn().map_err(|e| format!("The scan reader could not start: {e}. Looked for {}.", python.display()))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else { return Err("The scan reader could not start.".into()) };
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines() {
                let Ok(l) = l else { break };
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        self.worker = Some(Worker { child, stdin, lines });
        let ready = self.read(START).map_err(|e| format!("The scan reader stopped while starting: {e}"))?;
        if ready["ready"] != true {
            return Err("The scan reader did not start properly.".into());
        }
        self.versions = self.ask_once(&serde_json::json!({ "cmd": "ping" })).ok();
        self.error = None;
        Ok(())
    }
    fn read(&mut self, wait: Duration) -> Result<Value, String> {
        let w = self.worker.as_mut().ok_or("not running")?;
        match w.lines.recv_timeout(wait) {
            Ok(line) => serde_json::from_str(&line).map_err(|e| e.to_string()),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.stop();
                Err(format!("it took longer than {} s and was stopped", wait.as_secs()))
            }
            Err(_) => {
                self.stop();
                Err("the reader closed".into())
            }
        }
    }
    fn ask_once(&mut self, q: &Value) -> Result<Value, String> {
        let w = self.worker.as_mut().ok_or("not running")?;
        if writeln!(w.stdin, "{q}").and_then(|_| w.stdin.flush()).is_err() {
            self.stop();
            return Err("the reader closed".into());
        }
        let r = self.read(REQUEST)?;
        if r["ok"] == true { Ok(r) } else { Err(r["error"].as_str().unwrap_or("The scan reader failed.").chars().take(400).collect()) }
    }
    fn stop(&mut self) {
        if let Some(mut w) = self.worker.take() {
            let _ = w.child.kill();
            let _ = w.child.wait();
        }
    }
    /// Sends a request, starting (or restarting once) the worker if needed.
    pub fn ask(&mut self, app: &AppHandle, q: &Value) -> Result<Value, String> {
        for _ in 0..2 {
            if self.worker.is_none() {
                if let Err(e) = self.start(app) {
                    self.error = Some(e.clone());
                    return Err(e);
                }
            }
            match self.ask_once(q) {
                Err(e) if e.contains("longer than") => return Err(format!("The scan reader stopped: {e}.")),
                Err(e) if self.worker.is_none() => self.error = Some(e),
                r => return r,
            }
        }
        Err(format!("The scan reader stopped: {}", self.error.clone().unwrap_or_default()))
    }
}

impl Drop for Py {
    fn drop(&mut self) {
        self.stop();
    }
}
