use crate::color::Color;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTimestamp {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub unix_secs: u64,
}

impl LocalTimestamp {
    pub fn now() -> Self {
        let unix_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        #[cfg(windows)]
        unsafe {
            let mut st: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st);
            Self {
                year: st.wYear as i32,
                month: st.wMonth as u32,
                day: st.wDay as u32,
                hour: st.wHour as u32,
                minute: st.wMinute as u32,
                second: st.wSecond as u32,
                unix_secs,
            }
        }
        #[cfg(not(windows))]
        {
            Self::from_unix_utc(unix_secs)
        }
    }

    #[cfg_attr(windows, allow(dead_code))]
    pub fn from_unix_utc(unix_secs: u64) -> Self {
        let days = (unix_secs / 86400) as i64;
        let rem = (unix_secs % 86400) as u32;
        let hour = rem / 3600;
        let minute = (rem % 3600) / 60;
        let second = rem % 60;
        // Howard Hinnant civil-from-days algorithm
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let y = (yoe as i64) + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
        Self {
            year,
            month: m as u32,
            day: d as u32,
            hour,
            minute,
            second,
            unix_secs,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ToolKind {
    #[default]
    Select,
    Pen,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Highlighter,
    Text,
    StepCounter,
    Pixelate,
    Blur,
    Eyedropper,
    Checkmark,
    Cross,
}

impl ToolKind {
    pub const ALL: [Self; 14] = [
        Self::Select,
        Self::Pen,
        Self::Line,
        Self::Arrow,
        Self::Rect,
        Self::Ellipse,
        Self::Highlighter,
        Self::Text,
        Self::StepCounter,
        Self::Pixelate,
        Self::Blur,
        Self::Eyedropper,
        Self::Checkmark,
        Self::Cross,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Select => "Select / Move",
            Self::Pen => "Freehand Pen",
            Self::Line => "Straight Line",
            Self::Arrow => "Arrow",
            Self::Rect => "Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Highlighter => "Highlighter",
            Self::Text => "Text",
            Self::StepCounter => "Step Badge",
            Self::Pixelate => "Pixelate",
            Self::Blur => "Blur",
            Self::Eyedropper => "Color Picker",
            Self::Checkmark => "Checkmark",
            Self::Cross => "Cross",
        }
    }

    pub const fn shortcut_char(self) -> char {
        match self {
            Self::Select => 'V',
            Self::Pen => 'P',
            Self::Line => 'L',
            Self::Arrow => 'A',
            Self::Rect => 'R',
            Self::Ellipse => 'E',
            Self::Highlighter => 'H',
            Self::Text => 'T',
            Self::StepCounter => 'N',
            Self::Pixelate => 'M',
            Self::Blur => 'B',
            Self::Eyedropper => 'I',
            Self::Checkmark => 'K',
            Self::Cross => 'X',
        }
    }

    pub fn from_shortcut_key(ch: char) -> Option<Self> {
        match ch.to_ascii_uppercase() {
            'V' => Some(Self::Select),
            'P' => Some(Self::Pen),
            'L' => Some(Self::Line),
            'A' => Some(Self::Arrow),
            'R' => Some(Self::Rect),
            'E' => Some(Self::Ellipse),
            'H' => Some(Self::Highlighter),
            'T' => Some(Self::Text),
            'N' => Some(Self::StepCounter),
            'M' => Some(Self::Pixelate),
            'B' => Some(Self::Blur),
            'I' => Some(Self::Eyedropper),
            'K' => Some(Self::Checkmark),
            'X' => Some(Self::Cross),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreset {
    #[default]
    MidnightIndigo,
    ClassicLightshot,
    CyberEmerald,
    NordFrost,
    SolarLight,
    Custom,
}

impl ThemePreset {
    pub const PRESETS: [Self; 5] = [
        Self::MidnightIndigo,
        Self::ClassicLightshot,
        Self::CyberEmerald,
        Self::NordFrost,
        Self::SolarLight,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::MidnightIndigo => "Midnight Indigo",
            Self::ClassicLightshot => "Classic Lightshot",
            Self::CyberEmerald => "Cyber Emerald",
            Self::NordFrost => "Nord Frost",
            Self::SolarLight => "Solar Light",
            Self::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BorderStyle {
    Solid,
    #[default]
    Dashed,
    Glow,
}

impl BorderStyle {
    pub const ALL: [Self; 3] = [Self::Solid, Self::Dashed, Self::Glow];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Dashed => "Dashed",
            Self::Glow => "Glow",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EnterAction {
    #[default]
    CopyAndClose,
    QuickSaveAndClose,
    CopyAndQuickSave,
}

impl EnterAction {
    pub const ALL: [Self; 3] = [
        Self::CopyAndClose,
        Self::QuickSaveAndClose,
        Self::CopyAndQuickSave,
    ];

    #[allow(dead_code)]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CopyAndClose => "Copy & Close",
            Self::QuickSaveAndClose => "Quick Save & Close",
            Self::CopyAndQuickSave => "Copy + Quick Save",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorFormat {
    #[default]
    Hex,
    Rgb,
    Hsl,
}

impl ColorFormat {
    pub const ALL: [Self; 3] = [Self::Hex, Self::Rgb, Self::Hsl];

    #[allow(dead_code)]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hex => "HEX (#RRGGBB)",
            Self::Rgb => "RGB (r, g, b)",
            Self::Hsl => "HSL (h, s%, l%)",
        }
    }

    pub fn format_color(self, color: Color) -> String {
        match self {
            Self::Hex => color.to_hex_rgb(),
            Self::Rgb => color.to_css_rgb(),
            Self::Hsl => color.to_css_hsl(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ImageFormatKind {
    #[default]
    Png,
    Jpeg,
    Bmp,
}

impl ImageFormatKind {
    pub const ALL: [Self; 3] = [Self::Png, Self::Jpeg, Self::Bmp];

    pub const fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Bmp => "bmp",
        }
    }

    #[allow(dead_code)]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG (Lossless)",
            Self::Jpeg => "JPEG (Compact)",
            Self::Bmp => "BMP (Raw)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ThemeConfig {
    pub dim_opacity: u8,
    pub dim_tint: Color,
    pub accent_color: Color,
    pub border_width: u8,
    pub border_style: BorderStyle,
    pub toolbar_bg: Color,
    pub toolbar_border: Color,
    pub toolbar_text: Color,
    pub toolbar_hover: Color,
    pub toolbar_scale: f32,
    pub corner_radius: u8,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self::for_preset(ThemePreset::MidnightIndigo)
    }
}

impl ThemeConfig {
    pub fn for_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::MidnightIndigo | ThemePreset::Custom => Self {
                dim_opacity: 52,
                dim_tint: Color::rgb(7, 10, 18),
                accent_color: Color::rgb(99, 102, 241),
                border_width: 2,
                border_style: BorderStyle::Dashed,
                toolbar_bg: Color::rgba(20, 24, 36, 244),
                toolbar_border: Color::rgba(72, 84, 118, 215),
                toolbar_text: Color::rgb(238, 242, 250),
                toolbar_hover: Color::rgba(44, 53, 78, 255),
                toolbar_scale: 1.0,
                corner_radius: 10,
            },
            ThemePreset::ClassicLightshot => Self {
                dim_opacity: 50,
                dim_tint: Color::rgb(0, 0, 0),
                accent_color: Color::rgb(255, 255, 255),
                border_width: 1,
                border_style: BorderStyle::Dashed,
                toolbar_bg: Color::rgba(246, 247, 249, 246),
                toolbar_border: Color::rgba(196, 201, 212, 240),
                toolbar_text: Color::rgb(28, 32, 38),
                toolbar_hover: Color::rgba(224, 229, 238, 255),
                toolbar_scale: 1.0,
                corner_radius: 8,
            },
            ThemePreset::CyberEmerald => Self {
                dim_opacity: 56,
                dim_tint: Color::rgb(4, 14, 12),
                accent_color: Color::rgb(16, 185, 129),
                border_width: 2,
                border_style: BorderStyle::Glow,
                toolbar_bg: Color::rgba(13, 24, 22, 246),
                toolbar_border: Color::rgba(36, 92, 76, 225),
                toolbar_text: Color::rgb(234, 252, 246),
                toolbar_hover: Color::rgba(24, 52, 45, 255),
                toolbar_scale: 1.0,
                corner_radius: 10,
            },
            ThemePreset::NordFrost => Self {
                dim_opacity: 48,
                dim_tint: Color::rgb(24, 30, 40),
                accent_color: Color::rgb(136, 192, 208),
                border_width: 2,
                border_style: BorderStyle::Solid,
                toolbar_bg: Color::rgba(44, 50, 62, 244),
                toolbar_border: Color::rgba(78, 89, 110, 235),
                toolbar_text: Color::rgb(236, 239, 244),
                toolbar_hover: Color::rgba(65, 75, 94, 255),
                toolbar_scale: 1.0,
                corner_radius: 10,
            },
            ThemePreset::SolarLight => Self {
                dim_opacity: 42,
                dim_tint: Color::rgb(18, 21, 28),
                accent_color: Color::rgb(37, 99, 235),
                border_width: 2,
                border_style: BorderStyle::Solid,
                toolbar_bg: Color::rgba(252, 253, 255, 248),
                toolbar_border: Color::rgba(206, 214, 228, 240),
                toolbar_text: Color::rgb(22, 27, 36),
                toolbar_hover: Color::rgba(232, 239, 250, 255),
                toolbar_scale: 1.0,
                corner_radius: 10,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HotkeyConfig {
    pub capture_region: String,
    pub capture_region_alt: String,
    pub capture_fullscreen: String,
    pub capture_window: String,
    pub pin_clipboard: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            capture_region: "PrintScreen".to_string(),
            capture_region_alt: "Ctrl+Shift+S".to_string(),
            capture_fullscreen: "Ctrl+PrintScreen".to_string(),
            capture_window: "Alt+PrintScreen".to_string(),
            pin_clipboard: "Ctrl+Shift+P".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeyBinding {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u32,
}

impl HotkeyBinding {
    pub fn parse(spec: &str) -> Result<Self, String> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err("empty hotkey".to_string());
        }
        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut win = false;
        let mut key_part: Option<&str> = None;

        for raw in trimmed.split('+') {
            let part = raw.trim();
            if part.is_empty() {
                return Err(format!("invalid hotkey '{spec}'"));
            }
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" | "menu" => alt = true,
                "shift" => shift = true,
                "win" | "super" | "meta" => win = true,
                _ => {
                    if key_part.is_some() {
                        return Err(format!("multiple non-modifier keys in '{spec}'"));
                    }
                    key_part = Some(part);
                }
            }
        }

        let key = key_part.ok_or_else(|| format!("missing key in '{spec}'"))?;
        let vk = parse_vk_name(key)?;
        Ok(Self {
            ctrl,
            alt,
            shift,
            win,
            vk,
        })
    }

    /// Win32 `RegisterHotKey` modifier flags (`MOD_ALT=1`, `MOD_CONTROL=2`, `MOD_SHIFT=4`, `MOD_WIN=8`, `MOD_NOREPEAT=0x4000`).
    pub fn win32_modifiers(self, no_repeat: bool) -> u32 {
        let mut m = 0u32;
        if self.alt {
            m |= 0x0001;
        }
        if self.ctrl {
            m |= 0x0002;
        }
        if self.shift {
            m |= 0x0004;
        }
        if self.win {
            m |= 0x0008;
        }
        if no_repeat {
            m |= 0x4000;
        }
        m
    }
}

impl fmt::Display for HotkeyBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.win {
            parts.push("Win".to_string());
        }
        parts.push(vk_to_name(self.vk));
        write!(f, "{}", parts.join("+"))
    }
}

pub fn parse_vk_name(name: &str) -> Result<u32, String> {
    let lower = name.trim().to_ascii_lowercase();
    if lower.len() == 1 {
        let b = lower.as_bytes()[0];
        if b.is_ascii_lowercase() {
            return Ok((b - b'a' + b'A') as u32);
        }
        if b.is_ascii_digit() {
            return Ok(b as u32);
        }
    }
    if let Some(fnum) = lower.strip_prefix('f') {
        if let Ok(n) = fnum.parse::<u32>() {
            if (1..=24).contains(&n) {
                return Ok(0x70 + (n - 1));
            }
        }
    }
    match lower.as_str() {
        "printscreen" | "prtsc" | "prtscn" | "snapshot" => Ok(0x2C),
        "space" | "spacebar" => Ok(0x20),
        "tab" => Ok(0x09),
        "enter" | "return" => Ok(0x0D),
        "esc" | "escape" => Ok(0x1B),
        "insert" | "ins" => Ok(0x2D),
        "delete" | "del" => Ok(0x2E),
        "home" => Ok(0x24),
        "end" => Ok(0x23),
        "pageup" | "pgup" => Ok(0x21),
        "pagedown" | "pgdn" => Ok(0x22),
        "pause" => Ok(0x13),
        "backspace" => Ok(0x08),
        _ => Err(format!("unknown key name '{name}'")),
    }
}

pub fn vk_to_name(vk: u32) -> String {
    match vk {
        0x2C => "PrintScreen".to_string(),
        0x20 => "Space".to_string(),
        0x09 => "Tab".to_string(),
        0x0D => "Enter".to_string(),
        0x1B => "Esc".to_string(),
        0x2D => "Insert".to_string(),
        0x2E => "Delete".to_string(),
        0x24 => "Home".to_string(),
        0x23 => "End".to_string(),
        0x21 => "PageUp".to_string(),
        0x22 => "PageDown".to_string(),
        0x13 => "Pause".to_string(),
        0x08 => "Backspace".to_string(),
        0x41..=0x5A | 0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        other => format!("VK_{other:#X}"),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkflowConfig {
    pub enter_action: EnterAction,
    pub auto_copy_on_select: bool,
    pub auto_save_on_copy: bool,
    pub window_snap: bool,
    pub capture_cursor: bool,
    pub show_magnifier: bool,
    pub magnifier_zoom: u8,
    pub color_format: ColorFormat,
    pub show_notifications: bool,
    pub start_with_windows: bool,
    pub font_path: Option<String>,
}

impl Default for WorkflowConfig {
    fn default() -> Self {
        Self {
            enter_action: EnterAction::CopyAndClose,
            auto_copy_on_select: false,
            auto_save_on_copy: false,
            window_snap: true,
            capture_cursor: false,
            show_magnifier: true,
            magnifier_zoom: 8,
            color_format: ColorFormat::Hex,
            show_notifications: true,
            start_with_windows: false,
            font_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct OutputConfig {
    pub default_format: ImageFormatKind,
    pub jpeg_quality: u8,
    pub save_dir: String,
    pub filename_pattern: String,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            default_format: ImageFormatKind::Png,
            jpeg_quality: 92,
            save_dir: String::new(),
            filename_pattern: "Snap_{YYYY}-{MM}-{DD}_{HH}-{mm}-{ss}".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ToolDefaults {
    pub default_tool: ToolKind,
    pub stroke_width: f32,
    pub font_size: f32,
    pub pixelate_size: u32,
    pub active_color: Color,
    pub palette: Vec<Color>,
}

impl Default for ToolDefaults {
    fn default() -> Self {
        Self {
            default_tool: ToolKind::Select,
            stroke_width: 3.0,
            font_size: 20.0,
            pixelate_size: 12,
            active_color: Color::rgb(255, 59, 48),
            palette: Self::default_palette(),
        }
    }
}

impl ToolDefaults {
    pub fn default_palette() -> Vec<Color> {
        vec![
            Color::rgb(255, 59, 48),
            Color::rgb(255, 149, 0),
            Color::rgb(255, 204, 0),
            Color::rgb(52, 199, 89),
            Color::rgb(0, 199, 190),
            Color::rgb(0, 122, 255),
            Color::rgb(175, 82, 222),
            Color::rgb(255, 255, 255),
            Color::rgb(28, 28, 30),
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct AppConfig {
    pub theme_preset: ThemePreset,
    pub theme: ThemeConfig,
    pub hotkeys: HotkeyConfig,
    pub workflow: WorkflowConfig,
    pub output: OutputConfig,
    pub tools: ToolDefaults,
}

impl AppConfig {
    pub fn apply_preset(&mut self, preset: ThemePreset) {
        self.theme_preset = preset;
        if preset != ThemePreset::Custom {
            let prev_scale = self.theme.toolbar_scale;
            self.theme = ThemeConfig::for_preset(preset);
            self.theme.toolbar_scale = prev_scale.clamp(0.85, 1.5);
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn sanitized(mut self) -> Self {
        self.theme.dim_opacity = self.theme.dim_opacity.min(90);
        self.theme.border_width = self.theme.border_width.clamp(1, 4);
        self.theme.toolbar_scale = self.theme.toolbar_scale.clamp(0.85, 1.5);
        self.theme.corner_radius = self.theme.corner_radius.min(18);
        self.workflow.magnifier_zoom = self.workflow.magnifier_zoom.clamp(4, 16);
        self.output.jpeg_quality = self.output.jpeg_quality.clamp(1, 100);
        if self.output.filename_pattern.trim().is_empty() {
            self.output.filename_pattern = OutputConfig::default().filename_pattern;
        }
        self.tools.stroke_width = self.tools.stroke_width.clamp(1.0, 50.0);
        self.tools.font_size = self.tools.font_size.clamp(10.0, 96.0);
        self.tools.pixelate_size = self.tools.pixelate_size.clamp(4, 48);
        if self.tools.palette.is_empty() {
            self.tools.palette = ToolDefaults::default_palette();
        }
        self
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn resolve_config_path(custom_path: Option<&Path>, portable: bool) -> PathBuf {
        if let Some(p) = custom_path {
            return p.to_path_buf();
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let portable_cfg = dir.join("config.json");
                if portable || portable_cfg.exists() {
                    return portable_cfg;
                }
            }
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("SnapLite").join("config.json");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join(".config")
                    .join("snaplite")
                    .join("config.json");
            }
        }
        PathBuf::from("config.json")
    }

    pub fn resolve_save_dir(&self, portable: bool) -> PathBuf {
        if !self.output.save_dir.trim().is_empty() {
            return PathBuf::from(self.output.save_dir.trim());
        }
        if portable {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    return dir.join("Captures");
                }
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.trim().is_empty() {
                return PathBuf::from(profile).join("Pictures").join("SnapLite");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join("Pictures").join("SnapLite");
            }
        }
        PathBuf::from("Captures")
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("failed to read config {}: {e}", path.display()))?;
        let parsed: Self = serde_json::from_str(&raw)
            .map_err(|e| format!("failed to parse config {}: {e}", path.display()))?;
        Ok(parsed.sanitized())
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create config dir {}: {e}", parent.display()))?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("failed to serialize config: {e}"))?;
        fs::write(path, json)
            .map_err(|e| format!("failed to write config {}: {e}", path.display()))
    }
}

pub fn expand_filename_pattern(
    pattern: &str,
    now: LocalTimestamp,
    width: u32,
    height: u32,
    counter: u32,
) -> String {
    let raw = pattern
        .replace("{YYYY}", &format!("{:04}", now.year))
        .replace("{MM}", &format!("{:02}", now.month))
        .replace("{DD}", &format!("{:02}", now.day))
        .replace("{HH}", &format!("{:02}", now.hour))
        .replace("{mm}", &format!("{:02}", now.minute))
        .replace("{ss}", &format!("{:02}", now.second))
        .replace("{unix}", &now.unix_secs.to_string())
        .replace("{w}", &width.to_string())
        .replace("{h}", &height.to_string())
        .replace("{n}", &counter.to_string());

    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect();

    if cleaned.trim().is_empty() {
        format!(
            "Snap_{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
            now.year, now.month, now.day, now.hour, now.minute, now.second
        )
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip_and_presets() {
        let mut cfg = AppConfig::default();
        cfg.apply_preset(ThemePreset::CyberEmerald);
        assert_eq!(cfg.theme_preset, ThemePreset::CyberEmerald);
        assert_eq!(cfg.theme.border_style, BorderStyle::Glow);

        let json = serde_json::to_string_pretty(&cfg).unwrap();
        let loaded: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, cfg);

        // Partial JSON still loads with defaults
        let partial: AppConfig = serde_json::from_str(r#"{"theme":{"dim_opacity":75}}"#).unwrap();
        assert_eq!(partial.theme.dim_opacity, 75);
        assert_eq!(partial.hotkeys.capture_region, "PrintScreen");
    }

    #[test]
    fn hotkey_parse_and_format() {
        let b = HotkeyBinding::parse("ctrl + shift + s").unwrap();
        assert!(b.ctrl && b.shift && !b.alt && !b.win);
        assert_eq!(b.vk, b'S' as u32);
        assert_eq!(b.win32_modifiers(true), 0x0002 | 0x0004 | 0x4000);
        assert_eq!(b.to_string(), "Ctrl+Shift+S");

        let prt = HotkeyBinding::parse("Alt+PrtSc").unwrap();
        assert!(prt.alt && prt.vk == 0x2C);
        assert_eq!(prt.to_string(), "Alt+PrintScreen");

        let f12 = HotkeyBinding::parse("Win+F12").unwrap();
        assert!(f12.win && f12.vk == 0x7B);
        assert_eq!(f12.to_string(), "Win+F12");

        assert!(HotkeyBinding::parse("Ctrl+").is_err());
        assert!(HotkeyBinding::parse("Ctrl+A+B").is_err());
    }

    #[test]
    fn filename_pattern_expansion() {
        let dt = LocalTimestamp {
            year: 2026,
            month: 12,
            day: 4,
            hour: 15,
            minute: 7,
            second: 9,
            unix_secs: 1796386029,
        };
        let name = expand_filename_pattern("Shot_{YYYY}{MM}{DD}_{HH}{mm}{ss}_{w}x{h}_{n}", dt, 800, 600, 3);
        assert_eq!(name, "Shot_20261204_150709_800x600_3");
    }
}
