use crate::planner::{
    AudioFormat, ExecutionPlan, FrameFormat, PlanOptions, PlatformPreset, Quality, ResizePreset,
    RotateOp, TaskSpec, VideoCodecChoice, build_plan,
};
use crate::probe::{MediaInfo, find_binary, install_hint, probe_file};
use crate::runner::{ProgressEvent, RunResult, execute_task};
use crate::units::{normalize_bitrate, parse_duration, parse_size, parse_speed};
use anyhow::{Result, bail};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    FilePicker,
    ActionPicker,
    Configure,
    Running,
    Done,
}

#[derive(Debug, Clone)]
pub struct DirEntryItem {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_media: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    CompressDiscord,
    CompressWhatsapp,
    CompressTelegram,
    CompressCustomSize,
    CompressWeb,
    Cut,
    Gif,
    ExtractAudio,
    Resize,
    Speed,
    Silence,
    Frame,
    Rotate,
    Mute,
    Convert,
}

impl ActionKind {
    pub const ALL: &'static [ActionKind] = &[
        Self::CompressDiscord,
        Self::CompressWhatsapp,
        Self::CompressTelegram,
        Self::CompressCustomSize,
        Self::CompressWeb,
        Self::Cut,
        Self::Gif,
        Self::ExtractAudio,
        Self::Resize,
        Self::Speed,
        Self::Silence,
        Self::Frame,
        Self::Rotate,
        Self::Mute,
        Self::Convert,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::CompressDiscord => "Compress for Discord (10 MB)",
            Self::CompressWhatsapp => "Compress for WhatsApp (16 MB)",
            Self::CompressTelegram => "Compress for Telegram (50 MB)",
            Self::CompressCustomSize => "Compress to Custom Size",
            Self::CompressWeb => "Compress for Web (Balanced MP4)",
            Self::Cut => "Cut / Trim Clip",
            Self::Gif => "Convert to Crisp GIF",
            Self::ExtractAudio => "Extract Audio (MP3 / WAV / FLAC / Opus)",
            Self::Resize => "Resize Video (1080p / 720p / 480p / Vertical)",
            Self::Speed => "Change Speed (2x / 1.5x / 0.5x)",
            Self::Silence => "Remove Silent Pauses",
            Self::Frame => "Extract Frame / Thumbnail (PNG / JPG / WebP)",
            Self::Rotate => "Rotate / Flip Video (90 / 180 / 270 / Flip)",
            Self::Mute => "Mute Video (Instant Lossless)",
            Self::Convert => "Convert Format (MP4 / WebM / MKV / ...)",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::CompressDiscord => "Smart 2-pass encode to fit safely under Discord's 10 MB cap.",
            Self::CompressWhatsapp => "Smart 2-pass encode under 16 MB with universal H.264/AAC.",
            Self::CompressTelegram => "Smart 2-pass encode under 50 MB for fast chat previews.",
            Self::CompressCustomSize => "Pick any target file size (e.g. 8MB, 25MB, 100MB).",
            Self::CompressWeb => "CRF encode with yuv420p and +faststart for smooth streaming.",
            Self::Cut => "Trim start/end timestamps. Fast lossless copy or frame-accurate.",
            Self::Gif => "Custom 256-color palettegen + Lanczos scaling for crisp GIFs.",
            Self::ExtractAudio => "Strip video and save clean audio with optional loudnorm.",
            Self::Resize => "Scale cleanly with even dimensions (or 9:16 vertical crop).",
            Self::Speed => "Speed up or slow down video + pitch-preserved audio.",
            Self::Silence => "Detect silence and trim dead air while keeping A/V synced.",
            Self::Frame => "Grab a crisp single image frame at any timestamp.",
            Self::Rotate => "Fix sideways videos or mirror horizontally/vertically.",
            Self::Mute => "Drop audio track instantly without re-encoding video.",
            Self::Convert => "Transcode to MP4, WebM, MKV, MOV, MP3, WAV, FLAC, WebP...",
        }
    }
}

#[derive(Debug, Clone)]
pub enum FieldKind {
    Text,
    Choice(&'static [&'static str]),
    Bool,
}

