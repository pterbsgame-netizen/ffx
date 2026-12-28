use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ffx::probe::find_binary;
use ffx::tui::app::{ActionKind, App, Screen};
use ffx::tui::ui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn render_text(app: &App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut term = Terminal::new(backend).unwrap();
    term.draw(|f| ui::render(f, app)).unwrap();
    let buf = term.backend().buffer();
    let mut out = String::new();
    for y in 0..height {
        for x in 0..width {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

fn temp_test_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ffx_tui_test_{tag}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn tui_renders_navigation_and_live_preview_cleanly() {
    let dir = temp_test_dir("nav");
    let fake_video = dir.join("clip.mp4");
    fs::write(&fake_video, b"not-a-real-mp4").unwrap();

    let mut app = App::new(Some(dir.clone())).unwrap();
    assert_eq!(app.screen, Screen::FilePicker);

    // Render at both normal and compact terminal sizes
    let screen1 = render_text(&app, 120, 36);
    assert!(screen1.contains("1/3 Select File"));
    assert!(screen1.contains("clip.mp4"));
    let _compact = render_text(&app, 80, 24);

    // Filter via `/`
    app.on_key(key(KeyCode::Char('/')));
    for c in "clip".chars() {
        app.on_key(key(KeyCode::Char(c)));
    }
    app.on_key(key(KeyCode::Enter));
    assert!(!app.filter_mode);

    // Select clip.mp4 -> ActionPicker
    app.on_key(key(KeyCode::Enter));
    assert_eq!(app.screen, Screen::ActionPicker);
    let screen2 = render_text(&app, 120, 36);
    assert!(screen2.contains("2/3 Choose Action"));
    assert!(screen2.contains("Compress for Discord"));
    assert!(screen2.contains("ffmpeg"));

    // Move through EVERY action and verify render + preview never panics (standard & compact 80x24)
    for i in 0..ActionKind::ALL.len() {
        app.action_cursor = i;
        let rendered = render_text(&app, 120, 36);
        assert!(rendered.contains("Preview"));
        let _compact_action = render_text(&app, 80, 24);
    }

    // Open Configure for CompressDiscord, edit field, check live validation error & recovery
    app.action_cursor = 0;
    app.on_key(key(KeyCode::Enter));
    assert_eq!(app.screen, Screen::Configure);
    let screen3 = render_text(&app, 120, 36);
    assert!(screen3.contains("3/3 Configure & Run"));
    assert!(screen3.contains("Live FFmpeg Command"));
    let compact_cfg = render_text(&app, 80, 24);
    assert!(compact_cfg.contains("Parameters"));

    // Clear Target Size and type invalid text -> should render red error, not panic
    for _ in 0..10 {
        app.on_key(key(KeyCode::Backspace));
    }
    for c in "bogus".chars() {
        app.on_key(key(KeyCode::Char(c)));
    }
    let err_screen = render_text(&app, 120, 36);
    assert!(err_screen.contains("Invalid input"));

    // Esc back to ActionPicker -> Esc back to FilePicker -> q quits
    app.on_key(key(KeyCode::Esc));
    assert_eq!(app.screen, Screen::ActionPicker);
    app.on_key(key(KeyCode::Esc));
    assert_eq!(app.screen, Screen::FilePicker);
    app.on_key(key(KeyCode::Char('q')));
    assert!(app.should_quit);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tui_executes_real_ffmpeg_worker_end_to_end() {
    let Some(ffmpeg) = find_binary("ffmpeg") else {
        // Skip live execution test if ffmpeg isn't installed in environment
        return;
    };

    let dir = temp_test_dir("live");
    let sample = dir.join("sample.mp4");
    let status = Command::new(&ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x240:rate=15:duration=2",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
        ])
        .arg(&sample)
        .status()
        .unwrap();
    assert!(status.success());

    // Start directly on the file -> ActionPicker
    let mut app = App::new(Some(sample.clone())).unwrap();
    assert_eq!(app.screen, Screen::ActionPicker);
    assert!(app.media_info.is_some());

    // Pick CompressDiscord (real 2-pass!) and execute through the TUI state machine
    app.open_configure(ActionKind::CompressDiscord);
    assert_eq!(app.screen, Screen::Configure);

    app.on_key(key(KeyCode::Enter));
    assert_eq!(app.screen, Screen::Running);
    let running_frame = render_text(&app, 120, 36);
    assert!(running_frame.contains("Running ffmpeg"));

    let deadline = Instant::now() + Duration::from_secs(30);
    while app.screen == Screen::Running && Instant::now() < deadline {
        app.poll_worker();
        let _ = render_text(&app, 120, 36);
        std::thread::sleep(Duration::from_millis(30));
    }

    assert_eq!(app.screen, Screen::Done, "worker did not finish in time");
    assert!(app.last_error.is_none(), "TUI error: {:?}", app.last_error);
    let res = app.last_result.as_ref().expect("expected RunResult");
    assert!(
        res.output.exists(),
        "output missing: {}",
        res.output.display()
    );
    assert!(res.output_bytes > 0);

    let done_frame = render_text(&app, 120, 36);
    assert!(done_frame.contains("Success!"));

    let _ = fs::remove_dir_all(&dir);
}
