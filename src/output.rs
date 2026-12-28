use crate::planner::ExecutionPlan;
use crate::probe::{DoctorReport, MediaInfo};
use crate::runner::RunResult;
use crate::units::{format_bytes, format_duration_human};
use console::style;
use serde::Serialize;

#[derive(Serialize)]
struct JsonDryRun<'a> {
    ok: bool,
    dry_run: bool,
    action: &'a str,
    summary: &'a str,
    output: String,
    commands: Vec<String>,
    explanations: &'a [crate::planner::FlagExplanation],
    warnings: &'a [String],
}

#[derive(Serialize)]
struct JsonRunEnvelope<'a> {
    ok: bool,
    action: &'a str,
    summary: &'a str,
    output: String,
    input_bytes: Option<u64>,
    output_bytes: u64,
    saved_percent: Option<f64>,
    elapsed_secs: f64,
    commands: &'a [String],
    warnings: &'a [String],
}

#[derive(Serialize)]
struct JsonError<'a> {
    ok: bool,
    error: &'a str,
}

pub fn print_error(err: &anyhow::Error, json: bool) {
    if json {
        let payload = JsonError {
            ok: false,
            error: &format!("{err:#}"),
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_default()
        );
    } else {
        eprintln!("{} {err:#}", style("error:").red().bold());
    }
}

pub fn print_dry_run(plan: &ExecutionPlan, explain: bool, json: bool) {
    let commands: Vec<String> = plan.steps.iter().map(|s| s.shell_command()).collect();
    if json {
        let payload = JsonDryRun {
            ok: true,
            dry_run: true,
            action: &plan.action,
            summary: &plan.summary,
            output: plan.output.to_string_lossy().to_string(),
            commands,
            explanations: &plan.explanations,
            warnings: &plan.warnings,
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_default()
        );
        return;
    }

    println!("{} {}", style("Plan:").cyan().bold(), plan.summary);
    println!(
        "{} {}",
        style("Output:").cyan().bold(),
        plan.output.display()
    );

    for (i, cmd) in commands.iter().enumerate() {
        let label = if commands.len() > 1 {
            format!("Step {}/{}:", i + 1, commands.len())
        } else {
            "Command:".to_string()
        };
        println!("\n{}", style(label).yellow().bold());
        println!("  {}", style(cmd).white().bold());
    }

    if explain && !plan.explanations.is_empty() {
        println!("\n{}", style("Why these flags:").green().bold());
        for item in &plan.explanations {
            println!("  {} — {}", style(&item.flag).cyan(), item.meaning);
        }
    }

    for w in &plan.warnings {
        println!("\n{} {w}", style("note:").yellow().bold());
    }
}

pub fn print_run_success(
    plan: &ExecutionPlan,
    res: &RunResult,
    explain: bool,
    json: bool,
    quiet: bool,
) {
    if json {
        let payload = JsonRunEnvelope {
            ok: true,
            action: &plan.action,
            summary: &plan.summary,
            output: res.output.to_string_lossy().to_string(),
            input_bytes: res.input_bytes,
            output_bytes: res.output_bytes,
            saved_percent: res.saved_percent,
            elapsed_secs: (res.elapsed_secs * 100.0).round() / 100.0,
            commands: &res.commands,
            warnings: &plan.warnings,
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_default()
        );
        return;
    }

    if quiet {
        println!("{}", res.output.display());
        return;
    }

    println!(
        "{} {} {}",
        style("Done!").green().bold(),
        style(res.output.display()).white().bold(),
        style(format!("({:.1}s)", res.elapsed_secs)).dim()
    );

    if let Some(in_b) = res.input_bytes {
        let delta = match res.saved_percent {
            Some(pct) if pct >= 0.0 => style(format!("-{pct:.1}%")).green().bold().to_string(),
            Some(pct) => style(format!("+{:.1}%", -pct)).yellow().to_string(),
            None => String::new(),
        };
        println!(
            "  {} {} -> {} {}",
            style("Size:").dim(),
            format_bytes(in_b),
            style(format_bytes(res.output_bytes)).bold(),
            delta
        );
    } else {
        println!(
            "  {} {}",
            style("Size:").dim(),
            format_bytes(res.output_bytes)
        );
    }

    if explain && !plan.explanations.is_empty() {
        println!("\n{}", style("Flags used:").cyan().bold());
        for item in &plan.explanations {
            println!("  {} — {}", style(&item.flag).cyan(), item.meaning);
        }
    }

    for w in &plan.warnings {
        println!("  {} {w}", style("note:").yellow());
    }
}

