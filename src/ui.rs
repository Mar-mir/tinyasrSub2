//! The Persian right to left interface.
//!
//! iced lays rows out from left to right. Every row in this file is built
//! with `rtl_row`, which reverses its children, so the first item sits on
//! the right edge. Text is aligned to the right and shaped with the
//! advanced shaper (cosmic text), which handles joining and bidi.

use iced::alignment::{Horizontal, Vertical};
use iced::futures::channel::mpsc;
use iced::widget::{
    button, checkbox, column, container, pick_list, progress_bar, scrollable, space, svg, text,
    text_input, Column, Row,
};
use iced::{
    border, event, window, Background, Border, Color, Element, Event, Font, Length, Subscription,
    Task, Theme,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tinyasrsub::engine::{self, Engine, JobError, JobEvent, JobReport, JobRequest};
use tinyasrsub::langpack::{self, DownloadProgress, Language, PackError, PackStore};
use tinyasrsub::output;
use tinyasrsub::settings::{self, Quality, Settings, Tone, DEFAULT_COLOR};
use tinyasrsub::subtitle::{Format, ParseError, ParseWarning};

// ------------------------------------------------------------------ colors

const BG: Color = rgb(0x1E, 0x1F, 0x22);
const PANEL: Color = rgb(0x2A, 0x2C, 0x30);
const PANEL_2: Color = rgb(0x34, 0x37, 0x3C);
const LINE: Color = rgb(0x42, 0x45, 0x4B);
const TEXT: Color = rgb(0xF3, 0xF3, 0xF4);
const MUTED: Color = rgb(0x9C, 0x9F, 0xA6);
const RED: Color = rgb(0xDC, 0x26, 0x26);
const RED_HOVER: Color = rgb(0xEF, 0x44, 0x44);
const ORANGE: Color = rgb(0xFF, 0xA5, 0x00);
const GREEN: Color = rgb(0x4A, 0xDE, 0x80);

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

const FONT: Font = Font::with_name("Vazirmatn");
const FONT_BOLD: Font = Font {
    weight: iced::font::Weight::Bold,
    ..Font::with_name("Vazirmatn")
};

// ------------------------------------------------------------------ icons

#[derive(Clone, Copy)]
enum Icon {
    FileUp,
    FolderOpen,
    Languages,
    Settings,
    Download,
    Trash,
    X,
    Check,
    Alert,
    Info,
    External,
    Search,
    Square,
}

fn icon_bytes(i: Icon) -> &'static [u8] {
    match i {
        Icon::FileUp => include_bytes!("../assets/icons/file-up.svg"),
        Icon::FolderOpen => include_bytes!("../assets/icons/folder-open.svg"),
        Icon::Languages => include_bytes!("../assets/icons/languages.svg"),
        Icon::Settings => include_bytes!("../assets/icons/settings.svg"),
        Icon::Download => include_bytes!("../assets/icons/download.svg"),
        Icon::Trash => include_bytes!("../assets/icons/trash.svg"),
        Icon::X => include_bytes!("../assets/icons/x.svg"),
        Icon::Check => include_bytes!("../assets/icons/check.svg"),
        Icon::Alert => include_bytes!("../assets/icons/triangle-exclamation-point.svg"),
        Icon::Info => include_bytes!("../assets/icons/info.svg"),
        Icon::External => include_bytes!("../assets/icons/external-link.svg"),
        Icon::Search => include_bytes!("../assets/icons/search.svg"),
        Icon::Square => include_bytes!("../assets/icons/square.svg"),
    }
}

fn icon<'a>(i: Icon, size: f32, color: Color) -> Element<'a, Message> {
    svg(svg::Handle::from_memory(icon_bytes(i)))
        .width(size)
        .height(size)
        .style(move |_t, _s| svg::Style { color: Some(color) })
        .into()
}

// ------------------------------------------------------------------ helpers

/// Row whose first child is placed on the right.
fn rtl_row<'a>(mut items: Vec<Element<'a, Message>>) -> Row<'a, Message> {
    items.reverse();
    Row::with_children(items).align_y(Vertical::Center)
}

fn rtl_col<'a>(items: Vec<Element<'a, Message>>) -> Column<'a, Message> {
    Column::with_children(items)
        .align_x(Horizontal::Right)
        .width(Length::Fill)
}

fn t<'a>(s: impl ToString) -> iced::widget::Text<'a> {
    text(s.to_string()).font(FONT).color(TEXT)
}

fn muted<'a>(s: impl ToString) -> iced::widget::Text<'a> {
    text(s.to_string()).font(FONT).size(14).color(MUTED)
}

fn heading<'a>(s: impl ToString) -> iced::widget::Text<'a> {
    text(s.to_string()).font(FONT_BOLD).size(18).color(TEXT)
}

/// Fixed width box with its content on the right.
///
/// Text widgets are never given `align_x(Right)` here. cosmic text already
/// places a right to left paragraph at the right edge of its box, and iced
/// would shift it a second time out of view.
fn fixed<'a>(content: impl Into<Element<'a, Message>>, width: f32) -> Element<'a, Message> {
    container(content)
        .width(width)
        .align_x(Horizontal::Right)
        .into()
}

fn hex_color(s: &str) -> Option<Color> {
    let v = u32::from_str_radix(s.trim_start_matches('#'), 16).ok()?;
    Some(Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Western digits to Persian digits for numbers shown in the interface.
fn fa_num(s: impl ToString) -> String {
    s.to_string()
        .chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32(0x06F0 + (c as u32 - '0' as u32)).unwrap(),
            '.' => '٫',
            _ => c,
        })
        .collect()
}

/// Wrap a left to right string such as a path in an isolate so it keeps its order.
fn ltr(s: &str) -> String {
    format!("\u{2066}{s}\u{2069}")
}

/// Shorten long paths in the middle.
fn middle_ellipsis(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        return s.to_string();
    }
    let keep = (max.saturating_sub(1)) / 2;
    let head: String = chars[..keep].iter().collect();
    let tail: String = chars[chars.len() - keep..].iter().collect();
    format!("{head}…{tail}")
}

fn panel_style(_t: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(PANEL)),
        border: Border {
            color: LINE,
            width: 1.0,
            radius: 10.0.into(),
        },
        text_color: Some(TEXT),
        ..Default::default()
    }
}

fn drop_style(hover: bool) -> impl Fn(&Theme) -> container::Style {
    move |_t| container::Style {
        background: Some(Background::Color(if hover { PANEL_2 } else { PANEL })),
        border: Border {
            color: if hover { RED } else { LINE },
            width: if hover { 2.0 } else { 1.5 },
            radius: 12.0.into(),
        },
        text_color: Some(TEXT),
        ..Default::default()
    }
}

fn panel<'a>(content: impl Into<Element<'a, Message>>) -> container::Container<'a, Message> {
    container(content)
        .padding(16)
        .width(Length::Fill)
        .style(panel_style)
}

