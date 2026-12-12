mod audio;
mod config;
mod recorder;
mod theme;

use anyhow::Result;
use iced::multi_window::Application;
use iced::widget::{Column, Row, Space, button, column, container, pick_list, row, text};
use iced::{
    Color, Command, Element, Font, Length, Padding, Settings, Size, Subscription,
    Theme as IcedTheme, alignment, executor, window,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use config::Config;
use recorder::{
    CaptureRegion, OutputFormat, OutputInfo, Recorder, RecordingConfig, list_outputs,
    validate_geometry,
};
use theme::{Theme, design};

// Static slice avoids a heap allocation on every settings view render
static OUTPUT_FORMATS: &[OutputFormat] =
    &[OutputFormat::WebM, OutputFormat::Mp4, OutputFormat::Mkv];

fn settings_window_width(scale: f32) -> f32 {
    (design::BASE_WINDOW_WIDTH * scale).clamp(design::MIN_WINDOW_WIDTH, design::MAX_WINDOW_WIDTH)
}

/// Mirrors the settings layout so the window fits its content exactly.
fn settings_window_height(scale: f32, has_outputs: bool) -> f32 {
    let px = |v: f32| design::px(v, scale);
    let line = |size: f32| px(size) * design::LINE_HEIGHT;

    let header = line(design::TITLE_SIZE) + 2.0 + line(design::SUBTITLE_SIZE);
    let label = line(design::LABEL_SIZE) + px(design::LABEL_GAP);
    let segment_row = label + px(design::SEGMENT_HEIGHT);
    let location = label + px(design::CARD_HEIGHT);
    let record = px(design::REC_RING_SIZE) + px(design::LABEL_GAP) + line(design::HINT_SIZE);

    // The display row slot is always reserved when outputs exist (it collapses
    // into the spacer in region mode), and the spacer adds one more gap.
    let rows = if has_outputs { 3.0 } else { 2.0 };
    let gaps = if has_outputs { 6.0 } else { 5.0 };

    2.0 * px(design::WINDOW_PADDING)
        + header
        + rows * segment_row
        + location
        + record
        + gaps * px(design::SECTION_SPACING)
        + px(8.0)
}

/// Shortens a directory for display: `~` for home, ellipsis on the left.
fn display_path(path: &Path, max_chars: usize) -> String {
    let full =
        match dirs::home_dir().and_then(|home| path.strip_prefix(&home).ok().map(PathBuf::from)) {
            Some(rel) if rel.as_os_str().is_empty() => "~".to_string(),
            Some(rel) => format!("~/{}", rel.to_string_lossy()),
            None => path.to_string_lossy().into_owned(),
        };
    let count = full.chars().count();
    if count <= max_chars {
        full
    } else {
        let tail: String = full.chars().skip(count - (max_chars - 1)).collect();
        format!("…{tail}")
    }
}

fn main() -> Result<()> {
    let screen_size = App::detect_screen_size();
    let scale_factor = design::scale_factor(screen_size.width, screen_size.height);

    let config = Config::load().unwrap_or_default();
    let outputs = list_outputs();

    let initial_size = Size::new(
        settings_window_width(scale_factor),
        settings_window_height(scale_factor, !outputs.is_empty()),
    );

    App::run(Settings {
        window: window_settings(initial_size, false),
        flags: (config, outputs),
        antialiasing: true,
        default_font: Font::default(),
        ..Default::default()
    })?;
    Ok(())
}

#[derive(Debug, Clone)]
enum Message {
    FormatSelected(OutputFormat),
    ToggleRegion(bool),
    ToggleSystemAudio(bool),
    ToggleMicAudio(bool),
    OutputSelected(OutputInfo),
    FramerateSelected(u32),
    BrowseFolder,
    FolderSelected(PathBuf),
    StartRecording,
    RegionSelected(Option<String>),
    StopRecording,
    DismissError,
    Tick,
    WindowOpened(window::Id),
    NoOp,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum AppState {
    Settings,
    CompactCountdown(u8),
    CompactRecording,
    CompactError,
}

struct App {
    state: AppState,
    config: Config,
    recorder: Option<Recorder>,
    recording_start: Option<Instant>,
    recording_duration: Duration,
    theme: Theme,
    scale_factor: f32,
    available_outputs: Vec<OutputInfo>,
    pending_geometry: Option<String>,
    last_error: Option<String>,
    /// Window showing the current state.
    current_window: window::Id,
    /// Previous window, closed once `current_window` has opened.
    closing_window: Option<window::Id>,
}

impl Application for App {
    type Executor = executor::Default;
    type Message = Message;
    type Theme = IcedTheme;
    type Flags = (Config, Vec<OutputInfo>);

    fn new((mut config, available_outputs): Self::Flags) -> (Self, Command<Message>) {
        let screen_size = Self::detect_screen_size();
        let scale_factor = design::scale_factor(screen_size.width, screen_size.height);

        // Always pre-select first display when none is configured
        if config.output.is_none()
            && let Some(first) = available_outputs.first()
        {
            config.output = Some(first.name.clone());
            let _ = config.save();
        }

        let app = App {
            state: AppState::Settings,
            config,
            recorder: None,
            recording_start: None,
            recording_duration: Duration::default(),
            theme: Theme::default(),
            scale_factor,
            available_outputs,
            pending_geometry: None,
            last_error: None,
            current_window: window::Id::MAIN,
            closing_window: None,
        };

        (app, Command::none())
    }

    fn title(&self, id: window::Id) -> String {
        if id != self.current_window {
            return String::from("Recway");
        }
        match self.state {
            AppState::Settings => String::from("Recway"),
            AppState::CompactCountdown(_) | AppState::CompactRecording => {
                String::from("Recway - recording")
            }
            AppState::CompactError => String::from("Recway - error"),
        }
    }

    fn theme(&self, _: window::Id) -> IcedTheme {
        IcedTheme::Dark
    }

    fn subscription(&self) -> Subscription<Message> {
        iced::event::listen_with(|event, _| match event {
            iced::Event::Window(id, window::Event::Opened { .. }) => {
                Some(Message::WindowOpened(id))
            }
            _ => None,
        })
    }

    fn update(&mut self, message: Message) -> Command<Message> {
        match message {
            Message::FormatSelected(format) => {
                self.config.format = format;
                let _ = self.config.save();
                Command::none()
            }
            Message::ToggleRegion(is_fullscreen) => {
                self.config.region = if is_fullscreen {
                    CaptureRegion::FullScreen
                } else {
                    CaptureRegion::Selection
                };
                let _ = self.config.save();
                Command::none()
            }
            Message::ToggleSystemAudio(on) => {
                self.config.audio.system = on;
                let _ = self.config.save();
                Command::none()
            }
            Message::ToggleMicAudio(on) => {
                self.config.audio.microphone = on;
                let _ = self.config.save();
                Command::none()
            }
            Message::OutputSelected(info) => {
                self.config.output = Some(info.name);
                let _ = self.config.save();
                Command::none()
            }
            Message::FramerateSelected(fps) => {
                self.config.framerate = fps;
                let _ = self.config.save();
                Command::none()
            }
            Message::BrowseFolder => {
                let current_dir = self.config.output_dir.clone();
                Command::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_directory(current_dir)
                            .pick_folder()
                            .await
                            .map(|path| path.path().to_path_buf())
                    },
                    |path| {
                        if let Some(p) = path {
                            Message::FolderSelected(p)
                        } else {
                            Message::NoOp
                        }
                    },
                )
            }
            Message::FolderSelected(path) => {
                self.config.output_dir = path;
                let _ = self.config.save();
                Command::none()
            }
            Message::StartRecording => {
                self.last_error = None;
                if matches!(self.config.region, CaptureRegion::Selection) {
                    // Run slurp first, before showing countdown
                    Command::perform(
                        async {
                            let result = tokio::task::spawn_blocking(|| {
                                std::process::Command::new("slurp")
                                    .output()
                                    .ok()
                                    .and_then(|o| {
                                        let geo =
                                            String::from_utf8_lossy(&o.stdout).trim().to_string();
                                        if geo.is_empty() { None } else { Some(geo) }
                                    })
                            })
                            .await;
                            result.ok().flatten()
                        },
                        Message::RegionSelected,
                    )
                } else {
                    self.start_countdown()
                }
            }
            Message::RegionSelected(geo) => {
                match geo {
                    None => Command::none(), // user cancelled slurp, stay on settings
                    Some(geometry) => {
                        // Pre-validate before countdown: detect multi-display overlap immediately
                        if let Some(err) = validate_geometry(&geometry, &self.available_outputs) {
                            return self.show_error(err);
                        }
                        self.pending_geometry = Some(geometry);
                        self.start_countdown()
                    }
                }
            }
            Message::DismissError => {
                self.last_error = None;
                self.show_settings()
            }
            Message::StopRecording => {
                if let Some(recorder) = &mut self.recorder {
                    let _ = recorder.stop();
                }
                self.recorder = None;
                self.recording_start = None;
                self.recording_duration = Duration::default();
                self.show_settings()
            }
            Message::Tick => match self.state {
                AppState::CompactCountdown(count) if count > 1 => {
                    self.state = AppState::CompactCountdown(count - 1);
                    tick_in_one_second()
                }
                AppState::CompactCountdown(_) => self.begin_recording(),
                AppState::CompactRecording => {
                    if let Some(start) = self.recording_start {
                        self.recording_duration = start.elapsed();
                    }
                    // Detect if wf-recorder exited unexpectedly (e.g. geometry error)
                    if let Some(recorder) = &mut self.recorder
                        && let Some(error) = recorder.check_running()
                    {
                        self.recorder = None;
                        self.recording_start = None;
                        self.recording_duration = Duration::default();
                        return self.show_error(error);
                    }
                    tick_in_one_second()
                }
                AppState::Settings | AppState::CompactError => Command::none(),
            },
            Message::WindowOpened(id) => {
                // The replacement window is up: the previous one can go
                if id == self.current_window
                    && let Some(old) = self.closing_window.take()
                {
                    window::close(old)
                } else {
                    Command::none()
                }
            }
            Message::NoOp => Command::none(),
        }
    }

    fn view(&self, id: window::Id) -> Element<'_, Message> {
        // A window being replaced only shows the bare background until it closes
        let content = if id != self.current_window {
            Space::new(Length::Fill, Length::Fill).into()
        } else {
            match self.state {
                AppState::Settings => self.view_settings(),
                AppState::CompactCountdown(count) => self.view_compact_countdown(count),
                AppState::CompactRecording => self.view_compact_recording(),
                AppState::CompactError => self.view_compact_error(),
            }
        };

        // Compact overlays draw their own edges; settings get a padded frame
        let padding = match self.state {
            AppState::Settings if id == self.current_window => {
                design::px(design::WINDOW_PADDING, self.scale_factor)
            }
            _ => 0.0,
        };

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(padding)
            .style(iced::theme::Container::Custom(Box::new(
                theme::WindowStyle(self.theme.colors),
            )))
            .into()
    }
}

