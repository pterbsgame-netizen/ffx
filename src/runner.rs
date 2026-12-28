use crate::planner::{
    ExecutionPlan, FfmpegStep, MergeInputMeta, PlanOptions, TaskSpec, build_plan,
};
use crate::probe::{MediaInfo, detect_nonsilent_segments, probe_file, require_ffmpeg};
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct ProgressEvent {
    pub step_index: usize,
    pub total_steps: usize,
    pub step_label: String,
    pub out_time_secs: f64,
    pub total_duration_secs: Option<f64>,
    pub speed: Option<String>,
    pub out_bytes: Option<u64>,
}

impl ProgressEvent {
    pub fn fraction(&self) -> Option<f64> {
        let total = self.total_duration_secs?;
        if total <= 0.0 {
            return None;
        }
        Some((self.out_time_secs / total).clamp(0.0, 1.0))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RunResult {
    pub output: PathBuf,
    pub input_bytes: Option<u64>,
    pub output_bytes: u64,
    pub saved_percent: Option<f64>,
    pub elapsed_secs: f64,
    pub commands: Vec<String>,
}

/// RAII cleanup for two-pass logs and concat lists so nothing leaks on error or cancel.
struct TempGuard {
    paths: Vec<PathBuf>,
}

impl TempGuard {
    fn new() -> Self {
        Self { paths: Vec::new() }
    }

    fn track(&mut self, p: PathBuf) {
        self.paths.push(p);
    }

    fn track_passlog(&mut self, prefix: &Path) {
        let base = prefix.to_string_lossy();
        for suffix in [
            "-0.log",
            "-0.log.mbtree",
            "-0.log.temp",
            "-0.log.mbtree.temp",
        ] {
            self.paths.push(PathBuf::from(format!("{base}{suffix}")));
        }
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        for p in &self.paths {
            let _ = fs::remove_file(p);
        }
    }
}

pub fn make_temp_paths() -> (PathBuf, PathBuf) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let dir = std::env::temp_dir();
    let passlog = dir.join(format!("ffx_2pass_{pid}_{nanos}"));
    let concat = dir.join(format!("ffx_concat_{pid}_{nanos}.txt"));
    (passlog, concat)
}

/// Prepare a live execution plan (including video silence pre-pass if needed),
/// then execute all ffmpeg steps while streaming progress callbacks.
pub fn execute_task<F>(
    spec: &TaskSpec,
    media: Option<&MediaInfo>,
    overwrite: bool,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<(ExecutionPlan, RunResult)>
where
    F: FnMut(ProgressEvent),
{
    let ffmpeg = require_ffmpeg()?;
    let (passlog, concat_path) = make_temp_paths();
    let mut guard = TempGuard::new();
    guard.track_passlog(&passlog);

    // If trimming silence from a video file, verify audio exists and run silencedetect pre-pass.
    let resolved_spec = match spec {
        TaskSpec::Silence {
            input,
            output,
            noise_db,
            min_duration,
            keep_segments: None,
        } if media.is_some_and(|m| m.video.is_some()) => {
            if media.is_some_and(|m| m.audio.is_none()) {
                bail!("input file has no audio stream — cannot detect silence");
            }
            let total_dur = media.and_then(|m| m.duration_secs).ok_or_else(|| {
                anyhow::anyhow!("cannot detect video duration for silence removal")
            })?;
            on_progress(ProgressEvent {
                step_index: 0,
                total_steps: 2,
                step_label: "Scanning audio for silent pauses".into(),
                out_time_secs: 0.0,
                total_duration_secs: Some(total_dur),
                speed: None,
                out_bytes: None,
            });
            let segs = detect_nonsilent_segments(input, total_dur, *noise_db, *min_duration)?;
            TaskSpec::Silence {
                input: input.clone(),
                output: output.clone(),
                noise_db: *noise_db,
                min_duration: *min_duration,
                keep_segments: Some(segs),
            }
        }
        TaskSpec::Merge {
            inputs,
            output,
            reencode: true,
            input_meta: None,
        } => {
            let mut metas = Vec::with_capacity(inputs.len());
            for inp in inputs {
                if !inp.exists() {
                    bail!("input file not found: {}", inp.display());
                }
                let info = probe_file(inp).ok();
                metas.push(MergeInputMeta {
                    has_audio: info.as_ref().map(|m| m.audio.is_some()).unwrap_or(true),
                    duration_secs: info.and_then(|m| m.duration_secs),
                });
            }
            TaskSpec::Merge {
                inputs: inputs.clone(),
                output: output.clone(),
                reencode: true,
                input_meta: Some(metas),
            }
        }
        other => other.clone(),
    };

    let plan_opts = PlanOptions {
        overwrite,
        passlog_prefix: Some(passlog),
        concat_list_path: Some(concat_path.clone()),
    };

    let plan = build_plan(&resolved_spec, media, &plan_opts)?;

    for inp in &plan.inputs {
        if !inp.exists() {
            bail!("input file not found: {}", inp.display());
        }
    }

    if !overwrite && plan.output.exists() {
        bail!(
            "output file already exists: {}\nPass -y / --yes to overwrite, or pick another path with -o.",
            plan.output.display()
        );
    }

    if let Some(parent) = plan.output.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create directory {}", parent.display()))?;
    }

    if plan.needs_concat_list {
        write_concat_list(&concat_path, &plan.inputs)?;
        guard.track(concat_path);
    }

    let input_bytes = plan
        .inputs
        .iter()
        .try_fold(0u64, |acc, p| fs::metadata(p).ok().map(|m| acc + m.len()));

    let started = Instant::now();
    let total_steps = plan.steps.len();

    for (idx, step) in plan.steps.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&plan.output);
            bail!("cancelled by user");
        }
        if let Err(err) = run_single_step(
            &ffmpeg,
            step,
            idx,
            total_steps,
            plan.expected_duration_secs,
            Arc::clone(&cancel),
            &mut on_progress,
        ) {
            if cancel.load(Ordering::Relaxed) {
                let _ = fs::remove_file(&plan.output);
            }
            return Err(err);
        }
    }

    let output_bytes = fs::metadata(&plan.output).map(|m| m.len()).unwrap_or(0);
    let saved_percent = input_bytes.and_then(|ib| {
        if ib > 0 {
            Some((1.0 - (output_bytes as f64 / ib as f64)) * 100.0)
        } else {
            None
        }
    });

    let commands = plan.steps.iter().map(|s| s.shell_command()).collect();

    Ok((
        plan.clone(),
        RunResult {
            output: plan.output,
            input_bytes,
            output_bytes,
            saved_percent,
            elapsed_secs: started.elapsed().as_secs_f64(),
            commands,
        },
    ))
}

