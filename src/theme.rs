use iced::border::Radius;
use iced::widget::{button, container};
use iced::{Background, Border, Color};

/// "Studio" palette: warm graphite surfaces, hairline borders, a single
/// recording red, and a pastel mauve accent for selection states.
#[derive(Debug, Clone, Copy)]
pub struct ColorPalette {
    pub background: Color,     // Window background
    pub track: Color,          // Segmented control track, cards
    pub raised: Color,         // Selected segment, round buttons
    pub raised_hover: Color,   // Hover on raised elements
    pub border: Color,         // Hairline borders
    pub text: Color,           // Primary text
    pub text_secondary: Color, // Labels, hints
    pub accent: Color,         // Selection highlight
    pub rec: Color,            // Recording red
}

const fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

impl Default for ColorPalette {
    fn default() -> Self {
        Self {
            background: rgb8(0x1c, 0x1b, 0x1a),
            track: rgb8(0x26, 0x25, 0x23),
            raised: rgb8(0x3a, 0x38, 0x35),
            raised_hover: rgb8(0x45, 0x42, 0x3f),
            border: rgb8(0x2e, 0x2c, 0x2a),
            text: rgb8(0xec, 0xeb, 0xe8),
            text_secondary: rgb8(0x8a, 0x87, 0x83),
            accent: rgb8(0xc8, 0xa8, 0xe9),
            rec: rgb8(0xe5, 0x48, 0x4d),
        }
    }
}

// Responsive design constants (base values at 1920x1080)
pub mod design {
    pub const REFERENCE_WIDTH: f32 = 1920.0;
    pub const REFERENCE_HEIGHT: f32 = 1080.0;

    pub const MIN_SCALE_FACTOR: f32 = 0.7;
    pub const MAX_SCALE_FACTOR: f32 = 1.5;

    // Settings window
    pub const BASE_WINDOW_WIDTH: f32 = 520.0;
    pub const MIN_WINDOW_WIDTH: f32 = 400.0;
    pub const MAX_WINDOW_WIDTH: f32 = 680.0;
    pub const WINDOW_PADDING: f32 = 20.0;
    pub const SECTION_SPACING: f32 = 16.0;
    pub const COLUMN_GAP: f32 = 12.0;

    // Compact overlay
    pub const COMPACT_WINDOW_WIDTH: f32 = 200.0;
    pub const COMPACT_WINDOW_HEIGHT: f32 = 56.0;
    pub const COMPACT_BUTTON_SIZE: f32 = 32.0;

    // Error popup
    pub const ERROR_WINDOW_WIDTH: f32 = 420.0;
    pub const ERROR_WINDOW_HEIGHT: f32 = 110.0;

    // Corners
    pub const RADIUS_SEGMENT: f32 = 6.0;
    pub const RADIUS_TRACK: f32 = 9.0;
    pub const RADIUS_ROUND: f32 = 999.0;

    // Controls
    pub const LABEL_GAP: f32 = 6.0;
    pub const SEGMENT_HEIGHT: f32 = 36.0;
    pub const TRACK_PADDING: f32 = 3.0;
    pub const CARD_HEIGHT: f32 = 44.0;
    pub const REC_RING_SIZE: f32 = 64.0;
    pub const REC_DOT_SIZE: f32 = 46.0;

    // Text sizes
    pub const TITLE_SIZE: f32 = 18.0;
    pub const SUBTITLE_SIZE: f32 = 12.0;
    pub const LABEL_SIZE: f32 = 11.0;
    pub const CONTROL_TEXT_SIZE: f32 = 13.0;
    pub const HINT_SIZE: f32 = 12.0;
    pub const TIMER_SIZE: f32 = 18.0;
    pub const COUNTDOWN_SIZE: f32 = 24.0;

    pub const LINE_HEIGHT: f32 = 1.3;

    pub fn scale_factor(screen_width: f32, screen_height: f32) -> f32 {
        let width_scale = screen_width / REFERENCE_WIDTH;
        let height_scale = screen_height / REFERENCE_HEIGHT;
        let base_scale = width_scale.min(height_scale);

        // Smaller screens keep a higher floor so controls stay usable
        let adjusted_min = if screen_width < 1600.0 || screen_height < 900.0 {
            0.85
        } else {
            MIN_SCALE_FACTOR
        };

        base_scale.clamp(adjusted_min, MAX_SCALE_FACTOR)
    }

    /// Scales a base value and rounds it to a whole pixel.
    pub fn px(base: f32, scale: f32) -> f32 {
        (base * scale).round()
    }

    /// Scaled text size as expected by iced text widgets.
    pub fn text(base: f32, scale: f32) -> u16 {
        px(base, scale) as u16
    }
}

#[derive(Default)]
pub struct Theme {
    pub colors: ColorPalette,
}

fn radius(r: f32) -> Radius {
    Radius::from(r)
}

// ---------------------------------------------------------------------------
// Containers
// ---------------------------------------------------------------------------

/// Root window surface.
pub struct WindowStyle(pub ColorPalette);

impl container::StyleSheet for WindowStyle {
    type Style = iced::Theme;

    fn appearance(&self, _: &Self::Style) -> container::Appearance {
        container::Appearance {
            background: Some(Background::Color(self.0.background)),
            text_color: Some(self.0.text),
            ..container::Appearance::default()
        }
    }
}

/// Recessed track holding segmented buttons; also used for the folder card.
pub struct TrackStyle(pub ColorPalette);