fn tick_in_one_second() -> Command<Message> {
    Command::perform(
        async {
            tokio::time::sleep(Duration::from_secs(1)).await;
        },
        |_| Message::Tick,
    )
}

/// Window settings shared by every window the app opens.
fn window_settings(size: Size, overlay: bool) -> window::Settings {
    window::Settings {
        size,
        // Fixed size: compositors such as Hyprland ignore client resize requests,
        // so every state that needs another size gets its own window instead.
        resizable: false,
        decorations: !overlay,
        transparent: false,
        // An overlay must be closed through its stop button so recording is
        // never left running without a window.
        exit_on_close_request: !overlay,
        // Wayland app_id, matches recway.desktop and compositor window rules
        platform_specific: window::settings::PlatformSpecific {
            application_id: "recway".to_string(),
        },
        ..Default::default()
    }
}

impl App {
    // Detect screen size using multiple methods
    pub fn detect_screen_size() -> Size {
        // Method 1: Check environment variables
        if let (Ok(width), Ok(height)) = (
            std::env::var("SCREEN_WIDTH")
                .and_then(|w| w.parse::<f32>().map_err(|_| std::env::VarError::NotPresent)),
            std::env::var("SCREEN_HEIGHT")
                .and_then(|h| h.parse::<f32>().map_err(|_| std::env::VarError::NotPresent)),
        ) {
            return Size::new(width, height);
        }

        // Method 2: Try wlr-randr on Wayland (wlroots compositors)
        if let Ok(output) = std::process::Command::new("wlr-randr").output()
            && let Ok(output_str) = String::from_utf8(output.stdout)
        {
            // Lines with current mode look like: "  1920x1080 px, 60.000 Hz (current)"
            for line in output_str.lines() {
                if line.contains("current")
                    && let Some(resolution) = line.split_whitespace().next()
                {
                    let parts: Vec<&str> = resolution.split('x').collect();
                    if parts.len() == 2
                        && let (Ok(w), Ok(h)) = (parts[0].parse::<f32>(), parts[1].parse::<f32>())
                    {
                        return Size::new(w, h);
                    }
                }
            }
        }

        // Method 3: Common screen size detection based on typical resolutions
        // This could be expanded with more platform-specific code

        // Default fallback - use reference resolution
        Size::new(design::REFERENCE_WIDTH, design::REFERENCE_HEIGHT)
    }
    fn view_settings(&self) -> Element<'_, Message> {
        let c = self.theme.colors;
        let s = self.scale_factor;
        let spacing = design::px(design::SECTION_SPACING, s);
        let col_gap = design::px(design::COLUMN_GAP, s);

