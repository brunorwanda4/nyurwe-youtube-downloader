use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use crate::models::{DownloadEvent, DownloadRequest, EngineMetric, EngineStatus, now_ms};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const ALL_ENGINE_IDS: [&str; 4] = ["yt-dlp", "youtubejs", "ytdl_core", "rust_native"];

pub const PROGRESS_TEMPLATE: &str =
    "download:@@%(progress._percent_str)s@@%(info.title)s@@%(progress.downloaded_bytes)s@@%(progress.total_bytes|progress.total_bytes_estimate)s@@%(progress.speed)s@@%(progress.eta)s";

pub fn engine_display_name(id: &str) -> &'static str {
    match id {
        "yt-dlp" => "yt-dlp",
        "youtubejs" => "YouTube.js",
        "ytdl_core" => "ytdl-core",
        "rust_native" => "Rust Native",
        _ => "yt-dlp",
    }
}

pub fn base_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn compute_engine_score(id: &str, metric: &EngineMetric) -> f64 {
    let reliability =
        (metric.successes as f64 + 1.5) / (metric.successes as f64 + metric.failures as f64 + 2.0);
    let penalty = if metric.consecutive_failures > 0 {
        0.42_f64.powi(metric.consecutive_failures.min(4) as i32)
    } else {
        1.0
    };
    let speed_bonus = if metric.avg_speed_bps > 0.0 {
        0.38 * (metric.avg_speed_bps / (metric.avg_speed_bps + 1_500_000.0))
    } else {
        0.0
    };
    let tie_breaker = match id {
        "yt-dlp" => 0.03,
        "youtubejs" => 0.02,
        "rust_native" => 0.01,
        _ => 0.0,
    };
    (reliability * penalty) + speed_bonus + tie_breaker
}

pub fn build_engine_status_views(stats: &HashMap<String, EngineMetric>) -> Vec<EngineStatus> {
    let mut ranked: Vec<(&str, EngineMetric, f64)> = ALL_ENGINE_IDS
        .iter()
        .map(|&id| {
            let metric = stats.get(id).cloned().unwrap_or_default();
            let score = compute_engine_score(id, &metric);
            (id, metric, score)
        })
        .collect();

    ranked.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));

    ranked
        .into_iter()
        .enumerate()
        .map(|(idx, (id, metric, score))| EngineStatus {
            id: id.to_string(),
            name: engine_display_name(id).to_string(),
            rank: idx + 1,
            score: (score * 100.0).round() / 100.0,
            successes: metric.successes,
            failures: metric.failures,
            consecutive_failures: metric.consecutive_failures,
            avg_speed_bps: metric.avg_speed_bps,
            is_primary: idx == 0,
        })
        .collect()
}

pub fn ranked_engine_ids(stats: &Arc<Mutex<HashMap<String, EngineMetric>>>) -> Vec<&'static str> {
    let guard = stats.lock().ok();
    let map = guard.as_deref();
    let mut list: Vec<(&'static str, f64)> = ALL_ENGINE_IDS
        .iter()
        .map(|&id| {
            let metric = map.and_then(|m| m.get(id)).cloned().unwrap_or_default();
            (id, compute_engine_score(id, &metric))
        })
        .collect();
    list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    list.into_iter().map(|(id, _)| id).collect()
}

pub fn record_engine_outcome(
    stats_path: &Path,
    stats: &Arc<Mutex<HashMap<String, EngineMetric>>>,
    engine_id: &str,
    succeeded: bool,
    speed_bps: Option<f64>,
    elapsed_ms: f64,
) {
    let Ok(mut guard) = stats.lock() else {
        return;
    };
    let entry = guard.entry(engine_id.to_string()).or_default();
    entry.last_used_ms = now_ms();
    if succeeded {
        entry.successes = entry.successes.saturating_add(1);
        entry.consecutive_failures = 0;
        if let Some(speed) = speed_bps.filter(|s| s.is_finite() && *s > 0.0) {
            entry.avg_speed_bps = if entry.avg_speed_bps > 0.0 {
                entry.avg_speed_bps * 0.65 + speed * 0.35
            } else {
                speed
            };
        }
        if elapsed_ms.is_finite() && elapsed_ms > 0.0 {
            entry.avg_duration_ms = if entry.avg_duration_ms > 0.0 {
                entry.avg_duration_ms * 0.7 + elapsed_ms * 0.3
            } else {
                elapsed_ms
            };
        }
    } else {
        entry.failures = entry.failures.saturating_add(1);
        entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
    }
    if let Some(parent) = stats_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&*guard) {
        let _ = fs::write(stats_path, json);
    }
}

