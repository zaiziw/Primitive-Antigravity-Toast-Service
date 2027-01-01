#![windows_subsystem = "windows"]

mod anim;
mod drag;
mod model;
mod transcript;
mod ui;
mod uia_jump;
mod win_util;
mod wpn;

use chrono::Utc;
use model::{format_relative_time, load_config, load_history, NotifKind};
use std::io::Write;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

fn run_check() -> i32 {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
    let cfg = load_config();
    let mon = win_util::resolve_dock_monitor(
        cfg.dock_monitor,
        cfg.dock_monitor_device.as_deref(),
    );
    let eff_dpi = win_util::compute_effective_dpi_for_monitor(mon.work, mon.dpi);
    let dims = anim::dims_for_edge(cfg.dock_edge);
    let (dock_rc, fx_side) = win_util::compute_docked_shell_rect(
        mon.work,
        eff_dpi,
        cfg.dock_edge,
        cfg.dock_offset_dip,
        dims.standby_w,
        dims.standby_h,
    );
    println!(
        "Target monitor: {} ({}) | pref={:?} | dock={:?} ({:?}) | offset={:?} | rect=({}, {}, {}x{}) | dpi={} | eff_dpi={:.1} ({:.2}x)",
        if !mon.is_primary {
            "secondary"
        } else {
            "primary"
        },
        mon.device_name,
        cfg.dock_monitor,
        cfg.dock_edge,
        fx_side,
        cfg.dock_offset_dip,
        dock_rc.left,
        dock_rc.top,
        dock_rc.right - dock_rc.left,
        dock_rc.bottom - dock_rc.top,
        mon.dpi,
        eff_dpi,
        eff_dpi / 96.0
    );

    match wpn::fetch_notifications() {
        Ok(items) => {
            let now = Utc::now().timestamp();
            let agy_items: Vec<_> = items.iter().filter(|i| i.is_antigravity()).collect();
            let approvals = agy_items
                .iter()
                .filter(|i| i.kind == NotifKind::Approval)
                .count();
            let questions = agy_items
                .iter()
                .filter(|i| i.kind == NotifKind::Question)
                .count();
            let finished = agy_items
                .iter()
                .filter(|i| i.kind == NotifKind::Finished)
                .count();
            println!(
                "Fetched {} Antigravity toast(s) ({} approval, {} question, {} finished)",
                agy_items.len(),
                approvals,
                questions,
                finished
            );
            for (idx, item) in agy_items.iter().take(5).enumerate() {
                let rel = format_relative_time(item.arrival_unix_secs, now);
                let read_tag = if item.read { "已读" } else { "未读" };
                let cid_part = match item.conversation_id.as_deref() {
                    Some(c) if !c.is_empty() => {
                        let short: String = c.chars().take(8).collect();
                        format!(" | id={short}")
                    }
                    _ => String::new(),
                };
                let hint_part = match item.conversation_hint.as_deref() {
                    Some(h) if !h.is_empty() => format!(" | hint={h}"),
                    _ => String::new(),
                };
                println!(
                    "  [{}] [{}] {:?} | {} | {} | {}{}{}",
                    idx + 1,
                    read_tag,
                    item.kind,
                    item.badge,
                    rel,
                    item.title.chars().take(60).collect::<String>(),
                    cid_part,
                    hint_part
                );
            }
            0
        }
        Err(err) => {
            eprintln!("Failed to read wpndatabase.db: {err}");
            1
        }
    }
}

fn flush_stdio() {
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
}

#[derive(Debug, Default, PartialEq, Eq)]
struct JumpTestArgs {
    id: Option<String>,
    hint: Option<String>,
    timeout_ms: Option<u64>,
}

fn parse_jump_test_args(args: &[String]) -> Result<JumpTestArgs, String> {
    let mut parsed = JumpTestArgs::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--jump-test" {
            i += 1;
            continue;
        }
        if arg == "--id" {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing value for --id".to_string())?;
            parsed.id = Some(val.clone());
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--id=") {
            parsed.id = Some(val.to_string());
            i += 1;
        } else if arg == "--hint" {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing value for --hint".to_string())?;
            parsed.hint = Some(val.clone());
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--hint=") {
            parsed.hint = Some(val.to_string());
            i += 1;
        } else if arg == "--timeout" {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Missing value for --timeout".to_string())?;
            let ms = val
                .parse::<u64>()
                .map_err(|_| format!("Invalid --timeout value: {val}"))?;
            parsed.timeout_ms = Some(ms);
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--timeout=") {
            let ms = val
                .parse::<u64>()
                .map_err(|_| format!("Invalid --timeout value: {val}"))?;
            parsed.timeout_ms = Some(ms);
            i += 1;
        } else {
            return Err(format!("Unknown argument for --jump-test: {arg}"));
        }
    }
    Ok(parsed)
}

