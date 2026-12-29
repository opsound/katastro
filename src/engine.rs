use crate::{EngineProfile, Fingerprint, Result, analysis::MIN_CACHE_VISITS};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    ops::RangeInclusive,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};
pub(crate) const DEFAULT_PARALLEL_POSITIONS: usize = 8;
fn configuration(settings: &AnalysisSettings) -> String {
    let positions = settings.parallel_positions;
    let threads = settings.threads_per_position;
    let batch = positions * threads;
    format!(
        "logToStderr = true\nreportAnalysisWinratesAs = BLACK\nnumAnalysisThreads = {positions}\nnumSearchThreadsPerAnalysisThread = {threads}\nnnMaxBatchSize = {batch}\nnnCacheSizePowerOfTwo = 18\nnnMutexPoolSizePowerOfTwo = 14\nnumNNServerThreadsPerModel = 1\nmetalDeviceToUseThread0 = 0\nmaxVisits = 64\nanalysisPVLen = 1\n"
    )
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalysisSettings {
    pub max_visits: Option<u64>,
    pub parallel_positions: usize,
    pub threads_per_position: usize,
    /// Minutes without focus before searches stop; none lets them continue.
    pub away_minutes: Option<u64>,
}
impl Default for AnalysisSettings {
    fn default() -> Self {
        Self {
            max_visits: None,
            parallel_positions: DEFAULT_PARALLEL_POSITIONS,
            threads_per_position: 1,
            away_minutes: Some(Self::DEFAULT_AWAY_MINUTES),
        }
    }
}
impl AnalysisSettings {
    pub(crate) const VISITS: RangeInclusive<u64> = MIN_CACHE_VISITS..=1_048_576;
    pub(crate) const POSITIONS: RangeInclusive<usize> = 1..=32;
    pub(crate) const THREADS: RangeInclusive<usize> = 1..=16;
    pub(crate) const AWAY_MINUTES: RangeInclusive<u64> = 0..=240;
    pub(crate) const DEFAULT_AWAY_MINUTES: u64 = 10;
    pub fn validate(&self) -> Result<()> {
        if self.max_visits.is_some_and(|v| !Self::VISITS.contains(&v)) {
            return Err(
                "Visits per position must be between 64 and 1,048,576, or unlimited".into(),
            );
        }
        if !Self::POSITIONS.contains(&self.parallel_positions) {
            return Err("Parallel positions must be between 1 and 32".into());
        }
        if !Self::THREADS.contains(&self.threads_per_position) {
            return Err("Threads per position must be between 1 and 16".into());
        }
        if self
            .away_minutes
            .is_some_and(|m| !Self::AWAY_MINUTES.contains(&m))
        {
            return Err("Minutes away before pausing must be between 0 and 240, or off".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EngineConfig {
    pub executable: PathBuf,
    pub model: PathBuf,
    #[serde(default)]
    pub analysis: AnalysisSettings,
}
impl EngineConfig {
    pub fn discover(_home: &Path) -> Self {
        let Some(runtime) = crate::runtime::directory() else {
            return Self::default();
        };
        let executable = runtime.join("Helpers/katago");
        let model = runtime.join("Resources/Models/review.bin.gz");
        Self {
            executable,
            model,
            analysis: AnalysisSettings::default(),
        }
    }
}
#[derive(Debug)]
pub enum EngineEvent {
    Response(Value),
    Diagnostic(String),
    Fault(String),
    Exited,
}
pub struct Engine {
    child: Child,
    stdin: ChildStdin,
    events: Receiver<EngineEvent>,
    /// Removed when the engine is dropped or fails to start.
    _config: tempfile::NamedTempFile,
}
impl Engine {
    pub fn spawn_with_human(config: &EngineConfig, human: &Path) -> Result<Self> {
        if !human.is_file() {
            return Err("HumanSL model is missing".into());
        }
        Self::spawn_models(config, Some(human))
    }
    pub fn spawn(config: &EngineConfig) -> Result<Self> {
        Self::spawn_models(config, None)
    }
    fn spawn_models(config: &EngineConfig, human: Option<&Path>) -> Result<Self> {
        config.analysis.validate()?;
        if !config.model.is_file() {
            return Err("Choose a KataGo .bin.gz model in Engine settings".into());
        }
        let mut settings = tempfile::Builder::new()
            .prefix("katastro-")
            .suffix(".cfg")
            .tempfile()?;
        settings.write_all(configuration(&config.analysis).as_bytes())?;
        let mut command = Command::new(&config.executable);
        command.arg("analysis");
        if let Some(human) = human {
            command.arg("-human-model").arg(human);
        }
        let mut child = command
            .arg("-config")
            .arg(settings.path())
            .arg("-model")
            .arg(&config.model)
            .arg("-quit-without-waiting")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Could not start KataGo: {error}"))?;
        let stdin = child.stdin.take().ok_or("KataGo stdin unavailable")?;
        let stdout = child.stdout.take().ok_or("KataGo stdout unavailable")?;
        let stderr = child.stderr.take().ok_or("KataGo stderr unavailable")?;
        let (tx, events) = mpsc::channel();
        let out = tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(line) => {
                        if line.trim().is_empty() {
                            continue;
                        }
                        let event = match serde_json::from_str(&line) {
                            Ok(value) => EngineEvent::Response(value),
                            Err(error) => {
                                EngineEvent::Fault(format!("Invalid KataGo JSON: {error}"))
                            }
                        };
                        if out.send(event).is_err() {
                            return;
                        }
                    }
                    Err(error) => {
                        let _ = out.send(EngineEvent::Fault(error.to_string()));
                        break;
                    }
                }
            }
            let _ = out.send(EngineEvent::Exited);
        });
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let Ok(line) = line else {
                    break;
                };
                if tx.send(EngineEvent::Diagnostic(line)).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            events,
            _config: settings,
        })
    }
    pub fn send(&mut self, request: &Value) -> Result<()> {
        serde_json::to_writer(&mut self.stdin, request)?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()?;
        Ok(())
    }
    pub fn recv_timeout(&self, timeout: Duration) -> Result<EngineEvent> {
        Ok(self.events.recv_timeout(timeout)?)
    }
    pub fn try_recv(&self) -> Option<EngineEvent> {
        self.events.try_recv().ok()
    }
    pub fn profile(config: &EngineConfig) -> Result<EngineProfile> {
        config.analysis.validate()?;
        Ok(EngineProfile {
            model: Fingerprint::file(&config.model)?.to_string(),
            engine: Fingerprint::file(&config.executable)?.to_string(),
            // Effort and concurrency do not change evaluation semantics, so tuning
            // them reuses completed results.
            settings: Fingerprint::of(&configuration(&AnalysisSettings::default()))?.to_string(),
        })
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