fn run_single_step<F>(
    ffmpeg: &Path,
    step: &FfmpegStep,
    step_index: usize,
    total_steps: usize,
    expected_duration: Option<f64>,
    cancel: Arc<AtomicBool>,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(ProgressEvent),
{
    let mut cmd = Command::new(ffmpeg);
    cmd.args(&step.args)
        .args(["-nostats", "-loglevel", "error", "-progress", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to start ffmpeg ({})", ffmpeg.display()))?;

    let stdout = child
        .stdout
        .take()
        .context("failed to capture ffmpeg stdout")?;
    let stderr = child
        .stderr
        .take()
        .context("failed to capture ffmpeg stderr")?;

    let (tx, rx) = std::sync::mpsc::channel::<ProgressEvent>();
    let step_label = step.label.clone();

    let stdout_handle = thread::spawn(move || {
        let reader = BufReader::new(stdout);
        let mut out_time_secs = 0.0_f64;
        let mut speed: Option<String> = None;
        let mut out_bytes: Option<u64> = None;

        for line in reader.lines().map_while(Result::ok) {
            if let Some((k, v)) = line.split_once('=') {
                let v = v.trim();
                match k.trim() {
                    "out_time_us" | "out_time_ms" => {
                        if let Ok(us) = v.parse::<i64>()
                            && us >= 0
                        {
                            out_time_secs = us as f64 / 1_000_000.0;
                        }
                    }
                    "speed" if v != "N/A" => {
                        speed = Some(v.to_string());
                    }
                    "total_size" => {
                        if let Ok(b) = v.parse::<u64>() {
                            out_bytes = Some(b);
                        }
                    }
                    "progress" => {
                        let _ = tx.send(ProgressEvent {
                            step_index,
                            total_steps,
                            step_label: step_label.clone(),
                            out_time_secs,
                            total_duration_secs: expected_duration,
                            speed: speed.clone(),
                            out_bytes,
                        });
                    }
                    _ => {}
                }
            }
        }
    });

    let stderr_handle = thread::spawn(move || {
        let mut buf = String::new();
        let mut reader = BufReader::new(stderr);
        let _ = std::io::Read::read_to_string(&mut reader, &mut buf);
        buf
    });

    // Emit an initial tick immediately so UIs respond before first keyframe
    on_progress(ProgressEvent {
        step_index,
        total_steps,
        step_label: step.label.clone(),
        out_time_secs: 0.0,
        total_duration_secs: expected_duration,
        speed: None,
        out_bytes: None,
    });

    let status = loop {
        while let Ok(ev) = rx.try_recv() {
            on_progress(ev);
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_handle.join();
            let _ = stderr_handle.join();
            bail!("cancelled by user");
        }
        if let Some(exit) = child.try_wait()? {
            break exit;
        }
        thread::sleep(Duration::from_millis(40));
    };

    let _ = stdout_handle.join();
    while let Ok(ev) = rx.try_recv() {
        on_progress(ev);
    }
    let stderr_text = stderr_handle.join().unwrap_or_default();

    if !status.success() {
        let msg = stderr_text.trim();
        if msg.is_empty() {
            bail!("ffmpeg exited with status {}", status);
        } else {
            bail!("ffmpeg error:\n{msg}");
        }
    }

    Ok(())
}

fn write_concat_list(list_path: &Path, inputs: &[PathBuf]) -> Result<()> {
    let mut content = String::new();
    for inp in inputs {
        let abs = fs::canonicalize(inp).unwrap_or_else(|_| inp.clone());
        let cleaned = strip_windows_verbatim(&abs.to_string_lossy()).replace('\\', "/");
        let escaped = cleaned.replace('\'', r"'\''");
        content.push_str(&format!("file '{escaped}'\n"));
    }
    fs::write(list_path, content)
        .with_context(|| format!("failed to write concat list {}", list_path.display()))
}

fn strip_windows_verbatim(s: &str) -> String {
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s.to_string()
    }
}