fn primary_style(_t: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered | button::Status::Pressed => RED_HOVER,
        button::Status::Disabled => Color { a: 0.4, ..RED },
        _ => RED,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if matches!(status, button::Status::Disabled) {
            Color { a: 0.6, ..TEXT }
        } else {
            Color::WHITE
        },
        border: border::rounded(8),
        ..Default::default()
    }
}

fn secondary_style(_t: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered | button::Status::Pressed => LINE,
        _ => PANEL_2,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if matches!(status, button::Status::Disabled) {
            MUTED
        } else {
            TEXT
        },
        border: Border {
            color: LINE,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

fn link_style(_t: &Theme, status: button::Status) -> button::Style {
    button::Style {
        background: None,
        text_color: if matches!(status, button::Status::Hovered) {
            RED_HOVER
        } else {
            ORANGE
        },
        ..Default::default()
    }
}

fn btn<'a>(
    label: &str,
    ic: Option<Icon>,
    primary: bool,
    msg: Option<Message>,
) -> Element<'a, Message> {
    let color = if primary { Color::WHITE } else { TEXT };
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    if let Some(i) = ic {
        items.push(icon(i, 18.0, color));
    }
    items.push(
        text(label.to_string())
            .font(if primary { FONT_BOLD } else { FONT })
            .color(color)
            .into(),
    );
    let content = rtl_row(items).spacing(8);
    button(content)
        .padding([8, 16])
        .style(if primary {
            primary_style
        } else {
            secondary_style
        })
        .on_press_maybe(msg)
        .into()
}

fn link<'a>(label: &str, url: &'static str) -> Element<'a, Message> {
    button(
        rtl_row(vec![
            icon(Icon::External, 14.0, ORANGE),
            text(label.to_string()).font(FONT).size(14).into(),
        ])
        .spacing(6),
    )
    .padding(0)
    .style(link_style)
    .on_press(Message::OpenUrl(url.to_string()))
    .into()
}

fn input_style(_t: &Theme, _s: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(PANEL_2),
        border: Border {
            color: LINE,
            width: 1.0,
            radius: 8.0.into(),
        },
        icon: MUTED,
        placeholder: MUTED,
        value: TEXT,
        selection: Color { a: 0.5, ..RED },
    }
}

fn pick_style(_t: &Theme, _s: pick_list::Status) -> pick_list::Style {
    pick_list::Style {
        text_color: TEXT,
        placeholder_color: MUTED,
        handle_color: MUTED,
        background: Background::Color(PANEL_2),
        border: Border {
            color: LINE,
            width: 1.0,
            radius: 8.0.into(),
        },
    }
}

fn bar_style(_t: &Theme) -> progress_bar::Style {
    progress_bar::Style {
        background: Background::Color(PANEL_2),
        bar: Background::Color(RED),
        border: border::rounded(6),
    }
}

fn theme() -> Theme {
    Theme::custom(
        "tinyasrSub",
        iced::theme::Palette {
            background: BG,
            text: TEXT,
            primary: RED,
            success: GREEN,
            warning: ORANGE,
            danger: RED,
        },
    )
}

// ------------------------------------------------------------------ model

#[derive(Debug, Clone, PartialEq)]
struct LangChoice {
    code: String,
    label: String,
}

impl std::fmt::Display for LangChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[derive(Debug, Clone, PartialEq)]
struct ColorChoice {
    value: Option<&'static str>,
    label: &'static str,
}

impl std::fmt::Display for ColorChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label)
    }
}

const COLORS: &[ColorChoice] = &[
    ColorChoice {
        value: Some(DEFAULT_COLOR),
        label: "نارنجی",
    },
    ColorChoice {
        value: Some("#FFFFFF"),
        label: "سفید",
    },
    ColorChoice {
        value: Some("#FFFF00"),
        label: "زرد",
    },
    ColorChoice {
        value: Some("#00FFFF"),
        label: "فیروزه‌ای",
    },
    ColorChoice {
        value: None,
        label: "بدون رنگ",
    },
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum QualityChoice {
    Quality,
    Fast,
}

impl std::fmt::Display for QualityChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            QualityChoice::Quality => "کیفیت بالا",
            QualityChoice::Fast => "سریع",
        })
    }
}

#[derive(Debug, Clone)]
enum FileState {
    Ready,
    Waiting,
    Working,
    Done(PathBuf),
    Skipped,
    Failed(String),
}

#[derive(Debug, Clone)]
struct FileItem {
    path: PathBuf,
    info: Result<(Format, usize), String>,
    state: FileState,
}

struct JobState {
    file: usize,
    done: usize,
    total: usize,
    loading: bool,
    started: Instant,
    cancel: Arc<AtomicBool>,
}

struct DownloadState {
    code: String,
    progress: Option<DownloadProgress>,
    cancel: Arc<AtomicBool>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Main,
    Settings,
}

struct Overwrite {
    file: usize,
    output: PathBuf,
}

struct App {
    screen: Screen,
    settings: Settings,
    data_dir: PathBuf,
    store: PackStore,
    engine: Arc<Mutex<Engine>>,
    files: Vec<FileItem>,
    hover: bool,
    job: Option<JobState>,
    queue: Vec<usize>,
    overwrite: Option<Overwrite>,
    status: Option<(bool, String)>,
    last_output: Option<PathBuf>,
    log: Vec<String>,
    search: String,
    download: Option<DownloadState>,
    lang_message: Option<(bool, String)>,
    show_license: bool,
    now: Instant,
}

#[derive(Debug, Clone)]
enum Message {
    PickFiles,
    FilesPicked(Vec<PathBuf>),
    FileDropped(PathBuf),
    Hover(bool),
    RemoveFile(usize),
    ClearFiles,
    SourceChanged(LangChoice),
    ToneChanged(Tone),
    Translate,
    Cancel,
    Worker(WorkerEvent),
    Tick,
    OverwriteYes,
    OverwriteSkip,
    OpenOutputFolder,
    TranslateAnother,
    OpenSettings,
    CloseSettings,
    ColorChanged(ColorChoice),
    QualityChanged(QualityChoice),
    OutputBeside(bool),
    PickOutputDir,
    OutputDirPicked(Option<PathBuf>),
    AskOverwrite(bool),
    Search(String),
    DownloadLang(String),
    CancelDownload,
    DownloadEvent(DownloadEvent),
    DeleteLang(String),
    OpenUrl(String),
    ToggleLicense,
    CopyLog,
}

#[derive(Debug, Clone)]
enum WorkerEvent {
    Job(JobEvent),
    Finished(Result<JobReport, JobError>),
}

#[derive(Debug, Clone)]
enum DownloadEvent {
    Progress(DownloadProgress),
    Finished(String, Result<(), String>, bool),
}

// ------------------------------------------------------------------ messages in Persian

