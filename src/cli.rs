use crate::planner::{
    AudioFormat, FrameFormat, PlatformPreset, Quality, ResizePreset, RotateOp, VideoCodecChoice,
};
use clap::{Args, Parser, Subcommand};
use clap_complete::Shell;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "ffx",
    version,
    about = "Human-friendly CLI & TUI for ffmpeg — stop googling ffmpeg flags",
    long_about = "Human-friendly CLI & TUI for ffmpeg.\n\nRun `ffx` with no arguments to open the interactive TUI wizard,\nor use subcommands like `ffx compress video.mp4 --for discord`."
)]
pub struct Cli {
    /// Print the generated ffmpeg command(s) without executing
    #[arg(short = 'n', long, global = true)]
    pub dry_run: bool,

    /// Explain why each ffmpeg flag was chosen
    #[arg(long, global = true)]
    pub explain: bool,

    /// Output machine-readable JSON (great for scripts and AI agents)
    #[arg(long, global = true)]
    pub json: bool,

    /// Overwrite output file without asking
    #[arg(short = 'y', long, global = true)]
    pub yes: bool,

    /// Minimize terminal output
    #[arg(short = 'q', long, global = true)]
    pub quiet: bool,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Compress video to a target file size or platform preset (Discord, Telegram, WhatsApp, Web)
    #[command(visible_aliases = ["c", "shrink"])]
    Compress(CompressArgs),

    /// Cut / trim a clip by timestamps (fast lossless copy by default, or --accurate)
    #[command(visible_alias = "trim")]
    Cut(CutArgs),

    /// Convert video (or a slice of it) into a crisp palette-optimized GIF
    Gif(GifArgs),

    /// Extract or convert audio (MP3, WAV, FLAC, Opus, M4A) with optional loudness normalization
    #[command(visible_alias = "extract-audio")]
    Audio(AudioArgs),

    /// Convert between video/audio/image formats with sensible codecs
    #[command(visible_alias = "to")]
    Convert(ConvertArgs),

    /// Resize video by preset (1080p, 720p, 480p, vertical) or width/height
    #[command(visible_alias = "scale")]
    Resize(ResizeArgs),

    /// Speed up or slow down video & audio (e.g. 2x, 1.5x, 0.5x)
    Speed(SpeedArgs),

    /// Merge / concatenate multiple media files into one
    #[command(visible_alias = "concat")]
    Merge(MergeArgs),

    /// Strip audio from a video instantly (lossless video copy)
    Mute(MuteArgs),

    /// Burn subtitles into video (or mux soft subtitles with --soft)
    Subs(SubsArgs),

    /// Automatically detect and remove silent pauses
    #[command(visible_alias = "trim-silence")]
    Silence(SilenceArgs),

    /// Extract a single frame / thumbnail image (PNG, JPG, WebP) from a video
    #[command(visible_aliases = ["thumb", "screenshot", "snap"])]
    Frame(FrameArgs),

    /// Rotate or flip a video (90, 180, 270, cw, ccw, hflip, vflip)
    #[command(visible_alias = "flip")]
    Rotate(RotateArgs),

    /// Show clean media file info (duration, resolution, codecs, bitrate, size)
    #[command(visible_alias = "probe")]
    Info(InfoArgs),

    /// Check ffmpeg/ffprobe installation and available encoders
    Doctor,

    /// Generate shell tab-completion scripts (bash, zsh, fish, powershell, elvish)
    Completions(CompletionsArgs),

    /// Launch interactive TUI wizard (default when `ffx` is run with no arguments)
    Tui(TuiArgs),
}

#[derive(Debug, Args)]
pub struct CompressArgs {
    /// Input video file
    pub input: PathBuf,

    /// Output file path (auto-named if omitted)
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Target file size (e.g. 10MB, 8.5M, 25MB) — uses smart 2-pass bitrate math
    #[arg(short = 's', long = "size")]
    pub size: Option<String>,

    /// Target platform preset
    #[arg(long = "for", value_enum)]
    pub preset: Option<PlatformPreset>,

    /// Quality level when not targeting a specific size
    #[arg(long, value_enum, default_value_t = Quality::Medium)]
    pub quality: Quality,

    /// Video codec
    #[arg(long, value_enum, default_value_t = VideoCodecChoice::H264)]
    pub codec: VideoCodecChoice,

    /// Cap video height (e.g. 720, 1080) without upscaling
    #[arg(long)]
    pub max_height: Option<u32>,

    /// Cap frame rate (e.g. 30, 60)
    #[arg(long)]
    pub fps: Option<u32>,

    /// Remove audio track
    #[arg(long)]
    pub no_audio: bool,
}

#[derive(Debug, Args)]
pub struct CutArgs {
    /// Input media file
    pub input: PathBuf,

    /// Output file path
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Start timestamp (e.g. 0:15, 1:20.5, 90s)
    #[arg(long)]
    pub from: Option<String>,

    /// End timestamp (e.g. 1:45, 00:02:10)
    #[arg(long)]
    pub to: Option<String>,

    /// Clip duration from --from (e.g. 30s, 1m15s)
    #[arg(short = 'd', long)]
    pub duration: Option<String>,

    /// Re-encode for frame-exact cutting instead of fast lossless keyframe copy
    #[arg(long)]
    pub accurate: bool,
}

