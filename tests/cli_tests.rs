use serde_json::Value;
use std::process::Command;

fn ffx() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ffx"))
}

#[test]
fn doctor_outputs_valid_json() {
    let out = ffx().args(["doctor", "--json"]).output().unwrap();
    assert!(out.status.success());
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(json.get("install_hint").and_then(|v| v.as_str()).is_some());
}

#[test]
fn compress_discord_dry_run_json() {
    let out = ffx()
        .args([
            "compress",
            "demo.mov",
            "--for",
            "discord",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["ok"], true);
    assert_eq!(json["dry_run"], true);
    assert_eq!(json["output"], "demo_discord.mp4");
    let cmds = json["commands"].as_array().unwrap();
    assert_eq!(cmds.len(), 2, "Discord preset should build 2-pass commands");
    assert!(cmds[0].as_str().unwrap().contains("-y"));
    assert!(cmds[0].as_str().unwrap().contains("-pass 1"));
    assert!(cmds[1].as_str().unwrap().contains("-pass 2"));
    assert!(cmds[1].as_str().unwrap().contains("+faststart"));
}

#[test]
fn compress_custom_size_explain_text() {
    let out = ffx()
        .args([
            "compress",
            "clip.mp4",
            "--size",
            "10MB",
            "--dry-run",
            "--explain",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Why these flags:"));
    assert!(stdout.contains("-pass 1 / -pass 2"));
}

#[test]
fn cut_fast_and_accurate() {
    let fast = ffx()
        .args([
            "cut",
            "a.mp4",
            "--from",
            "0:15",
            "--to",
            "1:20",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(fast.status.success());
    let j: Value = serde_json::from_slice(&fast.stdout).unwrap();
    let cmd = j["commands"][0].as_str().unwrap();
    assert!(cmd.contains("-c copy"));
    assert!(cmd.contains("00:00:15"));
    assert!(cmd.contains("00:01:05"));

    let acc = ffx()
        .args([
            "cut",
            "a.mp4",
            "--from",
            "0:15",
            "--duration",
            "30s",
            "--accurate",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(acc.status.success());
    let j2: Value = serde_json::from_slice(&acc.stdout).unwrap();
    let cmd2 = j2["commands"][0].as_str().unwrap();
    assert!(cmd2.contains("libx264"));
    assert!(cmd2.contains("00:00:30"));
}

#[test]
fn gif_palette_pipeline() {
    let out = ffx()
        .args([
            "gif",
            "clip.mp4",
            "--from",
            "5s",
            "--duration",
            "4s",
            "--fps",
            "12",
            "--width",
            "360",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let j: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(j["output"], "clip.gif");
    let cmd = j["commands"][0].as_str().unwrap();
    assert!(cmd.contains("fps=12,scale=360:-1:flags=lanczos"));
    assert!(cmd.contains("palettegen"));
}

#[test]
fn audio_extract_with_loudnorm() {
    let out = ffx()
        .args([
            "audio",
            "video.mp4",
            "--format",
            "opus",
            "--normalize",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let j: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(j["output"], "video.opus");
    let cmd = j["commands"][0].as_str().unwrap();
    assert!(cmd.contains("libopus"));
    assert!(cmd.contains("loudnorm"));
}

#[test]
fn resize_vertical_preset() {
    let out = ffx()
        .args([
            "resize",
            "wide.mp4",
            "--preset",
            "vertical",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let j: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(j["output"], "wide_vertical.mp4");
    assert!(
        j["commands"][0]
            .as_str()
            .unwrap()
            .contains("crop=1080:1920")
    );
}

#[test]
fn speed_chains_atempo() {
    let out = ffx()
        .args(["speed", "talk.mp4", "4x", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let j: Value = serde_json::from_slice(&out.stdout).unwrap();
    let cmd = j["commands"][0].as_str().unwrap();
    assert!(cmd.contains("atempo=2.0,atempo=2.0000"));
}

#[test]
fn merge_and_mute_and_subs_and_silence() {
    let merge = ffx()
        .args(["merge", "p1.mp4", "p2.mp4", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(merge.status.success());
    let mj: Value = serde_json::from_slice(&merge.stdout).unwrap();
    assert!(mj["commands"][0].as_str().unwrap().contains("-f concat"));

    let mute = ffx()
        .args(["mute", "clip.mp4", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(mute.status.success());
    let muj: Value = serde_json::from_slice(&mute.stdout).unwrap();
    assert!(
        muj["commands"][0]
            .as_str()
            .unwrap()
            .contains("-c:v copy -an")
    );

    let subs = ffx()
        .args(["subs", "clip.mp4", r"C:\subs\en.srt", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(subs.status.success());
    let sj: Value = serde_json::from_slice(&subs.stdout).unwrap();
    assert!(
        sj["commands"][0]
            .as_str()
            .unwrap()
            .contains(r"C\:/subs/en.srt")
    );

    let sil = ffx()
        .args([
            "silence",
            "pod.mp3",
            "--noise",
            "-40",
            "--min-duration",
            "0.8",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(sil.status.success());
    let silj: Value = serde_json::from_slice(&sil.stdout).unwrap();
    assert!(
        silj["commands"][0]
            .as_str()
            .unwrap()
            .contains("silenceremove")
    );
}

#[test]
fn invalid_cut_returns_json_error() {
    let out = ffx()
        .args([
            "cut",
            "clip.mp4",
            "--from",
            "1:00",
            "--to",
            "0:30",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let j: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(j["ok"], false);
    assert!(j["error"].as_str().unwrap().contains("--to"));
}

#[test]
fn frame_and_rotate_and_completions() {
    let frame = ffx()
        .args([
            "frame",
            "video.mp4",
            "--at",
            "0:12",
            "--format",
            "webp",
            "--width",
            "640",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(frame.status.success());
    let fj: Value = serde_json::from_slice(&frame.stdout).unwrap();
    assert_eq!(fj["output"], "video_frame.webp");
    let fcmd = fj["commands"][0].as_str().unwrap();
    assert!(fcmd.contains("-frames:v 1"));
    assert!(fcmd.contains("00:00:12"));
    assert!(fcmd.contains("libwebp"));

    let rot = ffx()
        .args(["rotate", "phone.mp4", "90", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(rot.status.success());
    let rj: Value = serde_json::from_slice(&rot.stdout).unwrap();
    assert_eq!(rj["output"], "phone_rot90.mp4");
    assert!(rj["commands"][0].as_str().unwrap().contains("transpose=1"));

    for shell in ["bash", "zsh", "fish", "powershell"] {
        let comp = ffx().args(["completions", shell]).output().unwrap();
        assert!(comp.status.success(), "completions failed for {shell}");
        let stdout = String::from_utf8_lossy(&comp.stdout);
        assert!(stdout.contains("ffx"), "missing ffx in {shell} completions");
    }
}