pub fn print_media_info(info: &MediaInfo, json: bool) {
    if json {
        println!("{}", serde_json::to_string_pretty(info).unwrap_or_default());
        return;
    }

    println!("{} {}", style("File:").cyan().bold(), info.path.display());
    println!("  {:<12} {}", style("Container:").dim(), info.format_name);
    println!(
        "  {:<12} {}",
        style("Size:").dim(),
        format_bytes(info.size_bytes)
    );
    if let Some(d) = info.duration_secs {
        println!(
            "  {:<12} {}",
            style("Duration:").dim(),
            format_duration_human(d)
        );
    }
    if let Some(br) = info.overall_bitrate {
        println!("  {:<12} {} kbps", style("Bitrate:").dim(), br / 1000);
    }
    if let Some(v) = &info.video {
        let fps = v
            .fps
            .map(|f| format!("{f:.2} fps"))
            .unwrap_or_else(|| "unknown fps".into());
        let pix = v.pix_fmt.as_deref().unwrap_or("-");
        println!(
            "  {:<12} {} {}x{} @ {} ({})",
            style("Video:").green().bold(),
            v.codec,
            v.width,
            v.height,
            fps,
            pix
        );
    }
    if let Some(a) = &info.audio {
        let sr = a
            .sample_rate
            .map(|r| format!("{r} Hz"))
            .unwrap_or_else(|| "-".into());
        let ch = a
            .channels
            .map(|c| format!("{c}ch"))
            .unwrap_or_else(|| "-".into());
        let br = a
            .bitrate
            .map(|b| format!("{} kbps", b / 1000))
            .unwrap_or_else(|| "vbr".into());
        println!(
            "  {:<12} {} ({}, {}, {})",
            style("Audio:").yellow().bold(),
            a.codec,
            sr,
            ch,
            br
        );
    }
    if info.subtitle_streams > 0 {
        println!(
            "  {:<12} {}",
            style("Subtitles:").dim(),
            info.subtitle_streams
        );
    }
}

pub fn print_doctor(report: &DoctorReport, json: bool) {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(report).unwrap_or_default()
        );
        return;
    }

    println!("{}", style("ffx doctor").cyan().bold());
    match (&report.ffmpeg_path, &report.ffmpeg_version) {
        (Some(p), v) => {
            println!("  {} ffmpeg:  {}", style("OK").green().bold(), p.display());
            if let Some(ver) = v {
                println!("     {}", style(ver).dim());
            }
        }
        (None, _) => {
            println!("  {} ffmpeg:  not found", style("MISSING").red().bold());
        }
    }

    match (&report.ffprobe_path, &report.ffprobe_version) {
        (Some(p), _) => {
            println!("  {} ffprobe: {}", style("OK").green().bold(), p.display());
        }
        (None, _) => {
            println!("  {} ffprobe: not found", style("MISSING").red().bold());
        }
    }

    if !report.encoders.is_empty() {
        println!(
            "  {} {}",
            style("Codecs:").dim(),
            report.encoders.join(", ")
        );
    }
    if !report.hw_encoders.is_empty() {
        println!(
            "  {} {}",
            style("Compiled HW:").green(),
            report.hw_encoders.join(", ")
        );
    }

    if report.ffmpeg_path.is_none() || report.ffprobe_path.is_none() {
        println!(
            "\n{} {}",
            style("Install ffmpeg:").yellow().bold(),
            report.install_hint
        );
    }
}