fn parse_error_fa(e: &ParseError) -> String {
    match e {
        ParseError::Empty => "فایل زیرنویس خالی است.".into(),
        ParseError::UnsupportedFormat => "قالب این فایل پشتیبانی نمی‌شود.".into(),
        ParseError::NoCues => "هیچ زیرنویسی در این فایل پیدا نشد.".into(),
        ParseError::Corrupt(_) => "فایل زیرنویس خراب است.".into(),
        ParseError::Io(_) => "فایل خوانده نشد.".into(),
    }
}

fn job_error_fa(e: &JobError) -> String {
    match e {
        JobError::Parse(p) => parse_error_fa(p),
        JobError::Engine(engine::EngineError::SourceMissing(_)) => {
            "بسته زبان مبدأ نصب نیست. آن را از تنظیمات دانلود کنید.".into()
        }
        JobError::Engine(engine::EngineError::ModelCorrupt(_)) => {
            "بسته مدل خراب است. برنامه را دوباره نصب کنید.".into()
        }
        JobError::Cancelled => "ترجمه لغو شد.".into(),
        JobError::OutputNotWritable(_) => "در پوشه خروجی نمی‌شود نوشت.".into(),
        JobError::DiskFull => "فضای کافی روی دیسک نیست.".into(),
    }
}

fn pack_error_fa(e: &str) -> String {
    if e.contains("cancelled") {
        "دانلود لغو شد.".into()
    } else if e.contains("disk space") {
        "فضای کافی روی دیسک نیست.".into()
    } else if e.contains("corrupt") || e.contains("mismatch") {
        "فایل دانلودشده سالم نبود. دوباره امتحان کنید.".into()
    } else {
        "دانلود انجام نشد. اتصال اینترنت را بررسی کنید.".into()
    }
}

fn warning_fa(w: &ParseWarning) -> String {
    match w {
        ParseWarning::AssumedFrameRate(f) => {
            format!(
                "نرخ فریم در فایل MicroDVD نبود. {} فریم بر ثانیه فرض شد.",
                fa_num(format!("{f}"))
            )
        }
        ParseWarning::LegacyEncoding(e) => format!("کدگذاری فایل حدس زده شد: {}", ltr(e)),
    }
}

// ------------------------------------------------------------------ app

pub fn run() -> iced::Result {
    install_panic_logger();
    let icon =
        window::icon::from_rgba(include_bytes!("../assets/app-64.rgba").to_vec(), 64, 64).ok();
    iced::application(App::new, App::update, App::view)
        .title("tinyasrSub")
        .theme(|_: &App| theme())
        .subscription(App::subscription)
        .font(include_bytes!("../assets/fonts/Vazirmatn-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Vazirmatn-Bold.ttf").as_slice())
        .default_font(FONT)
        .window(window::Settings {
            size: iced::Size::new(860.0, 640.0),
            min_size: Some(iced::Size::new(640.0, 460.0)),
            icon,
            ..Default::default()
        })
        .run()
}

fn install_panic_logger() {
    let dir = settings::data_dir();
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::create_dir_all(&dir);
        let line = format!("panic: {info}\n");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("tinyasrSub.log"))
            .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
    }));
}

impl App {
    fn new() -> (App, Task<Message>) {
        let data_dir = settings::data_dir();
        let mut settings = Settings::load_from(&data_dir);
        let store = PackStore::default_locations();
        if !store.is_installed(&settings.source_lang)
            && settings.source_lang != langpack::SOURCE_DEFAULT
        {
            settings.source_lang = langpack::SOURCE_DEFAULT.into();
        }
        let engine = Arc::new(Mutex::new(Engine::new(store.clone())));
        let mut app = App {
            screen: Screen::Main,
            settings,
            data_dir,
            store,
            engine: engine.clone(),
            files: Vec::new(),
            hover: false,
            job: None,
            queue: Vec::new(),
            overwrite: None,
            status: None,
            last_output: None,
            log: Vec::new(),
            search: String::new(),
            download: None,
            lang_message: None,
            show_license: false,
            now: Instant::now(),
        };
        // Used by CI to take screenshots of a given screen with a file loaded.
        if std::env::var("TINYASRSUB_START_SCREEN").as_deref() == Ok("settings") {
            app.screen = Screen::Settings;
        }
        if let Ok(p) = std::env::var("TINYASRSUB_OPEN_FILE") {
            app.add_file(PathBuf::from(p));
        }
        // Extract the bundled packs and warm up the default model in the background.
        let src = app.settings.source_lang.clone();
        let warm = Task::perform(
            async move {
                let _ = std::thread::spawn(move || {
                    if let Ok(mut e) = engine.lock() {
                        let _ = e.translator(&src);
                    }
                })
                .join();
            },
            |_| Message::Tick,
        );
        if std::env::var("TINYASRSUB_AUTOSTART").is_ok() {
            return (app, warm.chain(Task::done(Message::Translate)));
        }
        (app, warm)
    }

    fn save(&mut self) {
        if let Err(e) = self.settings.save_to(&self.data_dir) {
            self.log(format!("settings save failed: {e}"));
        }
    }

