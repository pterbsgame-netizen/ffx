use crate::probe::{KeepSegment, MediaInfo, null_sink};
use crate::units::{build_atempo_chain, format_bytes, format_ffmpeg_time};
use anyhow::{Result, bail};
use clap::ValueEnum;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlatformPreset {
    Discord,
    DiscordNitro,
    Telegram,
    Whatsapp,
    Twitter,
    Web,
}

impl PlatformPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Discord => "Discord (10 MB)",
            Self::DiscordNitro => "Discord Nitro (50 MB)",
            Self::Telegram => "Telegram (50 MB)",
            Self::Whatsapp => "WhatsApp (16 MB)",
            Self::Twitter => "Twitter / X (1080p)",
            Self::Web => "Web (MP4 faststart)",
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            Self::Discord => "discord",
            Self::DiscordNitro => "nitro",
            Self::Telegram => "telegram",
            Self::Whatsapp => "whatsapp",
            Self::Twitter => "twitter",
            Self::Web => "web",
        }
    }

    /// Target size in bytes (slightly below hard platform cap for safe uploads).
    pub fn target_size_bytes(self) -> Option<u64> {
        match self {
            Self::Discord => Some(9_700_000),
            Self::DiscordNitro => Some(48_500_000),
            Self::Telegram => Some(48_500_000),
            Self::Whatsapp => Some(15_500_000),
            Self::Twitter => None,
            Self::Web => None,
        }
    }

    pub fn default_max_height(self) -> Option<u32> {
        match self {
            Self::Discord => Some(720),
            Self::Whatsapp => Some(720),
            Self::Twitter => Some(1080),
            Self::DiscordNitro | Self::Telegram | Self::Web => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    High,
    Medium,
    Low,
}

impl Quality {
    pub fn x264_crf(self) -> u8 {
        match self {
            Self::High => 19,
            Self::Medium => 23,
            Self::Low => 28,
        }
    }

    pub fn x265_crf(self) -> u8 {
        match self {
            Self::High => 22,
            Self::Medium => 26,
            Self::Low => 30,
        }
    }

    pub fn vp9_crf(self) -> u8 {
        match self {
            Self::High => 24,
            Self::Medium => 31,
            Self::Low => 37,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoCodecChoice {
    H264,
    H265,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    Mp3,
    Wav,
    Flac,
    Ogg,
    Opus,
    M4a,
    Copy,
}

impl AudioFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Wav => "wav",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
            Self::Opus => "opus",
            Self::M4a => "m4a",
            Self::Copy => "m4a",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ResizePreset {
    #[value(name = "2160p", alias = "4k")]
    P2160,
    #[value(name = "1080p", alias = "fhd")]
    P1080,
    #[value(name = "720p", alias = "hd")]
    P720,
    #[value(name = "480p", alias = "sd")]
    P480,
    #[value(name = "360p")]
    P360,
    #[value(name = "vertical", alias = "shorts")]
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FrameFormat {
    Png,
    #[value(alias = "jpeg")]
    Jpg,
    Webp,
}

impl FrameFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
            Self::Webp => "webp",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RotateOp {
    #[value(name = "90", alias = "cw")]
    Cw90,
    #[value(name = "180")]
    R180,
    #[value(name = "270", alias = "ccw")]
    Ccw270,
    #[value(name = "hflip")]
    HFlip,
    #[value(name = "vflip")]
    VFlip,
}

impl RotateOp {
    pub fn filter(self) -> &'static str {
        match self {
            Self::Cw90 => "transpose=1",
            Self::Ccw270 => "transpose=2",
            Self::R180 => "hflip,vflip",
            Self::HFlip => "hflip",
            Self::VFlip => "vflip",
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            Self::Cw90 => "rot90",
            Self::Ccw270 => "rot270",
            Self::R180 => "rot180",
            Self::HFlip => "hflip",
            Self::VFlip => "vflip",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cw90 => "90 deg clockwise",
            Self::Ccw270 => "270 deg (90 deg counter-clockwise)",
            Self::R180 => "180 deg",
            Self::HFlip => "horizontal flip",
            Self::VFlip => "vertical flip",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MergeInputMeta {
    pub has_audio: bool,
    pub duration_secs: Option<f64>,
}

#[derive(Debug, Clone)]
pub enum TaskSpec {
    Compress {
        input: PathBuf,
        output: Option<PathBuf>,
        target_size_bytes: Option<u64>,
        preset: Option<PlatformPreset>,
        quality: Quality,
        codec: VideoCodecChoice,
        max_height: Option<u32>,
        fps: Option<u32>,
        no_audio: bool,
    },
    Cut {
        input: PathBuf,
        output: Option<PathBuf>,
        from: Option<f64>,
        to: Option<f64>,
        duration: Option<f64>,
        accurate: bool,
    },
    Gif {
        input: PathBuf,
        output: Option<PathBuf>,
        from: Option<f64>,
        to: Option<f64>,
        duration: Option<f64>,
        fps: u32,
        width: u32,
    },
    Audio {
        input: PathBuf,
        output: Option<PathBuf>,
        format: AudioFormat,
        bitrate: Option<String>,
        normalize: bool,
    },
    Convert {
        input: PathBuf,
        output: Option<PathBuf>,
        to: Option<String>,
        quality: Quality,
        no_audio: bool,
    },
    Resize {
        input: PathBuf,
        output: Option<PathBuf>,
        width: Option<u32>,
        height: Option<u32>,
        preset: Option<ResizePreset>,
        quality: Quality,
    },
    Speed {
        input: PathBuf,
        output: Option<PathBuf>,
        factor: f64,
        no_audio: bool,
    },
    Merge {
        inputs: Vec<PathBuf>,
        output: Option<PathBuf>,
        reencode: bool,
        input_meta: Option<Vec<MergeInputMeta>>,
    },
    Mute {
        input: PathBuf,
        output: Option<PathBuf>,
    },
    Subs {
        input: PathBuf,
        subtitle: PathBuf,
        output: Option<PathBuf>,
        soft: bool,
    },
    Silence {
        input: PathBuf,
        output: Option<PathBuf>,
        noise_db: f64,
        min_duration: f64,
        /// Populated for video inputs after running `silencedetect`; empty means audio-only filter or preview.
        keep_segments: Option<Vec<KeepSegment>>,
    },
    Frame {
        input: PathBuf,
        output: Option<PathBuf>,
        at: Option<f64>,
        format: Option<FrameFormat>,
        width: Option<u32>,
    },
    Rotate {
        input: PathBuf,
        output: Option<PathBuf>,
        op: RotateOp,
        quality: Quality,
    },
}

#[derive(Debug, Clone)]
pub struct PlanOptions {
    pub overwrite: bool,
    /// Optional prefix for two-pass log files (filled with temp path during execution).
    pub passlog_prefix: Option<PathBuf>,
    /// Optional concat list path for `merge` (filled with temp path during execution).
    pub concat_list_path: Option<PathBuf>,
}

impl Default for PlanOptions {
    fn default() -> Self {
        Self {
            overwrite: true,
            passlog_prefix: None,
            concat_list_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct FfmpegStep {
    pub label: String,
    pub args: Vec<String>,
}

impl FfmpegStep {
    pub fn shell_command(&self) -> String {
        let mut out = String::from("ffmpeg");
        for arg in &self.args {
            out.push(' ');
            out.push_str(&shell_quote(arg));
        }
        out
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct FlagExplanation {
    pub flag: String,
    pub meaning: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecutionPlan {
    pub action: String,
    pub summary: String,
    pub inputs: Vec<PathBuf>,
    pub output: PathBuf,
    pub expected_duration_secs: Option<f64>,
    pub steps: Vec<FfmpegStep>,
    pub explanations: Vec<FlagExplanation>,
    pub warnings: Vec<String>,
    pub needs_concat_list: bool,
}

pub fn build_plan(
    spec: &TaskSpec,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    match spec {
        TaskSpec::Compress {
            input,
            output,
            target_size_bytes,
            preset,
            quality,
            codec,
            max_height,
            fps,
            no_audio,
        } => plan_compress(
            input,
            output.as_deref(),
            *target_size_bytes,
            *preset,
            *quality,
            *codec,
            *max_height,
            *fps,
            *no_audio,
            media,
            opts,
        ),
        TaskSpec::Cut {
            input,
            output,
            from,
            to,
            duration,
            accurate,
        } => plan_cut(
            input,
            output.as_deref(),
            *from,
            *to,
            *duration,
            *accurate,
            media,
            opts,
        ),
        TaskSpec::Gif {
            input,
            output,
            from,
            to,
            duration,
            fps,
            width,
        } => plan_gif(
            input,
            output.as_deref(),
            *from,
            *to,
            *duration,
            *fps,
            *width,
            media,
            opts,
        ),
        TaskSpec::Audio {
            input,
            output,
            format,
            bitrate,
            normalize,
        } => plan_audio(
            input,
            output.as_deref(),
            *format,
            bitrate.as_deref(),
            *normalize,
            media,
            opts,
        ),
        TaskSpec::Convert {
            input,
            output,
            to,
            quality,
            no_audio,
        } => plan_convert(
            input,
            output.as_deref(),
            to.as_deref(),
            *quality,
            *no_audio,
            media,
            opts,
        ),
        TaskSpec::Resize {
            input,
            output,
            width,
            height,
            preset,
            quality,
        } => plan_resize(
            input,
            output.as_deref(),
            *width,
            *height,
            *preset,
            *quality,
            media,
            opts,
        ),
        TaskSpec::Speed {
            input,
            output,
            factor,
            no_audio,
        } => plan_speed(input, output.as_deref(), *factor, *no_audio, media, opts),
        TaskSpec::Merge {
            inputs,
            output,
            reencode,
            input_meta,
        } => plan_merge(
            inputs,
            output.as_deref(),
            *reencode,
            input_meta.as_deref(),
            media,
            opts,
        ),
        TaskSpec::Mute { input, output } => plan_mute(input, output.as_deref(), media, opts),
        TaskSpec::Subs {
            input,
            subtitle,
            output,
            soft,
        } => plan_subs(input, subtitle, output.as_deref(), *soft, media, opts),
        TaskSpec::Silence {
            input,
            output,
            noise_db,
            min_duration,
            keep_segments,
        } => plan_silence(
            input,
            output.as_deref(),
            *noise_db,
            *min_duration,
            keep_segments.as_deref(),
            media,
            opts,
        ),
        TaskSpec::Frame {
            input,
            output,
            at,
            format,
            width,
        } => plan_frame(input, output.as_deref(), *at, *format, *width, media, opts),
        TaskSpec::Rotate {
            input,
            output,
            op,
            quality,
        } => plan_rotate(input, output.as_deref(), *op, *quality, media, opts),
    }
}

#[allow(clippy::too_many_arguments)]
fn plan_compress(
    input: &Path,
    output: Option<&Path>,
    explicit_size: Option<u64>,
    preset: Option<PlatformPreset>,
    quality: Quality,
    codec: VideoCodecChoice,
    explicit_max_height: Option<u32>,
    fps: Option<u32>,
    no_audio: bool,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    let target_bytes = explicit_size.or_else(|| preset.and_then(|p| p.target_size_bytes()));
    let suffix = preset
        .map(|p| p.suffix().to_string())
        .or_else(|| target_bytes.map(|b| format!("{}mb", (b / 1_000_000).max(1))))
        .unwrap_or_else(|| "compressed".to_string());
    let out_path = resolve_output(input, output, &suffix, Some("mp4"));

    let mut warnings = Vec::new();
    let mut explanations = Vec::new();
    let vcodec = match codec {
        VideoCodecChoice::H264 => "libx264",
        VideoCodecChoice::H265 => "libx265",
    };

    let has_audio = !no_audio && media.map(|m| m.audio.is_some()).unwrap_or(true);
    let duration = media.and_then(|m| m.duration_secs);

    let mut max_h = explicit_max_height.or_else(|| preset.and_then(|p| p.default_max_height()));
    let effective_fps = fps.or_else(|| {
        if preset == Some(PlatformPreset::Twitter) {
            Some(60)
        } else {
            None
        }
    });

    // If targeting a concrete byte budget, compute accurate 2-pass bitrates!
    if let Some(budget) = target_bytes {
        let dur = match duration {
            Some(d) if d > 0.1 => d,
            _ => {
                warnings.push(
                    "Could not probe exact video duration; assuming 60s for bitrate preview."
                        .to_string(),
                );
                60.0
            }
        };

        // Leave 4% headroom for MP4 muxing overhead + audio packet padding
        let usable_bytes = (budget as f64) * 0.96;
        let total_kbps = (usable_bytes * 8.0) / dur / 1000.0;

        let audio_kbps: f64 = if !has_audio {
            0.0
        } else if total_kbps > 700.0 {
            128.0
        } else if total_kbps > 350.0 {
            96.0
        } else if total_kbps > 180.0 {
            64.0
        } else {
            48.0
        };

        let video_kbps = (total_kbps - audio_kbps).max(80.0);
        if total_kbps - audio_kbps < 80.0 {
            warnings.push(format!(
                "Target size {} is very tight for {:.1}s video — using minimum floor 80 kbps video.",
                format_bytes(budget),
                dur
            ));
        }

        // Auto-downscale if bitrate is too low for high resolution and user didn't lock max_height
        if explicit_max_height.is_none() {
            if video_kbps < 400.0 {
                max_h = Some(max_h.map(|h| h.min(480)).unwrap_or(480));
            } else if video_kbps < 1200.0 {
                max_h = Some(max_h.map(|h| h.min(720)).unwrap_or(720));
            }
        }

        let vf = build_video_filters(max_h, effective_fps, media);
        let passlog = opts
            .passlog_prefix
            .as_deref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "ffx_2pass".to_string());

        let vbit_arg = format!("{}k", video_kbps.round() as u64);
        let maxrate_arg = format!("{}k", (video_kbps * 1.15).round() as u64);
        let bufsize_arg = format!("{}k", (video_kbps * 2.0).round() as u64);

        // Pass 1 (analysis) always writes to null sink + temp passlog, so it must pass -y
        // (otherwise ffmpeg aborts with "File 'NUL' / '/dev/null' already exists" under -n).
        let mut p1 = common_head(true);
        p1.extend(["-i".into(), path_str(input)]);
        if let Some(ref f) = vf {
            p1.extend(["-vf".into(), f.clone()]);
        }
        p1.extend([
            "-c:v".into(),
            vcodec.into(),
            "-b:v".into(),
            vbit_arg.clone(),
            "-maxrate".into(),
            maxrate_arg.clone(),
            "-bufsize".into(),
            bufsize_arg.clone(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-pass".into(),
            "1".into(),
            "-passlogfile".into(),
            passlog.clone(),
            "-an".into(),
            "-f".into(),
            "null".into(),
            null_sink().into(),
        ]);

        // Pass 2 (final encode)
        let mut p2 = common_head(opts.overwrite);
        p2.extend(["-i".into(), path_str(input)]);
        if let Some(ref f) = vf {
            p2.extend(["-vf".into(), f.clone()]);
        }
        p2.extend([
            "-c:v".into(),
            vcodec.into(),
            "-b:v".into(),
            vbit_arg.clone(),
            "-maxrate".into(),
            maxrate_arg,
            "-bufsize".into(),
            bufsize_arg,
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-pass".into(),
            "2".into(),
            "-passlogfile".into(),
            passlog,
        ]);
        if codec == VideoCodecChoice::H265 {
            p2.extend(["-tag:v".into(), "hvc1".into()]);
        }
        if has_audio {
            p2.extend([
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                format!("{}k", audio_kbps as u64),
            ]);
        } else {
            p2.push("-an".into());
        }
        p2.extend(["-movflags".into(), "+faststart".into(), path_str(&out_path)]);

        explanations.push(explain(
            "-pass 1 / -pass 2",
            "Two-pass encoding hits the target file size accurately with best visual quality.",
        ));
        explanations.push(explain(
            &format!("-b:v {vbit_arg}"),
            &format!(
                "Calculated video bitrate for {} over {:.1}s (with 4% container headroom).",
                format_bytes(budget),
                dur
            ),
        ));
        if let Some(h) = max_h {
            explanations.push(explain(
                &format!("max height {h}p"),
                "Caps resolution (never upscales) with even dimensions so playback works everywhere.",
            ));
        }
        explanations.push(explain(
            "-pix_fmt yuv420p",
            "Ensures compatibility with Discord, Telegram, Safari, iOS, and Android.",
        ));
        explanations.push(explain(
            "-movflags +faststart",
            "Moves MP4 index to the start so videos begin playing immediately online.",
        ));

        let label_target = preset
            .map(|p| p.label().to_string())
            .unwrap_or_else(|| format!("target {}", format_bytes(budget)));

        return Ok(ExecutionPlan {
            action: "compress".into(),
            summary: format!(
                "Two-pass compress for {label_target} ({vcodec}, video {vbit_arg}, audio {}k)",
                audio_kbps as u64
            ),
            inputs: vec![input.to_path_buf()],
            output: out_path,
            expected_duration_secs: duration,
            steps: vec![
                FfmpegStep {
                    label: "Pass 1/2 (analyzing video)".into(),
                    args: p1,
                },
                FfmpegStep {
                    label: "Pass 2/2 (encoding target size)".into(),
                    args: p2,
                },
            ],
            explanations,
            warnings,
            needs_concat_list: false,
        });
    }

    // Quality / CRF single-pass mode
    let crf = match codec {
        VideoCodecChoice::H264 => quality.x264_crf(),
        VideoCodecChoice::H265 => quality.x265_crf(),
    };
    let vf = build_video_filters(max_h, effective_fps, media);
    let mut args = common_head(opts.overwrite);
    args.extend(["-i".into(), path_str(input)]);
    if let Some(f) = vf {
        args.extend(["-vf".into(), f]);
    }
    args.extend([
        "-c:v".into(),
        vcodec.into(),
        "-crf".into(),
        crf.to_string(),
        "-preset".into(),
        "medium".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
    ]);
    if codec == VideoCodecChoice::H265 {
        args.extend(["-tag:v".into(), "hvc1".into()]);
    }
    if has_audio {
        args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "128k".into()]);
    } else {
        args.push("-an".into());
    }
    args.extend(["-movflags".into(), "+faststart".into(), path_str(&out_path)]);

    explanations.push(explain(
        &format!("-c:v {vcodec} -crf {crf}"),
        "Constant Rate Factor balances file size and consistent perceptual quality.",
    ));
    explanations.push(explain(
        "-pix_fmt yuv420p -movflags +faststart",
        "Universal player compatibility + instant web/chat streaming.",
    ));

    Ok(ExecutionPlan {
        action: "compress".into(),
        summary: format!("Compress ({vcodec}, CRF {crf})"),
        inputs: vec![input.to_path_buf()],
        output: out_path,
        expected_duration_secs: duration,
        steps: vec![FfmpegStep {
            label: "Compressing video".into(),
            args,
        }],
        explanations,
        warnings,
        needs_concat_list: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn plan_cut(
    input: &Path,
    output: Option<&Path>,
    from: Option<f64>,
    to: Option<f64>,
    duration: Option<f64>,
    accurate: bool,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    if from.is_none() && to.is_none() && duration.is_none() {
        bail!("specify at least one of --from, --to, or --duration");
    }
    if to.is_some() && duration.is_some() {
        bail!("use either --to or --duration, not both");
    }
    if let (Some(f), Some(t)) = (from, to)
        && t <= f
    {
        bail!("--to ({t}s) must be greater than --from ({f}s)");
    }

    let out_path = resolve_output(input, output, "cut", None);
    let mut args = common_head(opts.overwrite);
    let mut explanations = Vec::new();

    if accurate {
        args.extend(["-i".into(), path_str(input)]);
        if let Some(f) = from {
            args.extend(["-ss".into(), format_ffmpeg_time(f)]);
        }
        if let Some(t) = to {
            args.extend(["-to".into(), format_ffmpeg_time(t)]);
        } else if let Some(d) = duration {
            args.extend(["-t".into(), format_ffmpeg_time(d)]);
        }
        args.extend([
            "-c:v".into(),
            "libx264".into(),
            "-crf".into(),
            "20".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            "160k".into(),
            "-movflags".into(),
            "+faststart".into(),
            path_str(&out_path),
        ]);
        explanations.push(explain(
            "-ss after -i + libx264",
            "Frame-accurate cut by re-encoding cleanly from the exact timestamp.",
        ));
    } else {
        if let Some(f) = from {
            args.extend(["-ss".into(), format_ffmpeg_time(f)]);
        }
        args.extend(["-i".into(), path_str(input)]);
        if let Some(t) = to {
            let clip_dur = t - from.unwrap_or(0.0);
            args.extend(["-t".into(), format_ffmpeg_time(clip_dur)]);
        } else if let Some(d) = duration {
            args.extend(["-t".into(), format_ffmpeg_time(d)]);
        }
        args.extend([
            "-c".into(),
            "copy".into(),
            "-avoid_negative_ts".into(),
            "make_zero".into(),
            path_str(&out_path),
        ]);
        explanations.push(explain(
            "-c copy",
            "Stream copy: instant and zero quality loss (snaps to nearest keyframe; use --accurate if you need exact frame cuts).",
        ));
    }

    let expected_dur = if let Some(d) = duration {
        Some(d)
    } else if let Some(t) = to {
        Some((t - from.unwrap_or(0.0)).max(0.1))
    } else {
        media
            .and_then(|m| m.duration_secs)
            .map(|total| (total - from.unwrap_or(0.0)).max(0.1))
    };

    Ok(ExecutionPlan {
        action: "cut".into(),
        summary: format!(
            "Cut clip ({})",
            if accurate {
                "frame-accurate"
            } else {
                "fast lossless copy"
            }
        ),
        inputs: vec![input.to_path_buf()],
        output: out_path,
        expected_duration_secs: expected_dur,
        steps: vec![FfmpegStep {
            label: "Cutting media".into(),
            args,
        }],
        explanations,
        warnings: Vec::new(),
        needs_concat_list: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn plan_gif(
    input: &Path,
    output: Option<&Path>,
    from: Option<f64>,
    to: Option<f64>,
    duration: Option<f64>,
    fps: u32,
    width: u32,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    if to.is_some() && duration.is_some() {
        bail!("use either --to or --duration, not both");
    }
    let out_path = resolve_output(input, output, "", Some("gif"));
    let mut args = common_head(opts.overwrite);

    if let Some(f) = from {
        args.extend(["-ss".into(), format_ffmpeg_time(f)]);
    }
    args.extend(["-i".into(), path_str(input)]);
    if let Some(t) = to {
        let dur = t - from.unwrap_or(0.0);
        if dur <= 0.0 {
            bail!("--to must be greater than --from");
        }
        args.extend(["-t".into(), format_ffmpeg_time(dur)]);
    } else if let Some(d) = duration {
        args.extend(["-t".into(), format_ffmpeg_time(d)]);
    }

    let filter = format!(
        "fps={fps},scale={width}:-1:flags=lanczos,split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=5"
    );
    args.extend([
        "-vf".into(),
        filter,
        "-loop".into(),
        "0".into(),
        path_str(&out_path),
    ]);

    let expected_dur = duration
        .or_else(|| to.map(|t| (t - from.unwrap_or(0.0)).max(0.1)))
        .or_else(|| {
            media
                .and_then(|m| m.duration_secs)
                .map(|total| (total - from.unwrap_or(0.0)).max(0.1))
        });

    let mut warnings = Vec::new();
    if expected_dur.is_some_and(|d| d > 20.0) {
        warnings.push("Clip is longer than 20s — GIF files can get very large. Consider --from/--to or lower --fps/--width.".into());
    }

    Ok(ExecutionPlan {
        action: "gif".into(),
        summary: format!("Create high-quality palette GIF ({width}px wide, {fps} fps)"),
        inputs: vec![input.to_path_buf()],
        output: out_path,
        expected_duration_secs: expected_dur,
        steps: vec![FfmpegStep {
            label: "Generating palette GIF".into(),
            args,
        }],
        explanations: vec![
            explain(
                "palettegen + paletteuse",
                "Builds a custom 256-color palette for your video instead of ffmpeg's grainy default palette.",
            ),
            explain(
                "flags=lanczos",
                "Sharp downscaling filter that keeps text and edges crisp.",
            ),
        ],
        warnings,
        needs_concat_list: false,
    })
}

fn plan_audio(
    input: &Path,
    output: Option<&Path>,
    format: AudioFormat,
    bitrate: Option<&str>,
    normalize: bool,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    if format == AudioFormat::Copy && normalize {
        bail!("--normalize requires re-encoding and cannot be combined with --format copy");
    }

    let out_path = resolve_output(input, output, "", Some(format.extension()));
    let mut args = common_head(opts.overwrite);
    args.extend(["-i".into(), path_str(input), "-vn".into()]);

    if normalize {
        args.extend(["-af".into(), "loudnorm=I=-16:TP=-1.5:LRA=11".into()]);
    }

    let mut explanations = vec![explain(
        "-vn",
        "Drops all video streams and keeps only audio.",
    )];

    match format {
        AudioFormat::Mp3 => {
            args.extend(["-c:a".into(), "libmp3lame".into()]);
            if let Some(b) = bitrate {
                args.extend(["-b:a".into(), b.into()]);
            } else {
                args.extend(["-q:a".into(), "2".into()]);
                explanations.push(explain(
                    "-q:a 2",
                    "High-quality VBR MP3 (~190 kbps average).",
                ));
            }
        }
        AudioFormat::Wav => {
            args.extend(["-c:a".into(), "pcm_s16le".into()]);
        }
        AudioFormat::Flac => {
            args.extend(["-c:a".into(), "flac".into()]);
        }
        AudioFormat::Ogg => {
            args.extend(["-c:a".into(), "libvorbis".into()]);
            args.extend(["-b:a".into(), bitrate.unwrap_or("192k").into()]);
        }
        AudioFormat::Opus => {
            args.extend(["-c:a".into(), "libopus".into()]);
            args.extend(["-b:a".into(), bitrate.unwrap_or("128k").into()]);
        }
        AudioFormat::M4a => {
            args.extend(["-c:a".into(), "aac".into()]);
            args.extend(["-b:a".into(), bitrate.unwrap_or("192k").into()]);
        }
        AudioFormat::Copy => {
            args.extend(["-c:a".into(), "copy".into()]);
        }
    }

    if normalize {
        explanations.push(explain(
            "-af loudnorm",
            "EBU R128 loudness normalization (-16 LUFS) for consistent listening volume.",
        ));
    }

    args.push(path_str(&out_path));

    Ok(ExecutionPlan {
        action: "audio".into(),
        summary: format!(
            "Extract audio as {}{}",
            format.extension().to_uppercase(),
            if normalize { " (loudnorm)" } else { "" }
        ),
        inputs: vec![input.to_path_buf()],
        output: out_path,
        expected_duration_secs: media.and_then(|m| m.duration_secs),
        steps: vec![FfmpegStep {
            label: "Extracting audio".into(),
            args,
        }],
        explanations,
        warnings: Vec::new(),
        needs_concat_list: false,
    })
}

fn plan_convert(
    input: &Path,
    output: Option<&Path>,
    to: Option<&str>,
    quality: Quality,
    no_audio: bool,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    let ext = to
        .map(|s| s.trim_start_matches('.').to_ascii_lowercase())
        .or_else(|| {
            output
                .and_then(|p| p.extension())
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
        })
        .ok_or_else(|| anyhow::anyhow!("specify target format via --to <ext> or -o <file.ext>"))?;

    let out_path = resolve_output(input, output, "", Some(&ext));
    let mut args = common_head(opts.overwrite);
    args.extend(["-i".into(), path_str(input)]);
    let mut explanations = Vec::new();

    match ext.as_str() {
        "mp4" | "mov" | "mkv" => {
            let crf = quality.x264_crf();
            args.extend([
                "-c:v".into(),
                "libx264".into(),
                "-crf".into(),
                crf.to_string(),
                "-pix_fmt".into(),
                "yuv420p".into(),
            ]);
            if no_audio {
                args.push("-an".into());
            } else {
                args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "160k".into()]);
            }
            if ext == "mp4" || ext == "mov" {
                args.extend(["-movflags".into(), "+faststart".into()]);
            }
            explanations.push(explain(
                &format!("libx264 CRF {crf} + aac"),
                "Standard H.264 + AAC output compatible with virtually every player.",
            ));
        }
        "webm" => {
            let crf = quality.vp9_crf();
            args.extend([
                "-c:v".into(),
                "libvpx-vp9".into(),
                "-crf".into(),
                crf.to_string(),
                "-b:v".into(),
                "0".into(),
            ]);
            if no_audio {
                args.push("-an".into());
            } else {
                args.extend([
                    "-c:a".into(),
                    "libopus".into(),
                    "-b:a".into(),
                    "128k".into(),
                ]);
            }
            explanations.push(explain(
                &format!("libvpx-vp9 -crf {crf} -b:v 0"),
                "Constant-quality VP9 + Opus for open web playback.",
            ));
        }
        "mp3" => {
            args.extend([
                "-vn".into(),
                "-c:a".into(),
                "libmp3lame".into(),
                "-q:a".into(),
                "2".into(),
            ]);
        }
        "wav" => {
            args.extend(["-vn".into(), "-c:a".into(), "pcm_s16le".into()]);
        }
        "flac" => {
            args.extend(["-vn".into(), "-c:a".into(), "flac".into()]);
        }
        "opus" => {
            args.extend([
                "-vn".into(),
                "-c:a".into(),
                "libopus".into(),
                "-b:a".into(),
                "128k".into(),
            ]);
        }
        "m4a" => {
            args.extend([
                "-vn".into(),
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
            ]);
        }
        "webp" => {
            args.extend(["-c:v".into(), "libwebp".into(), "-q:v".into(), "80".into()]);
        }
        "jpg" | "jpeg" => {
            args.extend(["-q:v".into(), "2".into()]);
        }
        _ => {
            // Let ffmpeg pick defaults for other container formats
            if no_audio {
                args.push("-an".into());
            }
        }
    }

    args.push(path_str(&out_path));

    Ok(ExecutionPlan {
        action: "convert".into(),
        summary: format!("Convert to .{ext}"),
        inputs: vec![input.to_path_buf()],
        output: out_path,
        expected_duration_secs: media.and_then(|m| m.duration_secs),
        steps: vec![FfmpegStep {
            label: format!("Converting to .{ext}"),
            args,
        }],
        explanations,
        warnings: Vec::new(),
        needs_concat_list: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn plan_resize(
    input: &Path,
    output: Option<&Path>,
    width: Option<u32>,
    height: Option<u32>,
    preset: Option<ResizePreset>,
    quality: Quality,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    let (scale_filter, suffix, desc) = match (preset, width, height) {
        (Some(ResizePreset::P2160), _, _) => {
            ("scale=-2:2160".into(), "2160p".into(), "2160p (4K)".into())
        }
        (Some(ResizePreset::P1080), _, _) => {
            ("scale=-2:1080".into(), "1080p".into(), "1080p".into())
        }
        (Some(ResizePreset::P720), _, _) => ("scale=-2:720".into(), "720p".into(), "720p".into()),
        (Some(ResizePreset::P480), _, _) => ("scale=-2:480".into(), "480p".into(), "480p".into()),
        (Some(ResizePreset::P360), _, _) => ("scale=-2:360".into(), "360p".into(), "360p".into()),
        (Some(ResizePreset::Vertical), _, _) => (
            "scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920".into(),
            "vertical".into(),
            "1080x1920 vertical (9:16 crop)".into(),
        ),
        (None, Some(w), Some(h)) => (
            format!("scale={}:{}", even(w), even(h)),
            format!("{w}x{h}"),
            format!("{w}x{h}"),
        ),
        (None, Some(w), None) => (
            format!("scale={}:-2", even(w)),
            format!("{w}w"),
            format!("width {w}px"),
        ),
        (None, None, Some(h)) => (
            format!("scale=-2:{}", even(h)),
            format!("{h}p"),
            format!("height {h}px"),
        ),
        (None, None, None) => bail!("specify --preset (e.g. 720p), --width, or --height"),
    };

    let out_path = resolve_output(input, output, &suffix, None);
    let crf = quality.x264_crf();
    let mut args = common_head(opts.overwrite);
    args.extend([
        "-i".into(),
        path_str(input),
        "-vf".into(),
        scale_filter.clone(),
        "-c:v".into(),
        "libx264".into(),
        "-crf".into(),
        crf.to_string(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-c:a".into(),
        "copy".into(),
        "-movflags".into(),
        "+faststart".into(),
        path_str(&out_path),
    ]);

    Ok(ExecutionPlan {
        action: "resize".into(),
        summary: format!("Resize video to {desc}"),
        inputs: vec![input.to_path_buf()],
        output: out_path,
        expected_duration_secs: media.and_then(|m| m.duration_secs),
        steps: vec![FfmpegStep {
            label: format!("Resizing to {desc}"),
            args,
        }],
        explanations: vec![
            explain(
                &format!("-vf {scale_filter}"),
                "Uses -2 to preserve aspect ratio while keeping dimensions divisible by 2 (required by H.264).",
            ),
            explain(
                "-c:a copy",
                "Copies original audio untouched without quality loss.",
            ),
        ],
        warnings: Vec::new(),
        needs_concat_list: false,
    })
}

fn plan_speed(
    input: &Path,
    output: Option<&Path>,
    factor: f64,
    no_audio: bool,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    let suffix = format!(
        "{}x",
        format!("{factor:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
    );
    let out_path = resolve_output(input, output, &suffix, None);
    let has_video = media.map(|m| m.video.is_some()).unwrap_or(true);
    let has_audio = !no_audio && media.map(|m| m.audio.is_some()).unwrap_or(true);

    let mut args = common_head(opts.overwrite);
    args.extend(["-i".into(), path_str(input)]);

    let mut explanations = Vec::new();
    let pts_mult = 1.0 / factor;

    if has_video {
        let vf = format!("setpts={pts_mult:.6}*PTS");
        args.extend([
            "-vf".into(),
            vf.clone(),
            "-c:v".into(),
            "libx264".into(),
            "-crf".into(),
            "21".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]);
        explanations.push(explain(
            &format!("-vf {vf}"),
            "Scales presentation timestamps to speed up or slow down video frames.",
        ));
    }

    if has_audio {
        let atempo = build_atempo_chain(factor);
        args.extend([
            "-af".into(),
            atempo.clone(),
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            "160k".into(),
        ]);
        explanations.push(explain(
            &format!("-af {atempo}"),
            "Automatically chains ffmpeg atempo filters (each capped to 0.5x..2.0x) while preserving audio pitch.",
        ));
    } else if has_video {
        args.push("-an".into());
    }

    if has_video {
        args.extend(["-movflags".into(), "+faststart".into()]);
    }
    args.push(path_str(&out_path));

    let expected_dur = media.and_then(|m| m.duration_secs).map(|d| d / factor);

    Ok(ExecutionPlan {
        action: "speed".into(),
        summary: format!("Change playback speed to {factor}x"),
        inputs: vec![input.to_path_buf()],
        output: out_path,
        expected_duration_secs: expected_dur,
        steps: vec![FfmpegStep {
            label: format!("Adjusting speed ({factor}x)"),
            args,
        }],
        explanations,
        warnings: Vec::new(),
        needs_concat_list: false,
    })
}

fn plan_merge(
    inputs: &[PathBuf],
    output: Option<&Path>,
    reencode: bool,
    input_meta: Option<&[MergeInputMeta]>,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    if inputs.len() < 2 {
        bail!("merge requires at least 2 input files");
    }
    let out_path = resolve_output(&inputs[0], output, "merged", None);
    let mut args = common_head(opts.overwrite);
    let mut explanations = Vec::new();

    if reencode {
        for inp in inputs {
            args.extend(["-i".into(), path_str(inp)]);
        }
        let (target_w, target_h) = media
            .and_then(|m| m.video.as_ref())
            .filter(|v| v.width > 0 && v.height > 0)
            .map(|v| (even(v.width), even(v.height)))
            .unwrap_or((1920, 1080));

        let per_input_audio: Vec<bool> = if let Some(metas) = input_meta
            && metas.len() == inputs.len()
        {
            metas.iter().map(|m| m.has_audio).collect()
        } else {
            let fallback = media.map(|m| m.audio.is_some()).unwrap_or(true);
            vec![fallback; inputs.len()]
        };
        let any_audio = per_input_audio.iter().any(|&a| a);

        let mut filter = String::new();
        for (i, &has_aud) in per_input_audio.iter().enumerate() {
            filter.push_str(&format!(
                "[{i}:v:0]scale={target_w}:{target_h}:force_original_aspect_ratio=decrease,\
                 pad={target_w}:{target_h}:(ow-iw)/2:(oh-ih)/2,setsar=1,format=yuv420p[v{i}];"
            ));
            if any_audio {
                if has_aud {
                    filter.push_str(&format!(
                        "[{i}:a:0]aformat=sample_rates=48000:channel_layouts=stereo[a{i}];"
                    ));
                } else {
                    let dur = input_meta
                        .and_then(|ms| ms.get(i))
                        .and_then(|m| m.duration_secs)
                        .unwrap_or(1.0);
                    filter.push_str(&format!(
                        "anullsrc=r=48000:cl=stereo,atrim=0:{dur:.3},asetpts=PTS-STARTPTS[a{i}];"
                    ));
                }
            }
        }
        for i in 0..inputs.len() {
            if any_audio {
                filter.push_str(&format!("[v{i}][a{i}]"));
            } else {
                filter.push_str(&format!("[v{i}]"));
            }
        }
        if any_audio {
            filter.push_str(&format!("concat=n={}:v=1:a=1[v][a]", inputs.len()));
        } else {
            filter.push_str(&format!("concat=n={}:v=1:a=0[v]", inputs.len()));
        }

        args.extend([
            "-filter_complex".into(),
            filter,
            "-map".into(),
            "[v]".into(),
        ]);
        if any_audio {
            args.extend(["-map".into(), "[a]".into()]);
        }
        args.extend([
            "-c:v".into(),
            "libx264".into(),
            "-crf".into(),
            "21".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]);
        if any_audio {
            args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "160k".into()]);
        } else {
            args.push("-an".into());
        }
        args.extend(["-movflags".into(), "+faststart".into(), path_str(&out_path)]);
        explanations.push(explain(
            "-filter_complex scale+pad+concat",
            &format!(
                "Normalizes all clips to {target_w}x{target_h} (SAR 1:1) and handles mixed audio/silent clips cleanly."
            ),
        ));
        let total_dur = input_meta.and_then(|ms| {
            let mut sum = 0.0;
            for m in ms {
                sum += m.duration_secs?;
            }
            Some(sum)
        });
        return Ok(ExecutionPlan {
            action: "merge".into(),
            summary: format!(
                "Merge {} files (re-encoding to {target_w}x{target_h})",
                inputs.len()
            ),
            inputs: inputs.to_vec(),
            output: out_path,
            expected_duration_secs: total_dur,
            steps: vec![FfmpegStep {
                label: format!("Merging {} files", inputs.len()),
                args,
            }],
            explanations,
            warnings: Vec::new(),
            needs_concat_list: false,
        });
    }

    let list_path = opts
        .concat_list_path
        .as_deref()
        .map(path_str)
        .unwrap_or_else(|| "concat_list.txt".into());

    args.extend([
        "-f".into(),
        "concat".into(),
        "-safe".into(),
        "0".into(),
        "-i".into(),
        list_path,
        "-c".into(),
        "copy".into(),
        path_str(&out_path),
    ]);
    explanations.push(explain(
        "-f concat -safe 0 -c copy",
        "Instant lossless join using ffmpeg's concat demuxer (use --reencode if clips have different codecs/resolutions).",
    ));

    Ok(ExecutionPlan {
        action: "merge".into(),
        summary: format!("Merge {} files (lossless concat)", inputs.len()),
        inputs: inputs.to_vec(),
        output: out_path,
        expected_duration_secs: None,
        steps: vec![FfmpegStep {
            label: format!("Merging {} files", inputs.len()),
            args,
        }],
        explanations,
        warnings: Vec::new(),
        needs_concat_list: true,
    })
}

fn plan_mute(
    input: &Path,
    output: Option<&Path>,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    let out_path = resolve_output(input, output, "muted", None);
    let mut args = common_head(opts.overwrite);
    args.extend([
        "-i".into(),
        path_str(input),
        "-c:v".into(),
        "copy".into(),
        "-an".into(),
        path_str(&out_path),
    ]);

    Ok(ExecutionPlan {
        action: "mute".into(),
        summary: "Strip audio track (instant lossless video copy)".into(),
        inputs: vec![input.to_path_buf()],
        output: out_path,
        expected_duration_secs: media.and_then(|m| m.duration_secs),
        steps: vec![FfmpegStep {
            label: "Removing audio".into(),
            args,
        }],
        explanations: vec![explain(
            "-c:v copy -an",
            "Copies video untouched and removes all audio streams.",
        )],
        warnings: Vec::new(),
        needs_concat_list: false,
    })
}

fn plan_subs(
    input: &Path,
    subtitle: &Path,
    output: Option<&Path>,
    soft: bool,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    let out_path = resolve_output(input, output, "subbed", None);
    let mut args = common_head(opts.overwrite);
    let mut explanations = Vec::new();

    if soft {
        let out_ext = out_path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let sub_codec = if out_ext == "mp4" || out_ext == "mov" {
            "mov_text"
        } else {
            "srt"
        };
        args.extend([
            "-i".into(),
            path_str(input),
            "-i".into(),
            path_str(subtitle),
            "-c:v".into(),
            "copy".into(),
            "-c:a".into(),
            "copy".into(),
            "-c:s".into(),
            sub_codec.into(),
            path_str(&out_path),
        ]);
        explanations.push(explain(
            &format!("-c:s {sub_codec}"),
            "Muxes toggleable soft subtitles without re-encoding video.",
        ));
    } else {
        let escaped = escape_ffmpeg_filter_path(subtitle);
        let filter = format!("subtitles='{escaped}'");
        args.extend([
            "-i".into(),
            path_str(input),
            "-vf".into(),
            filter,
            "-c:v".into(),
            "libx264".into(),
            "-crf".into(),
            "20".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-c:a".into(),
            "copy".into(),
            "-movflags".into(),
            "+faststart".into(),
            path_str(&out_path),
        ]);
        explanations.push(explain(
            "-vf subtitles=...",
            "Hard-burns subtitles directly into the video with Windows/Unix path escaping handled automatically.",
        ));
    }

    Ok(ExecutionPlan {
        action: "subs".into(),
        summary: if soft {
            "Mux soft subtitles".into()
        } else {
            "Burn subtitles into video".into()
        },
        inputs: vec![input.to_path_buf(), subtitle.to_path_buf()],
        output: out_path,
        expected_duration_secs: media.and_then(|m| m.duration_secs),
        steps: vec![FfmpegStep {
            label: if soft {
                "Muxing subtitles".into()
            } else {
                "Burning subtitles".into()
            },
            args,
        }],
        explanations,
        warnings: Vec::new(),
        needs_concat_list: false,
    })
}

fn plan_silence(
    input: &Path,
    output: Option<&Path>,
    noise_db: f64,
    min_duration: f64,
    keep_segments: Option<&[KeepSegment]>,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    if media.is_some_and(|m| m.audio.is_none()) {
        bail!("input file has no audio stream — cannot detect silence");
    }
    let out_path = resolve_output(input, output, "nosilence", None);
    let has_video = media.map(|m| m.video.is_some()).unwrap_or(false);
    let mut args = common_head(opts.overwrite);
    let mut warnings = Vec::new();

    if has_video {
        if let Some(segs) = keep_segments {
            if segs.is_empty() {
                bail!(
                    "entire clip appears silent at {noise_db} dB — try lowering threshold (e.g. --noise -45)"
                );
            }
            let mut fc = String::new();
            for (i, seg) in segs.iter().enumerate() {
                fc.push_str(&format!(
                    "[0:v]trim=start={:.3}:end={:.3},setpts=PTS-STARTPTS[v{i}];\
                     [0:a]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS[a{i}];",
                    seg.start, seg.end, seg.start, seg.end
                ));
            }
            for i in 0..segs.len() {
                fc.push_str(&format!("[v{i}][a{i}]"));
            }
            fc.push_str(&format!("concat=n={}:v=1:a=1[outv][outa]", segs.len()));

            let kept_secs: f64 = segs.iter().map(|s| s.end - s.start).sum();
            args.extend([
                "-i".into(),
                path_str(input),
                "-filter_complex".into(),
                fc,
                "-map".into(),
                "[outv]".into(),
                "-map".into(),
                "[outa]".into(),
                "-c:v".into(),
                "libx264".into(),
                "-crf".into(),
                "21".into(),
                "-pix_fmt".into(),
                "yuv420p".into(),
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "160k".into(),
                "-movflags".into(),
                "+faststart".into(),
                path_str(&out_path),
            ]);

            return Ok(ExecutionPlan {
                action: "silence".into(),
                summary: format!(
                    "Remove silence (< {noise_db} dB for >= {min_duration}s), keeping {} segments (~{:.1}s)",
                    segs.len(),
                    kept_secs
                ),
                inputs: vec![input.to_path_buf()],
                output: out_path,
                expected_duration_secs: Some(kept_secs),
                steps: vec![FfmpegStep {
                    label: "Cutting silent sections".into(),
                    args,
                }],
                explanations: vec![explain(
                    "silencedetect + trim/atrim + concat",
                    "Detects silence first, then cuts both video and audio segments together so A/V stays in sync.",
                )],
                warnings,
                needs_concat_list: false,
            });
        } else {
            warnings.push(
                "Video silence removal runs a fast `silencedetect` pre-pass before building exact cut segments."
                    .into(),
            );
        }
    }

    // Audio-only (or dry-run preview without pre-pass)
    let af = format!(
        "silenceremove=start_periods=1:start_duration=0.1:start_threshold={noise_db}dB:stop_periods=-1:stop_duration={min_duration}:stop_threshold={noise_db}dB"
    );
    args.extend([
        "-i".into(),
        path_str(input),
        "-af".into(),
        af,
        path_str(&out_path),
    ]);

    Ok(ExecutionPlan {
        action: "silence".into(),
        summary: format!("Remove silence (< {noise_db} dB for >= {min_duration}s)"),
        inputs: vec![input.to_path_buf()],
        output: out_path,
        expected_duration_secs: media.and_then(|m| m.duration_secs),
        steps: vec![FfmpegStep {
            label: "Removing silence".into(),
            args,
        }],
        explanations: vec![explain(
            "-af silenceremove",
            "Trims leading and internal silent pauses below the dB threshold.",
        )],
        warnings,
        needs_concat_list: false,
    })
}

fn plan_frame(
    input: &Path,
    output: Option<&Path>,
    at: Option<f64>,
    format: Option<FrameFormat>,
    width: Option<u32>,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    let ext = format
        .map(|f| f.extension().to_string())
        .or_else(|| {
            output
                .and_then(|p| p.extension())
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
        })
        .unwrap_or_else(|| "png".to_string());

    let out_path = resolve_output(input, output, "frame", Some(&ext));
    let capture_at = at.unwrap_or_else(|| {
        media
            .and_then(|m| m.duration_secs)
            .map(|d| (d * 0.1).min(5.0))
            .unwrap_or(1.0)
    });

    let mut args = common_head(opts.overwrite);
    args.extend([
        "-ss".into(),
        format_ffmpeg_time(capture_at),
        "-i".into(),
        path_str(input),
        "-frames:v".into(),
        "1".into(),
    ]);

    if let Some(w) = width {
        args.extend([
            "-vf".into(),
            format!("scale={}:-1:flags=lanczos", w.max(16)),
        ]);
    }
    match ext.as_str() {
        "jpg" | "jpeg" => args.extend(["-q:v".into(), "2".into()]),
        "webp" => args.extend(["-c:v".into(), "libwebp".into(), "-q:v".into(), "85".into()]),
        _ => {}
    }
    args.push(path_str(&out_path));

    Ok(ExecutionPlan {
        action: "frame".into(),
        summary: format!(
            "Extract {} frame at {}",
            ext.to_uppercase(),
            format_ffmpeg_time(capture_at)
        ),
        inputs: vec![input.to_path_buf()],
        output: out_path,
        expected_duration_secs: Some(0.1),
        steps: vec![FfmpegStep {
            label: "Capturing frame".into(),
            args,
        }],
        explanations: vec![explain(
            "-ss before -i + -frames:v 1",
            "Fast keyframe-seeking capture of a single crisp image frame.",
        )],
        warnings: Vec::new(),
        needs_concat_list: false,
    })
}

fn plan_rotate(
    input: &Path,
    output: Option<&Path>,
    op: RotateOp,
    quality: Quality,
    media: Option<&MediaInfo>,
    opts: &PlanOptions,
) -> Result<ExecutionPlan> {
    let out_path = resolve_output(input, output, op.suffix(), None);
    let crf = quality.x264_crf();
    let has_audio = media.map(|m| m.audio.is_some()).unwrap_or(true);

    let mut args = common_head(opts.overwrite);
    args.extend([
        "-i".into(),
        path_str(input),
        "-vf".into(),
        op.filter().into(),
        "-c:v".into(),
        "libx264".into(),
        "-crf".into(),
        crf.to_string(),
        "-pix_fmt".into(),
        "yuv420p".into(),
    ]);
    if has_audio {
        args.extend(["-c:a".into(), "copy".into()]);
    } else {
        args.push("-an".into());
    }
    args.extend(["-movflags".into(), "+faststart".into(), path_str(&out_path)]);

    Ok(ExecutionPlan {
        action: "rotate".into(),
        summary: format!("Rotate/flip video ({})", op.label()),
        inputs: vec![input.to_path_buf()],
        output: out_path,
        expected_duration_secs: media.and_then(|m| m.duration_secs),
        steps: vec![FfmpegStep {
            label: format!("Applying {}", op.label()),
            args,
        }],
        explanations: vec![
            explain(
                &format!("-vf {}", op.filter()),
                "Rotates or flips pixels directly so playback orientation is right in every player and chat app.",
            ),
            explain("-c:a copy", "Copies audio untouched without re-encoding."),
        ],
        warnings: Vec::new(),
        needs_concat_list: false,
    })
}

fn build_video_filters(
    max_height: Option<u32>,
    fps: Option<u32>,
    media: Option<&MediaInfo>,
) -> Option<String> {
    let mut filters = Vec::new();
    if let Some(mh) = max_height {
        let mh = even(mh);
        let should_scale = media
            .and_then(|m| m.video.as_ref())
            .map(|v| v.height == 0 || v.height > mh)
            .unwrap_or(true);
        if should_scale {
            // Never upscale; keep aspect ratio & even width
            filters.push(format!("scale=-2:'min({mh},ih)'"));
        }
    }
    if let Some(f) = fps {
        filters.push(format!("fps={f}"));
    }
    if filters.is_empty() {
        None
    } else {
        Some(filters.join(","))
    }
}

pub fn resolve_output(
    input: &Path,
    explicit: Option<&Path>,
    suffix: &str,
    force_ext: Option<&str>,
) -> PathBuf {
    if let Some(out) = explicit {
        return out.to_path_buf();
    }
    let parent = input.parent().unwrap_or_else(|| Path::new(""));
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "output".into());
    let orig_ext = input
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_else(|| "mp4".into());
    let ext = force_ext.unwrap_or(&orig_ext);

    let file_name = if suffix.is_empty() && !ext.eq_ignore_ascii_case(&orig_ext) {
        format!("{stem}.{ext}")
    } else {
        let tag = if suffix.is_empty() { "ffx" } else { suffix };
        format!("{stem}_{tag}.{ext}")
    };

    let candidate = parent.join(file_name);
    if candidate == input {
        parent.join(format!("{stem}_ffx.{ext}"))
    } else {
        candidate
    }
}

fn common_head(overwrite: bool) -> Vec<String> {
    let mut v = vec!["-hide_banner".to_string()];
    v.push(if overwrite { "-y" } else { "-n" }.to_string());
    v
}

fn even(n: u32) -> u32 {
    let clamped = n.max(2);
    clamped - (clamped % 2)
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

/// Escape a file path for ffmpeg libass `subtitles='...'` filter (2-level filtergraph + option escaping).
/// Handles Windows drive colons (`C:\`), spaces, brackets, commas, Unicode, and apostrophes (`'`).
pub fn escape_ffmpeg_filter_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    s.replace(':', r"\:").replace('\'', r"'\\\''")
}

pub fn shell_quote(arg: &str) -> String {
    if arg.is_empty() {
        return "\"\"".to_string();
    }
    let safe = arg.chars().all(|c| {
        c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '+' | '=' | '@')
    });
    if safe {
        arg.to_string()
    } else {
        format!("\"{}\"", arg.replace('"', r#"\""#))
    }
}

fn explain(flag: &str, meaning: &str) -> FlagExplanation {
    FlagExplanation {
        flag: flag.to_string(),
        meaning: meaning.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::{AudioStreamInfo, VideoStreamInfo};

    fn sample_media(duration: f64, width: u32, height: u32) -> MediaInfo {
        MediaInfo {
            path: PathBuf::from("demo.mp4"),
            format_name: "mp4".into(),
            duration_secs: Some(duration),
            size_bytes: 50_000_000,
            overall_bitrate: Some(6_000_000),
            video: Some(VideoStreamInfo {
                codec: "h264".into(),
                width,
                height,
                fps: Some(30.0),
                pix_fmt: Some("yuv420p".into()),
                bitrate: Some(5_800_000),
            }),
            audio: Some(AudioStreamInfo {
                codec: "aac".into(),
                sample_rate: Some(48000),
                channels: Some(2),
                bitrate: Some(128_000),
            }),
            subtitle_streams: 0,
        }
    }

    #[test]
    fn compress_discord_builds_two_pass_plan() {
        let spec = TaskSpec::Compress {
            input: PathBuf::from("clip.mov"),
            output: None,
            target_size_bytes: None,
            preset: Some(PlatformPreset::Discord),
            quality: Quality::Medium,
            codec: VideoCodecChoice::H264,
            max_height: None,
            fps: None,
            no_audio: false,
        };
        let media = sample_media(60.0, 1920, 1080);
        let plan = build_plan(&spec, Some(&media), &PlanOptions::default()).unwrap();
        assert_eq!(plan.steps.len(), 2);
        assert_eq!(plan.output, PathBuf::from("clip_discord.mp4"));
        assert!(plan.steps[0].args.contains(&"1".to_string()));
        assert!(plan.steps[1].args.contains(&"+faststart".to_string()));
        assert!(plan.steps[1].args.iter().any(|a| a.contains("min(720,ih)")));
    }

    #[test]
    fn gif_uses_palettegen() {
        let spec = TaskSpec::Gif {
            input: PathBuf::from("clip.mp4"),
            output: None,
            from: Some(5.0),
            to: Some(10.0),
            duration: None,
            fps: 15,
            width: 480,
        };
        let plan = build_plan(&spec, None, &PlanOptions::default()).unwrap();
        assert_eq!(plan.output, PathBuf::from("clip.gif"));
        let cmd = plan.steps[0].shell_command();
        assert!(cmd.contains("palettegen"));
        assert!(cmd.contains("paletteuse"));
    }

    #[test]
    fn escapes_windows_subtitle_paths() {
        let escaped = escape_ffmpeg_filter_path(Path::new(r"C:\Users\demo\sub's.srt"));
        assert_eq!(escaped, r"C\:/Users/demo/sub'\\\''s.srt");
    }

    #[test]
    fn speed_chains_atempo_for_4x() {
        let spec = TaskSpec::Speed {
            input: PathBuf::from("talk.mp4"),
            output: None,
            factor: 4.0,
            no_audio: false,
        };
        let plan = build_plan(&spec, None, &PlanOptions::default()).unwrap();
        let cmd = plan.steps[0].shell_command();
        assert!(cmd.contains("atempo=2.0,atempo=2.0000"));
        assert!(cmd.contains("setpts=0.250000*PTS"));
    }
}
