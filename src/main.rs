use anyhow::Result;
use clap::{CommandFactory, Parser};
use ffx::cli::{Cli, Commands};
use ffx::output::{print_doctor, print_dry_run, print_error, print_media_info, print_run_success};
use ffx::planner::{PlanOptions, TaskSpec, build_plan};
use ffx::probe::{detect_doctor, probe_file};
use ffx::runner::execute_task;
use ffx::tui;
use ffx::units::{
    format_duration_human, normalize_bitrate, parse_duration, parse_size, parse_speed,
};
use indicatif::{ProgressBar, ProgressStyle};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            print_error(&err, json);
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let Some(command) = cli.command else {
        return tui::run_tui(None);
    };

    match command {
        Commands::Tui(args) => tui::run_tui(args.path),
        Commands::Doctor => {
            let report = detect_doctor();
            print_doctor(&report, cli.json);
            Ok(())
        }
        Commands::Completions(args) => {
            let mut cmd = Cli::command();
            clap_complete::generate(args.shell, &mut cmd, "ffx", &mut std::io::stdout());
            Ok(())
        }
        Commands::Info(args) => {
            let info = probe_file(&args.input)?;
            print_media_info(&info, cli.json);
            Ok(())
        }
        other => {
            let (spec, primary_input) = command_to_spec(other)?;

            // Probe primary input best-effort (in --dry-run, don't fail if ffprobe or file is missing)
            let media = if cli.dry_run {
                probe_file(&primary_input).ok()
            } else {
                if !primary_input.exists() {
                    anyhow::bail!("input file not found: {}", primary_input.display());
                }
                probe_file(&primary_input).ok()
            };

            if cli.dry_run {
                let plan = build_plan(
                    &spec,
                    media.as_ref(),
                    &PlanOptions {
                        overwrite: cli.yes,
                        ..Default::default()
                    },
                )?;
                print_dry_run(&plan, cli.explain, cli.json);
                return Ok(());
            }

            let show_progress = !cli.json && !cli.quiet;
            let pb = if show_progress {
                let bar = ProgressBar::new(1000);
                bar.set_style(
                    ProgressStyle::with_template(
                        "{spinner:.cyan} {msg} [{bar:32.cyan/blue}] {percent:>3}% {prefix}",
                    )
                    .unwrap_or_else(|_| ProgressStyle::default_bar())
                    .progress_chars("=>-"),
                );
                bar.enable_steady_tick(std::time::Duration::from_millis(120));
                Some(bar)
            } else {
                None
            };

            let cancel = Arc::new(AtomicBool::new(false));
            let cancel_sig = Arc::clone(&cancel);
            let _ = ctrlc::set_handler(move || {
                cancel_sig.store(true, Ordering::Relaxed);
            });
            let res = execute_task(&spec, media.as_ref(), cli.yes, cancel, |ev| {
                if let Some(bar) = &pb {
                    let step_prefix = if ev.total_steps > 1 {
                        format!(
                            "[{}/{}] {}",
                            ev.step_index + 1,
                            ev.total_steps,
                            ev.step_label
                        )
                    } else {
                        ev.step_label.clone()
                    };
                    bar.set_message(step_prefix);

                    if let Some(frac) = ev.fraction() {
                        bar.set_position((frac * 1000.0).round() as u64);
                    }

                    let mut stats = Vec::new();
                    if let Some(total) = ev.total_duration_secs {
                        stats.push(format!(
                            "{} / {}",
                            format_duration_human(ev.out_time_secs),
                            format_duration_human(total)
                        ));
                    }
                    if let Some(spd) = &ev.speed {
                        stats.push(spd.clone());
                    }
                    bar.set_prefix(stats.join(" | "));
                }
            });

            if let Some(bar) = pb {
                bar.finish_and_clear();
            }

            let (plan, run_result) = res?;
            print_run_success(&plan, &run_result, cli.explain, cli.json, cli.quiet);
            Ok(())
        }
    }
}