    fn log(&mut self, line: String) {
        let _ = std::fs::create_dir_all(&self.data_dir);
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.data_dir.join("tinyasrSub.log"))
            .and_then(|mut f| std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()));
        self.log.push(line);
        if self.log.len() > 200 {
            self.log.remove(0);
        }
    }

    fn add_file(&mut self, path: PathBuf) {
        if self.files.iter().any(|f| f.path == path) {
            return;
        }
        let info = engine::inspect(&path, self.settings.microdvd_fps)
            .map(|p| (p.format, p.cues.len()))
            .map_err(|e| {
                self.log.push(format!("{}: {e}", path.display()));
                parse_error_fa(&e)
            });
        self.files.push(FileItem {
            path,
            info,
            state: FileState::Ready,
        });
        self.status = None;
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = event::listen_with(|e, _status, _id| match e {
            Event::Window(window::Event::FileDropped(p)) => Some(Message::FileDropped(p)),
            Event::Window(window::Event::FileHovered(_)) => Some(Message::Hover(true)),
            Event::Window(window::Event::FilesHoveredLeft) => Some(Message::Hover(false)),
            _ => None,
        });
        if self.job.is_some() {
            Subscription::batch([
                events,
                iced::time::every(Duration::from_millis(500)).map(|_| Message::Tick),
            ])
        } else {
            events
        }
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::PickFiles => return pick_files(),
            Message::FilesPicked(paths) => {
                for p in paths {
                    self.add_file(p);
                }
            }
            Message::FileDropped(p) => {
                self.hover = false;
                if self.job.is_none() {
                    self.add_file(p);
                }
            }
            Message::Hover(h) => self.hover = h,
            Message::RemoveFile(i) => {
                if self.job.is_none() && i < self.files.len() {
                    self.files.remove(i);
                }
            }
            Message::ClearFiles => {
                if self.job.is_none() {
                    self.files.clear();
                    self.status = None;
                }
            }
            Message::SourceChanged(c) => {
                self.settings.source_lang = c.code;
                self.save();
            }
            Message::ToneChanged(tone) => {
                self.settings.tone = tone;
                self.save();
            }
            Message::Translate => {
                self.queue = self
                    .files
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.info.is_ok() && !matches!(f.state, FileState::Done(_)))
                    .map(|(i, _)| i)
                    .collect();
                for &i in &self.queue {
                    self.files[i].state = FileState::Waiting;
                }
                self.status = None;
                return self.start_next();
            }
            Message::Cancel => {
                if let Some(j) = &self.job {
                    j.cancel.store(true, Ordering::Relaxed);
                }
                self.queue.clear();
                self.overwrite = None;
            }
            Message::OverwriteYes => {
                if let Some(o) = self.overwrite.take() {
                    return self.start_job(o.file, o.output);
                }
            }
            Message::OverwriteSkip => {
                if let Some(o) = self.overwrite.take() {
                    self.files[o.file].state = FileState::Skipped;
                    return self.start_next();
                }
            }
            Message::Worker(ev) => return self.on_worker(ev),
            Message::Tick => self.now = Instant::now(),
            Message::OpenOutputFolder => {
                if let Some(dir) = self.last_output.as_ref().and_then(|p| p.parent()) {
                    if let Err(e) = open::that_detached(dir) {
                        self.log(format!("open folder failed: {e}"));
                    }
                }
            }
            Message::TranslateAnother => {
                self.files.clear();
                self.status = None;
                return pick_files();
            }
            Message::OpenSettings => self.screen = Screen::Settings,
            Message::CloseSettings => self.screen = Screen::Main,
            Message::ColorChanged(c) => {
                self.settings.color = c.value.map(str::to_string);
                self.save();
            }
            Message::QualityChanged(q) => {
                self.settings.quality = match q {
                    QualityChoice::Quality => Quality::Quality,
                    QualityChoice::Fast => Quality::Fast,
                };
                self.save();
            }
            Message::OutputBeside(b) => {
                if b {
                    self.settings.output_dir = None;
                    self.save();
                } else {
                    return pick_folder();
                }
            }
            Message::PickOutputDir => return pick_folder(),
            Message::OutputDirPicked(p) => {
                if let Some(p) = p {
                    self.settings.output_dir = Some(p);
                    self.save();
                }
            }
            Message::AskOverwrite(b) => {
                self.settings.ask_before_overwrite = b;
                self.save();
            }
            Message::Search(s) => self.search = s,
            Message::DownloadLang(code) => return self.start_download(code),
            Message::CancelDownload => {
                if let Some(d) = &self.download {
                    d.cancel.store(true, Ordering::Relaxed);
                }
            }
            Message::DownloadEvent(DownloadEvent::Progress(p)) => {
                if let Some(d) = &mut self.download {
                    d.progress = Some(p);
                }
            }
            Message::DownloadEvent(DownloadEvent::Finished(code, r, cancelled)) => {
                self.download = None;
                match r {
                    Ok(()) => {
                        let name = langpack::manifest()
                            .language(&code)
                            .map(|l| l.name_fa.clone())
                            .unwrap_or_default();
                        self.lang_message = Some((true, format!("زبان {name} نصب شد.")));
                        self.log(format!("installed {code}"));
                    }
                    Err(e) => {
                        self.lang_message = Some((
                            false,
                            if cancelled {
                                "دانلود لغو شد.".into()
                            } else {
                                pack_error_fa(&e)
                            },
                        ));
                        self.log(format!("download {code} failed: {e}"));
                    }
                }
            }
            Message::DeleteLang(code) => {
                if self.job.is_some() {
                    return Task::none();
                }
                if let Ok(mut e) = self.engine.lock() {
                    e.invalidate(Some(&code));
                }
                match self.store.delete(&code) {
                    Ok(()) => {
                        let name = langpack::manifest()
                            .language(&code)
                            .map(|l| l.name_fa.clone())
                            .unwrap_or_default();
                        self.lang_message = Some((true, format!("زبان {name} حذف شد.")));
                        if self.settings.source_lang == code {
                            self.settings.source_lang = langpack::SOURCE_DEFAULT.into();
                            self.save();
                        }
                    }
                    Err(e) => {
                        self.lang_message = Some((false, "حذف انجام نشد.".into()));
                        self.log(format!("delete {code} failed: {e}"));
                    }
                }
            }
            Message::OpenUrl(u) => {
                if let Err(e) = open::that_detached(&u) {
                    self.log(format!("open url failed: {e}"));
                }
            }
            Message::ToggleLicense => self.show_license = !self.show_license,
            Message::CopyLog => return iced::clipboard::write(self.log.join("\n")),
        }
        Task::none()
    }

    fn output_for(&self, input: &Path) -> PathBuf {
        output::output_path(input, self.settings.output_dir.as_deref())
    }

    fn start_next(&mut self) -> Task<Message> {
        if self.job.is_some() || self.overwrite.is_some() {
            return Task::none();
        }
        let Some(i) = (if self.queue.is_empty() {
            None
        } else {
            Some(self.queue.remove(0))
        }) else {
            return Task::none();
        };
        let out = self.output_for(&self.files[i].path);
        if out.exists() && self.settings.ask_before_overwrite {
            self.overwrite = Some(Overwrite {
                file: i,
                output: out,
            });
            return Task::none();
        }
        self.start_job(i, out)
    }

    fn start_job(&mut self, i: usize, output: PathBuf) -> Task<Message> {
        let req = JobRequest {
            input: self.files[i].path.clone(),
            output,
            source_lang: self.settings.source_lang.clone(),
            ctrl_mask: self.settings.ctrl_mask(),
            beam: self.settings.quality.beam(),
            color: self.settings.color.clone(),
            fallback_fps: self.settings.microdvd_fps,
        };
        let total = self.files[i].info.as_ref().map(|x| x.1).unwrap_or(0);
        let cancel = Arc::new(AtomicBool::new(false));
        self.files[i].state = FileState::Working;
        self.job = Some(JobState {
            file: i,
            done: 0,
            total,
            loading: false,
            started: Instant::now(),
            cancel: cancel.clone(),
        });
        let (tx, rx) = mpsc::unbounded::<WorkerEvent>();
        let engine = self.engine.clone();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut eng = match engine.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                let tx2 = tx.clone();
                engine::run_job(&mut eng, &req, &cancel, move |e| {
                    let _ = tx2.unbounded_send(WorkerEvent::Job(e));
                })
            }));
            let r = r.unwrap_or_else(|_| {
                Err(JobError::Engine(engine::EngineError::ModelCorrupt(
                    "worker panicked".into(),
                )))
            });
            let _ = tx.unbounded_send(WorkerEvent::Finished(r));
        });
        Task::run(rx, Message::Worker)
    }

    fn on_worker(&mut self, ev: WorkerEvent) -> Task<Message> {
        let Some(job) = self.job.as_mut() else {
            return Task::none();
        };
        match ev {
            WorkerEvent::Job(JobEvent::Parsed { cues, .. }) => job.total = cues,
            WorkerEvent::Job(JobEvent::LoadingModel) => job.loading = true,
            WorkerEvent::Job(JobEvent::Progress { done, total }) => {
                job.loading = false;
                job.done = done;
                job.total = total;
            }
            WorkerEvent::Finished(r) => {
                let i = job.file;
                let job = self.job.take().unwrap();
                match r {
                    Ok(rep) => {
                        let secs = rep.elapsed.as_secs_f32();
                        self.log(format!(
                            "{} -> {} ({} cues, {:.1}s)",
                            self.files[i].path.display(),
                            rep.output.display(),
                            rep.cues,
                            secs
                        ));
                        let mut notes = Vec::new();
                        for w in &rep.warnings {
                            notes.push(warning_fa(w));
                            self.log(format!("warning: {w:?}"));
                        }
                        if !rep.failed_cues.is_empty() {
                            let list = rep
                                .failed_cues
                                .iter()
                                .map(|n| fa_num(n))
                                .collect::<Vec<_>>()
                                .join("، ");
                            notes.push(format!(
                                "ترجمه این زیرنویس‌ها انجام نشد و متن اصلی ماند: {list}"
                            ));
                            self.log(format!("failed cues: {:?}", rep.failed_cues));
                        }
                        self.last_output = Some(rep.output.clone());
                        self.files[i].state = FileState::Done(rep.output);
                        let mut msg = String::from("تمام شد.");
                        for n in notes {
                            msg.push('\n');
                            msg.push_str(&n);
                        }
                        self.status = Some((true, msg));
                    }
                    Err(e) => {
                        let fa = job_error_fa(&e);
                        self.log(format!("{}: {e}", self.files[i].path.display()));
                        let cancelled =
                            matches!(e, JobError::Cancelled) || job.cancel.load(Ordering::Relaxed);
                        self.files[i].state = FileState::Failed(fa.clone());
                        self.status = Some((false, fa));
                        if cancelled {
                            for f in &mut self.files {
                                if matches!(f.state, FileState::Waiting) {
                                    f.state = FileState::Ready;
                                }
                            }
                            self.queue.clear();
                        }
                    }
                }
                return self.start_next();
            }
        }
        Task::none()
    }

    fn start_download(&mut self, code: String) -> Task<Message> {
        if self.download.is_some() {
            return Task::none();
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.download = Some(DownloadState {
            code: code.clone(),
            progress: None,
            cancel: cancel.clone(),
        });
        self.lang_message = None;
        let (tx, rx) = mpsc::unbounded::<DownloadEvent>();
        let store = self.store.clone();
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let s2 = store.clone();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                store.install(
                    &code,
                    &cancel,
                    |p| {
                        let _ = tx2.unbounded_send(DownloadEvent::Progress(p));
                    },
                    |a, b| engine::validate_source_packs(&s2, a, b),
                    &langpack::http_fetch,
                )
            }));
            let r: Result<(), String> = match r {
                Ok(Ok(())) => Ok(()),
                Ok(Err(e)) => Err(e.to_string()),
                Err(_) => Err(PackError::Corrupt("installer panicked".into()).to_string()),
            };
            let cancelled = cancel.load(Ordering::Relaxed);
            let _ = tx.unbounded_send(DownloadEvent::Finished(code, r, cancelled));
        });
        Task::run(rx, Message::DownloadEvent)
    }

    // -------------------------------------------------------------- views

    fn view(&self) -> Element<'_, Message> {
        let body = match self.screen {
            Screen::Main => self.view_main(),
            Screen::Settings => self.view_settings(),
        };
        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(20)
            .style(|_t| container::Style {
                background: Some(Background::Color(BG)),
                ..Default::default()
            })
            .into()
    }

    fn header(&self, subtitle: &str, settings_button: bool) -> Element<'_, Message> {
        let title = rtl_col(vec![
            text("tinyasrSub")
                .font(FONT_BOLD)
                .size(26)
                .color(TEXT)
                .into(),
            muted(subtitle).into(),
        ])
        .spacing(2);
        let action = if settings_button {
            btn(
                "تنظیمات",
                Some(Icon::Settings),
                false,
                Some(Message::OpenSettings),
            )
        } else {
            btn("بازگشت", Some(Icon::X), false, Some(Message::CloseSettings))
        };
        rtl_row(vec![icon(Icon::Languages, 30.0, RED), title.into(), action])
            .spacing(12)
            .into()
    }

    fn view_main(&self) -> Element<'_, Message> {
        let busy = self.job.is_some();
        let mut col: Vec<Element<'_, Message>> =
            vec![self.header("ترجمه آفلاین زیرنویس به فارسی، روی همین رایانه", true)];

        // Drop area.
        let drop = container(
            column![
                icon(Icon::FileUp, 40.0, if self.hover { RED } else { MUTED }),
                text("فایل زیرنویس را اینجا رها کنید")
                    .font(FONT_BOLD)
                    .size(18)
                    .color(TEXT),
                muted("SRT، ASS، SSA، VTT، SBV، TTML، DFXP، SAMI، SUB، MPL2 و LRC"),
                btn(
                    "انتخاب فایل",
                    Some(Icon::FolderOpen),
                    false,
                    (!busy).then_some(Message::PickFiles)
                ),
            ]
            .spacing(10)
            .align_x(Horizontal::Center),
        )
        .width(Length::Fill)
        .padding(24)
        .align_x(Horizontal::Center)
        .style(drop_style(self.hover));
        col.push(drop.into());

        // File list.
        if !self.files.is_empty() {
            let mut list: Vec<Element<'_, Message>> = Vec::new();
            for (i, f) in self.files.iter().enumerate() {
                list.push(self.file_row(i, f, busy));
            }
            let clear = btn(
                "پاک کردن فهرست",
                Some(Icon::Trash),
                false,
                (!busy).then_some(Message::ClearFiles),
            );
            let files = rtl_col(vec![
                rtl_row(vec![
                    heading("فایل‌ها").into(),
                    space::horizontal().into(),
                    clear,
                ])
                .into(),
                scrollable(rtl_col(list).spacing(8))
                    .height(Length::Shrink)
                    .into(),
            ])
            .spacing(10);
            col.push(panel(files).into());
        }

        // Options.
        let installed = self.store.installed();
        let choices: Vec<LangChoice> = installed
            .iter()
            .map(|l| LangChoice {
                code: l.code.clone(),
                label: l.name_fa.clone(),
            })
            .collect();
        let selected = choices
            .iter()
            .find(|c| c.code == self.settings.source_lang)
            .cloned();
        let source = rtl_col(vec![
            muted("زبان مبدأ").into(),
            pick_list(choices, selected, Message::SourceChanged)
                .font(FONT)
                .style(pick_style)
                .width(180)
                .into(),
        ])
        .spacing(4)
        .width(Length::Shrink);
        let target = rtl_col(vec![
            muted("زبان مقصد").into(),
            container(t("فارسی"))
                .padding([6, 12])
                .width(140)
                .align_x(Horizontal::Right)
                .style(|_t| container::Style {
                    background: Some(Background::Color(PANEL_2)),
                    border: Border {
                        color: LINE,
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                })
                .into(),
        ])
        .spacing(4)
        .width(Length::Shrink);
        let tone = rtl_col(vec![
            muted("لحن ترجمه").into(),
            pick_list(
                Tone::ALL.to_vec(),
                Some(self.settings.tone),
                Message::ToneChanged,
            )
            .font(FONT)
            .style(pick_style)
            .width(160)
            .into(),
        ])
        .spacing(4)
        .width(Length::Shrink);
        let can_translate = !busy
            && self
                .files
                .iter()
                .any(|f| f.info.is_ok() && !matches!(f.state, FileState::Done(_)));
        let go = btn(
            "شروع ترجمه",
            Some(Icon::Languages),
            true,
            can_translate.then_some(Message::Translate),
        );
        let options = rtl_row(vec![
            source.into(),
            target.into(),
            tone.into(),
            space::horizontal().into(),
            go,
        ])
        .spacing(16)
        .align_y(Vertical::Bottom);
        col.push(panel(options).into());

        // Progress.
        if let Some(job) = &self.job {
            col.push(self.progress_view(job));
        }
        if let Some(o) = &self.overwrite {
            let name = o
                .output
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            col.push(
                panel(
                    rtl_col(vec![
                        rtl_row(vec![
                            icon(Icon::Alert, 20.0, ORANGE),
                            t("فایل خروجی از قبل وجود دارد").into(),
                        ])
                        .spacing(8)
                        .into(),
                        muted(ltr(&name)).into(),
                        rtl_row(vec![
                            btn("جایگزین شود", None, true, Some(Message::OverwriteYes)),
                            btn("رد شدن", None, false, Some(Message::OverwriteSkip)),
                            btn("لغو", Some(Icon::X), false, Some(Message::Cancel)),
                        ])
                        .spacing(8)
                        .into(),
                    ])
                    .spacing(10),
                )
                .into(),
            );
        }

        // Result.
        if let Some((ok, msg)) = &self.status {
            if !busy {
                let mut items: Vec<Element<'_, Message>> = vec![rtl_row(vec![
                    icon(
                        if *ok { Icon::Check } else { Icon::Alert },
                        20.0,
                        if *ok { GREEN } else { ORANGE },
                    ),
                    t(msg.lines().next().unwrap_or_default())
                        .font(FONT_BOLD)
                        .into(),
                ])
                .spacing(8)
                .into()];
                for l in msg.lines().skip(1) {
                    items.push(muted(l).into());
                }
                if *ok {
                    if let Some(p) = &self.last_output {
                        items.push(
                            muted(ltr(&middle_ellipsis(&p.display().to_string(), 90))).into(),
                        );
                    }
                    items.push(
                        rtl_row(vec![
                            btn(
                                "باز کردن پوشه خروجی",
                                Some(Icon::FolderOpen),
                                true,
                                Some(Message::OpenOutputFolder),
                            ),
                            btn(
                                "ترجمه فایل دیگر",
                                Some(Icon::FileUp),
                                false,
                                Some(Message::TranslateAnother),
                            ),
                        ])
                        .spacing(8)
                        .into(),
                    );
                }
                col.push(panel(rtl_col(items).spacing(8)).into());
            }
        }

        scrollable(rtl_col(col).spacing(16).padding(iced::Padding {
            right: 16.0,
            left: 10.0,
            top: 0.0,
            bottom: 0.0,
        }))
        .height(Length::Fill)
        .into()
    }

    fn file_row<'a>(&'a self, i: usize, f: &'a FileItem, busy: bool) -> Element<'a, Message> {
        let name = f
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let detail = match &f.info {
            Ok((fmt, n)) => format!("{} · {} زیرنویس", ltr(fmt.name()), fa_num(n)),
            Err(e) => e.clone(),
        };
        let (state_text, state_color) = match &f.state {
            FileState::Ready => ("", MUTED),
            FileState::Waiting => ("در صف", MUTED),
            FileState::Working => ("در حال ترجمه", ORANGE),
            FileState::Done(_) => ("تمام شد", GREEN),
            FileState::Skipped => ("رد شد", MUTED),
            FileState::Failed(_) => ("ناموفق", ORANGE),
        };
        let info = rtl_col(vec![
            t(ltr(&middle_ellipsis(&name, 70))).into(),
            muted(detail)
                .color(if f.info.is_err() { ORANGE } else { MUTED })
                .into(),
        ])
        .spacing(2);
        let remove = button(icon(Icon::X, 16.0, MUTED))
            .padding(6)
            .style(secondary_style)
            .on_press_maybe((!busy).then_some(Message::RemoveFile(i)));
        container(
            rtl_row(vec![
                icon(
                    Icon::FileUp,
                    20.0,
                    if f.info.is_ok() { TEXT } else { ORANGE },
                ),
                info.into(),
                text(state_text)
                    .font(FONT)
                    .size(14)
                    .color(state_color)
                    .into(),
                remove.into(),
            ])
            .spacing(10),
        )
        .padding([8, 10])
        .width(Length::Fill)
        .style(|_t| container::Style {
            background: Some(Background::Color(PANEL_2)),
            border: border::rounded(8),
            ..Default::default()
        })
        .into()
    }

    fn progress_view<'a>(&'a self, job: &'a JobState) -> Element<'a, Message> {
        let pct = if job.total > 0 {
            job.done as f32 * 100.0 / job.total as f32
        } else {
            0.0
        };
        let elapsed = self.now.saturating_duration_since(job.started).as_secs();
        let elapsed = format!("{}:{:02}", elapsed / 60, elapsed % 60);
        let name = self.files[job.file]
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let label = if job.loading {
            "در حال بارگذاری مدل"
        } else {
            "در حال ترجمه"
        };
        panel(
            rtl_col(vec![
                rtl_row(vec![
                    heading(label).into(),
                    space::horizontal().into(),
                    t(format!("{}٪", fa_num(format!("{pct:.0}"))))
                        .font(FONT_BOLD)
                        .into(),
                ])
                .into(),
                container(progress_bar(0.0..=100.0, pct).style(bar_style).girth(12)).into(),
                rtl_row(vec![
                    muted(format!(
                        "زیرنویس {} از {}",
                        fa_num(job.done),
                        fa_num(job.total)
                    ))
                    .into(),
                    muted("·").into(),
                    muted(ltr(&middle_ellipsis(&name, 50))).into(),
                    muted("·").into(),
                    muted(format!("زمان سپری‌شده {}", fa_num(elapsed))).into(),
                    space::horizontal().into(),
                    btn("لغو", Some(Icon::Square), false, Some(Message::Cancel)),
                ])
                .spacing(8)
                .into(),
            ])
            .spacing(10),
        )
        .into()
    }

    fn view_settings(&self) -> Element<'_, Message> {
        let s = &self.settings;
        let mut col: Vec<Element<'_, Message>> = vec![self.header("تنظیمات", false)];

        // Translation settings.
        let tone = pick_list(Tone::ALL.to_vec(), Some(s.tone), Message::ToneChanged)
            .font(FONT)
            .style(pick_style)
            .width(180);
        let color_sel = COLORS
            .iter()
            .find(|c| c.value.map(str::to_string) == s.color)
            .cloned()
            .or_else(|| {
                s.color.as_ref().map(|_| ColorChoice {
                    value: None,
                    label: "سفارشی",
                })
            });
        let color = pick_list(COLORS.to_vec(), color_sel, Message::ColorChanged)
            .font(FONT)
            .style(pick_style)
            .width(180);
        let swatch_color = s
            .color
            .as_deref()
            .filter(|c| settings::valid_color(c))
            .and_then(hex_color)
            .unwrap_or(MUTED);
        let preview = container(
            text(if s.color.is_some() {
                "نمونه زیرنویس فارسی"
            } else {
                "نمونه زیرنویس بدون رنگ"
            })
            .font(FONT_BOLD)
            .color(if s.color.is_some() {
                swatch_color
            } else {
                TEXT
            }),
        )
        .padding([6, 14])
        .style(|_t| container::Style {
            background: Some(Background::Color(Color::BLACK)),
            border: border::rounded(6),
            ..Default::default()
        });
        let quality_sel = match s.quality {
            Quality::Quality => QualityChoice::Quality,
            Quality::Fast => QualityChoice::Fast,
        };
        let quality = pick_list(
            vec![QualityChoice::Quality, QualityChoice::Fast],
            Some(quality_sel),
            Message::QualityChanged,
        )
        .font(FONT)
        .style(pick_style)
        .width(180);
        let out_text = match &s.output_dir {
            None => "کنار فایل ورودی".to_string(),
            Some(p) => ltr(&middle_ellipsis(&p.display().to_string(), 60)),
        };
        let setting_row =
            |label: &str, w: Element<'static, Message>| -> Element<'static, Message> {
                rtl_row(vec![fixed(t(label.to_string()), 180.0), w])
                    .spacing(12)
                    .into()
            };
        let translation = rtl_col(vec![
            heading("ترجمه").into(),
            setting_row("لحن پیش‌فرض", tone.into()),
            setting_row(
                "رنگ زیرنویس",
                rtl_row(vec![color.into(), preview.into()])
                    .spacing(12)
                    .into(),
            ),
            setting_row("کیفیت ترجمه", quality.into()),
            setting_row(
                "پوشه خروجی",
                rtl_row(vec![
                    muted(out_text).into(),
                    btn(
                        "انتخاب پوشه",
                        Some(Icon::FolderOpen),
                        false,
                        Some(Message::PickOutputDir),
                    ),
                    btn(
                        "کنار فایل ورودی",
                        None,
                        false,
                        s.output_dir
                            .is_some()
                            .then_some(Message::OutputBeside(true)),
                    ),
                ])
                .spacing(8)
                .into(),
            ),
            rtl_row(vec![
                t("پیش از جایگزین کردن فایل موجود بپرس").into(),
                checkbox(s.ask_before_overwrite)
                    .on_toggle(Message::AskOverwrite)
                    .into(),
            ])
            .spacing(12)
            .into(),
            muted("تغییر لحن چیزی دانلود نمی‌کند و از ترجمه بعدی اعمال می‌شود.").into(),
        ])
        .spacing(12);
        col.push(panel(translation).into());

        // Languages.
        col.push(self.view_languages());

        // About.
        let mut about: Vec<Element<'_, Message>> = vec![
            rtl_row(vec![
                icon(Icon::Info, 20.0, TEXT),
                heading("درباره برنامه").into(),
            ])
            .spacing(8)
            .into(),
            t(format!(
                "tinyasrSub نسخه {}",
                fa_num(tinyasrsub::APP_VERSION)
            ))
            .into(),
            rtl_row(vec![
                fixed(muted("مدل ترجمه"), 120.0),
                t("tinytranslate ساخته dkaraush").into(),
            ])
            .spacing(8)
            .into(),
            rtl_row(vec![
                fixed(muted("مجوز"), 120.0),
                t(ltr("Apache License 2.0")).into(),
            ])
            .spacing(8)
            .into(),
            rtl_row(vec![
                fixed(muted("نسخه مدل"), 120.0),
                t(ltr(&tinyasrsub::TINYTRANSLATE_COMMIT[..12])).into(),
            ])
            .spacing(8)
            .into(),
            muted(
                "ترجمه کاملا روی همین رایانه انجام می‌شود و متن زیرنویس به هیچ سروری فرستاده نمی‌شود.",
            )
            .into(),
            rtl_row(vec![
                link("مخزن tinytranslate", tinyasrsub::TINYTRANSLATE_URL),
                link("گیت‌هاب سازنده", tinyasrsub::OWNER_URL),
            ])
            .spacing(20)
            .into(),
            muted(ltr(tinyasrsub::OWNER_URL)).into(),
            heading("منابع مدل").size(15).into(),
            muted("مدل‌ها و داده‌هایی که در آموزش tinytranslate به کار رفته‌اند:").into(),
            t(ltr("Tencent Hy-MT3, Qwen3.8")).size(14).into(),
            t(ltr("FineWeb, FineWeb2, HPLT, Wikipedia")).size(14).into(),
            t(ltr("Aya, OpenAssistant")).size(14).into(),
            btn(
                if self.show_license {
                    "بستن متن مجوز"
                } else {
                    "نمایش متن کامل مجوز"
                },
                None,
                false,
                Some(Message::ToggleLicense),
            ),
        ];
        if self.show_license {
            about.push(
                container(
                    scrollable(
                        text(include_str!("../assets/licenses/tinytranslate-LICENSE.txt"))
                            .size(12)
                            .color(MUTED)
                            .align_x(Horizontal::Left)
                            .width(Length::Fill),
                    )
                    .height(260),
                )
                .padding(10)
                .style(|_t| container::Style {
                    background: Some(Background::Color(BG)),
                    border: border::rounded(6),
                    ..Default::default()
                })
                .into(),
            );
        }
        col.push(panel(rtl_col(about).spacing(8)).into());

        // Log.
        if !self.log.is_empty() {
            let log_text = self
                .log
                .iter()
                .rev()
                .take(30)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n");
            col.push(
                panel(
                    rtl_col(vec![
                        rtl_row(vec![
                            heading("گزارش فنی").into(),
                            space::horizontal().into(),
                            btn("کپی", None, false, Some(Message::CopyLog)),
                        ])
                        .into(),
                        container(
                            text(log_text)
                                .size(12)
                                .color(MUTED)
                                .align_x(Horizontal::Left)
                                .width(Length::Fill),
                        )
                        .into(),
                    ])
                    .spacing(8),
                )
                .into(),
            );
        }

        scrollable(rtl_col(col).spacing(16).padding(iced::Padding {
            right: 16.0,
            left: 10.0,
            top: 0.0,
            bottom: 0.0,
        }))
        .height(Length::Fill)
        .into()
    }

    fn view_languages(&self) -> Element<'_, Message> {
        let m = langpack::manifest();
        let search = text_input(
            "جستجوی زبان با نام فارسی، نام بومی، نام انگلیسی یا کد",
            &self.search,
        )
        .on_input(Message::Search)
        .font(FONT)
        .padding(8)
        .align_x(Horizontal::Right)
        .style(input_style);
        let mut items: Vec<Element<'_, Message>> = vec![
            rtl_row(vec![icon(Icon::Languages, 20.0, TEXT), heading("زبان‌ها").into()]).spacing(8).into(),
            muted("زبان مقصد همیشه فارسی است. انگلیسی همراه برنامه نصب شده و حذف نمی‌شود. هر زبان تازه حدود ۱۰ مگابایت دانلود دارد.").into(),
            rtl_row(vec![icon(Icon::Search, 18.0, MUTED), search.into()]).spacing(8).into(),
        ];
        if let Some((ok, msg)) = &self.lang_message {
            items.push(
                rtl_row(vec![
                    icon(
                        if *ok { Icon::Check } else { Icon::Alert },
                        18.0,
                        if *ok { GREEN } else { ORANGE },
                    ),
                    t(msg).into(),
                ])
                .spacing(8)
                .into(),
            );
        }
        let mut list: Vec<Element<'_, Message>> = Vec::new();
        let mut langs: Vec<&Language> = m
            .languages
            .iter()
            .filter(|l| l.matches(&self.search))
            .collect();
        langs.sort_by_key(|l| (!l.bundled, !self.store.is_installed(&l.code)));
        for l in langs {
            list.push(self.lang_row(l));
        }
        if list.is_empty() {
            list.push(muted("زبانی پیدا نشد.").into());
        }
        items.push(
            scrollable(rtl_col(list).spacing(6).padding(iced::Padding {
                left: 12.0,
                ..Default::default()
            }))
            .height(320)
            .into(),
        );
        panel(rtl_col(items).spacing(10)).into()
    }

    fn lang_row<'a>(&'a self, l: &'a Language) -> Element<'a, Message> {
        let installed = self.store.is_installed(&l.code);
        let downloading = self.download.as_ref().filter(|d| d.code == l.code);
        let names = rtl_col(vec![
            t(&l.name_fa).into(),
            muted(format!(
                "{} · {} · {}",
                l.name_native,
                ltr(&l.name_en),
                ltr(&l.code)
            ))
            .into(),
        ])
        .spacing(0)
        .width(Length::Fill);
        let size = fixed(
            muted(format!(
                "{} مگابایت",
                fa_num(langpack::mib(l.download_size()))
            )),
            110.0,
        );
        let action: Element<'a, Message> = if l.bundled {
            muted("همراه برنامه").into()
        } else if let Some(d) = downloading {
            let (pct, pack) = match d.progress {
                Some(p) if p.all_total > 0 => (
                    p.all_done as f32 * 100.0 / p.all_total as f32,
                    format!(
                        "بسته {} از {} · {}٪",
                        fa_num(p.pack_index + 1),
                        fa_num(p.pack_count),
                        fa_num(format!(
                            "{:.0}",
                            p.pack_done as f32 * 100.0 / p.pack_total.max(1) as f32
                        ))
                    ),
                ),
                _ => (0.0, "در حال اتصال".to_string()),
            };
            rtl_col(vec![
                rtl_row(vec![
                    muted(pack).into(),
                    space::horizontal().into(),
                    muted(format!("{}٪", fa_num(format!("{pct:.0}")))).into(),
                ])
                .width(200)
                .into(),
                rtl_row(vec![
                    container(progress_bar(0.0..=100.0, pct).style(bar_style).girth(8))
                        .width(150)
                        .into(),
                    button(icon(Icon::X, 14.0, TEXT))
                        .padding(4)
                        .style(secondary_style)
                        .on_press(Message::CancelDownload)
                        .into(),
                ])
                .spacing(6)
                .into(),
            ])
            .width(Length::Shrink)
            .spacing(4)
            .into()
        } else if installed {
            rtl_row(vec![
                rtl_row(vec![
                    icon(Icon::Check, 16.0, GREEN),
                    muted("نصب شده").into(),
                ])
                .spacing(4)
                .into(),
                btn(
                    "حذف",
                    Some(Icon::Trash),
                    false,
                    (self.job.is_none()).then(|| Message::DeleteLang(l.code.clone())),
                ),
            ])
            .spacing(10)
            .into()
        } else {
            btn(
                "دانلود زبان",
                Some(Icon::Download),
                false,
                self.download
                    .is_none()
                    .then(|| Message::DownloadLang(l.code.clone())),
            )
        };
        container(rtl_row(vec![names.into(), size, action]).spacing(12))
            .padding([6, 10])
            .width(Length::Fill)
            .style(|_t| container::Style {
                background: Some(Background::Color(PANEL_2)),
                border: border::rounded(8),
                ..Default::default()
            })
            .into()
    }
}

// ------------------------------------------------------------------ dialogs

#[cfg(windows)]
fn pick_files() -> Task<Message> {
    let exts: Vec<&str> = tinyasrsub::subtitle::SUPPORTED_EXTENSIONS.to_vec();
    Task::perform(
        async move {
            rfd::AsyncFileDialog::new()
                .set_title("انتخاب فایل زیرنویس")
                .add_filter("زیرنویس", &exts)
                .pick_files()
                .await
                .map(|v| v.into_iter().map(|f| f.path().to_path_buf()).collect())
                .unwrap_or_default()
        },
        Message::FilesPicked,
    )
}

#[cfg(windows)]
fn pick_folder() -> Task<Message> {
    Task::perform(
        async move {
            rfd::AsyncFileDialog::new()
                .set_title("انتخاب پوشه خروجی")
                .pick_folder()
                .await
                .map(|f| f.path().to_path_buf())
        },
        Message::OutputDirPicked,
    )
}

#[cfg(not(windows))]
fn pick_files() -> Task<Message> {
    Task::none()
}

#[cfg(not(windows))]
fn pick_folder() -> Task<Message> {
    Task::none()
}