#[derive(Debug, Clone)]
pub struct FormField {
    pub key: &'static str,
    pub label: &'static str,
    pub placeholder: &'static str,
    pub kind: FieldKind,
    pub value: String,
    pub choice_idx: usize,
    pub bool_val: bool,
}

impl FormField {
    fn text(
        key: &'static str,
        label: &'static str,
        default: &str,
        placeholder: &'static str,
    ) -> Self {
        Self {
            key,
            label,
            placeholder,
            kind: FieldKind::Text,
            value: default.to_string(),
            choice_idx: 0,
            bool_val: false,
        }
    }

    fn choice(
        key: &'static str,
        label: &'static str,
        options: &'static [&'static str],
        default_idx: usize,
    ) -> Self {
        Self {
            key,
            label,
            placeholder: "",
            kind: FieldKind::Choice(options),
            value: options[default_idx].to_string(),
            choice_idx: default_idx,
            bool_val: false,
        }
    }

    fn toggle(key: &'static str, label: &'static str, default: bool) -> Self {
        Self {
            key,
            label,
            placeholder: "",
            kind: FieldKind::Bool,
            value: String::new(),
            choice_idx: 0,
            bool_val: default,
        }
    }

    pub fn display_value(&self) -> String {
        match &self.kind {
            FieldKind::Text => self.value.clone(),
            FieldKind::Choice(opts) => format!("< {} >", opts[self.choice_idx]),
            FieldKind::Bool => if self.bool_val { "[x] Yes" } else { "[ ] No" }.to_string(),
        }
    }

    pub fn cycle_choice(&mut self, dir: isize) {
        match &self.kind {
            FieldKind::Choice(opts) => {
                let len = opts.len() as isize;
                let next = (self.choice_idx as isize + dir).rem_euclid(len) as usize;
                self.choice_idx = next;
                self.value = opts[next].to_string();
            }
            FieldKind::Bool => {
                self.bool_val = !self.bool_val;
            }
            FieldKind::Text => {}
        }
    }
}

pub enum WorkerMessage {
    Progress(ProgressEvent),
    Finished(Box<Result<(ExecutionPlan, RunResult)>>),
}

pub struct App {
    pub screen: Screen,
    pub should_quit: bool,

    // Environment
    pub ffmpeg_found: bool,
    pub install_hint: String,

    // File picker
    pub cwd: PathBuf,
    pub entries: Vec<DirEntryItem>,
    pub filtered_indices: Vec<usize>,
    pub file_cursor: usize,
    pub filter_mode: bool,
    pub filter_query: String,
    pub path_input_mode: bool,
    pub path_input: String,
    pub picker_error: Option<String>,

    // Selected input & probed metadata
    pub selected_file: Option<PathBuf>,
    pub media_info: Option<MediaInfo>,

    // Action picker
    pub action_cursor: usize,

    // Configure screen
    pub current_action: ActionKind,
    pub fields: Vec<FormField>,
    pub field_cursor: usize,

    // Running screen
    pub progress: Option<ProgressEvent>,
    pub worker_rx: Option<Receiver<WorkerMessage>>,
    pub cancel_flag: Option<Arc<AtomicBool>>,
    pub active_plan_preview: Option<ExecutionPlan>,

    // Done screen
    pub last_plan: Option<ExecutionPlan>,
    pub last_result: Option<RunResult>,
    pub last_error: Option<String>,
}

impl App {
    pub fn new(start_path: Option<PathBuf>) -> Result<Self> {
        let ffmpeg_found = find_binary("ffmpeg").is_some();
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

        let mut app = Self {
            screen: Screen::FilePicker,
            should_quit: false,
            ffmpeg_found,
            install_hint: install_hint().to_string(),
            cwd: cwd.clone(),
            entries: Vec::new(),
            filtered_indices: Vec::new(),
            file_cursor: 0,
            filter_mode: false,
            filter_query: String::new(),
            path_input_mode: false,
            path_input: String::new(),
            picker_error: None,
            selected_file: None,
            media_info: None,
            action_cursor: 0,
            current_action: ActionKind::CompressDiscord,
            fields: Vec::new(),
            field_cursor: 0,
            progress: None,
            worker_rx: None,
            cancel_flag: None,
            active_plan_preview: None,
            last_plan: None,
            last_result: None,
            last_error: None,
        };

        if let Some(p) = start_path {
            if p.is_file() {
                app.cwd = p.parent().map(|d| d.to_path_buf()).unwrap_or(cwd);
                app.load_dir();
                app.select_file(p);
                return Ok(app);
            } else if p.is_dir() {
                app.cwd = p;
            }
        }

        app.load_dir();
        Ok(app)
    }