fn command_to_spec(cmd: Commands) -> Result<(TaskSpec, PathBuf)> {
    match cmd {
        Commands::Compress(a) => {
            let size = a.size.as_deref().map(parse_size).transpose()?;
            let input = a.input.clone();
            Ok((
                TaskSpec::Compress {
                    input: a.input,
                    output: a.output,
                    target_size_bytes: size,
                    preset: a.preset,
                    quality: a.quality,
                    codec: a.codec,
                    max_height: a.max_height,
                    fps: a.fps,
                    no_audio: a.no_audio,
                },
                input,
            ))
        }
        Commands::Cut(a) => {
            let from = a.from.as_deref().map(parse_duration).transpose()?;
            let to = a.to.as_deref().map(parse_duration).transpose()?;
            let duration = a.duration.as_deref().map(parse_duration).transpose()?;
            let input = a.input.clone();
            Ok((
                TaskSpec::Cut {
                    input: a.input,
                    output: a.output,
                    from,
                    to,
                    duration,
                    accurate: a.accurate,
                },
                input,
            ))
        }
        Commands::Gif(a) => {
            let from = a.from.as_deref().map(parse_duration).transpose()?;
            let to = a.to.as_deref().map(parse_duration).transpose()?;
            let duration = a.duration.as_deref().map(parse_duration).transpose()?;
            let input = a.input.clone();
            Ok((
                TaskSpec::Gif {
                    input: a.input,
                    output: a.output,
                    from,
                    to,
                    duration,
                    fps: a.fps,
                    width: a.width,
                },
                input,
            ))
        }
        Commands::Audio(a) => {
            let bitrate = a.bitrate.as_deref().map(normalize_bitrate).transpose()?;
            let input = a.input.clone();
            Ok((
                TaskSpec::Audio {
                    input: a.input,
                    output: a.output,
                    format: a.format,
                    bitrate,
                    normalize: a.normalize,
                },
                input,
            ))
        }
        Commands::Convert(a) => {
            let input = a.input.clone();
            Ok((
                TaskSpec::Convert {
                    input: a.input,
                    output: a.output,
                    to: a.to,
                    quality: a.quality,
                    no_audio: a.no_audio,
                },
                input,
            ))
        }
        Commands::Resize(a) => {
            let input = a.input.clone();
            Ok((
                TaskSpec::Resize {
                    input: a.input,
                    output: a.output,
                    width: a.width,
                    height: a.height,
                    preset: a.preset,
                    quality: a.quality,
                },
                input,
            ))
        }
        Commands::Speed(a) => {
            let factor = parse_speed(&a.factor)?;
            let input = a.input.clone();
            Ok((
                TaskSpec::Speed {
                    input: a.input,
                    output: a.output,
                    factor,
                    no_audio: a.no_audio,
                },
                input,
            ))
        }
        Commands::Merge(a) => {
            let primary = a.inputs[0].clone();
            Ok((
                TaskSpec::Merge {
                    inputs: a.inputs,
                    output: a.output,
                    reencode: a.reencode,
                    input_meta: None,
                },
                primary,
            ))
        }
        Commands::Mute(a) => {
            let input = a.input.clone();
            Ok((
                TaskSpec::Mute {
                    input: a.input,
                    output: a.output,
                },
                input,
            ))
        }
        Commands::Subs(a) => {
            let input = a.input.clone();
            Ok((
                TaskSpec::Subs {
                    input: a.input,
                    subtitle: a.subtitle,
                    output: a.output,
                    soft: a.soft,
                },
                input,
            ))
        }
        Commands::Silence(a) => {
            let input = a.input.clone();
            Ok((
                TaskSpec::Silence {
                    input: a.input,
                    output: a.output,
                    noise_db: a.noise,
                    min_duration: a.min_duration,
                    keep_segments: None,
                },
                input,
            ))
        }
        Commands::Frame(a) => {
            let at = a.at.as_deref().map(parse_duration).transpose()?;
            let input = a.input.clone();
            Ok((
                TaskSpec::Frame {
                    input: a.input,
                    output: a.output,
                    at,
                    format: a.format,
                    width: a.width,
                },
                input,
            ))
        }
        Commands::Rotate(a) => {
            let input = a.input.clone();
            Ok((
                TaskSpec::Rotate {
                    input: a.input,
                    output: a.output,
                    op: a.angle,
                    quality: a.quality,
                },
                input,
            ))
        }
        Commands::Doctor | Commands::Info(_) | Commands::Tui(_) | Commands::Completions(_) => {
            unreachable!()
        }
    }
}
