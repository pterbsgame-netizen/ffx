use anyhow::{Result, bail};

/// Parse a human-friendly size string into bytes.
/// Examples: "10MB", "8.5M", "500KB", "1.2GB", "10MiB", "10485760".
pub fn parse_size(input: &str) -> Result<u64> {
    let s = input.trim();
    if s.is_empty() {
        bail!("size cannot be empty");
    }

    let split_idx = s
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '_')
        .unwrap_or(s.len());

    let num_str: String = s[..split_idx].chars().filter(|&c| c != '_').collect();
    let unit = s[split_idx..].trim().to_ascii_lowercase();

    let value: f64 = num_str
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid size number: '{input}'"))?;

    if !value.is_finite() || value <= 0.0 {
        bail!("size must be a positive number: '{input}'");
    }

    // Decimal units for MB/GB keep compressed outputs safely under platform upload limits
    // (e.g., 10MB = 10_000_000 bytes fits under both 10 MB and 10 MiB limits).
    let multiplier: f64 = match unit.as_str() {
        "" | "b" => 1.0,
        "k" | "kb" => 1_000.0,
        "kib" => 1_024.0,
        "m" | "mb" => 1_000_000.0,
        "mib" => 1_048_576.0,
        "g" | "gb" => 1_000_000_000.0,
        "gib" => 1_073_741_824.0,
        _ => {
            bail!("unknown size unit '{unit}' in '{input}' (expected B, KB, MB, GB, KiB, MiB, GiB)")
        }
    };

    Ok((value * multiplier).round() as u64)
}

/// Parse human-friendly timestamps/durations into seconds.
/// Supports:
/// - plain seconds: "15", "12.5"
/// - suffixed units: "30s", "2m", "1m30s", "1h2m3.5s", "500ms"
/// - colon notation: "0:15", "1:20.5", "01:02:03"
pub fn parse_duration(input: &str) -> Result<f64> {
    let s = input.trim();
    if s.is_empty() {
        bail!("timestamp/duration cannot be empty");
    }

    if s.contains(':') {
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() < 2 || parts.len() > 3 {
            bail!("invalid timestamp '{input}' (expected MM:SS or HH:MM:SS)");
        }
        let mut total = 0.0_f64;
        for (i, part) in parts.iter().enumerate() {
            let val: f64 = part
                .trim()
                .parse()
                .map_err(|_| anyhow::anyhow!("invalid number '{part}' in timestamp '{input}'"))?;
            if val < 0.0 || !val.is_finite() {
                bail!("negative or invalid value in timestamp '{input}'");
            }
            if i > 0 && val >= 60.0 {
                bail!("minutes/seconds component must be < 60 in '{input}'");
            }
            total = total * 60.0 + val;
        }
        return Ok(total);
    }

    // Pure number -> seconds
    if let Ok(secs) = s.parse::<f64>() {
        if !secs.is_finite() || secs < 0.0 {
            bail!("duration must be non-negative: '{input}'");
        }
        return Ok(secs);
    }

    // Suffixed compound duration like "1h2m30s", "90s", "1.5m", "500ms"
    let lower = s.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0;
    let mut total = 0.0_f64;
    let mut matched_any = false;

    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let num_start = i;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
            i += 1;
        }
        if i == num_start {
            bail!("invalid duration '{input}'");
        }
        let num: f64 = lower[num_start..i]
            .parse()
            .map_err(|_| anyhow::anyhow!("invalid number in duration '{input}'"))?;
        let unit_start = i;
        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        let unit = &lower[unit_start..i];
        let factor = match unit {
            "ms" => 0.001,
            "s" | "sec" | "secs" | "" => 1.0,
            "m" | "min" | "mins" => 60.0,
            "h" | "hr" | "hrs" => 3600.0,
            _ => bail!("unknown duration unit '{unit}' in '{input}'"),
        };
        total += num * factor;
        matched_any = true;
    }

    if !matched_any || !total.is_finite() || total < 0.0 {
        bail!("invalid duration '{input}'");
    }

    Ok(total)
}

/// Format seconds into canonical ffmpeg timestamp `HH:MM:SS.mmm` (or `HH:MM:SS` if exact).
pub fn format_ffmpeg_time(seconds: f64) -> String {
    let clamped = seconds.max(0.0);
    let total_ms = (clamped * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let m = (total_s / 60) % 60;
    let h = total_s / 3600;
    if ms == 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{h:02}:{m:02}:{s:02}.{ms:03}")
    }
}