    pub fn load_dir(&mut self) {
        self.entries.clear();
        self.picker_error = None;

        if let Some(parent) = self.cwd.parent() {
            self.entries.push(DirEntryItem {
                name: "..".to_string(),
                path: parent.to_path_buf(),
                is_dir: true,
                is_media: false,
                size_bytes: 0,
            });
        }

        match fs::read_dir(&self.cwd) {
            Ok(rd) => {
                let mut dirs = Vec::new();
                let mut media = Vec::new();
                let mut others = Vec::new();

                for entry in rd.flatten() {
                    let path = entry.path();
                    let name = entry.file_name().to_string_lossy().to_string();
                    let meta = entry.metadata().ok();
                    let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
                    let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                    let is_media = !is_dir && is_media_file(&path);
                    let item = DirEntryItem {
                        name,
                        path,
                        is_dir,
                        is_media,
                        size_bytes,
                    };
                    if is_dir {
                        dirs.push(item);
                    } else if is_media {
                        media.push(item);
                    } else {
                        others.push(item);
                    }
                }

                let by_name = |a: &DirEntryItem, b: &DirEntryItem| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                };
                dirs.sort_by(by_name);
                media.sort_by(by_name);
                others.sort_by(by_name);

                self.entries.extend(dirs);
                self.entries.extend(media);
                self.entries.extend(others);
            }
            Err(e) => {
                self.picker_error = Some(format!("Cannot read directory: {e}"));
            }
        }

