use crate::canvas::{draw_icon, Canvas, FontRenderer, IconKind, TextStyle};
use crate::color::Color;
use crate::config::{
    expand_filename_pattern, AppConfig, BorderStyle, ColorFormat, EnterAction, HotkeyBinding,
    ImageFormatKind, LocalTimestamp, ThemeConfig, ThemePreset, ToolKind,
};
use crate::geometry::{Point, Rect};

const BRAND_SIZE: f32 = 19.0;
const PAGE_TITLE_SIZE: f32 = 20.0;
const PAGE_SUBTITLE_SIZE: f32 = 12.5;
const SECTION_SIZE: f32 = 11.5;
const BODY_SIZE: f32 = 13.5;
const BODY_SM_SIZE: f32 = 12.5;
const CAPTION_SIZE: f32 = 11.5;

// Palette for the Control Hub chrome (dark Fluent-inspired slate)
const BG_WINDOW: Color = Color::rgb(15, 18, 26);
const BG_SIDEBAR: Color = Color::rgb(19, 23, 34);
const BG_HEADER: Color = Color::rgb(17, 21, 31);
const BG_FOOTER: Color = Color::rgb(17, 21, 31);
const BG_CARD: Color = Color::rgb(24, 29, 42);
const BG_CONTROL: Color = Color::rgb(31, 37, 54);
const BG_CONTROL_HOVER: Color = Color::rgb(41, 49, 70);
const BG_SEGMENT: Color = Color::rgb(17, 21, 30);
const BORDER_SUBTLE: Color = Color::rgb(38, 46, 66);
const BORDER_CONTROL: Color = Color::rgb(52, 62, 86);
const BORDER_STRONG: Color = Color::rgb(78, 92, 124);
const TEXT_PRIMARY: Color = Color::rgb(238, 242, 248);
const TEXT_SECONDARY: Color = Color::rgb(176, 186, 206);
const TEXT_MUTED: Color = Color::rgb(128, 140, 164);
const STATUS_GREEN: Color = Color::rgb(52, 211, 153);
const DANGER_RED: Color = Color::rgb(235, 87, 87);

const SIDEBAR_W: i32 = 216;
const HEADER_H: i32 = 68;
const FOOTER_H: i32 = 60;
const CONTENT_X: i32 = SIDEBAR_W + 24;
const CARD_PAD: i32 = 16;

#[derive(Debug, Clone, Copy)]
struct UiScale(f32);

impl UiScale {
    #[inline]
    fn px(self, v: i32) -> i32 {
        (v as f32 * self.0).round() as i32
    }

    #[inline]
    fn f(self, v: f32) -> f32 {
        v * self.0
    }

