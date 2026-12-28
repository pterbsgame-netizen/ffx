# Changelog

All notable changes to `ffx` will be documented in this file.

## [0.1.0] - 2026-12-29

### Added
- **CLI subcommands:**
  - `compress` (`c`, `shrink`): target exact file size (`--size 10MB`) or platform caps (`--for discord|discord-nitro|telegram|whatsapp|twitter|web`) with automatic two-pass bitrate math, container headroom, and smart downscaling.
  - `cut` (`trim`): fast lossless copy (`-c copy`) or frame-exact `--accurate` cutting with human timestamps (`0:15`, `1m30s`).
  - `gif`: palette-optimized GIF generation (`palettegen` + `paletteuse` + Lanczos).
  - `audio` (`extract-audio`): extract/convert to `mp3`, `wav`, `flac`, `opus`, `m4a`, `ogg`, `copy` with optional EBU R128 `--normalize`.
  - `convert` (`to`): sensible defaults for `mp4`, `webm`, `mkv`, `mov`, `mp3`, `wav`, `flac`, `opus`, `m4a`, `webp`, `jpg`.
  - `resize` (`scale`): presets (`4k`, `1080p`, `720p`, `480p`, `360p`, `vertical` 9:16 crop) or custom `--width`/`--height` with automatic even dimensions.
  - `speed`: video + pitch-preserved audio speed changes (`0.1x`..`16x`) with automatic `atempo` chaining.
  - `merge` (`concat`): instant lossless concat demuxer or `--reencode` with automatic resolution/SAR normalization and mixed audio/silent clip handling.
  - `mute`: instant lossless audio stripping.
  - `subs`: hard-burn (with automatic Windows/Unix path escaping) or `--soft` muxing.
  - `silence` (`trim-silence`): synced video+audio silence trimming (`silencedetect` + `trim`/`atrim`) and audio `silenceremove`.
  - `frame` (`thumb`, `screenshot`, `snap`): fast single-frame extraction to PNG/JPG/WebP.
  - `rotate` (`flip`): `90`, `180`, `270`, `cw`, `ccw`, `hflip`, `vflip`.
  - `info` (`probe`): clean media stream summary.
  - `doctor`: checks `ffmpeg`/`ffprobe` discovery (including WinGet/Scoop paths on Windows) and compiled codecs.
  - `completions`: generates shell tab-completion scripts (`bash`, `zsh`, `fish`, `powershell`, `elvish`).
- **Interactive TUI wizard** (`ffx` / `ffx tui [path]`): built with `ratatui`, featuring file browser with `/` filter and `p` path paste, live `ffmpeg` command & explanation preview, editable parameters, real-time progress gauge, and instant `Esc`/`q` cancellation.
- **Automation & transparency:** `--dry-run`, `--explain`, `--json`, `-y/--yes`, `-q/--quiet`, live CLI progress bar, graceful `Ctrl+C` cancellation with temp/partial file cleanup.