        self.filter_query.clear();
        self.filter_mode = false;
        self.rebuild_filter();
    }

    fn rebuild_filter(&mut self) {
        let q = self.filter_query.to_ascii_lowercase();
        self.filtered_indices = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| q.is_empty() || e.name.to_ascii_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect();
        if self.file_cursor >= self.filtered_indices.len() {
            self.file_cursor = self.filtered_indices.len().saturating_sub(1);
        }
    }

    fn select_file(&mut self, path: PathBuf) {
        self.media_info = probe_file(&path).ok();
        self.selected_file = Some(path);
        self.action_cursor = 0;
        self.screen = Screen::ActionPicker;
    }

    pub fn open_configure(&mut self, action: ActionKind) {
        self.current_action = action;
        self.field_cursor = 0;
        self.fields = build_fields_for_action(action);
        self.screen = Screen::Configure;
    }

    pub fn preview_plan_for_action(&self, action: ActionKind) -> Result<ExecutionPlan> {
        let input = self
            .selected_file
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("no file selected"))?;
        let fields = build_fields_for_action(action);
        let spec = build_spec_from_fields(input, action, &fields)?;
        build_plan(&spec, self.media_info.as_ref(), &PlanOptions::default())
    }

    pub fn current_config_plan(&self) -> Result<(TaskSpec, ExecutionPlan)> {
        let input = self
            .selected_file
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("no file selected"))?;
        let spec = build_spec_from_fields(input, self.current_action, &self.fields)?;
        let overwrite = self
            .fields
            .iter()
            .find(|f| f.key == "overwrite")
            .map(|f| f.bool_val)
            .unwrap_or(true);
        let plan = build_plan(
            &spec,
            self.media_info.as_ref(),
            &PlanOptions {
                overwrite,
                ..Default::default()
            },
        )?;
        Ok((spec, plan))
    }

    fn start_execution(&mut self) {
        let Ok((spec, plan)) = self.current_config_plan() else {
            return;
        };
        let overwrite = self
            .fields
            .iter()
            .find(|f| f.key == "overwrite")
            .map(|f| f.bool_val)
            .unwrap_or(true);

        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let media = self.media_info.clone();

        self.active_plan_preview = Some(plan);
        self.progress = None;
        self.worker_rx = Some(rx);
        self.cancel_flag = Some(cancel);
        self.last_plan = None;
        self.last_result = None;
        self.last_error = None;
        self.screen = Screen::Running;

        thread::spawn(move || {
            let tx_prog = tx.clone();
            let res = execute_task(&spec, media.as_ref(), overwrite, cancel_worker, move |ev| {
                let _ = tx_prog.send(WorkerMessage::Progress(ev));
            });
            let _ = tx.send(WorkerMessage::Finished(Box::new(res)));
        });
    }

    pub fn poll_worker(&mut self) {
        let mut finished: Option<Result<(ExecutionPlan, RunResult)>> = None;
        if let Some(rx) = &self.worker_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    WorkerMessage::Progress(ev) => self.progress = Some(ev),
                    WorkerMessage::Finished(res) => {
                        finished = Some(*res);
                        break;
                    }
                }
            }
        }
        if let Some(res) = finished {
            self.worker_rx = None;
            self.cancel_flag = None;
            match res {
                Ok((plan, run_res)) => {
                    self.last_plan = Some(plan);
                    self.last_result = Some(run_res);
                    self.last_error = None;
                }
                Err(e) => {
                    self.last_error = Some(format!("{e:#}"));
                }
            }
            self.screen = Screen::Done;
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            if let Some(flag) = &self.cancel_flag {
                flag.store(true, Ordering::Relaxed);
            }
            self.should_quit = true;
            return;
        }

        match self.screen {
            Screen::FilePicker => self.handle_file_picker_key(key),
            Screen::ActionPicker => self.handle_action_picker_key(key),
            Screen::Configure => self.handle_configure_key(key),
            Screen::Running => self.handle_running_key(key),
            Screen::Done => self.handle_done_key(key),
        }
    }

    fn handle_file_picker_key(&mut self, key: KeyEvent) {
        if self.path_input_mode {
            match key.code {
                KeyCode::Esc => {
                    self.path_input_mode = false;
                    self.path_input.clear();
                }
                KeyCode::Enter => {
                    let raw = self.path_input.trim().trim_matches('"');
                    let p = PathBuf::from(raw);
                    if p.is_file() {
                        self.path_input_mode = false;
                        self.picker_error = None;
                        self.select_file(p);
                    } else if p.is_dir() {
                        self.cwd = p;
                        self.path_input_mode = false;
                        self.load_dir();
                    } else {
                        self.picker_error = Some(format!("Path does not exist: {raw}"));
                    }
                }
                KeyCode::Backspace => {
                    self.path_input.pop();
                }
                KeyCode::Char(c) => {
                    self.path_input.push(c);
                }
                _ => {}
            }
            return;
        }

        if self.filter_mode {
            match key.code {
                KeyCode::Esc => {
                    self.filter_mode = false;
                    self.filter_query.clear();
                    self.rebuild_filter();
                }
                KeyCode::Enter => {
                    self.filter_mode = false;
                }
                KeyCode::Backspace => {
                    self.filter_query.pop();
                    self.rebuild_filter();
                }
                KeyCode::Char(c) => {
                    self.filter_query.push(c);
                    self.rebuild_filter();
                }
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Char('/') => {
                self.filter_mode = true;
            }
            KeyCode::Char('p') => {
                self.path_input_mode = true;
                self.path_input.clear();
                self.picker_error = None;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.file_cursor = self.file_cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.file_cursor + 1 < self.filtered_indices.len() {
                    self.file_cursor += 1;
                }
            }
            KeyCode::PageUp => {
                self.file_cursor = self.file_cursor.saturating_sub(10);
            }
            KeyCode::PageDown => {
                if !self.filtered_indices.is_empty() {
                    self.file_cursor = (self.file_cursor + 10).min(self.filtered_indices.len() - 1);
                }
            }
            KeyCode::Home => {
                self.file_cursor = 0;
            }
            KeyCode::End => {
                self.file_cursor = self.filtered_indices.len().saturating_sub(1);
            }
            KeyCode::Backspace => {
                if let Some(parent) = self.cwd.parent().map(|p| p.to_path_buf()) {
                    self.cwd = parent;
                    self.file_cursor = 0;
                    self.load_dir();
                }
            }
            KeyCode::Enter => {
                if let Some(&idx) = self.filtered_indices.get(self.file_cursor) {
                    let item = self.entries[idx].clone();
                    if item.is_dir {
                        self.cwd = item.path;
                        self.file_cursor = 0;
                        self.load_dir();
                    } else {
                        self.select_file(item.path);
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_action_picker_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Esc | KeyCode::Backspace => {
                self.screen = Screen::FilePicker;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.action_cursor = self.action_cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.action_cursor + 1 < ActionKind::ALL.len() {
                    self.action_cursor += 1;
                }
            }
            KeyCode::Home => {
                self.action_cursor = 0;
            }
            KeyCode::End => {
                self.action_cursor = ActionKind::ALL.len() - 1;
            }
            KeyCode::Enter => {
                let action = ActionKind::ALL[self.action_cursor];
                self.open_configure(action);
            }
            _ => {}
        }
    }

    fn handle_configure_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.screen = Screen::ActionPicker;
            }
            KeyCode::Up => {
                self.field_cursor = self.field_cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Tab => {
                if !self.fields.is_empty() {
                    self.field_cursor = (self.field_cursor + 1) % self.fields.len();
                }
            }
            KeyCode::BackTab => {
                if !self.fields.is_empty() {
                    self.field_cursor =
                        (self.field_cursor + self.fields.len() - 1) % self.fields.len();
                }
            }
            KeyCode::Left => {
                if let Some(f) = self.fields.get_mut(self.field_cursor) {
                    f.cycle_choice(-1);
                }
            }
            KeyCode::Right => {
                if let Some(f) = self.fields.get_mut(self.field_cursor) {
                    f.cycle_choice(1);
                }
            }
            KeyCode::Enter => {
                self.start_execution();
            }
            KeyCode::Backspace => {
                if let Some(f) = self.fields.get_mut(self.field_cursor)
                    && matches!(f.kind, FieldKind::Text)
                {
                    f.value.pop();
                }
            }
            KeyCode::Char(' ') => {
                if let Some(f) = self.fields.get_mut(self.field_cursor) {
                    match f.kind {
                        FieldKind::Text => f.value.push(' '),
                        FieldKind::Choice(_) | FieldKind::Bool => f.cycle_choice(1),
                    }
                }
            }
            KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.start_execution();
            }
            KeyCode::Char(c) => {
                if let Some(f) = self.fields.get_mut(self.field_cursor)
                    && matches!(f.kind, FieldKind::Text)
                {
                    f.value.push(c);
                }
            }
            _ => {}
        }
    }

    fn handle_running_key(&mut self, key: KeyEvent) {
        if matches!(key.code, KeyCode::Esc | KeyCode::Char('q'))
            && let Some(flag) = &self.cancel_flag
        {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn handle_done_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Enter => {
                self.load_dir();
                self.screen = Screen::ActionPicker;
            }
            KeyCode::Esc | KeyCode::Char('f') => {
                self.load_dir();
                self.screen = Screen::FilePicker;
            }
            _ => {}
        }
    }
}