/// Format seconds into compact human-readable duration (e.g. `1m 24s`, `02:15`, `45.2s`).
pub fn format_duration_human(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "unknown".to_string();
    }
    let total_s = seconds.round() as u64;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let s = total_s % 60;
    if h > 0 {
        format!("{h}h {m:02}m {s:02}s")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{seconds:.1}s")
    }
}

/// Format bytes in human-readable form (e.g. `9.4 MB`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1_000.0;
    const MB: f64 = 1_000_000.0;
    const GB: f64 = 1_000_000_000.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Parse speed multiplier like "2x", "1.5", "0.5x".
pub fn parse_speed(input: &str) -> Result<f64> {
    let s = input.trim().trim_end_matches(['x', 'X']).trim();
    let val: f64 = s
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid speed factor '{input}' (examples: 2x, 1.5, 0.5x)"))?;
    if !val.is_finite() || !(0.1..=16.0).contains(&val) {
        bail!("speed factor must be between 0.1x and 16x (got '{input}')");
    }
    Ok(val)
}

/// Build an ffmpeg `atempo` filter chain for any speed factor in [0.1, 16.0].
/// FFmpeg's `atempo` accepts only [0.5, 2.0] per filter instance, so values outside
/// that range must be chained (e.g. 4.0 -> "atempo=2.0,atempo=2.0").
pub fn build_atempo_chain(factor: f64) -> String {
    let mut parts = Vec::new();
    let mut remaining = factor;

    while remaining > 2.0 + 1e-6 {
        parts.push("atempo=2.0".to_string());
        remaining /= 2.0;
    }
    while remaining < 0.5 - 1e-6 {
        parts.push("atempo=0.5".to_string());
        remaining /= 0.5;
    }
    parts.push(format!("atempo={remaining:.4}"));
    parts.join(",")
}

/// Parse bitrate strings like "192k", "128kbps", "2M" -> normalized ffmpeg value like "192k".
pub fn normalize_bitrate(input: &str) -> Result<String> {
    let s = input.trim().to_ascii_lowercase();
    let cleaned = s.trim_end_matches("bps").trim();
    if cleaned.is_empty() {
        bail!("bitrate cannot be empty");
    }
    let last = cleaned.chars().last().unwrap();
    let (num_part, suffix) = if last == 'k' || last == 'm' {
        (&cleaned[..cleaned.len() - 1], Some(last))
    } else {
        (cleaned, None)
    };
    let val: f64 = num_part
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid bitrate '{input}' (examples: 128k, 192k, 2M)"))?;
    if !val.is_finite() || val <= 0.0 {
        bail!("bitrate must be positive: '{input}'");
    }
    match suffix {
        Some('k') => Ok(format!("{}k", val.round() as u64)),
        Some('m') => Ok(format!("{}k", (val * 1000.0).round() as u64)),
        _ => Ok(format!("{}k", val.round() as u64)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_size("10MB").unwrap(), 10_000_000);
        assert_eq!(parse_size("8.5M").unwrap(), 8_500_000);
        assert_eq!(parse_size("10MiB").unwrap(), 10_485_760);
        assert_eq!(parse_size("500kb").unwrap(), 500_000);
        assert_eq!(parse_size("1.5GB").unwrap(), 1_500_000_000);
        assert!(parse_size("0MB").is_err());
        assert!(parse_size("abc").is_err());
    }

    #[test]
    fn parses_durations() {
        assert!((parse_duration("15").unwrap() - 15.0).abs() < 1e-6);
        assert!((parse_duration("0:15").unwrap() - 15.0).abs() < 1e-6);
        assert!((parse_duration("1:20.5").unwrap() - 80.5).abs() < 1e-6);
        assert!((parse_duration("01:02:03").unwrap() - 3723.0).abs() < 1e-6);
        assert!((parse_duration("1m30s").unwrap() - 90.0).abs() < 1e-6);
        assert!((parse_duration("500ms").unwrap() - 0.5).abs() < 1e-6);
        assert!(parse_duration("1:99").is_err());
    }

    #[test]
    fn formats_ffmpeg_times() {
        assert_eq!(format_ffmpeg_time(0.0), "00:00:00");
        assert_eq!(format_ffmpeg_time(80.5), "00:01:20.500");
        assert_eq!(format_ffmpeg_time(3723.0), "01:02:03");
    }

    #[test]
    fn chains_atempo() {
        assert_eq!(build_atempo_chain(1.5), "atempo=1.5000");
        assert_eq!(build_atempo_chain(4.0), "atempo=2.0,atempo=2.0000");
        assert_eq!(build_atempo_chain(0.25), "atempo=0.5,atempo=0.5000");
    }
}