#[derive(Debug, Args)]
pub struct GifArgs {
    /// Input video file
    pub input: PathBuf,

    /// Output .gif file path
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Start timestamp (e.g. 0:05)
    #[arg(long)]
    pub from: Option<String>,

    /// End timestamp (e.g. 0:12)
    #[arg(long)]
    pub to: Option<String>,

    /// Duration (e.g. 5s)
    #[arg(short = 'd', long)]
    pub duration: Option<String>,

    /// Frames per second
    #[arg(long, default_value_t = 15)]
    pub fps: u32,

    /// Output width in pixels (height scales proportionally)
    #[arg(long, default_value_t = 480)]
    pub width: u32,
}

#[derive(Debug, Args)]
pub struct AudioArgs {
    /// Input video or audio file
    pub input: PathBuf,

    /// Output audio file path
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Output audio format
    #[arg(short = 'f', long, value_enum, default_value_t = AudioFormat::Mp3)]
    pub format: AudioFormat,

    /// Explicit audio bitrate (e.g. 128k, 192k, 320k)
    #[arg(short = 'b', long)]
    pub bitrate: Option<String>,

    /// Normalize loudness to -16 LUFS (EBU R128)
    #[arg(long)]
    pub normalize: bool,
}

#[derive(Debug, Args)]
pub struct ConvertArgs {
    /// Input file
    pub input: PathBuf,

    /// Output file path
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Target format/extension (e.g. mp4, webm, mkv, mp3, wav, webp)
    #[arg(long)]
    pub to: Option<String>,

    /// Quality level for video formats
    #[arg(long, value_enum, default_value_t = Quality::Medium)]
    pub quality: Quality,

    /// Strip audio
    #[arg(long)]
    pub no_audio: bool,
}

#[derive(Debug, Args)]
pub struct ResizeArgs {
    /// Input video file
    pub input: PathBuf,

    /// Output file path
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Target width in pixels
    #[arg(long)]
    pub width: Option<u32>,

    /// Target height in pixels
    #[arg(long)]
    pub height: Option<u32>,

    /// Resolution preset (1080p, 720p, 480p, 360p, 4k, vertical)
    #[arg(short = 'p', long, value_enum)]
    pub preset: Option<ResizePreset>,

    /// Encoding quality
    #[arg(long, value_enum, default_value_t = Quality::Medium)]
    pub quality: Quality,
}

#[derive(Debug, Args)]
pub struct SpeedArgs {
    /// Input media file
    pub input: PathBuf,

    /// Speed multiplier (e.g. 2x, 1.5x, 0.5x)
    pub factor: String,

    /// Output file path
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Drop audio instead of stretching it
    #[arg(long)]
    pub no_audio: bool,
}

#[derive(Debug, Args)]
pub struct MergeArgs {
    /// Input media files in order (at least 2)
    #[arg(required = true, num_args = 2..)]
    pub inputs: Vec<PathBuf>,

    /// Output file path
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Re-encode inputs (needed if codecs or resolutions differ)
    #[arg(long)]
    pub reencode: bool,
}

#[derive(Debug, Args)]
pub struct MuteArgs {
    /// Input video file
    pub input: PathBuf,

    /// Output file path
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct SubsArgs {
    /// Input video file
    pub input: PathBuf,

    /// Subtitle file (.srt, .ass, .vtt)
    pub subtitle: PathBuf,

    /// Output file path
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Mux as toggleable soft subtitles instead of hard-burning into frames
    #[arg(long)]
    pub soft: bool,
}

#[derive(Debug, Args)]
pub struct SilenceArgs {
    /// Input video or audio file
    pub input: PathBuf,

    /// Output file path
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Silence threshold in dB (default: -35)
    #[arg(long, default_value_t = -35.0, allow_hyphen_values = true)]
    pub noise: f64,

    /// Minimum silence duration to cut in seconds (default: 0.6)
    #[arg(long, default_value_t = 0.6)]
    pub min_duration: f64,
}

#[derive(Debug, Args)]
pub struct FrameArgs {
    /// Input video file
    pub input: PathBuf,

    /// Output image path (auto-named if omitted)
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Timestamp to capture (e.g. 0:15, 1:20.5; default: 10% into clip or 0:01)
    #[arg(long)]
    pub at: Option<String>,

    /// Output image format (inferred from -o if omitted)
    #[arg(short = 'f', long, value_enum)]
    pub format: Option<FrameFormat>,

    /// Optional target width in pixels (height scales proportionally)
    #[arg(long)]
    pub width: Option<u32>,
}

#[derive(Debug, Args)]
pub struct RotateArgs {
    /// Input video file
    pub input: PathBuf,

    /// Rotation or flip operation (90, 180, 270, cw, ccw, hflip, vflip)
    #[arg(value_enum)]
    pub angle: RotateOp,

    /// Output file path
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Encoding quality
    #[arg(long, value_enum, default_value_t = Quality::Medium)]
    pub quality: Quality,
}

#[derive(Debug, Args)]
pub struct CompletionsArgs {
    /// Target shell
    #[arg(value_enum)]
    pub shell: Shell,
}

#[derive(Debug, Args)]
pub struct InfoArgs {
    /// Media file to inspect
    pub input: PathBuf,
}

#[derive(Debug, Args)]
pub struct TuiArgs {
    /// Optional starting file or directory
    pub path: Option<PathBuf>,
}