fn run_jump_test(args: &[String]) -> i32 {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }

    let parsed = match parse_jump_test_args(args) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("{err}");
            eprintln!("Usage: agy-notif-bar.exe --jump-test [--id <uuid>] [--hint <title>] [--timeout <ms>]");
            flush_stdio();
            return 2;
        }
    };

    let cfg = load_config();
    let max_timeout_ms = parsed
        .timeout_ms
        .unwrap_or(cfg.jump_search_timeout_ms)
        .clamp(300, 3000);

    let target = if parsed.id.is_some() || parsed.hint.is_some() {
        uia_jump::JumpTarget {
            conversation_id: parsed
                .id
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            conversation_hint: parsed
                .hint
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
        }
    } else {
        match wpn::fetch_notifications() {
            Ok(items) => {
                let Some(latest) = items.into_iter().find(|i| i.is_antigravity()) else {
                    eprintln!("No Antigravity notifications found in wpndatabase.db");
                    flush_stdio();
                    return 1;
                };
                let hint = latest
                    .conversation_hint
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        let t = latest.title.trim();
                        if t.is_empty() {
                            None
                        } else {
                            Some(t.to_string())
                        }
                    });
                uia_jump::JumpTarget {
                    conversation_id: latest
                        .conversation_id
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                    conversation_hint: hint,
                }
            }
            Err(err) => {
                eprintln!("Failed to read wpndatabase.db: {err}");
                flush_stdio();
                return 1;
            }
        }
    };

    println!(
        "Jump target: id={} | hint={} | max_timeout={}ms",
        target.conversation_id.as_deref().unwrap_or("<none>"),
        target.conversation_hint.as_deref().unwrap_or("<none>"),
        max_timeout_ms
    );
    let report = uia_jump::execute_jump_sync_with_report(&target, max_timeout_ms, &|| false);
    println!("Jump outcome: {}", report.outcome);
    println!(
        "Jump trace: cold_start={}ms (retried={}) | tier1={}ms | tier15={}ms ({} groups) | tier18={}ms (sidebar_expanded={}) | tier2_discover={}ms | tier2_open={}ms (reused={}, via_focus={}) | tier2_poll={}ms ({} iters) | post_scroll={}ms (scrolled={})",
        report.trace.cold_start_wait_ms,
        report.trace.cold_start_retried,
        report.trace.tier1_ms,
        report.trace.tier15_ms,
        report.trace.tier15_groups_checked,
        report.trace.tier18_ms,
        report.trace.tier18_sidebar_expanded,
        report.trace.tier2_discover_ms,
        report.trace.tier2_open_ms,
        report.trace.palette_reused,
        report.trace.palette_via_focus,
        report.trace.tier2_poll_ms,
        report.trace.tier2_poll_iters,
        report.trace.post_scroll_ms,
        report.trace.scrolled_to_bottom
    );
    flush_stdio();

    match report.outcome {
        uia_jump::JumpOutcome::WindowNotFound => 1,
        _ => 0,
    }
}

fn install_panic_hook() {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f %:z");
        let pid = std::process::id();
        let thread = std::thread::current();
        let thread_name = thread.name().unwrap_or("<unnamed>");
        let thread_id = thread.id();
        let location = match info.location() {
            Some(loc) => format!("{}:{}:{}", loc.file(), loc.line(), loc.column()),
            None => "<unknown>".to_string(),
        };
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "<non-string panic payload>".to_string()
        };
        let backtrace = std::backtrace::Backtrace::force_capture();
        let entry = format!(
            "[{ts}] PANIC pid={pid} thread={thread_name} ({thread_id:?}) at {location}\n  message: {payload}\n  backtrace:\n{backtrace}\n"
        );
        model::append_crash_log(&entry);
        prev_hook(info);
    }));
}

fn main() {
    install_panic_hook();

    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    if cli_args.iter().any(|a| a == "--check") {
        let code = run_check();
        flush_stdio();
        std::process::exit(code);
    }
    if cli_args.iter().any(|a| a == "--jump-test") {
        let code = run_jump_test(&cli_args);
        std::process::exit(code);
    }

    let Some(_mutex) = win_util::acquire_single_instance_mutex() else {
        unsafe {
            if let Ok(hwnd) = FindWindowW(ui::WINDOW_CLASS_NAME, None) {
                if !hwnd.0.is_null() {
                    let _ = PostMessageW(hwnd, ui::WM_APP_SHOW_WINDOW, WPARAM(0), LPARAM(0));
                }
            }
        }
        return;
    };

    let config = load_config();
    let mut history = load_history();
    if history.upgrade_legacy_items() {
        model::save_history(&history);
    }
    let shared = Arc::new(Mutex::new(wpn::SharedState {
        history,
        silent_keys: std::collections::HashSet::new(),
    }));
    let force_refresh = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::new(AtomicBool::new(false));

    let _ = ui::run(config, shared, force_refresh, stop_flag);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_jump_test_args_supports_flag_and_equals_forms() {
        let args: Vec<String> = vec![
            "--jump-test".into(),
            "--id".into(),
            "11111111-2222-3333-4444-555555555555".into(),
            "--hint=PATS UIA 快速跳转改造".into(),
            "--timeout".into(),
            "800".into(),
        ];
        assert_eq!(
            parse_jump_test_args(&args),
            Ok(JumpTestArgs {
                id: Some("11111111-2222-3333-4444-555555555555".into()),
                hint: Some("PATS UIA 快速跳转改造".into()),
                timeout_ms: Some(800),
            })
        );
    }

    #[test]
    fn parse_jump_test_args_defaults_empty_and_rejects_bad_flags() {
        assert_eq!(
            parse_jump_test_args(&["--jump-test".into()]),
            Ok(JumpTestArgs::default())
        );
        assert!(parse_jump_test_args(&["--jump-test".into(), "--id".into()]).is_err());
        assert!(parse_jump_test_args(&["--jump-test".into(), "--timeout=abc".into()]).is_err());
        assert!(parse_jump_test_args(&["--jump-test".into(), "--unknown".into()]).is_err());
    }
}