pub fn is_permanent_failure(error: Option<&str>) -> bool {
    let Some(raw) = error else { return false };
    let lower = raw.to_ascii_lowercase();
    lower.contains("private video")
        || lower.contains("video unavailable")
        || lower.contains("has been removed")
        || lower.contains("account associated with this video has been terminated")
        || lower.contains("copyright claim")
        || lower.contains("incomplete youtube id")
}

pub fn is_ssl_cert_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("certificate_verify_failed")
        || lower.contains("self-signed certificate")
        || lower.contains("unable to get local issuer certificate")
}

fn parse_opt_f64(raw: &str) -> Option<f64> {
    let t = raw.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("na") || t.eq_ignore_ascii_case("none") {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

fn parse_opt_u64(raw: &str) -> Option<u64> {
    parse_opt_f64(raw).map(|v| v.round() as u64)
}

pub struct RunCtx {
    pub ytdlp: String,
    pub ffmpeg: String,
    pub deno: Option<String>,
    pub tools_dir: PathBuf,
    pub proxy: Option<String>,
    pub cookies_file: Option<String>,
    pub relax_ssl: Arc<AtomicBool>,
    pub children: Arc<Mutex<HashMap<String, Child>>>,
    pub cancelled: Arc<Mutex<HashSet<String>>>,
    pub paused: Arc<Mutex<HashSet<String>>>,
    pub engine_stats: Arc<Mutex<HashMap<String, EngineMetric>>>,
    pub engine_stats_path: PathBuf,
}

#[derive(Default)]
struct AttemptStats {
    last_error: Option<String>,
    speed_sum: f64,
    speed_samples: u32,
    max_bytes: u64,
}

fn is_stopped(ctx: &RunCtx, job_id: &str) -> bool {
    let c = ctx
        .cancelled
        .lock()
        .map(|s| s.contains(job_id))
        .unwrap_or(false);
    let p = ctx
        .paused
        .lock()
        .map(|s| s.contains(job_id))
        .unwrap_or(false);
    c || p
}

fn wait_for_child(ctx: &RunCtx, job_id: &str) -> Option<std::io::Result<std::process::ExitStatus>> {
    loop {
        {
            let mut guard = ctx.children.lock().ok()?;
            match guard.get_mut(job_id) {
                Some(child) => match child.try_wait() {
                    Ok(Some(status)) => {
                        guard.remove(job_id);
                        return Some(Ok(status));
                    }
                    Ok(None) => {}
                    Err(e) => {
                        guard.remove(job_id);
                        return Some(Err(e));
                    }
                },
                None => return None,
            }
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

fn run_process_with_progress(
    ctx: &RunCtx,
    job_id: &str,
    mut cmd: Command,
    on_event: &Arc<dyn Fn(DownloadEvent) + Send + Sync>,
) -> Result<(bool, AttemptStats), String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start engine process: {e}"))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    if let Ok(mut guard) = ctx.children.lock() {
        guard.insert(job_id.to_string(), child);
    }

    let stats = Arc::new(Mutex::new(AttemptStats::default()));
    let stats_out = Arc::clone(&stats);
    let job_out = job_id.to_string();
    let cb_out = Arc::clone(on_event);

    let out_handle = stdout.map(|pipe| {
        std::thread::spawn(move || {
            let reader = BufReader::new(pipe);
            let mut last_emit = Instant::now() - Duration::from_secs(1);
            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("@@") {
                    let mut parts = rest.split("@@");
                    let pct_str = parts.next().unwrap_or("");
                    let title = parts.next().unwrap_or("").trim().to_string();
                    let dl = parts.next().and_then(parse_opt_u64);
                    let tot = parts.next().and_then(parse_opt_u64);
                    let spd = parts.next().and_then(parse_opt_f64);
                    let eta = parts.next().and_then(parse_opt_u64);
                    let pct = pct_str
                        .trim()
                        .trim_end_matches('%')
                        .parse::<f64>()
                        .unwrap_or(0.0)
                        .clamp(0.0, 100.0);

                    if let Ok(mut s) = stats_out.lock() {
                        if let Some(d) = dl {
                            s.max_bytes = s.max_bytes.max(d);
                        }
                        if let Some(sp) = spd.filter(|v| *v > 0.0) {
                            s.speed_sum += sp;
                            s.speed_samples = s.speed_samples.saturating_add(1);
                        }
                    }

                    // Throttle UI progress callbacks to ~10 Hz so the UI stays at 120fps!
                    if last_emit.elapsed() >= Duration::from_millis(100) || pct >= 99.9 {
                        last_emit = Instant::now();
                        cb_out(DownloadEvent::Progress {
                            job_id: job_out.clone(),
                            percent: pct,
                            status_text: title,
                            downloaded_bytes: dl,
                            total_bytes: tot,
                            speed_bps: spd,
                            eta_secs: eta,
                        });
                    }
                }
            }
        })
    });

    let stats_err = Arc::clone(&stats);
    let err_handle = stderr.map(|pipe| {
        std::thread::spawn(move || {
            let reader = BufReader::new(pipe);
            for line in reader.lines().map_while(Result::ok) {
                let t = line.trim();
                if let Some(err) = t.strip_prefix("ERROR:") {
                    if let Ok(mut s) = stats_err.lock() {
                        s.last_error = Some(err.trim().to_string());
                    }
                }
            }
        })
    });

    let exit = wait_for_child(ctx, job_id);
    if let Some(h) = out_handle {
        let _ = h.join();
    }
    if let Some(h) = err_handle {
        let _ = h.join();
    }

    let ok = matches!(exit, Some(Ok(status)) if status.success());
    let final_stats = stats
        .lock()
        .map(|s| AttemptStats {
            last_error: s.last_error.clone(),
            speed_sum: s.speed_sum,
            speed_samples: s.speed_samples,
            max_bytes: s.max_bytes,
        })
        .unwrap_or_default();
    Ok((ok, final_stats))
}

pub fn execute_smart_download(
    ctx: RunCtx,
    req: DownloadRequest,
    destination: PathBuf,
    on_event: Arc<dyn Fn(DownloadEvent) + Send + Sync>,
) {
    let ranked = ranked_engine_ids(&ctx.engine_stats);
    let audio = req.mode == "audio";
    let filename = if let Some(idx) = req.item_index {
        if audio {
            format!("{idx:02} - %(title)s.%(ext)s")
        } else {
            format!("{idx:02} - %(title)s [%(height)sp].%(ext)s")
        }
    } else if audio {
        "%(title)s.%(ext)s".to_string()
    } else {
        "%(title)s [%(height)sp].%(ext)s".to_string()
    };
    let output_template = destination.join(filename).to_string_lossy().into_owned();

    let mut errors: Vec<String> = Vec::new();
    let mut winning_engine: Option<&'static str> = None;

    for (idx, engine_id) in ranked.iter().enumerate() {
        if is_stopped(&ctx, &req.job_id) {
            break;
        }
        let rank_pos = idx + 1;
        let name = engine_display_name(engine_id);
        on_event(DownloadEvent::EngineChanged {
            job_id: req.job_id.clone(),
            engine: name.to_string(),
            message: format!("Engine {rank_pos}/4 · {name}"),
        });

        let started = Instant::now();
        let attempt_res = match *engine_id {
            "yt-dlp" => {
                let mut cmd = base_command(&ctx.ytdlp);
                let mut args: Vec<String> = vec![
                    "--ignore-config".into(),
                    "--progress-template".into(),
                    PROGRESS_TEMPLATE.into(),
                    "--output".into(),
                    output_template.clone(),
                    "--ffmpeg-location".into(),
                    ctx.ffmpeg.clone(),
                    "--concurrent-fragments".into(),
                    "8".into(),
                    "--http-chunk-size".into(),
                    "10M".into(),
                    "--buffer-size".into(),
                    "16K".into(),
                    "--retries".into(),
                    "3".into(),
                    "--fragment-retries".into(),
                    "3".into(),
                    "--socket-timeout".into(),
                    "20".into(),
                    "--newline".into(),
                    "--no-colors".into(),
                    "--continue".into(),
                    "--no-playlist".into(),
                ];
                if req.embed_metadata {
                    args.push("--embed-metadata".into());
                    args.push("--embed-chapters".into());
                }
                if req.embed_thumbnail {
                    args.push("--embed-thumbnail".into());
                }
                if req.embed_subtitles {
                    args.extend([
                        "--write-subs".into(),
                        "--write-auto-subs".into(),
                        "--sub-langs".into(),
                        "en.*".into(),
                        "--embed-subs".into(),
                    ]);
                }
                if req.sponsorblock {
                    args.extend([
                        "--sponsorblock-remove".into(),
                        "sponsor,intro,outro,selfpromo".into(),
                    ]);
                }
                if let Some(ref deno) = ctx.deno {
                    args.push("--js-runtimes".into());
                    args.push(format!("deno:{deno}"));
                }
                if let Some(ref proxy) = ctx.proxy {
                    args.push("--proxy".into());
                    args.push(proxy.clone());
                }
                if let Some(ref cookies) = ctx.cookies_file {
                    args.push("--cookies".into());
                    args.push(cookies.clone());
                }
                if cfg!(windows) {
                    args.push("--windows-filenames".into());
                }
                if ctx.relax_ssl.load(Ordering::Relaxed) {
                    args.push("--no-check-certificates".into());
                }
                if audio {
                    let q = if req.quality == "best" {
                        "0".to_string()
                    } else {
                        format!("{}K", req.quality)
                    };
                    args.extend([
                        "--extract-audio".into(),
                        "--audio-format".into(),
                        req.audio_format.clone(),
                        "--audio-quality".into(),
                        q,
                    ]);
                } else {
                    let container = match req.video_format.as_str() {
                        "mkv" | "webm" => req.video_format.as_str(),
                        _ => "mp4",
                    };
                    let sel = if req.quality == "best" {
                        if container == "mp4" {
                            "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best[ext=mp4]/best".to_string()
                        } else {
                            "bestvideo+bestaudio/best".to_string()
                        }
                    } else if container == "mp4" {
                        format!(
                            "bestvideo[height<={0}][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<={0}]+bestaudio/best[height<={0}]",
                            req.quality
                        )
                    } else {
                        format!("bestvideo[height<={0}]+bestaudio/best[height<={0}]", req.quality)
                    };
                    args.extend([
                        "--format".into(),
                        sel,
                        "--merge-output-format".into(),
                        container.into(),
                    ]);
                }
                args.push(req.url.clone());
                cmd.args(&args);
                run_process_with_progress(&ctx, &req.job_id, cmd, &on_event)
            }
            "youtubejs" | "ytdl_core" => {
                let script = ctx.tools_dir.join("deno_engines.mjs");
                if let (Some(deno), true) = (&ctx.deno, script.is_file()) {
                    let cfg = serde_json::json!({
                        "engine": engine_id,
                        "url": req.url,
                        "mode": req.mode,
                        "quality": req.quality,
                        "audioFormat": req.audio_format,
                        "destinationDir": destination.to_string_lossy(),
                        "itemIndex": req.item_index,
                        "ffmpegPath": ctx.ffmpeg,
                        "cookiesFile": ctx.cookies_file,
                    });
                    let mut cmd = base_command(deno);
                    cmd.args([
                        "run",
                        "--allow-net",
                        "--allow-read",
                        "--allow-write",
                        "--allow-env",
                        "--allow-run",
                        "--no-prompt",
                        "--node-modules-dir=none",
                        &script.to_string_lossy(),
                        &cfg.to_string(),
                    ]);
                    run_process_with_progress(&ctx, &req.job_id, cmd, &on_event)
                } else {
                    Err("Deno backup runner not installed".into())
                }
            }
            _ => Err("Rust native engine delegated to fallback".into()),
        };

        let elapsed = started.elapsed();
        match attempt_res {
            Ok((true, stats)) => {
                let speed = if stats.speed_samples > 0 {
                    Some(stats.speed_sum / stats.speed_samples as f64)
                } else if stats.max_bytes > 0 && elapsed.as_secs_f64() > 0.1 {
                    Some(stats.max_bytes as f64 / elapsed.as_secs_f64())
                } else {
                    None
                };
                record_engine_outcome(
                    &ctx.engine_stats_path,
                    &ctx.engine_stats,
                    engine_id,
                    true,
                    speed,
                    elapsed.as_secs_f64() * 1000.0,
                );
                winning_engine = Some(name);
                break;
            }
            Ok((false, stats)) => {
                let err = stats
                    .last_error
                    .unwrap_or_else(|| format!("{name} exited with an error"));
                if is_ssl_cert_error(&err) {
                    ctx.relax_ssl.store(true, Ordering::Relaxed);
                }
                let perm = is_permanent_failure(Some(&err));
                if !is_stopped(&ctx, &req.job_id) && !perm {
                    record_engine_outcome(
                        &ctx.engine_stats_path,
                        &ctx.engine_stats,
                        engine_id,
                        false,
                        None,
                        elapsed.as_secs_f64() * 1000.0,
                    );
                }
                errors.push(format!("{name}: {err}"));
                if perm {
                    break;
                }
            }
            Err(err) => {
                errors.push(format!("{name}: {err}"));
            }
        }
    }

    let was_paused = ctx
        .paused
        .lock()
        .map(|mut s| s.remove(&req.job_id))
        .unwrap_or(false);
    let was_cancelled = ctx
        .cancelled
        .lock()
        .map(|mut s| s.remove(&req.job_id))
        .unwrap_or(false);

    if was_paused {
        on_event(DownloadEvent::Paused { job_id: req.job_id });
    } else if was_cancelled {
        on_event(DownloadEvent::Cancelled { job_id: req.job_id });
    } else if let Some(engine) = winning_engine {
        on_event(DownloadEvent::Done {
            job_id: req.job_id,
            engine: engine.to_string(),
            folder: destination.to_string_lossy().into_owned(),
        });
    } else {
        on_event(DownloadEvent::Failed {
            job_id: req.job_id,
            error: if errors.is_empty() {
                "All engines failed.".into()
            } else {
                errors.join(" | ")
            },
        });
    }
}
