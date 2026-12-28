use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaInfo {
    pub path: PathBuf,
    pub format_name: String,
    pub duration_secs: Option<f64>,
    pub size_bytes: u64,
    pub overall_bitrate: Option<u64>,
    pub video: Option<VideoStreamInfo>,
    pub audio: Option<AudioStreamInfo>,
    pub subtitle_streams: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoStreamInfo {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: Option<f64>,
    pub pix_fmt: Option<String>,
    pub bitrate: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioStreamInfo {
    pub codec: String,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub bitrate: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    pub ffmpeg_path: Option<PathBuf>,
    pub ffmpeg_version: Option<String>,
    pub ffprobe_path: Option<PathBuf>,
    pub ffprobe_version: Option<String>,
    pub encoders: Vec<String>,
    pub hw_encoders: Vec<String>,
    pub install_hint: String,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct KeepSegment {
    pub start: f64,
    pub end: f64,
}

/// Find `ffmpeg` or `ffprobe` in PATH or common Windows/macOS/Linux locations.
pub fn find_binary(name: &str) -> Option<PathBuf> {
    if let Ok(path) = which::which(name) {
        return Some(path);
    }

    #[cfg(windows)]
    {
        let exe = format!("{name}.exe");
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let links = PathBuf::from(&local)
                .join("Microsoft")
                .join("WinGet")
                .join("Links")
                .join(&exe);
            candidates.push(links);
            // Also scan WinGet Packages directory for Gyan.FFmpeg or BtbN.FFmpeg
            let pkgs = PathBuf::from(&local)
                .join("Microsoft")
                .join("WinGet")
                .join("Packages");
            if let Ok(entries) = std::fs::read_dir(&pkgs) {
                for entry in entries.flatten() {
                    let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if fname.contains("ffmpeg")
                        && let Some(found) = find_exe_recursive(&entry.path(), &exe, 4)
                    {
                        return Some(found);
                    }
                }
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            candidates.push(
                PathBuf::from(&profile)
                    .join("scoop")
                    .join("shims")
                    .join(&exe),
            );
        }
        candidates.push(PathBuf::from(r"C:\ProgramData\chocolatey\bin").join(&exe));
        candidates.push(PathBuf::from(r"C:\ffmpeg\bin").join(&exe));

        for c in candidates {
            if c.is_file() {
                return Some(c);
            }
        }
    }

    #[cfg(not(windows))]
    {
        for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
            let candidate = PathBuf::from(dir).join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

#[cfg(windows)]
fn find_exe_recursive(dir: &Path, exe: &str, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(exe)) {
            return Some(p);
        } else if p.is_dir()
            && let Some(found) = find_exe_recursive(&p, exe, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

pub fn install_hint() -> &'static str {
    #[cfg(windows)]
    {
        "winget install Gyan.FFmpeg  (or: scoop install ffmpeg)"
    }
    #[cfg(target_os = "macos")]
    {
        "brew install ffmpeg"
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        "sudo apt install ffmpeg  (or: sudo pacman -S ffmpeg / sudo dnf install ffmpeg)"
    }
}

pub fn require_ffmpeg() -> Result<PathBuf> {
    find_binary("ffmpeg").ok_or_else(|| {
        anyhow::anyhow!(
            "ffmpeg not found in PATH.\nInstall it with: {}",
            install_hint()
        )
    })
}

pub fn require_ffprobe() -> Result<PathBuf> {
    find_binary("ffprobe").ok_or_else(|| {
        anyhow::anyhow!(
            "ffprobe not found in PATH.\nInstall ffmpeg with: {}",
            install_hint()
        )
    })
}

/// Probe a media file using `ffprobe`.
pub fn probe_file(path: &Path) -> Result<MediaInfo> {
    if !path.exists() {
        bail!("file not found: {}", path.display());
    }
    let ffprobe = require_ffprobe()?;
    let output = Command::new(&ffprobe)
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .with_context(|| format!("failed to run ffprobe on {}", path.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("ffprobe failed on {}: {}", path.display(), stderr.trim());
    }

    let raw: RawFfprobe =
        serde_json::from_slice(&output.stdout).context("failed to parse ffprobe JSON output")?;

    let fs_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let format = raw.format.unwrap_or_default();

    let duration_secs = format
        .duration
        .as_deref()
        .and_then(|d| d.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0);

    let size_bytes = format
        .size
        .as_deref()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(fs_size);

    let overall_bitrate = format
        .bit_rate
        .as_deref()
        .and_then(|b| b.parse::<u64>().ok());

    let mut video = None;
    let mut audio = None;
    let mut subtitle_streams = 0;

    for stream in raw.streams.unwrap_or_default() {
        match stream.codec_type.as_deref() {
            Some("video") if video.is_none() => {
                // Skip attached cover art pictures (e.g. mp3 thumbnails)
                let is_attached_pic = stream
                    .disposition
                    .as_ref()
                    .and_then(|d| d.attached_pic)
                    .unwrap_or(0)
                    == 1;
                if is_attached_pic {
                    continue;
                }
                let fps = stream
                    .avg_frame_rate
                    .as_deref()
                    .and_then(parse_fraction)
                    .or_else(|| stream.r_frame_rate.as_deref().and_then(parse_fraction));
                video = Some(VideoStreamInfo {
                    codec: stream.codec_name.unwrap_or_else(|| "unknown".into()),
                    width: stream.width.unwrap_or(0),
                    height: stream.height.unwrap_or(0),
                    fps,
                    pix_fmt: stream.pix_fmt,
                    bitrate: stream.bit_rate.as_deref().and_then(|b| b.parse().ok()),
                });
            }
            Some("audio") if audio.is_none() => {
                audio = Some(AudioStreamInfo {
                    codec: stream.codec_name.unwrap_or_else(|| "unknown".into()),
                    sample_rate: stream.sample_rate.as_deref().and_then(|r| r.parse().ok()),
                    channels: stream.channels,
                    bitrate: stream.bit_rate.as_deref().and_then(|b| b.parse().ok()),
                });
            }
            Some("subtitle") => subtitle_streams += 1,
            _ => {}
        }
    }

    Ok(MediaInfo {
        path: path.to_path_buf(),
        format_name: format.format_name.unwrap_or_else(|| "unknown".into()),
        duration_secs,
        size_bytes,
        overall_bitrate,
        video,
        audio,
        subtitle_streams,
    })
}

/// Run `ffmpeg silencedetect` to compute non-silent segments to keep (for video+audio sync).
pub fn detect_nonsilent_segments(
    input: &Path,
    total_duration: f64,
    noise_db: f64,
    min_silence_secs: f64,
) -> Result<Vec<KeepSegment>> {
    let ffmpeg = require_ffmpeg()?;
    let filter = format!("silencedetect=noise={noise_db}dB:d={min_silence_secs}");
    let output = Command::new(&ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(input)
        .args(["-af", &filter, "-f", "null"])
        .arg(null_sink())
        .output()
        .context("failed to run ffmpeg silencedetect")?;

    let stderr = String::from_utf8_lossy(&output.stderr);
    Ok(parse_silencedetect_output(&stderr, total_duration))
}

pub fn parse_silencedetect_output(stderr: &str, total_duration: f64) -> Vec<KeepSegment> {
    let mut silences: Vec<(f64, f64)> = Vec::new();
    let mut current_start: Option<f64> = None;

    for line in stderr.lines() {
        if let Some(idx) = line.find("silence_start:") {
            let rest = line[idx + "silence_start:".len()..].trim();
            if let Some(tok) = rest.split_whitespace().next()
                && let Ok(val) = tok.parse::<f64>()
            {
                current_start = Some(val.max(0.0));
            }
        } else if let Some(idx) = line.find("silence_end:") {
            let rest = line[idx + "silence_end:".len()..].trim();
            if let Some(tok) = rest.split_whitespace().next()
                && let Ok(end_val) = tok.parse::<f64>()
            {
                let start_val = current_start.take().unwrap_or(0.0);
                if end_val > start_val {
                    silences.push((start_val, end_val.min(total_duration)));
                }
            }
        }
    }

    if let Some(open_start) = current_start
        && total_duration > open_start
    {
        silences.push((open_start, total_duration));
    }

    // Invert silence intervals into non-silent keep segments (with small 0.05s breath margin).
    let mut keeps = Vec::new();
    let mut cursor = 0.0_f64;
    for (s_start, s_end) in silences {
        let seg_end = (s_start + 0.05).min(total_duration);
        if seg_end - cursor > 0.08 {
            keeps.push(KeepSegment {
                start: cursor,
                end: seg_end,
            });
        }
        cursor = (s_end - 0.05).max(cursor);
    }
    if total_duration - cursor > 0.08 {
        keeps.push(KeepSegment {
            start: cursor,
            end: total_duration,
        });
    }
    keeps
}

pub fn null_sink() -> &'static str {
    #[cfg(windows)]
    {
        "NUL"
    }
    #[cfg(not(windows))]
    {
        "/dev/null"
    }
}

pub fn detect_doctor() -> DoctorReport {
    let ffmpeg_path = find_binary("ffmpeg");
    let ffprobe_path = find_binary("ffprobe");

    let ffmpeg_version = ffmpeg_path.as_deref().and_then(read_first_version_line);
    let ffprobe_version = ffprobe_path.as_deref().and_then(read_first_version_line);

    let interesting_sw = [
        "libx264",
        "libx265",
        "libvpx-vp9",
        "libaom-av1",
        "libsvtav1",
        "libmp3lame",
        "libopus",
        "aac",
    ];
    let interesting_hw = [
        "h264_nvenc",
        "hevc_nvenc",
        "h264_qsv",
        "hevc_qsv",
        "h264_amf",
        "hevc_amf",
        "h264_videotoolbox",
        "hevc_videotoolbox",
    ];

    let mut encoders = Vec::new();
    let mut hw_encoders = Vec::new();

    if let Some(ff) = &ffmpeg_path
        && let Ok(out) = Command::new(ff)
            .args(["-hide_banner", "-encoders"])
            .output()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        for enc in interesting_sw {
            if text.contains(&format!(" {enc} ")) {
                encoders.push(enc.to_string());
            }
        }
        for enc in interesting_hw {
            if text.contains(&format!(" {enc} ")) {
                hw_encoders.push(enc.to_string());
            }
        }
    }

    DoctorReport {
        ffmpeg_path,
        ffmpeg_version,
        ffprobe_path,
        ffprobe_version,
        encoders,
        hw_encoders,
        install_hint: install_hint().to_string(),
    }
}

fn read_first_version_line(bin: &Path) -> Option<String> {
    let out = Command::new(bin).arg("-version").output().ok()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout.lines().next().map(|l| l.trim().to_string())
}

fn parse_fraction(raw: &str) -> Option<f64> {
    let mut parts = raw.split('/');
    let num: f64 = parts.next()?.parse().ok()?;
    let den: f64 = parts.next().unwrap_or("1").parse().ok()?;
    if den == 0.0 || num <= 0.0 {
        return None;
    }
    let v = num / den;
    if v.is_finite() && v < 1000.0 {
        Some(v)
    } else {
        None
    }
}

#[derive(Debug, Deserialize)]
struct RawFfprobe {
    format: Option<RawFormat>,
    streams: Option<Vec<RawStream>>,
}

#[derive(Debug, Default, Deserialize)]
struct RawFormat {
    format_name: Option<String>,
    duration: Option<String>,
    size: Option<String>,
    bit_rate: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    pix_fmt: Option<String>,
    bit_rate: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
    disposition: Option<RawDisposition>,
}

#[derive(Debug, Deserialize)]
struct RawDisposition {
    attached_pic: Option<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_silencedetect() {
        let log = "\
[silencedetect @ 0x1] silence_start: 0
[silencedetect @ 0x1] silence_end: 2.0 | silence_duration: 2.0
[silencedetect @ 0x1] silence_start: 5.5
[silencedetect @ 0x1] silence_end: 8.0 | silence_duration: 2.5
";
        let segs = parse_silencedetect_output(log, 10.0);
        assert_eq!(segs.len(), 2);
        assert!((segs[0].start - 1.95).abs() < 1e-3);
        assert!((segs[0].end - 5.55).abs() < 1e-3);
        assert!((segs[1].start - 7.95).abs() < 1e-3);
        assert!((segs[1].end - 10.0).abs() < 1e-3);
    }
}
