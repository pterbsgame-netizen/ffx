# ffx

> **Human-friendly CLI & interactive TUI for `ffmpeg`.** Stop googling cryptic flags every time you want to shrink a clip for Discord, cut a video, or make a crisp GIF.

[![CI](https://github.com/pterbsgame-netizen/ffx/actions/workflows/ci.yml/badge.svg)](https://github.com/pterbsgame-netizen/ffx/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/pterbsgame-netizen/ffx)](https://github.com/pterbsgame-netizen/ffx/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/built%20with-Rust-orange.svg)

Single fast native binary (~2.6 MB). Built for **humans** (readable commands, live progress bars, interactive TUI wizard) and for **scripts & AI agents** (strict `--json`, `--dry-run`, `--explain`).

<p align="center">
  <img src="assets/demo.gif" alt="ffx CLI and interactive TUI demo" width="900">
</p>

---

## Stop googling this -> Type this

| What you want | Raw `ffmpeg` nightmare | With `ffx` |
|---|---|---|
| Fit under Discord's 10 MB limit | Probe duration, calculate kbps, run 2-pass to `/dev/null` / `NUL`, delete `.log` files | `ffx compress clip.mov --for discord` |
| Make a GIF that doesn't look terrible | `fps=15,scale=480:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse` | `ffx gif clip.mp4 --from 0:05 --to 0:10` |
| Speed up a lecture 4x | `setpts=0.25*PTS` + chain `atempo=2.0,atempo=2.0` (because `atempo` caps at 2.0) | `ffx speed lecture.mp4 4x` |
| Resize to 720p without crashing H.264 | Remember `scale=-2:720` so height/width stay divisible by 2 | `ffx resize clip.mp4 --preset 720p` |
| Crop 16:9 to vertical Shorts/Reels | `scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920` | `ffx resize clip.mp4 --preset vertical` |
| Burn `.srt` subs on Windows | Escape `C:\path` as `subtitles='C\:/path'` without losing your mind | `ffx subs movie.mp4 subs.srt` |
| Merge clips of mixed sizes/audio | Build a complex `scale+pad+setsar+aformat+anullsrc+concat` graph | `ffx merge a.mp4 b.mp4 --reencode` |
| Remove silent pauses from video | Run `silencedetect`, parse timestamps, build synced `trim` + `atrim` + `concat` | `ffx silence talk.mp4` |

---

## Interactive TUI Wizard

Run `ffx` with **no arguments** (or `ffx tui clip.mp4`) to open the interactive terminal UI:

1. **Pick a file** — media files highlighted with sizes, `/` to filter, `p` to paste any path.
2. **Choose an action** — live `ffmpeg` command preview and flag explanations on the right.
3. **Tweak options & run** — live command updates as you type, real-time progress gauge, `Esc`/`q` to cancel cleanly.

---

## Commands Cheatsheet

```bash
# Compress to platform cap or exact size (automatic 2-pass bitrate math)
ffx compress video.mov --for discord           # < 10 MB (720p max)
ffx compress video.mov --for whatsapp          # < 16 MB
ffx compress video.mov --for telegram          # < 50 MB
ffx compress video.mov --for web               # CRF MP4 + faststart
ffx compress video.mov --size 25MB             # exact target size

# Cut / trim (fast lossless copy by default, or --accurate for frame-exact)
ffx cut stream.mp4 --from 1:20 --to 2:05
ffx cut stream.mp4 --from 0:30 --duration 15s --accurate

# Crisp palette-optimized GIF
ffx gif clip.mp4 --from 0:05 --to 0:10 --fps 15 --width 480

# Extract or convert audio (mp3, wav, flac, opus, m4a, ogg, copy)
ffx audio video.mp4 --format mp3 --normalize   # EBU R128 loudness normalization
ffx audio video.mp4 --format flac

# Resize or crop vertical (4k, 1080p, 720p, 480p, 360p, vertical, or --width/--height)
ffx resize clip.mp4 --preset 720p
ffx resize clip.mp4 --preset vertical
ffx resize clip.mp4 --width 1280

# Speed up / slow down (0.1x .. 16x with automatic atempo chaining)
ffx speed lecture.mp4 2x
ffx speed timelapse.mp4 4x --no-audio
ffx speed clip.mp4 0.5x

# Extract a frame / thumbnail (png, jpg, webp)
ffx frame video.mp4 --at 0:12 --format png
ffx thumb video.mp4 --at 0:05 --width 1280 -o cover.webp

# Rotate or flip sideways phone videos (90, 180, 270, cw, ccw, hflip, vflip)
ffx rotate phone.mp4 90
ffx flip webcam.mp4 hflip

# Merge clips (instant lossless concat, or --reencode for mixed codecs/resolutions/audio)
ffx merge part1.mp4 part2.mp4 -o full.mp4
ffx merge intro.mp4 main.mp4 --reencode -o full.mp4

# Remove silent pauses (video A/V synced or audio-only)
ffx silence podcast.mp4 --noise -35 --min-duration 0.6

# Mute video instantly, burn/mux subtitles, convert formats
ffx mute clip.mp4
ffx subs movie.mp4 subtitles.srt               # hard-burn
ffx subs movie.mp4 subtitles.srt --soft        # toggleable soft track
ffx convert clip.mov --to webm

# Inspect media & check environment
ffx info clip.mp4
ffx doctor
```

---

## Transparency, Scripting & AI Agents

`ffx` never hides what it runs:

```bash
# Preview exact ffmpeg command(s) without executing + learn why each flag is used
ffx compress clip.mp4 --for discord --dry-run --explain

# Machine-readable JSON output (zero ANSI, structured errors, before/after byte sizes)
ffx compress clip.mp4 --for discord --json
ffx info clip.mp4 --json
ffx doctor --json
```

Global flags work on every subcommand:
- `-n, --dry-run` — print generated `ffmpeg` commands without running
- `--explain` — explain every chosen flag in plain English
- `--json` — strict JSON output for shell scripts and AI coding agents
- `-y, --yes` — overwrite existing output file
- `-q, --quiet` — print only the output path on success

Pressing `Ctrl+C` kills `ffmpeg` cleanly and removes temporary 2-pass logs and partial output files.

---

## Installation

### 1. Install `ffmpeg` (runtime dependency)

Run `ffx doctor` to check if `ffmpeg` and `ffprobe` are ready. If missing:

- **Windows:** `winget install Gyan.FFmpeg` (or `scoop install ffmpeg`)
- **macOS:** `brew install ffmpeg`
- **Linux:** `sudo apt install ffmpeg` / `sudo pacman -S ffmpeg` / `sudo dnf install ffmpeg`

*(On Windows, `ffx` automatically locates WinGet/Scoop `ffmpeg` installs even before you restart your terminal.)*

### 2. Install `ffx`

**From GitHub Releases:** download the pre-built archive for your OS/arch from the [Releases page](https://github.com/pterbsgame-netizen/ffx/releases) and put `ffx` in your `PATH`.

**Via Cargo:**
```bash
cargo install --git https://github.com/pterbsgame-netizen/ffx
```

### 3. Shell Completions (optional)

```bash
# Bash
ffx completions bash > ~/.local/share/bash-completion/completions/ffx

# Zsh
ffx completions zsh > ~/.zfunc/_ffx

# Fish
ffx completions fish > ~/.config/fish/completions/ffx.fish

# PowerShell
ffx completions powershell | Out-String | Invoke-Expression
```

---

## License

[MIT](LICENSE)