impl container::StyleSheet for TrackStyle {
    type Style = iced::Theme;

    fn appearance(&self, _: &Self::Style) -> container::Appearance {
        container::Appearance {
            background: Some(Background::Color(self.0.track)),
            text_color: Some(self.0.text),
            border: Border {
                color: self.0.border,
                width: 1.0,
                radius: radius(design::RADIUS_TRACK),
            },
            ..container::Appearance::default()
        }
    }
}

/// Compact overlay surface (countdown, recording). The window itself is the pill.
pub struct CompactStyle(pub ColorPalette);

impl container::StyleSheet for CompactStyle {
    type Style = iced::Theme;

    fn appearance(&self, _: &Self::Style) -> container::Appearance {
        container::Appearance {
            background: Some(Background::Color(self.0.background)),
            text_color: Some(self.0.text),
            border: Border {
                color: self.0.border,
                width: 1.0,
                radius: radius(0.0),
            },
            ..container::Appearance::default()
        }
    }
}

/// Error popup surface with a red hairline.
pub struct ErrorStyle(pub ColorPalette);

impl container::StyleSheet for ErrorStyle {
    type Style = iced::Theme;

    fn appearance(&self, _: &Self::Style) -> container::Appearance {
        container::Appearance {
            background: Some(Background::Color(self.0.background)),
            text_color: Some(self.0.text),
            border: Border {
                color: with_alpha(self.0.rec, 0.6),
                width: 1.0,
                radius: radius(0.0),
            },
            ..container::Appearance::default()
        }
    }
}

/// Solid filled shape (dots, stop square). Radius is configurable.
pub struct FillStyle(pub Color, pub f32);

impl container::StyleSheet for FillStyle {
    type Style = iced::Theme;

    fn appearance(&self, _: &Self::Style) -> container::Appearance {
        container::Appearance {
            background: Some(Background::Color(self.0)),
            border: Border {
                radius: radius(self.1),
                ..Border::default()
            },
            ..container::Appearance::default()
        }
    }
}

// ---------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------

/// One segment of a segmented control.
pub struct SegmentStyle(pub ColorPalette, pub bool /* active */);

impl SegmentStyle {
    fn appearance(&self, hovered: bool) -> button::Appearance {
        let p = &self.0;
        if self.1 {
            button::Appearance {
                background: Some(Background::Color(if hovered {
                    p.raised_hover
                } else {
                    p.raised
                })),
                text_color: p.text,
                border: Border {
                    color: with_alpha(p.accent, 0.55),
                    width: 1.0,
                    radius: radius(design::RADIUS_SEGMENT),
                },
                ..button::Appearance::default()
            }
        } else {
            button::Appearance {
                background: Some(Background::Color(if hovered {
                    with_alpha(p.raised, 0.5)
                } else {
                    Color::TRANSPARENT
                })),
                text_color: if hovered { p.text } else { p.text_secondary },
                border: Border {
                    radius: radius(design::RADIUS_SEGMENT),
                    ..Border::default()
                },
                ..button::Appearance::default()
            }
        }
    }
}

impl button::StyleSheet for SegmentStyle {
    type Style = iced::Theme;

    fn active(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(false)
    }

    fn hovered(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(true)
    }

    fn pressed(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(false)
    }
}

/// Quiet text button (e.g. "Change", "Back").
pub struct GhostButton(pub ColorPalette);

impl GhostButton {
    fn appearance(&self, hovered: bool) -> button::Appearance {
        let p = &self.0;
        button::Appearance {
            background: Some(Background::Color(if hovered {
                p.raised_hover
            } else {
                p.raised
            })),
            text_color: p.text,
            border: Border {
                radius: radius(design::RADIUS_SEGMENT),
                ..Border::default()
            },
            ..button::Appearance::default()
        }
    }
}

impl button::StyleSheet for GhostButton {
    type Style = iced::Theme;

    fn active(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(false)
    }

    fn hovered(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(true)
    }

    fn pressed(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(false)
    }
}

/// Outer ring of the big record button. The red disc is a child container.
pub struct RecRingStyle(pub ColorPalette);

impl RecRingStyle {
    fn appearance(&self, hovered: bool) -> button::Appearance {
        let p = &self.0;
        button::Appearance {
            background: Some(Background::Color(Color::TRANSPARENT)),
            text_color: p.text,
            border: Border {
                color: if hovered { p.rec } else { p.text },
                width: 2.0,
                radius: radius(design::RADIUS_ROUND),
            },
            ..button::Appearance::default()
        }
    }
}

impl button::StyleSheet for RecRingStyle {
    type Style = iced::Theme;

    fn active(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(false)
    }

    fn hovered(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(true)
    }

    fn pressed(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(false)
    }
}

/// Round stop button of the compact overlay; turns red on hover.
pub struct StopButtonStyle(pub ColorPalette);

impl StopButtonStyle {
    fn appearance(&self, hovered: bool) -> button::Appearance {
        let p = &self.0;
        button::Appearance {
            background: Some(Background::Color(if hovered { p.rec } else { p.raised })),
            text_color: p.text,
            border: Border {
                radius: radius(design::RADIUS_ROUND),
                ..Border::default()
            },
            ..button::Appearance::default()
        }
    }
}

impl button::StyleSheet for StopButtonStyle {
    type Style = iced::Theme;

    fn active(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(false)
    }

    fn hovered(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(true)
    }

    fn pressed(&self, _: &Self::Style) -> button::Appearance {
        self.appearance(true)
    }
}