    #[inline]
    fn rect(self, r: Rect) -> Rect {
        let x0 = self.px(r.x);
        let y0 = self.px(r.y);
        let x1 = self.px(r.right());
        let y1 = self.px(r.bottom());
        Rect::new(x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
    }

    #[inline]
    fn pt(self, p: Point) -> Point {
        Point::new(self.px(p.x), self.px(p.y))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    Hotkeys,
    Workflow,
    Output,
    Tools,
}

impl SettingsTab {
    pub const ALL: [Self; 5] = [
        Self::Appearance,
        Self::Hotkeys,
        Self::Workflow,
        Self::Output,
        Self::Tools,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Themes & Look",
            Self::Hotkeys => "Hotkeys",
            Self::Workflow => "Workflow",
            Self::Output => "Output & Files",
            Self::Tools => "Tools & Palette",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Appearance => "Preset themes, border & dimming",
            Self::Hotkeys => "Rebind global capture shortcuts",
            Self::Workflow => "Snapping, magnifier & actions",
            Self::Output => "Format, quality & file naming",
            Self::Tools => "Default tool, sizing & palette",
        }
    }

    pub const fn icon(self) -> IconKind {
        match self {
            Self::Appearance => IconKind::SidebarAppearance,
            Self::Hotkeys => IconKind::SidebarHotkeys,
            Self::Workflow => IconKind::SidebarWorkflow,
            Self::Output => IconKind::SidebarOutput,
            Self::Tools => IconKind::SidebarTools,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyField {
    CaptureRegion,
    CaptureRegionAlt,
    CaptureFullscreen,
    CaptureWindow,
    PinClipboard,
}

impl HotkeyField {
    pub const ALL: [Self; 5] = [
        Self::CaptureRegion,
        Self::CaptureRegionAlt,
        Self::CaptureFullscreen,
        Self::CaptureWindow,
        Self::PinClipboard,
    ];

    fn meta(self) -> (&'static str, &'static str) {
        match self {
            Self::CaptureRegion => ("Region Capture", "Primary shortcut to freeze screen and select an area"),
            Self::CaptureRegionAlt => ("Fallback Region", "Secondary shortcut if PrintScreen is unavailable"),
            Self::CaptureFullscreen => ("Fullscreen Capture", "Instantly copy & save the entire virtual desktop"),
            Self::CaptureWindow => ("Active Window", "Capture the focused foreground window immediately"),
            Self::PinClipboard => ("Pin Clipboard", "Float the current clipboard image above all windows"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderField {
    DimOpacity,
    BorderWidth,
    ToolbarScale,
    MagnifierZoom,
    JpegQuality,
    StrokeWidth,
    FontSize,
    PixelateSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleField {
    WindowSnap,
    ShowMagnifier,
    AutoCopyOnSelect,
    AutoSaveOnCopy,
    CaptureCursor,
    ShowNotifications,
    StartWithWindows,
}

impl ToggleField {
    pub const ALL: [Self; 7] = [
        Self::WindowSnap,
        Self::ShowMagnifier,
        Self::AutoCopyOnSelect,
        Self::AutoSaveOnCopy,
        Self::CaptureCursor,
        Self::ShowNotifications,
        Self::StartWithWindows,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::WindowSnap => "Smart Window Snap",
            Self::ShowMagnifier => "Pixel Magnifier Loupe",
            Self::AutoCopyOnSelect => "Auto-Copy on Select",
            Self::AutoSaveOnCopy => "Auto-Save on Copy",
            Self::CaptureCursor => "Capture Mouse Cursor",
            Self::ShowNotifications => "Tray Notifications",
            Self::StartWithWindows => "Start with Windows",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlId {
    Tab(SettingsTab),
    Preset(ThemePreset),
    BorderStyle(BorderStyle),
    PickAccentColor,
    HotkeyBox(HotkeyField),
    EnterAction(EnterAction),
    ColorFormat(ColorFormat),
    Toggle(ToggleField),
    ImageFormat(ImageFormatKind),
    FilenamePatternPreset(usize),
    DefaultTool(ToolKind),
    PaletteSwatch(usize),
    ResetPalette,
    Slider(SliderField),
    OpenScreenshotsDir,
    OpenConfigFile,
    HideToTray,
    QuitApp,
    ResetDefaults,
    ApplyAndSave,
    TriggerRegionCapture,
    TriggerFullscreenCapture,
    TriggerWindowCapture,
    TriggerPinClipboard,
}

#[derive(Debug, Clone, Copy)]
struct ControlHit {
    id: ControlId,
    rect: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsCommand {
    None,
    Redraw,
    PickAccentColor,
    PickPaletteColor(usize),
    OpenScreenshotsDir,
    OpenConfigFile,
    ConfigSaved,
    StartRegionCapture,
    StartFullscreenCapture,
    StartWindowCapture,
    StartPinClipboard,
    HideWindowToTray,
    QuitApplication,
}

pub struct SettingsDialogState {
    pub width: i32,
    pub height: i32,
    pub active_tab: SettingsTab,
    pub draft: AppConfig,
    pub recording_hotkey: Option<HotkeyField>,
    pub dragging_slider: Option<(SliderField, Rect)>,
    pub hovered: Option<ControlId>,
    pub status_msg: String,
    controls: Vec<ControlHit>,
}

impl SettingsDialogState {
    pub const LOGICAL_W: i32 = 900;
    pub const LOGICAL_H: i32 = 620;

    pub fn new(config: AppConfig) -> Self {
        let mut s = Self {
            width: Self::LOGICAL_W,
            height: Self::LOGICAL_H,
            active_tab: SettingsTab::Appearance,
            draft: config,
            recording_hotkey: None,
            dragging_slider: None,
            hovered: None,
            status_msg: "Ready · Changes apply after clicking Apply & Save".to_string(),
            controls: Vec::new(),
        };
        s.rebuild_layout();
        s
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn set_config(&mut self, config: AppConfig) {
        self.draft = config;
        self.recording_hotkey = None;
        self.status_msg = "Ready · Changes apply after clicking Apply & Save".to_string();
        self.rebuild_layout();
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn on_mouse_move(&mut self, p: Point) -> SettingsCommand {
        if let Some((field, track_rect)) = self.dragging_slider {
            self.update_slider_from_x(field, track_rect, p.x);
            return SettingsCommand::Redraw;
        }
        let next = self.hit_test(p);
        if next != self.hovered {
            self.hovered = next;
            SettingsCommand::Redraw
        } else {
            SettingsCommand::None
        }
    }

    pub fn on_mouse_down(&mut self, p: Point) -> SettingsCommand {
        self.rebuild_layout();
        let Some(id) = self.hit_test(p) else {
            if self.recording_hotkey.take().is_some() {
                return SettingsCommand::Redraw;
            }
            return SettingsCommand::None;
        };

        if !matches!(id, ControlId::HotkeyBox(_)) {
            self.recording_hotkey = None;
        }

        match id {
            ControlId::Tab(tab) => {
                self.active_tab = tab;
                self.rebuild_layout();
                SettingsCommand::Redraw
            }
            ControlId::Preset(preset) => {
                self.draft.apply_preset(preset);
                self.status_msg = format!("Previewing '{}' theme · Click Apply & Save", preset.name());
                SettingsCommand::Redraw
            }
            ControlId::BorderStyle(style) => {
                self.draft.theme.border_style = style;
                self.draft.theme_preset = ThemePreset::Custom;
                SettingsCommand::Redraw
            }
            ControlId::PickAccentColor => SettingsCommand::PickAccentColor,
            ControlId::HotkeyBox(field) => {
                self.recording_hotkey = Some(field);
                self.status_msg = "Press new key combination (Esc to cancel)…".to_string();
                SettingsCommand::Redraw
            }
            ControlId::EnterAction(act) => {
                self.draft.workflow.enter_action = act;
                SettingsCommand::Redraw
            }
            ControlId::ColorFormat(fmt) => {
                self.draft.workflow.color_format = fmt;
                SettingsCommand::Redraw
            }
            ControlId::Toggle(field) => {
                let w = &mut self.draft.workflow;
                match field {
                    ToggleField::WindowSnap => w.window_snap = !w.window_snap,
                    ToggleField::ShowMagnifier => w.show_magnifier = !w.show_magnifier,
                    ToggleField::AutoCopyOnSelect => w.auto_copy_on_select = !w.auto_copy_on_select,
                    ToggleField::AutoSaveOnCopy => w.auto_save_on_copy = !w.auto_save_on_copy,
                    ToggleField::CaptureCursor => w.capture_cursor = !w.capture_cursor,
                    ToggleField::ShowNotifications => w.show_notifications = !w.show_notifications,
                    ToggleField::StartWithWindows => w.start_with_windows = !w.start_with_windows,
                }
                SettingsCommand::Redraw
            }
            ControlId::ImageFormat(fmt) => {
                self.draft.output.default_format = fmt;
                SettingsCommand::Redraw
            }
            ControlId::FilenamePatternPreset(idx) => {
                let patterns = filename_pattern_presets();
                if let Some(&(_, pat)) = patterns.get(idx) {
                    self.draft.output.filename_pattern = pat.to_string();
                }
                SettingsCommand::Redraw
            }
            ControlId::DefaultTool(tool) => {
                self.draft.tools.default_tool = tool;
                SettingsCommand::Redraw
            }
            ControlId::PaletteSwatch(idx) => SettingsCommand::PickPaletteColor(idx),
            ControlId::ResetPalette => {
                self.draft.tools.palette = crate::config::ToolDefaults::default_palette();
                self.status_msg = "Restored default color palette".to_string();
                SettingsCommand::Redraw
            }
            ControlId::Slider(field) => {
                if let Some(hit) = self.controls.iter().find(|c| c.id == id) {
                    let track = slider_track_rect(hit.rect);
                    self.dragging_slider = Some((field, track));
                    self.update_slider_from_x(field, track, p.x);
                }
                SettingsCommand::Redraw
            }
            ControlId::OpenScreenshotsDir => SettingsCommand::OpenScreenshotsDir,
            ControlId::OpenConfigFile => SettingsCommand::OpenConfigFile,
            ControlId::HideToTray => SettingsCommand::HideWindowToTray,
            ControlId::QuitApp => SettingsCommand::QuitApplication,
            ControlId::TriggerRegionCapture => SettingsCommand::StartRegionCapture,
            ControlId::TriggerFullscreenCapture => SettingsCommand::StartFullscreenCapture,
            ControlId::TriggerWindowCapture => SettingsCommand::StartWindowCapture,
            ControlId::TriggerPinClipboard => SettingsCommand::StartPinClipboard,
            ControlId::ResetDefaults => {
                self.draft = AppConfig::default();
                self.status_msg = "Defaults restored · Click Apply & Save to persist".to_string();
                self.rebuild_layout();
                SettingsCommand::Redraw
            }
            ControlId::ApplyAndSave => {
                self.status_msg = "Settings saved and applied live".to_string();
                SettingsCommand::ConfigSaved
            }
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn on_mouse_up(&mut self) -> SettingsCommand {
        if self.dragging_slider.take().is_some() {
            SettingsCommand::Redraw
        } else {
            SettingsCommand::None
        }
    }

    pub fn on_hotkey_recorded(
        &mut self,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
        vk: u32,
    ) -> SettingsCommand {
        let Some(field) = self.recording_hotkey else {
            return SettingsCommand::None;
        };
        if vk == 0x1B {
            self.recording_hotkey = None;
            self.status_msg = "Hotkey edit cancelled".to_string();
            return SettingsCommand::Redraw;
        }
        if matches!(vk, 0x10 | 0x11 | 0x12 | 0xA0..=0xA5 | 0x5B | 0x5C) {
            return SettingsCommand::None;
        }
        let binding = HotkeyBinding {
            ctrl,
            alt,
            shift,
            win,
            vk,
        }
        .to_string();
        match field {
            HotkeyField::CaptureRegion => self.draft.hotkeys.capture_region = binding.clone(),
            HotkeyField::CaptureRegionAlt => {
                self.draft.hotkeys.capture_region_alt = binding.clone()
            }
            HotkeyField::CaptureFullscreen => {
                self.draft.hotkeys.capture_fullscreen = binding.clone()
            }
            HotkeyField::CaptureWindow => self.draft.hotkeys.capture_window = binding.clone(),
            HotkeyField::PinClipboard => self.draft.hotkeys.pin_clipboard = binding.clone(),
        }
        self.recording_hotkey = None;
        self.status_msg = format!("Set hotkey to {binding} · Click Apply & Save");
        SettingsCommand::Redraw
    }

    fn update_slider_from_x(&mut self, field: SliderField, track: Rect, x: i32) {
        let t = ((x - track.x) as f32 / (track.w.max(1) as f32)).clamp(0.0, 1.0);
        match field {
            SliderField::DimOpacity => {
                self.draft.theme.dim_opacity = (t * 90.0).round() as u8;
                self.draft.theme_preset = ThemePreset::Custom;
            }
            SliderField::BorderWidth => {
                self.draft.theme.border_width = (1.0 + t * 3.0).round() as u8;
                self.draft.theme_preset = ThemePreset::Custom;
            }
            SliderField::ToolbarScale => {
                self.draft.theme.toolbar_scale = ((0.85 + t * 0.65) * 20.0).round() / 20.0;
            }
            SliderField::MagnifierZoom => {
                self.draft.workflow.magnifier_zoom = (4.0 + t * 12.0).round() as u8;
            }
            SliderField::JpegQuality => {
                self.draft.output.jpeg_quality = (10.0 + t * 90.0).round() as u8;
            }
            SliderField::StrokeWidth => {
                self.draft.tools.stroke_width = (1.0 + t * 23.0).round();
            }
            SliderField::FontSize => {
                self.draft.tools.font_size = (12.0 + t * 44.0).round();
            }
            SliderField::PixelateSize => {
                self.draft.tools.pixelate_size = (4.0 + t * 36.0).round() as u32;
            }
        }
    }

    fn slider_fraction(&self, field: SliderField) -> f32 {
        match field {
            SliderField::DimOpacity => self.draft.theme.dim_opacity as f32 / 90.0,
            SliderField::BorderWidth => (self.draft.theme.border_width as f32 - 1.0) / 3.0,
            SliderField::ToolbarScale => (self.draft.theme.toolbar_scale - 0.85) / 0.65,
            SliderField::MagnifierZoom => (self.draft.workflow.magnifier_zoom as f32 - 4.0) / 12.0,
            SliderField::JpegQuality => (self.draft.output.jpeg_quality as f32 - 10.0) / 90.0,
            SliderField::StrokeWidth => (self.draft.tools.stroke_width - 1.0) / 23.0,
            SliderField::FontSize => (self.draft.tools.font_size - 12.0) / 44.0,
            SliderField::PixelateSize => (self.draft.tools.pixelate_size as f32 - 4.0) / 36.0,
        }
        .clamp(0.0, 1.0)
    }

    fn hit_test(&self, p: Point) -> Option<ControlId> {
        self.controls.iter().find(|c| c.rect.contains(p)).map(|c| c.id)
    }

    pub fn rebuild_layout(&mut self) {
        self.controls.clear();
        let content_w = self.width - CONTENT_X - 24;
        let inner_x = CONTENT_X + CARD_PAD;
        let inner_w = content_w - CARD_PAD * 2;

        // Sidebar navigation tabs
        let mut ty = 88;
        for tab in SettingsTab::ALL {
            self.controls.push(ControlHit {
                id: ControlId::Tab(tab),
                rect: Rect::new(12, ty, SIDEBAR_W - 24, 40),
            });
            ty += 46;
        }

        // Top-right Quick Capture cluster
        let qy = 17;
        let qh = 34;
        let right = self.width - 24;
        let pin_w = 58;
        let win_w = 78;
        let full_w = 94;
        let reg_w = 144;
        let qgap = 8;
        let pin_x = right - pin_w;
        let win_x = pin_x - qgap - win_w;
        let full_x = win_x - qgap - full_w;
        let reg_x = full_x - qgap - reg_w;
        self.controls.push(ControlHit {
            id: ControlId::TriggerRegionCapture,
            rect: Rect::new(reg_x, qy, reg_w, qh),
        });
        self.controls.push(ControlHit {
            id: ControlId::TriggerFullscreenCapture,
            rect: Rect::new(full_x, qy, full_w, qh),
        });
        self.controls.push(ControlHit {
            id: ControlId::TriggerWindowCapture,
            rect: Rect::new(win_x, qy, win_w, qh),
        });
        self.controls.push(ControlHit {
            id: ControlId::TriggerPinClipboard,
            rect: Rect::new(pin_x, qy, pin_w, qh),
        });

        // Footer bar actions
        let fy = self.height - FOOTER_H + 13;
        self.controls.push(ControlHit {
            id: ControlId::OpenConfigFile,
            rect: Rect::new(16, fy, 134, 34),
        });
        self.controls.push(ControlHit {
            id: ControlId::HideToTray,
            rect: Rect::new(158, fy, 108, 34),
        });
        self.controls.push(ControlHit {
            id: ControlId::QuitApp,
            rect: Rect::new(274, fy, 88, 34),
        });
        self.controls.push(ControlHit {
            id: ControlId::ResetDefaults,
            rect: Rect::new(self.width - 280, fy, 122, 34),
        });
        self.controls.push(ControlHit {
            id: ControlId::ApplyAndSave,
            rect: Rect::new(self.width - 150, fy, 134, 34),
        });

        match self.active_tab {
            SettingsTab::Appearance => {
                // Card 1: Theme Presets (y: 84..224)
                let gap = 10;
                let card_w = (inner_w - gap * 2) / 3;
                for (i, preset) in ThemePreset::PRESETS.iter().enumerate() {
                    let col = (i as i32) % 3;
                    let row = (i as i32) / 3;
                    self.controls.push(ControlHit {
                        id: ControlId::Preset(*preset),
                        rect: Rect::new(inner_x + col * (card_w + gap), 118 + row * 50, card_w, 42),
                    });
                }

                // Card 2: Overlay & Selection (y: 238..444)
                let slider_x = inner_x + 168;
                let slider_w = inner_w - 168;
                self.controls.push(ControlHit {
                    id: ControlId::Slider(SliderField::DimOpacity),
                    rect: Rect::new(slider_x, 272, slider_w, 26),
                });
                self.controls.push(ControlHit {
                    id: ControlId::Slider(SliderField::BorderWidth),
                    rect: Rect::new(slider_x, 308, slider_w, 26),
                });
                self.controls.push(ControlHit {
                    id: ControlId::Slider(SliderField::ToolbarScale),
                    rect: Rect::new(slider_x, 344, slider_w, 26),
                });

                // Segmented border style control
                let seg_w = 276;
                let seg_pad = 3;
                let item_w = (seg_w - seg_pad * 2) / 3;
                for (i, st) in BorderStyle::ALL.iter().enumerate() {
                    self.controls.push(ControlHit {
                        id: ControlId::BorderStyle(*st),
                        rect: Rect::new(slider_x + seg_pad + (i as i32) * item_w, 384, item_w, 28),
                    });
                }

                // Accent color picker button (fits swatch + hex cleanly with zero overflow)
                self.controls.push(ControlHit {
                    id: ControlId::PickAccentColor,
                    rect: Rect::new(slider_x + seg_w + 14, 381, inner_w - 168 - seg_w - 14, 34),
                });
            }
            SettingsTab::Hotkeys => {
                let row_h = 64;
                for (i, f) in HotkeyField::ALL.iter().enumerate() {
                    let ry = 120 + (i as i32) * row_h;
                    self.controls.push(ControlHit {
                        id: ControlId::HotkeyBox(*f),
                        rect: Rect::new(inner_x + inner_w - 236, ry + 6, 236, 38),
                    });
                }
            }
            SettingsTab::Workflow => {
                // Card 1: Capture & Behavior toggles (y: 84..294)
                let col_gap = 12;
                let tw = (inner_w - col_gap) / 2;
                for (i, t) in ToggleField::ALL.iter().enumerate() {
                    let col = (i as i32) % 2;
                    let row = (i as i32) / 2;
                    self.controls.push(ControlHit {
                        id: ControlId::Toggle(*t),
                        rect: Rect::new(inner_x + col * (tw + col_gap), 118 + row * 44, tw, 36),
                    });
                }

                // Card 2: Magnifier & Actions (y: 308..532)
                let ctrl_x = inner_x + 178;
                let ctrl_w = inner_w - 178;
                self.controls.push(ControlHit {
                    id: ControlId::Slider(SliderField::MagnifierZoom),
                    rect: Rect::new(ctrl_x, 346, ctrl_w, 26),
                });

                let seg_pad = 3;
                let enter_iw = (ctrl_w - seg_pad * 2) / 3;
                for (i, act) in EnterAction::ALL.iter().enumerate() {
                    self.controls.push(ControlHit {
                        id: ControlId::EnterAction(*act),
                        rect: Rect::new(ctrl_x + seg_pad + (i as i32) * enter_iw, 396, enter_iw, 30),
                    });
                }

                let color_iw = (ctrl_w - seg_pad * 2) / 3;
                for (i, cf) in ColorFormat::ALL.iter().enumerate() {
                    self.controls.push(ControlHit {
                        id: ControlId::ColorFormat(*cf),
                        rect: Rect::new(ctrl_x + seg_pad + (i as i32) * color_iw, 450, color_iw, 30),
                    });
                }
            }
            SettingsTab::Output => {
                // Card 1: Image Format & Compression (y: 84..228)
                let gap = 10;
                let fw = (inner_w - gap * 2) / 3;
                for (i, fmt) in ImageFormatKind::ALL.iter().enumerate() {
                    self.controls.push(ControlHit {
                        id: ControlId::ImageFormat(*fmt),
                        rect: Rect::new(inner_x + (i as i32) * (fw + gap), 118, fw, 44),
                    });
                }
                self.controls.push(ControlHit {
                    id: ControlId::Slider(SliderField::JpegQuality),
                    rect: Rect::new(inner_x + 168, 180, inner_w - 168, 26),
                });

                // Card 2: File Naming & Destination (y: 242..532)
                let pgap = 10;
                let pw = (inner_w - pgap) / 2;
                for i in 0..4 {
                    let col = (i as i32) % 2;
                    let row = (i as i32) / 2;
                    self.controls.push(ControlHit {
                        id: ControlId::FilenamePatternPreset(i),
                        rect: Rect::new(inner_x + col * (pw + pgap), 278 + row * 48, pw, 40),
                    });
                }
                self.controls.push(ControlHit {
                    id: ControlId::OpenScreenshotsDir,
                    rect: Rect::new(inner_x + inner_w - 208, 466, 208, 36),
                });
            }
            SettingsTab::Tools => {
                // Card 1: Default Initial Tool (y: 84..250) — 5 columns x 3 rows
                let cols = 5i32;
                let gap = 8;
                let tw = (inner_w - (cols - 1) * gap) / cols;
                for (i, tool) in ToolKind::ALL.iter().enumerate() {
                    let col = (i as i32) % cols;
                    let row = (i as i32) / cols;
                    self.controls.push(ControlHit {
                        id: ControlId::DefaultTool(*tool),
                        rect: Rect::new(inner_x + col * (tw + gap), 118 + row * 40, tw, 32),
                    });
                }

                // Card 2: Default Sizing (y: 264..414)
                let sx = inner_x + 168;
                let sw_total = inner_w - 168;
                self.controls.push(ControlHit {
                    id: ControlId::Slider(SliderField::StrokeWidth),
                    rect: Rect::new(sx, 298, sw_total, 26),
                });
                self.controls.push(ControlHit {
                    id: ControlId::Slider(SliderField::FontSize),
                    rect: Rect::new(sx, 336, sw_total, 26),
                });
                self.controls.push(ControlHit {
                    id: ControlId::Slider(SliderField::PixelateSize),
                    rect: Rect::new(sx, 374, sw_total, 26),
                });

                // Card 3: Color Palette (y: 428..532)
                let sw = 36;
                let sgap = 9;
                for i in 0..self.draft.tools.palette.len().min(10) {
                    self.controls.push(ControlHit {
                        id: ControlId::PaletteSwatch(i),
                        rect: Rect::new(inner_x + (i as i32) * (sw + sgap), 468, sw, sw),
                    });
                }
                self.controls.push(ControlHit {
                    id: ControlId::ResetPalette,
                    rect: Rect::new(inner_x + inner_w - 128, 469, 128, 34),
                });
            }
        }
    }

    /// Renders the Control Hub at `1.0x` logical pixel scale (used by unit tests).
    pub fn render(&self, canvas: &mut Canvas, font: &FontRenderer, portable: bool) {
        self.render_scaled(canvas, font, portable, 1.0);
    }

    /// Renders the Control Hub natively at the given DPI scale factor for razor-sharp HiDPI text.
    pub fn render_scaled(
        &self,
        canvas: &mut Canvas,
        font: &FontRenderer,
        portable: bool,
        dpi_scale: f32,
    ) {
        let s = UiScale(dpi_scale.max(0.5));
        let accent = self.draft.theme.accent_color;
        let accent_soft = accent.with_alpha(44);
        let accent_border = accent.with_alpha(128);
        let content_w = self.width - CONTENT_X - 24;
        let inner_x = CONTENT_X + CARD_PAD;
        let inner_w = content_w - CARD_PAD * 2;

        // 1. Structural chrome surfaces
        canvas.clear(BG_WINDOW);
        canvas.fill_rect(s.rect(Rect::new(0, 0, SIDEBAR_W, self.height - FOOTER_H)), BG_SIDEBAR);
        canvas.fill_rect(
            s.rect(Rect::new(SIDEBAR_W, 0, self.width - SIDEBAR_W, HEADER_H)),
            BG_HEADER,
        );
        canvas.fill_rect(
            s.rect(Rect::new(0, self.height - FOOTER_H, self.width, FOOTER_H)),
            BG_FOOTER,
        );
        // Subtle 1px structural dividers
        canvas.fill_rect(s.rect(Rect::new(SIDEBAR_W, 0, 1, self.height - FOOTER_H)), BORDER_SUBTLE);
        canvas.fill_rect(s.rect(Rect::new(SIDEBAR_W, HEADER_H, self.width - SIDEBAR_W, 1)), BORDER_SUBTLE);
        canvas.fill_rect(s.rect(Rect::new(0, self.height - FOOTER_H, self.width, 1)), BORDER_SUBTLE);
        canvas.fill_rect(s.rect(Rect::new(14, 72, SIDEBAR_W - 28, 1)), BORDER_SUBTLE);

        // 2. Sidebar Brand Header
        let logo_box = s.rect(Rect::new(16, 17, 36, 36));
        canvas.fill_rounded_rect(logo_box, s.f(9.0), accent);
        draw_icon(
            canvas,
            IconKind::BrandLogo,
            logo_box.center(),
            s.px(24),
            accent.contrasting_fg(),
        );
        font.draw_text_left_in_rect(
            canvas,
            s.rect(Rect::new(62, 16, 140, 22)),
            0,
            "SnapLite",
            s.f(BRAND_SIZE),
            TextStyle::Semibold,
            TEXT_PRIMARY,
        );
        font.draw_text_left_in_rect(
            canvas,
            s.rect(Rect::new(62, 39, 140, 16)),
            0,
            "v0.1 · Native Rust",
            s.f(CAPTION_SIZE),
            TextStyle::Regular,
            TEXT_MUTED,
        );

        // 3. Top Header Title & Subtitle
        let header_text_w = (self.width - 24 - (144 + 8 + 94 + 8 + 78 + 8 + 58) - CONTENT_X - 18).max(160);
        font.draw_text_left_in_rect(
            canvas,
            s.rect(Rect::new(CONTENT_X, 14, header_text_w, 26)),
            0,
            self.active_tab.title(),
            s.f(PAGE_TITLE_SIZE),
            TextStyle::Semibold,
            TEXT_PRIMARY,
        );
        font.draw_text_left_in_rect(
            canvas,
            s.rect(Rect::new(CONTENT_X, 40, header_text_w, 18)),
            0,
            &font.fit_label_styled(
                self.active_tab.subtitle(),
                s.f(PAGE_SUBTITLE_SIZE),
                s.px(header_text_w),
                TextStyle::Regular,
            ),
            s.f(PAGE_SUBTITLE_SIZE),
            TextStyle::Regular,
            TEXT_MUTED,
        );

        // 4. Sidebar Bottom Status Card
        let status_card = s.rect(Rect::new(12, self.height - FOOTER_H - 102, SIDEBAR_W - 24, 90));
        draw_card_surface(canvas, status_card, s.f(10.0), Color::rgb(26, 31, 46), BORDER_SUBTLE);
        canvas.draw_circle(
            s.pt(Point::new(28, self.height - FOOTER_H - 82)),
            s.f(4.0),
            true,
            1.0,
            STATUS_GREEN,
        );
        font.draw_text_left_in_rect(
            canvas,
            s.rect(Rect::new(38, self.height - FOOTER_H - 92, 148, 20)),
            0,
            "Ready in Tray",
            s.f(12.5),
            TextStyle::Semibold,
            TEXT_PRIMARY,
        );
        draw_keycap_chip(
            canvas,
            font,
            s.rect(Rect::new(22, self.height - FOOTER_H - 64, SIDEBAR_W - 44, 22)),
            &self.draft.hotkeys.capture_region,
            s,
        );
        draw_keycap_chip(
            canvas,
            font,
            s.rect(Rect::new(22, self.height - FOOTER_H - 37, SIDEBAR_W - 44, 22)),
            &self.draft.hotkeys.capture_region_alt,
            s,
        );

        // 5. Tab Content Card Backgrounds & Section Headers
        match self.active_tab {
            SettingsTab::Appearance => {
                draw_section_card(
                    canvas,
                    font,
                    Rect::new(CONTENT_X, 84, content_w, 142),
                    "THEME PRESETS",
                    s,
                );
                draw_section_card(
                    canvas,
                    font,
                    Rect::new(CONTENT_X, 238, content_w, 194),
                    "OVERLAY & SELECTION",
                    s,
                );
                draw_section_card(
                    canvas,
                    font,
                    Rect::new(CONTENT_X, 444, content_w, 102),
                    "LIVE PREVIEW",
                    s,
                );

                // Segmented control background tray for Border Style
                let slider_x = inner_x + 168;
                let seg_bg = s.rect(Rect::new(slider_x, 381, 276, 34));
                canvas.fill_rounded_rect(seg_bg, s.f(8.0), BG_SEGMENT);
                canvas.stroke_rounded_rect(seg_bg, s.f(8.0), s.f(1.0).max(1.0), BORDER_SUBTLE);

                // Row label for Border Style
                font.draw_text_left_in_rect(
                    canvas,
                    s.rect(Rect::new(inner_x, 381, 160, 34)),
                    0,
                    "Selection Border",
                    s.f(BODY_SIZE),
                    TextStyle::Regular,
                    TEXT_SECONDARY,
                );

                // Mini live preview viewport
                self.draw_theme_live_preview(
                    canvas,
                    font,
                    s.rect(Rect::new(inner_x, 476, inner_w, 56)),
                    accent,
                    s,
                );
            }
            SettingsTab::Hotkeys => {
                draw_section_card(
                    canvas,
                    font,
                    Rect::new(CONTENT_X, 84, content_w, 366),
                    "GLOBAL SHORTCUTS",
                    s,
                );
                for (i, field) in HotkeyField::ALL.iter().enumerate() {
                    let ry = 120 + (i as i32) * 64;
                    if i > 0 {
                        canvas.fill_rect(
                            s.rect(Rect::new(inner_x, ry - 4, inner_w, 1)),
                            Color::rgba(255, 255, 255, 14),
                        );
                    }
                    let (label, desc) = field.meta();
                    font.draw_text_left_in_rect(
                        canvas,
                        s.rect(Rect::new(inner_x, ry + 6, inner_w - 252, 20)),
                        0,
                        label,
                        s.f(BODY_SIZE),
                        TextStyle::Semibold,
                        TEXT_PRIMARY,
                    );
                    font.draw_text_left_in_rect(
                        canvas,
                        s.rect(Rect::new(inner_x, ry + 26, inner_w - 252, 18)),
                        0,
                        desc,
                        s.f(CAPTION_SIZE),
                        TextStyle::Regular,
                        TEXT_MUTED,
                    );
                }

                // Accent callout banner
                let callout = s.rect(Rect::new(CONTENT_X, 464, content_w, 68));
                canvas.fill_rounded_rect(callout, s.f(10.0), accent.with_alpha(24));
                canvas.stroke_rounded_rect(callout, s.f(10.0), s.f(1.0).max(1.0), accent.with_alpha(80));
                canvas.fill_rounded_rect(
                    s.rect(Rect::new(CONTENT_X + 12, 478, 3, 40)),
                    s.f(1.5),
                    accent,
                );
                font.draw_text_left_in_rect(
                    canvas,
                    s.rect(Rect::new(CONTENT_X + 26, 475, content_w - 40, 20)),
                    0,
                    "OS-Reserved Hotkey Support",
                    s.f(BODY_SM_SIZE),
                    TextStyle::Semibold,
                    TEXT_PRIMARY,
                );
                font.draw_text_left_in_rect(
                    canvas,
                    s.rect(Rect::new(CONTENT_X + 26, 497, content_w - 40, 20)),
                    0,
                    "Bindings like Win+Shift+S or PrintScreen use a low-level hook fallback automatically.",
                    s.f(CAPTION_SIZE),
                    TextStyle::Regular,
                    TEXT_SECONDARY,
                );
            }
            SettingsTab::Workflow => {
                draw_section_card(
                    canvas,
                    font,
                    Rect::new(CONTENT_X, 84, content_w, 214),
                    "CAPTURE & BEHAVIOR",
                    s,
                );
                draw_section_card(
                    canvas,
                    font,
                    Rect::new(CONTENT_X, 312, content_w, 200),
                    "MAGNIFIER & DEFAULT ACTIONS",
                    s,
                );

                let ctrl_x = inner_x + 178;
                let ctrl_w = inner_w - 178;

                font.draw_text_left_in_rect(
                    canvas,
                    s.rect(Rect::new(inner_x, 393, 170, 36)),
                    0,
                    "Enter Key Action",
                    s.f(BODY_SIZE),
                    TextStyle::Regular,
                    TEXT_SECONDARY,
                );
                let seg_enter = s.rect(Rect::new(ctrl_x, 393, ctrl_w, 36));
                canvas.fill_rounded_rect(seg_enter, s.f(8.0), BG_SEGMENT);
                canvas.stroke_rounded_rect(seg_enter, s.f(8.0), s.f(1.0).max(1.0), BORDER_SUBTLE);

                font.draw_text_left_in_rect(
                    canvas,
                    s.rect(Rect::new(inner_x, 447, 170, 36)),
                    0,
                    "Eyedropper Format",
                    s.f(BODY_SIZE),
                    TextStyle::Regular,
                    TEXT_SECONDARY,
                );
                let seg_fmt = s.rect(Rect::new(ctrl_x, 447, ctrl_w, 36));
                canvas.fill_rounded_rect(seg_fmt, s.f(8.0), BG_SEGMENT);
                canvas.stroke_rounded_rect(seg_fmt, s.f(8.0), s.f(1.0).max(1.0), BORDER_SUBTLE);
            }
            SettingsTab::Output => {
                draw_section_card(
                    canvas,
                    font,
                    Rect::new(CONTENT_X, 84, content_w, 144),
                    "IMAGE FORMAT & COMPRESSION",
                    s,
                );
                draw_section_card(
                    canvas,
                    font,
                    Rect::new(CONTENT_X, 242, content_w, 282),
                    "FILE NAMING & DESTINATION",
                    s,
                );

                let sample = expand_filename_pattern(
                    &self.draft.output.filename_pattern,
                    LocalTimestamp::now(),
                    1920,
                    1080,
                    1,
                );
                let ext = self.draft.output.default_format.ext();
                let dir = self.draft.resolve_save_dir(portable);

                let prev_box = s.rect(Rect::new(inner_x, 384, inner_w, 60));
                canvas.fill_rounded_rect(prev_box, s.f(8.0), BG_SEGMENT);
                canvas.stroke_rounded_rect(prev_box, s.f(8.0), s.f(1.0).max(1.0), BORDER_SUBTLE);

                font.draw_text_left_in_rect(
                    canvas,
                    s.rect(Rect::new(inner_x + 12, 392, 84, 20)),
                    0,
                    "EXAMPLE",
                    s.f(10.5),
                    TextStyle::Semibold,
                    TEXT_MUTED,
                );
                let sample_str = format!("{sample}.{ext}");
                font.draw_text_left_in_rect(
                    canvas,
                    s.rect(Rect::new(inner_x + 86, 392, inner_w - 102, 20)),
                    0,
                    &font.fit_label_styled(&sample_str, s.f(BODY_SM_SIZE), s.px(inner_w - 102), TextStyle::Mono),
                    s.f(BODY_SM_SIZE),
                    TextStyle::Mono,
                    accent,
                );
                font.draw_text_left_in_rect(
                    canvas,
                    s.rect(Rect::new(inner_x + 12, 416, 84, 20)),
                    0,
                    "FOLDER",
                    s.f(10.5),
                    TextStyle::Semibold,
                    TEXT_MUTED,
                );
                let dir_str = dir.display().to_string();
                font.draw_text_left_in_rect(
                    canvas,
                    s.rect(Rect::new(inner_x + 86, 416, inner_w - 102, 20)),
                    0,
                    &font.fit_label_styled(&dir_str, s.f(CAPTION_SIZE), s.px(inner_w - 102), TextStyle::Mono),
                    s.f(CAPTION_SIZE),
                    TextStyle::Mono,
                    TEXT_SECONDARY,
                );
            }
            SettingsTab::Tools => {
                draw_section_card(
                    canvas,
                    font,
                    Rect::new(CONTENT_X, 84, content_w, 166),
                    "DEFAULT INITIAL TOOL",
                    s,
                );
                draw_section_card(
                    canvas,
                    font,
                    Rect::new(CONTENT_X, 264, content_w, 150),
                    "DEFAULT SIZING",
                    s,
                );
                draw_section_card(
                    canvas,
                    font,
                    Rect::new(CONTENT_X, 428, content_w, 96),
                    "COLOR PALETTE (CLICK ANY SWATCH TO EDIT)",
                    s,
                );
            }
        }

        // 6. Interactive Controls
        for hit in &self.controls {
            let is_hover = self.hovered == Some(hit.id);
            let r = s.rect(hit.rect);
            match hit.id {
                ControlId::Tab(tab) => {
                    let active = self.active_tab == tab;
                    if active {
                        canvas.fill_rounded_rect(r, s.f(8.0), accent_soft);
                        canvas.stroke_rounded_rect(r, s.f(8.0), s.f(1.0).max(1.0), accent_border);
                        let indicator = s.rect(Rect::new(
                            hit.rect.x + 4,
                            hit.rect.y + 10,
                            3,
                            hit.rect.h - 20,
                        ));
                        canvas.fill_rounded_rect(indicator, s.f(1.5), accent);
                    } else if is_hover {
                        canvas.fill_rounded_rect(r, s.f(8.0), Color::rgb(29, 36, 52));
                    }
                    let fg = if active { TEXT_PRIMARY } else { TEXT_SECONDARY };
                    let icon_col = if active { accent } else { TEXT_MUTED };
                    let ic_center = Point::new(r.x + s.px(22), r.center().y);
                    draw_icon(canvas, tab.icon(), ic_center, s.px(18), icon_col);
                    font.draw_text_left_in_rect(
                        canvas,
                        r,
                        s.px(40),
                        tab.title(),
                        s.f(BODY_SIZE),
                        if active { TextStyle::Semibold } else { TextStyle::Regular },
                        fg,
                    );
                }
                ControlId::Preset(preset) => {
                    let active = self.draft.theme_preset == preset;
                    let pt = ThemeConfig::for_preset(preset);
                    let bg = if active {
                        accent.with_alpha(30)
                    } else if is_hover {
                        BG_CONTROL_HOVER
                    } else {
                        BG_CONTROL
                    };
                    canvas.fill_rounded_rect(r, s.f(8.0), bg);
                    canvas.stroke_rounded_rect(
                        r,
                        s.f(8.0),
                        if active { s.f(1.8) } else { s.f(1.0).max(1.0) },
                        if active { accent } else if is_hover { BORDER_STRONG } else { BORDER_CONTROL },
                    );
                    // Mini dual-tone theme swatch preview
                    let sw_r = s.rect(Rect::new(hit.rect.x + 10, hit.rect.y + 9, 28, 24));
                    canvas.fill_rounded_rect(sw_r, s.f(5.0), pt.toolbar_bg.with_alpha(255));
                    canvas.stroke_rounded_rect(sw_r, s.f(5.0), s.f(1.0).max(1.0), pt.toolbar_border);
                    canvas.draw_circle(sw_r.center(), s.f(5.5), true, 1.0, pt.accent_color);

                    let name = font.fit_label_styled(
                        preset.name(),
                        s.f(BODY_SM_SIZE),
                        r.w - s.px(52),
                        TextStyle::Semibold,
                    );
                    font.draw_text_left_in_rect(
                        canvas,
                        r,
                        s.px(46),
                        &name,
                        s.f(BODY_SM_SIZE),
                        if active { TextStyle::Semibold } else { TextStyle::Regular },
                        TEXT_PRIMARY,
                    );
                }
                ControlId::BorderStyle(st) => {
                    let active = self.draft.theme.border_style == st;
                    draw_segmented_item(canvas, font, r, st.name(), active, is_hover, accent, s);
                }
                ControlId::PickAccentColor => {
                    let bg = if is_hover { BG_CONTROL_HOVER } else { BG_CONTROL };
                    canvas.fill_rounded_rect(r, s.f(8.0), bg);
                    canvas.stroke_rounded_rect(
                        r,
                        s.f(8.0),
                        s.f(1.0).max(1.0),
                        if is_hover { BORDER_STRONG } else { BORDER_CONTROL },
                    );
                    let sw = s.rect(Rect::new(hit.rect.x + 9, hit.rect.y + 8, 18, 18));
                    canvas.fill_rounded_rect(sw, s.f(4.0), accent);
                    canvas.stroke_rounded_rect(sw, s.f(4.0), s.f(1.0).max(1.0), Color::rgba(255, 255, 255, 90));
                    let hex = accent.to_hex_rgb();
                    font.draw_text_left_in_rect(
                        canvas,
                        Rect::new(sw.right() + s.px(10), r.y, (r.right() - sw.right() - s.px(16)).max(40), r.h),
                        0,
                        &hex,
                        s.f(BODY_SM_SIZE),
                        TextStyle::Mono,
                        TEXT_PRIMARY,
                    );
                }
                ControlId::HotkeyBox(field) => {
                    let recording = self.recording_hotkey == Some(field);
                    let val = match field {
                        HotkeyField::CaptureRegion => &self.draft.hotkeys.capture_region,
                        HotkeyField::CaptureRegionAlt => &self.draft.hotkeys.capture_region_alt,
                        HotkeyField::CaptureFullscreen => &self.draft.hotkeys.capture_fullscreen,
                        HotkeyField::CaptureWindow => &self.draft.hotkeys.capture_window,
                        HotkeyField::PinClipboard => &self.draft.hotkeys.pin_clipboard,
                    };
                    let bg = if recording {
                        accent.with_alpha(28)
                    } else if is_hover {
                        BG_CONTROL_HOVER
                    } else {
                        BG_SEGMENT
                    };
                    canvas.fill_rounded_rect(r, s.f(8.0), bg);
                    canvas.stroke_rounded_rect(
                        r,
                        s.f(8.0),
                        if recording { s.f(1.8) } else { s.f(1.0).max(1.0) },
                        if recording {
                            accent
                        } else if is_hover {
                            BORDER_STRONG
                        } else {
                            BORDER_CONTROL
                        },
                    );
                    let display = if recording {
                        "Press shortcut… (Esc)".to_string()
                    } else {
                        val.clone()
                    };
                    let style = if recording { TextStyle::Semibold } else { TextStyle::Mono };
                    let fg = if recording { accent } else { TEXT_PRIMARY };
                    font.draw_text_centered_in_rect(
                        canvas,
                        r,
                        &font.fit_label_styled(&display, s.f(BODY_SM_SIZE), r.w - s.px(16), style),
                        s.f(BODY_SM_SIZE),
                        style,
                        fg,
                    );
                }
                ControlId::Toggle(field) => {
                    let val = match field {
                        ToggleField::WindowSnap => self.draft.workflow.window_snap,
                        ToggleField::ShowMagnifier => self.draft.workflow.show_magnifier,
                        ToggleField::AutoCopyOnSelect => self.draft.workflow.auto_copy_on_select,
                        ToggleField::AutoSaveOnCopy => self.draft.workflow.auto_save_on_copy,
                        ToggleField::CaptureCursor => self.draft.workflow.capture_cursor,
                        ToggleField::ShowNotifications => self.draft.workflow.show_notifications,
                        ToggleField::StartWithWindows => self.draft.workflow.start_with_windows,
                    };
                    draw_toggle_card(canvas, font, r, field.label(), val, is_hover, accent, s);
                }
                ControlId::EnterAction(act) => {
                    let label = match act {
                        EnterAction::CopyAndClose => "Copy & Close",
                        EnterAction::QuickSaveAndClose => "Quick Save",
                        EnterAction::CopyAndQuickSave => "Copy + Save",
                    };
                    let active = self.draft.workflow.enter_action == act;
                    draw_segmented_item(canvas, font, r, label, active, is_hover, accent, s);
                }
                ControlId::ColorFormat(cf) => {
                    let label = match cf {
                        ColorFormat::Hex => "HEX",
                        ColorFormat::Rgb => "RGB",
                        ColorFormat::Hsl => "HSL",
                    };
                    let active = self.draft.workflow.color_format == cf;
                    draw_segmented_item(canvas, font, r, label, active, is_hover, accent, s);
                }
                ControlId::ImageFormat(fmt) => {
                    let (title, sub) = match fmt {
                        ImageFormatKind::Png => ("PNG", "Lossless quality"),
                        ImageFormatKind::Jpeg => ("JPEG", "Compact file size"),
                        ImageFormatKind::Bmp => ("BMP", "Uncompressed raw"),
                    };
                    let active = self.draft.output.default_format == fmt;
                    let bg = if active {
                        accent.with_alpha(32)
                    } else if is_hover {
                        BG_CONTROL_HOVER
                    } else {
                        BG_CONTROL
                    };
                    canvas.fill_rounded_rect(r, s.f(8.0), bg);
                    canvas.stroke_rounded_rect(
                        r,
                        s.f(8.0),
                        if active { s.f(1.8) } else { s.f(1.0).max(1.0) },
                        if active { accent } else if is_hover { BORDER_STRONG } else { BORDER_CONTROL },
                    );
                    font.draw_text_left_in_rect(
                        canvas,
                        s.rect(Rect::new(hit.rect.x + 12, hit.rect.y + 5, hit.rect.w - 24, 18)),
                        0,
                        title,
                        s.f(BODY_SIZE),
                        TextStyle::Semibold,
                        if active { accent } else { TEXT_PRIMARY },
                    );
                    font.draw_text_left_in_rect(
                        canvas,
                        s.rect(Rect::new(hit.rect.x + 12, hit.rect.y + 23, hit.rect.w - 24, 16)),
                        0,
                        sub,
                        s.f(CAPTION_SIZE),
                        TextStyle::Regular,
                        TEXT_MUTED,
                    );
                }
                ControlId::FilenamePatternPreset(idx) => {
                    let presets = filename_pattern_presets();
                    if let Some(&(name, pat)) = presets.get(idx) {
                        let active = self.draft.output.filename_pattern == pat;
                        let bg = if active {
                            accent.with_alpha(30)
                        } else if is_hover {
                            BG_CONTROL_HOVER
                        } else {
                            BG_CONTROL
                        };
                        canvas.fill_rounded_rect(r, s.f(8.0), bg);
                        canvas.stroke_rounded_rect(
                            r,
                            s.f(8.0),
                            if active { s.f(1.6) } else { s.f(1.0).max(1.0) },
                            if active { accent } else if is_hover { BORDER_STRONG } else { BORDER_CONTROL },
                        );
                        font.draw_text_left_in_rect(
                            canvas,
                            s.rect(Rect::new(hit.rect.x + 12, hit.rect.y + 4, hit.rect.w - 24, 17)),
                            0,
                            name,
                            s.f(BODY_SM_SIZE),
                            TextStyle::Semibold,
                            TEXT_PRIMARY,
                        );
                        font.draw_text_left_in_rect(
                            canvas,
                            s.rect(Rect::new(hit.rect.x + 12, hit.rect.y + 20, hit.rect.w - 24, 16)),
                            0,
                            &font.fit_label_styled(pat, s.f(10.5), s.px(hit.rect.w - 24), TextStyle::Mono),
                            s.f(10.5),
                            TextStyle::Mono,
                            TEXT_MUTED,
                        );
                    }
                }
                ControlId::DefaultTool(tool) => {
                    let active = self.draft.tools.default_tool == tool;
                    let bg = if active {
                        accent
                    } else if is_hover {
                        BG_CONTROL_HOVER
                    } else {
                        BG_CONTROL
                    };
                    canvas.fill_rounded_rect(r, s.f(7.0), bg);
                    canvas.stroke_rounded_rect(
                        r,
                        s.f(7.0),
                        s.f(1.0).max(1.0),
                        if active { accent } else if is_hover { BORDER_STRONG } else { BORDER_CONTROL },
                    );
                    let fg = if active { accent.contrasting_fg() } else { TEXT_PRIMARY };
                    draw_icon(
                        canvas,
                        IconKind::Tool(tool),
                        Point::new(r.x + s.px(16), r.center().y),
                        s.px(15),
                        fg,
                    );
                    font.draw_text_left_in_rect(
                        canvas,
                        r,
                        s.px(30),
                        short_tool_label(tool),
                        s.f(12.5),
                        if active { TextStyle::Semibold } else { TextStyle::Regular },
                        fg,
                    );
                }
                ControlId::PaletteSwatch(idx) => {
                    if let Some(&c) = self.draft.tools.palette.get(idx) {
                        if is_hover {
                            canvas.fill_rounded_rect(r.expand(s.px(2)), s.f(8.0), Color::rgba(255, 255, 255, 190));
                        }
                        canvas.fill_rounded_rect(r, s.f(7.0), c);
                        canvas.stroke_rounded_rect(
                            r,
                            s.f(7.0),
                            s.f(1.0).max(1.0),
                            if is_hover { Color::WHITE } else { Color::rgba(255, 255, 255, 55) },
                        );
                    }
                }
                ControlId::ResetPalette => {
                    draw_button(canvas, font, r, "Reset Palette", ButtonVariant::Secondary, is_hover, accent, None, s);
                }
                ControlId::Slider(field) => {
                    let (label, val_str) = match field {
                        SliderField::DimOpacity => ("Backdrop Dim", format!("{}%", self.draft.theme.dim_opacity)),
                        SliderField::BorderWidth => ("Border Width", format!("{}px", self.draft.theme.border_width)),
                        SliderField::ToolbarScale => ("Toolbar Scale", format!("{:.0}%", self.draft.theme.toolbar_scale * 100.0)),
                        SliderField::MagnifierZoom => ("Magnifier Zoom", format!("{}x", self.draft.workflow.magnifier_zoom)),
                        SliderField::JpegQuality => ("JPEG Quality", format!("{}%", self.draft.output.jpeg_quality)),
                        SliderField::StrokeWidth => ("Default Stroke", format!("{}px", self.draft.tools.stroke_width as i32)),
                        SliderField::FontSize => ("Default Font", format!("{}px", self.draft.tools.font_size as i32)),
                        SliderField::PixelateSize => ("Mosaic / Blur", format!("{}px", self.draft.tools.pixelate_size)),
                    };
                    let label_rect = s.rect(Rect::new(inner_x, hit.rect.y, 160, hit.rect.h));
                    font.draw_text_left_in_rect(
                        canvas,
                        label_rect,
                        0,
                        label,
                        s.f(BODY_SIZE),
                        TextStyle::Regular,
                        TEXT_SECONDARY,
                    );
                    let track_logical = slider_track_rect(hit.rect);
                    let track = s.rect(Rect::new(
                        track_logical.x,
                        track_logical.y + (track_logical.h - 6) / 2,
                        track_logical.w,
                        6,
                    ));
                    canvas.fill_rounded_rect(track, s.f(3.0), Color::rgb(44, 52, 72));
                    let frac = self.slider_fraction(field);
                    let fill_w = ((track.w as f32) * frac).round() as i32;
                    if fill_w > 0 {
                        canvas.fill_rounded_rect(
                            Rect::new(track.x, track.y, fill_w.max(s.px(4)).min(track.w), track.h),
                            s.f(3.0),
                            accent,
                        );
                    }
                    let knob = Point::new(track.x + fill_w, track.center().y);
                    let is_drag = matches!(self.dragging_slider, Some((f, _)) if f == field);
                    canvas.draw_circle(
                        knob,
                        s.f(if is_drag || is_hover { 9.5 } else { 8.0 }),
                        true,
                        1.0,
                        accent.with_alpha(95),
                    );
                    canvas.draw_circle(knob, s.f(6.5), true, 1.0, Color::WHITE);
                    let pill = s.rect(Rect::new(hit.rect.right() - 56, hit.rect.y + 2, 56, 22));
                    canvas.fill_rounded_rect(pill, s.f(5.0), BG_SEGMENT);
                    canvas.stroke_rounded_rect(pill, s.f(5.0), s.f(1.0).max(1.0), BORDER_SUBTLE);
                    font.draw_text_centered_in_rect(
                        canvas,
                        pill,
                        &val_str,
                        s.f(CAPTION_SIZE),
                        TextStyle::Mono,
                        TEXT_PRIMARY,
                    );
                }
                ControlId::OpenScreenshotsDir => {
                    draw_button(canvas, font, r, "Open Screenshots Folder", ButtonVariant::Secondary, is_hover, accent, None, s);
                }
                ControlId::OpenConfigFile => {
                    draw_button(canvas, font, r, "Open config.json", ButtonVariant::Secondary, is_hover, accent, None, s);
                }
                ControlId::HideToTray => {
                    draw_button(canvas, font, r, "Hide to Tray", ButtonVariant::Secondary, is_hover, accent, None, s);
                }
                ControlId::QuitApp => {
                    draw_button(canvas, font, r, "Quit App", ButtonVariant::Danger, is_hover, accent, None, s);
                }
                ControlId::TriggerRegionCapture => {
                    draw_button(canvas, font, r, "Capture Region", ButtonVariant::Primary, is_hover, accent, Some(IconKind::CaptureCrosshair), s);
                }
                ControlId::TriggerFullscreenCapture => {
                    draw_button(canvas, font, r, "Fullscreen", ButtonVariant::Secondary, is_hover, accent, Some(IconKind::CaptureFullscreen), s);
                }
                ControlId::TriggerWindowCapture => {
                    draw_button(canvas, font, r, "Window", ButtonVariant::Secondary, is_hover, accent, Some(IconKind::CaptureWindow), s);
                }
                ControlId::TriggerPinClipboard => {
                    draw_button(canvas, font, r, "Pin", ButtonVariant::Secondary, is_hover, accent, None, s);
                }
                ControlId::ResetDefaults => {
                    draw_button(canvas, font, r, "Reset Defaults", ButtonVariant::Ghost, is_hover, accent, None, s);
                }
                ControlId::ApplyAndSave => {
                    draw_button(canvas, font, r, "Apply & Save", ButtonVariant::Primary, is_hover, accent, None, s);
                }
            }
        }

        // 7. Footer Status Message
        let status_max_w = (self.width - 280 - 386).max(120);
        let status_rect = s.rect(Rect::new(376, self.height - FOOTER_H + 13, status_max_w, 34));
        let status = font.fit_label_styled(
            &self.status_msg,
            s.f(CAPTION_SIZE),
            status_rect.w,
            TextStyle::Regular,
        );
        font.draw_text_left_in_rect(
            canvas,
            status_rect,
            0,
            &status,
            s.f(CAPTION_SIZE),
            TextStyle::Regular,
            TEXT_MUTED,
        );
    }

    fn draw_theme_live_preview(
        &self,
        canvas: &mut Canvas,
        font: &FontRenderer,
        viewport: Rect,
        accent: Color,
        s: UiScale,
    ) {
        // Fake colorful desktop wallpaper gradient behind dimmed backdrop
        let t = self.draft.theme.dim_opacity as f32 / 100.0;
        let base_top = Color::lerp(Color::rgb(54, 78, 134), self.draft.theme.dim_tint, t);
        let base_bot = Color::lerp(Color::rgb(34, 48, 86), self.draft.theme.dim_tint, t);
        canvas.fill_rounded_rect(viewport, s.f(8.0), base_top);
        canvas.fill_rect(
            Rect::new(viewport.x + s.px(2), viewport.center().y, viewport.w - s.px(4), viewport.h / 2 - s.px(1)),
            base_bot,
        );
        canvas.stroke_rounded_rect(viewport, s.f(8.0), s.f(1.0).max(1.0), BORDER_SUBTLE);

        // Bright selected window inside preview
        let sel = Rect::new(
            viewport.x + s.px(18),
            viewport.y + s.px(10),
            s.px(178),
            viewport.h - s.px(20),
        );
        canvas.fill_rect(sel, Color::rgb(68, 92, 146));
        canvas.fill_rect(Rect::new(sel.x, sel.y, sel.w, s.px(10)), Color::rgb(90, 114, 168));
        canvas.stroke_rect_styled(
            sel,
            (self.draft.theme.border_width as i32 * s.px(1).max(1)).max(1),
            accent,
            self.draft.theme.border_style,
        );
        let hs = s.px(5).max(4);
        for (hx, hy) in [
            (sel.x - hs / 2, sel.y - hs / 2),
            (sel.right() - hs / 2, sel.y - hs / 2),
            (sel.x - hs / 2, sel.bottom() - hs / 2),
            (sel.right() - hs / 2, sel.bottom() - hs / 2),
        ] {
            canvas.fill_rounded_rect(Rect::new(hx, hy, hs, hs), s.f(1.0), Color::WHITE);
        }

        // Mini floating toolbar preview using the actual theme colors
        let bar = Rect::new(sel.right() + s.px(12), viewport.y + s.px(13), s.px(154), s.px(30));
        canvas.fill_panel_with_shadow(
            bar,
            s.f((self.draft.theme.corner_radius as f32).min(9.0)),
            self.draft.theme.toolbar_bg,
            self.draft.theme.toolbar_border,
            70,
        );
        for i in 0..5 {
            let bx = bar.x + s.px(8) + i * s.px(28);
            let br = Rect::new(bx, bar.y + s.px(4), s.px(22), s.px(22));
            if i == 1 {
                canvas.fill_rounded_rect(br, s.f(5.0), accent);
                draw_icon(canvas, IconKind::Tool(ToolKind::Arrow), br.center(), s.px(14), accent.contrasting_fg());
            } else {
                let ic = match i {
                    0 => IconKind::Tool(ToolKind::Pen),
                    2 => IconKind::Tool(ToolKind::Checkmark),
                    3 => IconKind::Copy,
                    _ => IconKind::Save,
                };
                draw_icon(canvas, ic, br.center(), s.px(14), self.draft.theme.toolbar_text);
            }
        }

        let caption_rect = Rect::new(
            bar.right() + s.px(16),
            viewport.y,
            (viewport.right() - bar.right() - s.px(24)).max(40),
            viewport.h,
        );
        font.draw_text_left_in_rect(
            canvas,
            caption_rect,
            0,
            &format!(
                "{}  ·  {}px {}",
                self.draft.theme_preset.name(),
                self.draft.theme.border_width,
                self.draft.theme.border_style.name()
            ),
            s.f(CAPTION_SIZE),
            TextStyle::Regular,
            Color::rgba(238, 242, 248, 220),
        );
    }
}

fn slider_track_rect(control_rect: Rect) -> Rect {
    Rect::new(control_rect.x, control_rect.y, (control_rect.w - 70).max(40), control_rect.h)
}

fn short_tool_label(tool: ToolKind) -> &'static str {
    match tool {
        ToolKind::Select => "Select",
        ToolKind::Pen => "Pen",
        ToolKind::Line => "Line",
        ToolKind::Arrow => "Arrow",
        ToolKind::Rect => "Rectangle",
        ToolKind::Ellipse => "Ellipse",
        ToolKind::Highlighter => "Marker",
        ToolKind::Text => "Text",
        ToolKind::StepCounter => "Steps",
        ToolKind::Pixelate => "Pixelate",
        ToolKind::Blur => "Blur",
        ToolKind::Eyedropper => "Picker",
        ToolKind::Checkmark => "Check",
        ToolKind::Cross => "Cross",
    }
}

fn draw_card_surface(canvas: &mut Canvas, rect: Rect, radius: f32, bg: Color, border: Color) {
    canvas.fill_rounded_rect(rect, radius, bg);
    canvas.stroke_rounded_rect(rect, radius, 1.0, border);
}

fn draw_section_card(canvas: &mut Canvas, font: &FontRenderer, logical: Rect, title: &str, s: UiScale) {
    let r = s.rect(logical);
    draw_card_surface(canvas, r, s.f(10.0), BG_CARD, BORDER_SUBTLE);
    font.draw_text_left_in_rect(
        canvas,
        s.rect(Rect::new(logical.x + CARD_PAD, logical.y + 8, logical.w - CARD_PAD * 2, 20)),
        0,
        title,
        s.f(SECTION_SIZE),
        TextStyle::Semibold,
        TEXT_MUTED,
    );
}

fn draw_keycap_chip(canvas: &mut Canvas, font: &FontRenderer, rect: Rect, key_text: &str, s: UiScale) {
    canvas.fill_rounded_rect(rect, s.f(5.0), BG_SEGMENT);
    canvas.stroke_rounded_rect(rect, s.f(5.0), s.f(1.0).max(1.0), BORDER_CONTROL);
    font.draw_text_centered_in_rect(
        canvas,
        rect,
        &font.fit_label_styled(key_text, s.f(11.0), rect.w - s.px(10), TextStyle::Mono),
        s.f(11.0),
        TextStyle::Mono,
        TEXT_SECONDARY,
    );
}

#[derive(Clone, Copy)]
enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[allow(clippy::too_many_arguments)]
fn draw_button(
    canvas: &mut Canvas,
    font: &FontRenderer,
    rect: Rect,
    label: &str,
    variant: ButtonVariant,
    hovered: bool,
    accent: Color,
    icon: Option<IconKind>,
    s: UiScale,
) {
    let (bg, border, fg) = match variant {
        ButtonVariant::Primary => (
            if hovered {
                Color::lerp(accent, Color::WHITE, 0.14)
            } else {
                accent
            },
            accent,
            accent.contrasting_fg(),
        ),
        ButtonVariant::Secondary => (
            if hovered { BG_CONTROL_HOVER } else { BG_CONTROL },
            if hovered { BORDER_STRONG } else { BORDER_CONTROL },
            TEXT_PRIMARY,
        ),
        ButtonVariant::Ghost => (
            if hovered { BG_CONTROL } else { Color::TRANSPARENT },
            if hovered { BORDER_CONTROL } else { BORDER_SUBTLE },
            TEXT_SECONDARY,
        ),
        ButtonVariant::Danger => (
            if hovered { DANGER_RED } else { DANGER_RED.with_alpha(26) },
            DANGER_RED.with_alpha(if hovered { 255 } else { 115 }),
            if hovered { Color::WHITE } else { Color::rgb(252, 165, 165) },
        ),
    };
    if bg.a > 0 {
        canvas.fill_rounded_rect(rect, s.f(7.0), bg);
    }
    canvas.stroke_rounded_rect(rect, s.f(7.0), s.f(1.0).max(1.0), border);

    if let Some(ic) = icon {
        let ic_sz = s.px(15);
        let (tw, _) = font.measure_text_styled(label, s.f(BODY_SM_SIZE), TextStyle::Semibold);
        let total = ic_sz + s.px(6) + tw;
        let start_x = rect.x + (rect.w - total) / 2;
        draw_icon(canvas, ic, Point::new(start_x + ic_sz / 2, rect.center().y), ic_sz, fg);
        font.draw_text_left_in_rect(
            canvas,
            Rect::new(start_x + ic_sz + s.px(6), rect.y, tw + s.px(6), rect.h),
            0,
            label,
            s.f(BODY_SM_SIZE),
            TextStyle::Semibold,
            fg,
        );
    } else {
        let style = match variant {
            ButtonVariant::Primary => TextStyle::Semibold,
            _ => TextStyle::Regular,
        };
        font.draw_text_centered_in_rect(
            canvas,
            rect,
            &font.fit_label_styled(label, s.f(BODY_SM_SIZE), rect.w - s.px(12), style),
            s.f(BODY_SM_SIZE),
            style,
            fg,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_segmented_item(
    canvas: &mut Canvas,
    font: &FontRenderer,
    rect: Rect,
    label: &str,
    active: bool,
    hovered: bool,
    accent: Color,
    s: UiScale,
) {
    if active {
        canvas.fill_rounded_rect(rect, s.f(6.0), accent);
    } else if hovered {
        canvas.fill_rounded_rect(rect, s.f(6.0), Color::rgb(34, 41, 58));
    }
    let fg = if active {
        accent.contrasting_fg()
    } else if hovered {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    let style = if active { TextStyle::Semibold } else { TextStyle::Regular };
    font.draw_text_centered_in_rect(
        canvas,
        rect,
        &font.fit_label_styled(label, s.f(BODY_SM_SIZE), rect.w - s.px(8), style),
        s.f(BODY_SM_SIZE),
        style,
        fg,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle_card(
    canvas: &mut Canvas,
    font: &FontRenderer,
    rect: Rect,
    label: &str,
    on: bool,
    hovered: bool,
    accent: Color,
    s: UiScale,
) {
    canvas.fill_rounded_rect(
        rect,
        s.f(8.0),
        if hovered { BG_CONTROL_HOVER } else { BG_CONTROL },
    );
    canvas.stroke_rounded_rect(
        rect,
        s.f(8.0),
        s.f(1.0).max(1.0),
        if hovered { BORDER_STRONG } else { BORDER_CONTROL },
    );
    let label_fit = font.fit_label_styled(label, s.f(BODY_SM_SIZE), rect.w - s.px(66), TextStyle::Regular);
    font.draw_text_left_in_rect(
        canvas,
        rect,
        s.px(12),
        &label_fit,
        s.f(BODY_SM_SIZE),
        TextStyle::Regular,
        TEXT_PRIMARY,
    );

    let pill_w = s.px(38);
    let pill_h = s.px(20);
    let pill = Rect::new(
        rect.right() - pill_w - s.px(10),
        rect.y + (rect.h - pill_h) / 2,
        pill_w,
        pill_h,
    );
    canvas.fill_rounded_rect(
        pill,
        pill_h as f32 * 0.5,
        if on { accent } else { Color::rgb(64, 73, 96) },
    );
    let knob_r = (pill_h as f32 * 0.36).max(4.0);
    let knob_x = if on {
        pill.right() - pill_h / 2
    } else {
        pill.x + pill_h / 2
    };
    canvas.draw_circle(
        Point::new(knob_x, pill.center().y),
        knob_r,
        true,
        1.0,
        Color::WHITE,
    );
}

pub fn filename_pattern_presets() -> [(&'static str, &'static str); 4] {
    [
        ("Date + Time", "Snap_{YYYY}-{MM}-{DD}_{HH}-{mm}-{ss}"),
        ("Compact + Size", "Snap_{YYYY}{MM}{DD}_{w}x{h}_{n}"),
        ("Timestamp", "Shot_{unix}"),
        ("Daily Counter", "{YYYY}-{MM}-{DD}_#{n}"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_tabs_sliders_and_hotkeys() {
        let mut state = SettingsDialogState::new(AppConfig::default());
        let font = FontRenderer::load(None);
        let mut canvas = Canvas::new(
            SettingsDialogState::LOGICAL_W as u32,
            SettingsDialogState::LOGICAL_H as u32,
        );
        state.render(&mut canvas, &font, false);

        // Switch to Hotkeys tab (y = 88 + 46 = 134..174)
        state.on_mouse_down(Point::new(100, 150));
        assert_eq!(state.active_tab, SettingsTab::Hotkeys);

        // Click first hotkey box (right-aligned inside content card) and record Ctrl+Shift+X
        state.on_mouse_down(Point::new(760, 140));
        assert_eq!(state.recording_hotkey, Some(HotkeyField::CaptureRegion));
        state.on_hotkey_recorded(true, false, true, false, b'X' as u32);
        assert_eq!(state.draft.hotkeys.capture_region, "Ctrl+Shift+X");
        assert_eq!(state.recording_hotkey, None);

        // Switch to Appearance tab (y = 88..128) and apply Cyber Emerald preset (index 2, row 0 col 2)
        state.on_mouse_down(Point::new(100, 108));
        assert_eq!(state.active_tab, SettingsTab::Appearance);
        state.on_mouse_move(Point::new(760, 138));
        state.on_mouse_down(Point::new(760, 138));
        state.on_mouse_up();
        assert_eq!(state.draft.theme_preset, ThemePreset::CyberEmerald);
        state.set_config(AppConfig::default());
        assert_eq!(state.draft.theme_preset, ThemePreset::MidnightIndigo);

        // Quick Capture & Quit buttons
        assert_eq!(
            state.on_mouse_down(Point::new(560, 32)),
            SettingsCommand::StartRegionCapture
        );
        assert_eq!(
            state.on_mouse_down(Point::new(310, SettingsDialogState::LOGICAL_H - 30)),
            SettingsCommand::QuitApplication
        );

        // Optional visual preview dump when SNAPLITE_DUMP_PREVIEWS is set
        if let Ok(out_dir) = std::env::var("SNAPLITE_DUMP_PREVIEWS") {
            let dir = std::path::Path::new(&out_dir);
            let _ = std::fs::create_dir_all(dir);
            let scale = 1.25f32;
            let pw = (SettingsDialogState::LOGICAL_W as f32 * scale).round() as u32;
            let ph = (SettingsDialogState::LOGICAL_H as f32 * scale).round() as u32;
            let mut hi = Canvas::new(pw, ph);
            for (tab, file) in [
                (SettingsTab::Appearance, "hub_appearance.png"),
                (SettingsTab::Hotkeys, "hub_hotkeys.png"),
                (SettingsTab::Workflow, "hub_workflow.png"),
                (SettingsTab::Output, "hub_output.png"),
                (SettingsTab::Tools, "hub_tools.png"),
            ] {
                state.active_tab = tab;
                state.rebuild_layout();
                state.render_scaled(&mut hi, &font, false, scale);
                let _ = crate::export::save_canvas_to_file(
                    &hi,
                    &dir.join(file),
                    ImageFormatKind::Png,
                    95,
                );
            }
        }
    }
}