fn build_fields_for_action(action: ActionKind) -> Vec<FormField> {
    let mut fields = match action {
        ActionKind::CompressDiscord => vec![
            FormField::text("size", "Target Size", "9.7MB", "e.g. 9.7MB, 8MB"),
            FormField::text(
                "max_height",
                "Max Height (px)",
                "720",
                "empty = keep original",
            ),
            FormField::choice("codec", "Codec", &["h264", "h265"], 0),
            FormField::toggle("no_audio", "Remove Audio", false),
        ],
        ActionKind::CompressWhatsapp => vec![
            FormField::text("size", "Target Size", "15.5MB", "e.g. 15.5MB"),
            FormField::text(
                "max_height",
                "Max Height (px)",
                "720",
                "empty = keep original",
            ),
            FormField::choice("codec", "Codec", &["h264", "h265"], 0),
            FormField::toggle("no_audio", "Remove Audio", false),
        ],
        ActionKind::CompressTelegram => vec![
            FormField::text("size", "Target Size", "48.5MB", "e.g. 48.5MB"),
            FormField::text("max_height", "Max Height (px)", "", "empty = keep original"),
            FormField::choice("codec", "Codec", &["h264", "h265"], 0),
            FormField::toggle("no_audio", "Remove Audio", false),
        ],
        ActionKind::CompressCustomSize => vec![
            FormField::text("size", "Target Size", "10MB", "e.g. 10MB, 25MB, 100MB"),
            FormField::text("max_height", "Max Height (px)", "", "empty = auto"),
            FormField::choice("codec", "Codec", &["h264", "h265"], 0),
            FormField::toggle("no_audio", "Remove Audio", false),
        ],
        ActionKind::CompressWeb => vec![
            FormField::choice("quality", "Quality", &["high", "medium", "low"], 1),
            FormField::choice("codec", "Codec", &["h264", "h265"], 0),
            FormField::text("max_height", "Max Height (px)", "", "empty = keep original"),
            FormField::toggle("no_audio", "Remove Audio", false),
        ],
        ActionKind::Cut => vec![
            FormField::text("from", "Start (--from)", "0:00", "e.g. 0:15, 1:20.5"),
            FormField::text("to", "End (--to)", "0:15", "e.g. 1:45 (or leave blank)"),
            FormField::text(
                "duration",
                "Duration (optional)",
                "",
                "e.g. 30s (overrides End)",
            ),
            FormField::toggle("accurate", "Frame-accurate (re-encode)", false),
        ],
        ActionKind::Gif => vec![
            FormField::text("from", "Start (optional)", "", "e.g. 0:05"),
            FormField::text("to", "End (optional)", "", "e.g. 0:10"),
            FormField::text("fps", "FPS", "15", "e.g. 10, 15, 24"),
            FormField::text("width", "Width (px)", "480", "e.g. 360, 480, 640"),
        ],
        ActionKind::ExtractAudio => vec![
            FormField::choice(
                "format",
                "Format",
                &["mp3", "wav", "flac", "opus", "m4a", "ogg", "copy"],
                0,
            ),
            FormField::text("bitrate", "Bitrate (optional)", "", "e.g. 192k, 320k"),
            FormField::toggle("normalize", "Normalize Loudness (-16 LUFS)", false),
        ],
        ActionKind::Resize => vec![
            FormField::choice(
                "preset",
                "Resolution",
                &["1080p", "720p", "480p", "360p", "2160p", "vertical"],
                1,
            ),
            FormField::choice("quality", "Quality", &["high", "medium", "low"], 1),
        ],
        ActionKind::Speed => vec![
            FormField::text("factor", "Speed Multiplier", "2x", "e.g. 2x, 1.5x, 0.5x"),
            FormField::toggle("no_audio", "Remove Audio", false),
        ],
        ActionKind::Silence => vec![
            FormField::text("noise", "Noise Threshold (dB)", "-35", "e.g. -35, -40"),
            FormField::text("min_duration", "Min Pause (secs)", "0.6", "e.g. 0.5, 1.0"),
        ],
        ActionKind::Frame => vec![
            FormField::text(
                "at",
                "Timestamp (optional)",
                "",
                "e.g. 0:05 (empty = 10% into clip)",
            ),
            FormField::choice("format", "Image Format", &["png", "jpg", "webp"], 0),
            FormField::text(
                "width",
                "Width (optional)",
                "",
                "e.g. 1280 (empty = original)",
            ),
        ],
        ActionKind::Rotate => vec![
            FormField::choice(
                "op",
                "Operation",
                &["90", "180", "270", "hflip", "vflip"],
                0,
            ),
            FormField::choice("quality", "Quality", &["high", "medium", "low"], 1),
        ],
        ActionKind::Mute => vec![],
        ActionKind::Convert => vec![
            FormField::choice(
                "to",
                "Target Format",
                &["mp4", "webm", "mkv", "mov", "mp3", "wav", "flac", "webp"],
                0,
            ),
            FormField::choice("quality", "Quality", &["high", "medium", "low"], 1),
            FormField::toggle("no_audio", "Remove Audio", false),
        ],
    };

    fields.push(FormField::text(
        "output",
        "Output Path",
        "",
        "empty = auto name",
    ));
    fields.push(FormField::toggle("overwrite", "Overwrite if exists", true));
    fields
}