        // Header: title and current settings summary
        let header = column![
            text("recway")
                .size(design::text(design::TITLE_SIZE, s))
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::DEFAULT
                })
                .style(iced::theme::Text::Color(c.text)),
            text(format!(
                "{} · {} fps · {}",
                self.config.format, self.config.framerate, self.config.region
            ))
            .size(design::text(design::SUBTITLE_SIZE, s))
            .style(iced::theme::Text::Color(c.text_secondary)),
        ]
        .spacing(2)
        .width(Length::Fill);

        let fullscreen = matches!(self.config.region, CaptureRegion::FullScreen);

        let capture = self.section(
            "Capture",
            self.segmented(vec![
                (
                    "Screen".to_string(),
                    fullscreen,
                    Message::ToggleRegion(true),
                ),
                (
                    "Region".to_string(),
                    !fullscreen,
                    Message::ToggleRegion(false),
                ),
            ]),
        );

        let audio = self.section(
            "Audio",
            self.segmented(vec![
                (
                    "System".to_string(),
                    self.config.audio.system,
                    Message::ToggleSystemAudio(!self.config.audio.system),
                ),
                (
                    "Mic".to_string(),
                    self.config.audio.microphone,
                    Message::ToggleMicAudio(!self.config.audio.microphone),
                ),
            ]),
        );

        let framerate = self.section(
            "Framerate",
            self.segmented(
                [24, 30, 60]
                    .into_iter()
                    .map(|fps| {
                        (
                            fps.to_string(),
                            self.config.framerate == fps,
                            Message::FramerateSelected(fps),
                        )
                    })
                    .collect(),
            ),
        );

        let format = self.section(
            "Format",
            self.segmented(
                OUTPUT_FORMATS
                    .iter()
                    .map(|&f| {
                        (
                            f.to_string(),
                            self.config.format == f,
                            Message::FormatSelected(f),
                        )
                    })
                    .collect(),
            ),
        );

        // Display picker: segments for up to three outputs, a list beyond that
        let display = if fullscreen && !self.available_outputs.is_empty() {
            let selected = self.config.output.as_deref();
            let content: Element<Message> = if self.available_outputs.len() <= 3 {
                self.segmented(
                    self.available_outputs
                        .iter()
                        .map(|o| {
                            let label = match &o.position_label {
                                Some(pos) => format!("{} · {pos}", o.name),
                                None => o.name.clone(),
                            };
                            (
                                label,
                                selected == Some(o.name.as_str()),
                                Message::OutputSelected(o.clone()),
                            )
                        })
                        .collect(),
                )
            } else {
                let current = self
                    .available_outputs
                    .iter()
                    .find(|o| selected == Some(o.name.as_str()))
                    .cloned();
                container(
                    pick_list(
                        self.available_outputs.clone(),
                        current,
                        Message::OutputSelected,
                    )
                    .padding([0.0, design::px(12.0, s)])
                    .width(Length::Fill)
                    .text_size(design::text(design::CONTROL_TEXT_SIZE, s)),
                )
                .padding(design::px(design::TRACK_PADDING, s))
                .width(Length::Fill)
                .height(Length::Fixed(design::px(design::SEGMENT_HEIGHT, s)))
                .center_y()
                .style(iced::theme::Container::Custom(Box::new(theme::TrackStyle(
                    c,
                ))))
                .into()
            };
            Some(self.section("Display", content))
        } else {
            None
        };

        // Save location card
        let location = self.section(
            "Save to",
            container(
                row![
                    text(display_path(&self.config.output_dir, 40))
                        .size(design::text(design::CONTROL_TEXT_SIZE, s))
                        .style(iced::theme::Text::Color(c.text))
                        .width(Length::Fill),
                    button(text("Change").size(design::text(design::HINT_SIZE, s)))
                        .on_press(Message::BrowseFolder)
                        .padding([design::px(5.0, s), design::px(12.0, s)])
                        .style(iced::theme::Button::Custom(Box::new(theme::GhostButton(c)))),
                ]
                .spacing(design::px(8.0, s))
                .align_items(alignment::Alignment::Center),
            )
            .padding(Padding {
                top: 0.0,
                right: design::px(6.0, s),
                bottom: 0.0,
                left: design::px(12.0, s),
            })
            .width(Length::Fill)
            .height(Length::Fixed(design::px(design::CARD_HEIGHT, s)))
            .center_y()
            .style(iced::theme::Container::Custom(Box::new(theme::TrackStyle(
                c,
            )))),
        );

        // Record button: ring + red disc, with a hint underneath
        let ring = design::px(design::REC_RING_SIZE, s);
        let dot = design::px(design::REC_DOT_SIZE, s);
        let rec_button = button(
            container(Space::new(Length::Fixed(dot), Length::Fixed(dot))).style(
                iced::theme::Container::Custom(Box::new(theme::FillStyle(
                    c.rec,
                    design::RADIUS_ROUND,
                ))),
            ),
        )
        .on_press(Message::StartRecording)
        .padding((ring - dot) / 2.0)
        .width(Length::Fixed(ring))
        .height(Length::Fixed(ring))
        .style(iced::theme::Button::Custom(Box::new(theme::RecRingStyle(
            c,
        ))));

        let hint = if fullscreen {
            "Start recording"
        } else {
            "Select a region and record"
        };
        let rec_block = column![
            rec_button,
            text(hint)
                .size(design::text(design::HINT_SIZE, s))
                .style(iced::theme::Text::Color(c.text_secondary)),
        ]
        .spacing(design::px(design::LABEL_GAP, s))
        .width(Length::Fill)
        .align_items(alignment::Alignment::Center);

        let mut items: Vec<Element<Message>> =
            vec![header.into(), row![capture, audio].spacing(col_gap).into()];
        if let Some(display) = display {
            items.push(display);
        }
        items.push(row![framerate, format].spacing(col_gap).into());
        items.push(location);
        // Keeps the record button at the bottom whether or not the display row shows
        items.push(Space::with_height(Length::Fill).into());
        items.push(rec_block.into());

        Column::with_children(items)
            .spacing(spacing)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// Small label above a control.
    fn section<'a>(
        &self,
        label: &str,
        content: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let s = self.scale_factor;
        column![
            text(label)
                .size(design::text(design::LABEL_SIZE, s))
                .style(iced::theme::Text::Color(self.theme.colors.text_secondary)),
            Space::with_height(Length::Fixed(design::px(design::LABEL_GAP, s))),
            content.into(),
        ]
        .width(Length::Fill)
        .into()
    }

    /// Segmented control: equal-width segments on a recessed track.
    fn segmented<'a>(&self, items: Vec<(String, bool, Message)>) -> Element<'a, Message> {
        let c = self.theme.colors;
        let s = self.scale_factor;
        let pad = design::px(design::TRACK_PADDING, s);
        let inner_h = design::px(design::SEGMENT_HEIGHT, s) - 2.0 * pad;

        let segments = items.into_iter().fold(
            Row::new().spacing(design::px(2.0, s)),
            |r, (label, active, msg)| {
                r.push(
                    button(
                        container(text(label).size(design::text(design::CONTROL_TEXT_SIZE, s)))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .center_x()
                            .center_y(),
                    )
                    .on_press(msg)
                    .padding(0)
                    .width(Length::Fill)
                    .height(Length::Fixed(inner_h))
                    .style(iced::theme::Button::Custom(Box::new(theme::SegmentStyle(
                        c, active,
                    )))),
                )
            },
        );

        container(segments)
            .padding(pad)
            .width(Length::Fill)
            .style(iced::theme::Container::Custom(Box::new(theme::TrackStyle(
                c,
            ))))
            .into()
    }

    fn view_compact_error(&self) -> Element<'_, Message> {
        let c = self.theme.colors;
        let s = self.scale_factor.max(1.0);
        let msg = self
            .last_error
            .as_deref()
            .unwrap_or("wf-recorder exited unexpectedly");
        let dot = design::px(8.0, s);

        container(
            column![
                row![
                    container(Space::new(Length::Fixed(dot), Length::Fixed(dot))).style(
                        iced::theme::Container::Custom(Box::new(theme::FillStyle(
                            c.rec,
                            design::RADIUS_ROUND,
                        )))
                    ),
                    text(msg)
                        .size(design::text(design::HINT_SIZE, s))
                        .style(iced::theme::Text::Color(c.text))
                        .width(Length::Fill),
                ]
                .spacing(design::px(10.0, s))
                .align_items(alignment::Alignment::Center),
                row![
                    Space::with_width(Length::Fill),
                    button(text("Back").size(design::text(design::HINT_SIZE, s)))
                        .on_press(Message::DismissError)
                        .padding([design::px(5.0, s), design::px(14.0, s)])
                        .style(iced::theme::Button::Custom(Box::new(theme::GhostButton(c)))),
                ],
            ]
            .spacing(design::px(10.0, s)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_y()
        .padding(design::px(14.0, s))
        .style(iced::theme::Container::Custom(Box::new(theme::ErrorStyle(
            c,
        ))))
        .into()
    }

    /// Round stop button shared by the countdown and recording overlays.
    fn stop_button(&self) -> Element<'_, Message> {
        let c = self.theme.colors;
        let s = self.scale_factor.max(1.0);
        let size = design::px(design::COMPACT_BUTTON_SIZE, s);
        let square = design::px(10.0, s);
        button(
            container(
                container(Space::new(Length::Fixed(square), Length::Fixed(square))).style(
                    iced::theme::Container::Custom(Box::new(theme::FillStyle(c.text, 2.0))),
                ),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x()
            .center_y(),
        )
        .on_press(Message::StopRecording)
        .padding(0)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(iced::theme::Button::Custom(Box::new(
            theme::StopButtonStyle(c),
        )))
        .into()
    }

    /// Lays out the compact overlay: leading content, flexible gap, stop button.
    fn compact_shell<'a>(&'a self, leading: Element<'a, Message>) -> Element<'a, Message> {
        let s = self.scale_factor.max(1.0);
        let pad = design::px(12.0, s);
        container(
            row![leading, Space::with_width(Length::Fill), self.stop_button()]
                .align_items(alignment::Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_y()
        .padding(Padding {
            top: 0.0,
            right: pad,
            bottom: 0.0,
            left: design::px(16.0, s),
        })
        .style(iced::theme::Container::Custom(Box::new(
            theme::CompactStyle(self.theme.colors),
        )))
        .into()
    }

    fn view_compact_countdown(&self, count: u8) -> Element<'_, Message> {
        let c = self.theme.colors;
        let s = self.scale_factor.max(1.0);
        let leading = row![
            text(count.to_string())
                .size(design::text(design::COUNTDOWN_SIZE, s))
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::DEFAULT
                })
                .style(iced::theme::Text::Color(c.accent)),
            text("Get ready")
                .size(design::text(design::HINT_SIZE, s))
                .style(iced::theme::Text::Color(c.text_secondary)),
        ]
        .spacing(design::px(10.0, s))
        .align_items(alignment::Alignment::Center);
        self.compact_shell(leading.into())
    }

    fn view_compact_recording(&self) -> Element<'_, Message> {
        let c = self.theme.colors;
        let s = self.scale_factor.max(1.0);
        let secs = self.recording_duration.as_secs();
        let (h, m, sec) = (secs / 3600, (secs / 60) % 60, secs % 60);
        let timer = if h > 0 {
            format!("{h}:{m:02}:{sec:02}")
        } else {
            format!("{m:02}:{sec:02}")
        };

        // The red dot blinks with each tick
        let dot_color = if secs.is_multiple_of(2) {
            c.rec
        } else {
            Color { a: 0.3, ..c.rec }
        };
        let dot = design::px(8.0, s);

        let leading = row![
            container(Space::new(Length::Fixed(dot), Length::Fixed(dot))).style(
                iced::theme::Container::Custom(Box::new(theme::FillStyle(
                    dot_color,
                    design::RADIUS_ROUND,
                )))
            ),
            text(timer)
                .size(design::text(design::TIMER_SIZE, s))
                .font(Font {
                    family: iced::font::Family::Monospace,
                    ..Font::DEFAULT
                })
                .style(iced::theme::Text::Color(c.text)),
        ]
        .spacing(design::px(10.0, s))
        .align_items(alignment::Alignment::Center);
        self.compact_shell(leading.into())
    }

    // Window switching: each state lives in a window opened at the right size

    /// Opens a window of the given size for the current state; the previous
    /// window is closed once the new one reports it is open.
    fn switch_window(&mut self, size: Size, overlay: bool) -> Command<Message> {
        let (id, spawn) = window::spawn(window_settings(size, overlay));
        let previous = std::mem::replace(&mut self.current_window, id);
        match self.closing_window.replace(previous) {
            // A window from an earlier switch is still around: close it now
            Some(stale) => Command::batch([window::close(stale), spawn]),
            None => spawn,
        }
    }

    fn start_countdown(&mut self) -> Command<Message> {
        self.state = AppState::CompactCountdown(3);
        let size = self.get_compact_size();
        Command::batch([self.switch_window(size, true), tick_in_one_second()])
    }

    fn show_error(&mut self, error: String) -> Command<Message> {
        self.last_error = Some(error);
        self.state = AppState::CompactError;
        let size = self.get_error_size();
        self.switch_window(size, true)
    }

    fn show_settings(&mut self) -> Command<Message> {
        self.state = AppState::Settings;
        let size = self.get_settings_size();
        self.switch_window(size, false)
    }

    fn begin_recording(&mut self) -> Command<Message> {
        let output_geometry = if matches!(self.config.region, CaptureRegion::FullScreen) {
            self.config.output.as_ref().and_then(|name| {
                self.available_outputs
                    .iter()
                    .find(|o| &o.name == name)
                    .and_then(|o| o.geometry.clone())
            })
        } else {
            None
        };
        let recording_config = RecordingConfig {
            format: self.config.format,
            audio: self.config.audio,
            region: self.config.region,
            output: self.config.output.clone(),
            framerate: self.config.framerate,
            output_dir: self.config.output_dir.clone(),
            geometry: self.pending_geometry.take().or(output_geometry),
        };

        let mut recorder = Recorder::new(recording_config);
        if let Err(e) = recorder.start() {
            return self.show_error(format!("Couldn't start wf-recorder: {e}"));
        }
        self.recorder = Some(recorder);
        self.state = AppState::CompactRecording;
        self.recording_start = Some(Instant::now());
        tick_in_one_second()
    }

    // Window sizes

    fn get_settings_size(&self) -> Size {
        Size::new(
            settings_window_width(self.scale_factor),
            settings_window_height(self.scale_factor, !self.available_outputs.is_empty()),
        )
    }

    fn get_compact_size(&self) -> Size {
        let s = self.scale_factor.max(1.0);
        Size::new(
            design::COMPACT_WINDOW_WIDTH * s,
            design::COMPACT_WINDOW_HEIGHT * s,
        )
    }

    fn get_error_size(&self) -> Size {
        let s = self.scale_factor.max(1.0);
        Size::new(
            design::ERROR_WINDOW_WIDTH * s,
            design::ERROR_WINDOW_HEIGHT * s,
        )
    }
}

// Implement Display for our types
impl std::fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OutputFormat::WebM => write!(f, "WebM"),
            OutputFormat::Mp4 => write!(f, "MP4"),
            OutputFormat::Mkv => write!(f, "MKV"),
        }
    }
}

impl std::fmt::Display for CaptureRegion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureRegion::FullScreen => write!(f, "Full Screen"),
            CaptureRegion::Selection => write!(f, "Select Region"),
        }
    }
}