fn field_str<'a>(fields: &'a [FormField], key: &str) -> &'a str {
    fields
        .iter()
        .find(|f| f.key == key)
        .map(|f| f.value.trim())
        .unwrap_or("")
}

fn field_bool(fields: &[FormField], key: &str) -> bool {
    fields
        .iter()
        .find(|f| f.key == key)
        .map(|f| f.bool_val)
        .unwrap_or(false)
}

fn field_output(fields: &[FormField]) -> Option<PathBuf> {
    let s = field_str(fields, "output");
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

fn parse_quality(s: &str) -> Quality {
    match s {
        "high" => Quality::High,
        "low" => Quality::Low,
        _ => Quality::Medium,
    }
}

fn parse_codec(s: &str) -> VideoCodecChoice {
    match s {
        "h265" => VideoCodecChoice::H265,
        _ => VideoCodecChoice::H264,
    }
}

fn build_spec_from_fields(
    input: &Path,
    action: ActionKind,
    fields: &[FormField],
) -> Result<TaskSpec> {
    let output = field_output(fields);
    match action {
        ActionKind::CompressDiscord
        | ActionKind::CompressWhatsapp
        | ActionKind::CompressTelegram
        | ActionKind::CompressCustomSize => {
            let preset = match action {
                ActionKind::CompressDiscord => Some(PlatformPreset::Discord),
                ActionKind::CompressWhatsapp => Some(PlatformPreset::Whatsapp),
                ActionKind::CompressTelegram => Some(PlatformPreset::Telegram),
                _ => None,
            };
            let size_raw = field_str(fields, "size");
            let target_size_bytes = if size_raw.is_empty() {
                None
            } else {
                Some(parse_size(size_raw)?)
            };
            let mh_raw = field_str(fields, "max_height");
            let max_height = if mh_raw.is_empty() {
                None
            } else {
                Some(
                    mh_raw
                        .parse::<u32>()
                        .map_err(|_| anyhow::anyhow!("invalid max height"))?,
                )
            };
            Ok(TaskSpec::Compress {
                input: input.to_path_buf(),
                output,
                target_size_bytes,
                preset,
                quality: Quality::Medium,
                codec: parse_codec(field_str(fields, "codec")),
                max_height,
                fps: None,
                no_audio: field_bool(fields, "no_audio"),
            })
        }
        ActionKind::CompressWeb => {
            let mh_raw = field_str(fields, "max_height");
            let max_height = if mh_raw.is_empty() {
                None
            } else {
                Some(
                    mh_raw
                        .parse::<u32>()
                        .map_err(|_| anyhow::anyhow!("invalid max height"))?,
                )
            };
            Ok(TaskSpec::Compress {
                input: input.to_path_buf(),
                output,
                target_size_bytes: None,
                preset: Some(PlatformPreset::Web),
                quality: parse_quality(field_str(fields, "quality")),
                codec: parse_codec(field_str(fields, "codec")),
                max_height,
                fps: None,
                no_audio: field_bool(fields, "no_audio"),
            })
        }
        ActionKind::Cut => {
            let from_s = field_str(fields, "from");
            let to_s = field_str(fields, "to");
            let dur_s = field_str(fields, "duration");
            let from = if from_s.is_empty() {
                None
            } else {
                Some(parse_duration(from_s)?)
            };
            let duration = if dur_s.is_empty() {
                None
            } else {
                Some(parse_duration(dur_s)?)
            };
            let to = if duration.is_some() || to_s.is_empty() {
                None
            } else {
                Some(parse_duration(to_s)?)
            };
            Ok(TaskSpec::Cut {
                input: input.to_path_buf(),
                output,
                from,
                to,
                duration,
                accurate: field_bool(fields, "accurate"),
            })
        }
        ActionKind::Gif => {
            let from_s = field_str(fields, "from");
            let to_s = field_str(fields, "to");
            let from = if from_s.is_empty() {
                None
            } else {
                Some(parse_duration(from_s)?)
            };
            let to = if to_s.is_empty() {
                None
            } else {
                Some(parse_duration(to_s)?)
            };
            let fps: u32 = field_str(fields, "fps")
                .parse()
                .map_err(|_| anyhow::anyhow!("FPS must be a positive integer"))?;
            let width: u32 = field_str(fields, "width")
                .parse()
                .map_err(|_| anyhow::anyhow!("Width must be a positive integer"))?;
            if fps == 0 || width < 32 {
                bail!("FPS must be >= 1 and width >= 32");
            }
            Ok(TaskSpec::Gif {
                input: input.to_path_buf(),
                output,
                from,
                to,
                duration: None,
                fps,
                width,
            })
        }
        ActionKind::ExtractAudio => {
            let format = match field_str(fields, "format") {
                "wav" => AudioFormat::Wav,
                "flac" => AudioFormat::Flac,
                "opus" => AudioFormat::Opus,
                "m4a" => AudioFormat::M4a,
                "ogg" => AudioFormat::Ogg,
                "copy" => AudioFormat::Copy,
                _ => AudioFormat::Mp3,
            };
            let br_s = field_str(fields, "bitrate");
            let bitrate = if br_s.is_empty() {
                None
            } else {
                Some(normalize_bitrate(br_s)?)
            };
            Ok(TaskSpec::Audio {
                input: input.to_path_buf(),
                output,
                format,
                bitrate,
                normalize: field_bool(fields, "normalize"),
            })
        }
        ActionKind::Resize => {
            let preset = match field_str(fields, "preset") {
                "2160p" => ResizePreset::P2160,
                "1080p" => ResizePreset::P1080,
                "480p" => ResizePreset::P480,
                "360p" => ResizePreset::P360,
                "vertical" => ResizePreset::Vertical,
                _ => ResizePreset::P720,
            };
            Ok(TaskSpec::Resize {
                input: input.to_path_buf(),
                output,
                width: None,
                height: None,
                preset: Some(preset),
                quality: parse_quality(field_str(fields, "quality")),
            })
        }
        ActionKind::Speed => {
            let factor = parse_speed(field_str(fields, "factor"))?;
            Ok(TaskSpec::Speed {
                input: input.to_path_buf(),
                output,
                factor,
                no_audio: field_bool(fields, "no_audio"),
            })
        }
        ActionKind::Silence => {
            let noise_db: f64 = field_str(fields, "noise")
                .parse()
                .map_err(|_| anyhow::anyhow!("Noise must be a number in dB (e.g. -35)"))?;
            let min_duration: f64 = field_str(fields, "min_duration")
                .parse()
                .map_err(|_| anyhow::anyhow!("Min duration must be a positive number"))?;
            if min_duration <= 0.0 {
                bail!("Min duration must be > 0");
            }
            Ok(TaskSpec::Silence {
                input: input.to_path_buf(),
                output,
                noise_db,
                min_duration,
                keep_segments: None,
            })
        }
        ActionKind::Frame => {
            let at_s = field_str(fields, "at");
            let at = if at_s.is_empty() {
                None
            } else {
                Some(parse_duration(at_s)?)
            };
            let format = match field_str(fields, "format") {
                "jpg" => Some(FrameFormat::Jpg),
                "webp" => Some(FrameFormat::Webp),
                _ => Some(FrameFormat::Png),
            };
            let w_s = field_str(fields, "width");
            let width = if w_s.is_empty() {
                None
            } else {
                Some(
                    w_s.parse::<u32>()
                        .map_err(|_| anyhow::anyhow!("Width must be a positive integer"))?,
                )
            };
            Ok(TaskSpec::Frame {
                input: input.to_path_buf(),
                output,
                at,
                format,
                width,
            })
        }
        ActionKind::Rotate => {
            let op = match field_str(fields, "op") {
                "180" => RotateOp::R180,
                "270" => RotateOp::Ccw270,
                "hflip" => RotateOp::HFlip,
                "vflip" => RotateOp::VFlip,
                _ => RotateOp::Cw90,
            };
            Ok(TaskSpec::Rotate {
                input: input.to_path_buf(),
                output,
                op,
                quality: parse_quality(field_str(fields, "quality")),
            })
        }
        ActionKind::Mute => Ok(TaskSpec::Mute {
            input: input.to_path_buf(),
            output,
        }),
        ActionKind::Convert => Ok(TaskSpec::Convert {
            input: input.to_path_buf(),
            output,
            to: Some(field_str(fields, "to").to_string()),
            quality: parse_quality(field_str(fields, "quality")),
            no_audio: field_bool(fields, "no_audio"),
        }),
    }
}

fn is_media_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp4"
            | "mov"
            | "mkv"
            | "avi"
            | "webm"
            | "flv"
            | "wmv"
            | "m4v"
            | "ts"
            | "mp3"
            | "wav"
            | "flac"
            | "ogg"
            | "opus"
            | "m4a"
            | "aac"
            | "gif"
            | "png"
            | "jpg"
            | "jpeg"
            | "webp"
    )
}
