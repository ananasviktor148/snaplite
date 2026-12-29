use crate::annotation::{snap_45_deg, Annotation, AnnotationHistory, ImageData};
use crate::canvas::{draw_icon, Canvas, FontRenderer, IconKind, TextStyle};
use crate::color::Color;
use crate::config::{AppConfig, EnterAction, ToolKind};
use crate::geometry::{compute_toolbar_layout, Point, Rect, ResizeHandle};
use std::ops::DerefMut;
use std::sync::Arc;

const BADGE_TEXT_SIZE: f32 = 13.5;
const BADGE_PADDING_X: i32 = 10;
const BADGE_PADDING_Y: i32 = 6;
const MAGNIFIER_COLOR_SIZE: f32 = 12.5;
const MAGNIFIER_POSITION_SIZE: f32 = 11.0;

#[derive(Debug, Clone)]
pub struct WindowCandidate {
    pub rect: Rect,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorKind {
    Crosshair,
    Arrow,
    Move,
    SizeNs,
    SizeWe,
    SizeNwSe,
    SizeNeSw,
    Text,
}

impl From<ResizeHandle> for CursorKind {
    fn from(h: ResizeHandle) -> Self {
        match h {
            ResizeHandle::TopLeft | ResizeHandle::BottomRight => Self::SizeNwSe,
            ResizeHandle::TopRight | ResizeHandle::BottomLeft => Self::SizeNeSw,
            ResizeHandle::Top | ResizeHandle::Bottom => Self::SizeNs,
            ResizeHandle::Left | ResizeHandle::Right => Self::SizeWe,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiButtonId {
    Tool(ToolKind),
    InsertImage,
    PasteImage,
    FillToggle,
    StrokeSize,
    ColorSwatch(usize),
    CustomColor,
    Undo,
    Redo,
    Copy,
    QuickSave,
    SaveAs,
    Pin,
    Settings,
    Close,
}

impl UiButtonId {
    pub fn tooltip(self) -> String {
        match self {
            Self::Tool(t) => format!("{} ({})", t.label(), t.shortcut_char()),
            Self::InsertImage => "Insert Image from File (G)".to_string(),
            Self::PasteImage => "Paste Image from Clipboard (Ctrl+V)".to_string(),
            Self::FillToggle => "Toggle Fill / Outline (F)".to_string(),
            Self::StrokeSize => "Cycle Size (Scroll Wheel)".to_string(),
            Self::ColorSwatch(_) => "Select Color".to_string(),
            Self::CustomColor => "Custom Color Picker".to_string(),
            Self::Undo => "Undo (Ctrl+Z)".to_string(),
            Self::Redo => "Redo (Ctrl+Y)".to_string(),
            Self::Copy => "Copy to Clipboard (Ctrl+C / Enter)".to_string(),
            Self::QuickSave => "Quick Save (Ctrl+S)".to_string(),
            Self::SaveAs => "Save As... (Ctrl+Shift+S)".to_string(),
            Self::Pin => "Pin to Screen (Ctrl+P)".to_string(),
            Self::Settings => "Settings & Themes".to_string(),
            Self::Close => "Cancel (Esc)".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct HitButton {
    id: UiButtonId,
    rect: Rect,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct KeyModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub space: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualKey {
    Escape,
    Enter,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Char(char),
}

#[derive(Debug, Clone)]
pub struct TextInputState {
    pub pos: Point,
    pub text: String,
    pub color: Color,
    pub font_size: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorCommand {
    None,
    Redraw,
    SetCursor(CursorKind),
    CopySelectionAndClose { also_quick_save: bool },
    QuickSaveAndClose,
    SaveAsDialog,
    PinSelection,
    CopyTextToClipboard(String),
    PickCustomColor,
    InsertImageFromFile,
    PasteImageFromClipboard,
    OpenSettings,
    Cancel,
}

#[derive(Debug, Clone, PartialEq)]
enum DragMode {
    Idle,
    Selecting { anchor: Point, moved: bool },
    MovingSelection { start_cursor: Point, initial: Rect },
    ResizingSelection { handle: ResizeHandle, start_cursor: Point, initial: Rect },
    Drawing { tool: ToolKind, anchor: Point },
    MovingAnnotation {
        index: usize,
        last_cursor: Point,
        before_items: Vec<Annotation>,
        before_step: u32,
        moved: bool,
    },
    ResizingImage {
        index: usize,
        handle: ResizeHandle,
        start_cursor: Point,
        initial_rect: Rect,
        aspect: f32,
        before_items: Vec<Annotation>,
        before_step: u32,
        moved: bool,
    },
}

pub struct CaptureSession {
    pub width: u32,
    pub height: u32,
    pub raw_bgra: Vec<u8>,
    pub dimmed_bgra: Vec<u8>,
    pub windows: Vec<WindowCandidate>,
    pub selection: Option<Rect>,
    pub hovered_window: Option<WindowCandidate>,
    drag_mode: DragMode,
    pub active_tool: ToolKind,
    pub active_color: Color,
    pub stroke_width: f32,
    pub font_size: f32,
    pub pixelate_size: u32,
    pub rect_filled: bool,
    pub history: AnnotationHistory,
    pub selected_annotation: Option<usize>,
    pub in_progress: Option<Annotation>,
    pub active_text: Option<TextInputState>,
    pub cursor_pos: Point,
    hovered_button: Option<UiButtonId>,
    pub toast: Option<(String, u8)>,
    cached_buttons: Vec<HitButton>,
}

impl CaptureSession {
    pub fn new(
        width: u32,
        height: u32,
        raw_bgra: Vec<u8>,
        windows: Vec<WindowCandidate>,
        config: &AppConfig,
        initial_selection: Option<Rect>,
    ) -> Self {
        let dimmed_bgra = Canvas::build_dimmed_backdrop(
            &raw_bgra,
            config.theme.dim_opacity,
            config.theme.dim_tint,
        );
        let mut session = Self {
            width,
            height,
            raw_bgra,
            dimmed_bgra,
            windows,
            selection: initial_selection.map(|r| r.clamp_to(Rect::new(0, 0, width as i32, height as i32))),
            hovered_window: None,
            drag_mode: DragMode::Idle,
            active_tool: config.tools.default_tool,
            active_color: config.tools.active_color,
            stroke_width: config.tools.stroke_width,
            font_size: config.tools.font_size,
            pixelate_size: config.tools.pixelate_size,
            rect_filled: false,
            history: AnnotationHistory::new(),
            selected_annotation: None,
            in_progress: None,
            active_text: None,
            cursor_pos: Point::new(width as i32 / 2, height as i32 / 2),
            hovered_button: None,
            toast: None,
            cached_buttons: Vec::new(),
        };
        session.recompute_button_layout(config);
        session
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn refresh_theme(&mut self, config: &AppConfig) {
        self.dimmed_bgra = Canvas::build_dimmed_backdrop(
            &self.raw_bgra,
            config.theme.dim_opacity,
            config.theme.dim_tint,
        );
        self.recompute_button_layout(config);
    }

    #[inline]
    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width as i32, self.height as i32)
    }

    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), 30));
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn tick_toast(&mut self) -> bool {
        if let Some((_, ticks)) = &mut self.toast {
            if *ticks <= 1 {
                self.toast = None;
                return true;
            }
            *ticks -= 1;
        }
        false
    }

    pub fn update_hover_window(&mut self, p: Point, config: &AppConfig) {
        if self.selection.is_some() || !config.workflow.window_snap {
            self.hovered_window = None;
            return;
        }
        let bounds = self.bounds();
        self.hovered_window = self
            .windows
            .iter()
            .find(|w| w.rect.contains(p))
            .map(|w| WindowCandidate {
                rect: w.rect.clamp_to(bounds),
                title: w.title.clone(),
            });
    }

    pub fn on_mouse_down(
        &mut self,
        p: Point,
        mods: KeyModifiers,
        config: &AppConfig,
        font: &FontRenderer,
    ) -> EditorCommand {
        self.cursor_pos = p;

        // 1. Check toolbar buttons first when a selection exists
        if self.selection.is_some() {
            self.recompute_button_layout(config);
            if let Some(btn_id) = self.hit_test_button(p) {
                self.commit_active_text();
                return self.activate_button(btn_id, config);
            }
        }

        // 2. If no selection yet, start dragging a region (or window-snap click)
        let Some(sel) = self.selection else {
            self.update_hover_window(p, config);
            self.drag_mode = DragMode::Selecting {
                anchor: p,
                moved: false,
            };
            return EditorCommand::Redraw;
        };

        // 3. Check selected image corner handles BEFORE outer selection resize handles
        if let Some((idx, handle, initial_rect, aspect)) = self.hit_test_selected_image_handle(p) {
            self.commit_active_text();
            self.drag_mode = DragMode::ResizingImage {
                index: idx,
                handle,
                start_cursor: p,
                initial_rect,
                aspect,
                before_items: self.history.items.clone(),
                before_step: self.history.next_step,
                moved: false,
            };
            return EditorCommand::SetCursor(handle.into());
        }

        // 4. Check 8 outer selection resize handles
        if let Some(handle) = ResizeHandle::hit_test_handles(sel, p, 14) {
            self.commit_active_text();
            self.drag_mode = DragMode::ResizingSelection {
                handle,
                start_cursor: p,
                initial: sel,
            };
            return EditorCommand::SetCursor(handle.into());
        }

        // 5. Spacebar temporary pan/move or Select tool
        let effective_tool = if mods.space {
            ToolKind::Select
        } else {
            self.active_tool
        };

        if effective_tool == ToolKind::Select {
            self.commit_active_text();
            if let Some(idx) = self.history.hit_test_top(p, font) {
                self.selected_annotation = Some(idx);
                self.drag_mode = DragMode::MovingAnnotation {
                    index: idx,
                    last_cursor: p,
                    before_items: self.history.items.clone(),
                    before_step: self.history.next_step,
                    moved: false,
                };
                return EditorCommand::SetCursor(CursorKind::Move);
            }
            self.selected_annotation = None;
            if sel.contains(p) {
                self.drag_mode = DragMode::MovingSelection {
                    start_cursor: p,
                    initial: sel,
                };
                return EditorCommand::SetCursor(CursorKind::Move);
            }
            // Clicked outside selection with Select tool -> start fresh selection
            self.selection = None;
            self.history.clear();
            self.recompute_button_layout(config);
            self.drag_mode = DragMode::Selecting {
                anchor: p,
                moved: false,
            };
            return EditorCommand::Redraw;
        }

        // 6. Eyedropper can pick anywhere
        if effective_tool == ToolKind::Eyedropper {
            return self.pick_color_at(p, config);
        }

        // 7. Drawing tools inside selection (or start new selection if outside when no text active)
        self.selected_annotation = None;
        if !sel.contains(p) {
            if self.active_text.is_some() {
                self.commit_active_text();
                return EditorCommand::Redraw;
            }
            self.drag_mode = DragMode::Selecting {
                anchor: p,
                moved: false,
            };
            self.selection = None;
            self.history.clear();
            self.recompute_button_layout(config);
            return EditorCommand::Redraw;
        }

        if effective_tool == ToolKind::Text {
            self.commit_active_text();
            self.active_text = Some(TextInputState {
                pos: p,
                text: String::new(),
                color: self.active_color,
                font_size: self.font_size,
            });
            return EditorCommand::Redraw;
        }

        if effective_tool == ToolKind::StepCounter {
            self.commit_active_text();
            let num = self.history.next_step;
            self.history.push(Annotation::Step {
                center: p,
                number: num,
                color: self.active_color,
                radius: (self.stroke_width * 2.2 + 9.0).clamp(11.0, 26.0),
            });
            return EditorCommand::Redraw;
        }

        if matches!(effective_tool, ToolKind::Checkmark | ToolKind::Cross) {
            self.commit_active_text();
            let mark_size = (self.stroke_width * 4.5 + 14.0).clamp(20.0, 64.0);
            let mark_thick = (self.stroke_width * 1.1).clamp(2.2, 10.0);
            let ann = if effective_tool == ToolKind::Checkmark {
                Annotation::Checkmark {
                    center: p,
                    size: mark_size,
                    color: self.active_color,
                    thickness: mark_thick,
                }
            } else {
                Annotation::Cross {
                    center: p,
                    size: mark_size,
                    color: self.active_color,
                    thickness: mark_thick,
                }
            };
            self.history.push(ann);
            return EditorCommand::Redraw;
        }

        self.commit_active_text();
        self.drag_mode = DragMode::Drawing {
            tool: effective_tool,
            anchor: p,
        };
        self.in_progress = match effective_tool {
            ToolKind::Pen => Some(Annotation::Freehand {
                points: vec![p],
                color: self.active_color,
                thickness: self.stroke_width,
                highlighter: false,
            }),
            ToolKind::Highlighter => Some(Annotation::Freehand {
                points: vec![p],
                color: self.active_color,
                thickness: (self.stroke_width * 4.5).max(16.0),
                highlighter: true,
            }),
            ToolKind::Line => Some(Annotation::Line {
                start: p,
                end: p,
                color: self.active_color,
                thickness: self.stroke_width,
            }),
            ToolKind::Arrow => Some(Annotation::Arrow {
                start: p,
                end: p,
                color: self.active_color,
                thickness: self.stroke_width,
            }),
            ToolKind::Rect => Some(Annotation::Rect {
                rect: Rect::new(p.x, p.y, 1, 1),
                color: self.active_color,
                thickness: self.stroke_width,
                filled: self.rect_filled,
            }),
            ToolKind::Ellipse => Some(Annotation::Ellipse {
                rect: Rect::new(p.x, p.y, 1, 1),
                color: self.active_color,
                thickness: self.stroke_width,
                filled: self.rect_filled,
            }),
            ToolKind::Pixelate => Some(Annotation::Pixelate {
                rect: Rect::new(p.x, p.y, 1, 1),
                block_size: self.pixelate_size,
            }),
            ToolKind::Blur => Some(Annotation::Blur {
                rect: Rect::new(p.x, p.y, 1, 1),
                radius: (self.pixelate_size / 2).max(4),
            }),
            _ => None,
        };
        EditorCommand::Redraw
    }

    pub fn on_mouse_move(
        &mut self,
        p: Point,
        mods: KeyModifiers,
        config: &AppConfig,
    ) -> EditorCommand {
        self.cursor_pos = p;
        let bounds = self.bounds();

        match self.drag_mode.clone() {
            DragMode::Idle => {
                if self.selection.is_none() {
                    self.update_hover_window(p, config);
                    return EditorCommand::Redraw;
                }
                let old_hover = self.hovered_button;
                self.hovered_button = self.hit_test_button(p);
                let cursor = self.cursor_for_idle(p, mods);
                if old_hover != self.hovered_button
                    || (self.hovered_button.is_some() && self.toast.is_none())
                    || (config.workflow.show_magnifier && self.active_tool == ToolKind::Eyedropper)
                {
                    return EditorCommand::Redraw;
                }
                EditorCommand::SetCursor(cursor)
            }
            DragMode::Selecting { anchor, moved } => {
                let dist_moved = moved || anchor.distance_sq(p) > 9;
                let r = if mods.shift {
                    Rect::from_points_square(anchor, p)
                } else {
                    Rect::from_points(anchor, p)
                }
                .clamp_to(bounds);
                if dist_moved && r.w >= 2 && r.h >= 2 {
                    self.selection = Some(r);
                }
                self.drag_mode = DragMode::Selecting {
                    anchor,
                    moved: dist_moved,
                };
                // Toolbars are hidden while creating a selection; lay them out on release.
                EditorCommand::Redraw
            }
            DragMode::MovingSelection {
                start_cursor,
                initial,
            } => {
                let dx = p.x - start_cursor.x;
                let dy = p.y - start_cursor.y;
                self.selection = Some(initial.translate(dx, dy, bounds));
                self.recompute_button_layout(config);
                EditorCommand::Redraw
            }
            DragMode::ResizingSelection {
                handle,
                start_cursor,
                initial,
            } => {
                let dx = p.x - start_cursor.x;
                let dy = p.y - start_cursor.y;
                self.selection = Some(ResizeHandle::apply_resize(
                    initial, handle, dx, dy, mods.shift, bounds,
                ));
                self.recompute_button_layout(config);
                EditorCommand::Redraw
            }
            DragMode::MovingAnnotation {
                index,
                last_cursor,
                before_items,
                before_step,
                moved,
            } => {
                let dx = p.x - last_cursor.x;
                let dy = p.y - last_cursor.y;
                let did_move = moved || dx != 0 || dy != 0;
                if dx != 0 || dy != 0 {
                    if let Some(ann) = self.history.items.get_mut(index) {
                        ann.translate(dx, dy);
                    }
                }
                self.drag_mode = DragMode::MovingAnnotation {
                    index,
                    last_cursor: p,
                    before_items,
                    before_step,
                    moved: did_move,
                };
                EditorCommand::Redraw
            }
            DragMode::ResizingImage {
                index,
                handle,
                start_cursor,
                initial_rect,
                aspect,
                before_items,
                before_step,
                moved,
            } => {
                let dx = p.x - start_cursor.x;
                let dy = p.y - start_cursor.y;
                let next_rect = resize_image_rect(
                    initial_rect,
                    handle,
                    dx,
                    dy,
                    aspect,
                    mods.shift,
                    bounds,
                );
                let did_move = moved || next_rect != initial_rect;
                if let Some(ann) = self.history.items.get_mut(index) {
                    ann.set_image_rect(next_rect);
                }
                self.drag_mode = DragMode::ResizingImage {
                    index,
                    handle,
                    start_cursor,
                    initial_rect,
                    aspect,
                    before_items,
                    before_step,
                    moved: did_move,
                };
                EditorCommand::Redraw
            }
            DragMode::Drawing { tool, anchor } => {
                let clamped = Point::new(
                    p.x.clamp(bounds.x, bounds.right() - 1),
                    p.y.clamp(bounds.y, bounds.bottom() - 1),
                );
                if let Some(ann) = &mut self.in_progress {
                    match ann {
                        Annotation::Freehand { points, .. } => {
                            if let Some(&last) = points.last() {
                                if last.distance_sq(clamped) >= 4 {
                                    points.push(clamped);
                                }
                            }
                        }
                        Annotation::Line { end, .. } | Annotation::Arrow { end, .. } => {
                            *end = if mods.shift {
                                snap_45_deg(anchor, clamped)
                            } else {
                                clamped
                            };
                        }
                        Annotation::Rect { rect, .. } | Annotation::Ellipse { rect, .. } => {
                            *rect = if mods.shift {
                                Rect::from_points_square(anchor, clamped)
                            } else {
                                Rect::from_points(anchor, clamped)
                            };
                        }
                        Annotation::Pixelate { rect, .. } | Annotation::Blur { rect, .. } => {
                            *rect = if mods.shift {
                                Rect::from_points_square(anchor, clamped)
                            } else {
                                Rect::from_points(anchor, clamped)
                            };
                        }
                        _ => {}
                    }
                } else {
                    let _ = tool;
                }
                EditorCommand::Redraw
            }
        }
    }

    pub fn on_mouse_up(
        &mut self,
        p: Point,
        _mods: KeyModifiers,
        config: &AppConfig,
    ) -> EditorCommand {
        self.cursor_pos = p;
        let mode = std::mem::replace(&mut self.drag_mode, DragMode::Idle);

        match mode {
            DragMode::Selecting { anchor: _, moved } => {
                if !moved {
                    if let Some(win) = &self.hovered_window {
                        if win.rect.w >= 4 && win.rect.h >= 4 {
                            self.selection = Some(win.rect);
                        }
                    }
                }
                self.recompute_button_layout(config);
                if self.selection.is_some() && config.workflow.auto_copy_on_select {
                    return EditorCommand::CopySelectionAndClose {
                        also_quick_save: config.workflow.auto_save_on_copy,
                    };
                }
                EditorCommand::Redraw
            }
            DragMode::Drawing { .. } => {
                if let Some(ann) = self.in_progress.take() {
                    let keep = match &ann {
                        Annotation::Rect { rect, .. }
                        | Annotation::Ellipse { rect, .. }
                        | Annotation::Pixelate { rect, .. }
                        | Annotation::Blur { rect, .. } => rect.w >= 2 && rect.h >= 2,
                        Annotation::Line { start, end, .. }
                        | Annotation::Arrow { start, end, .. } => start.distance_sq(*end) >= 4,
                        _ => true,
                    };
                    if keep {
                        self.history.push(ann);
                    }
                }
                EditorCommand::Redraw
            }
            DragMode::MovingAnnotation {
                before_items,
                before_step,
                moved,
                ..
            }
            | DragMode::ResizingImage {
                before_items,
                before_step,
                moved,
                ..
            } => {
                if moved {
                    self.history.record_undo_snapshot(before_items, before_step);
                }
                EditorCommand::Redraw
            }
            DragMode::MovingSelection { .. }
            | DragMode::ResizingSelection { .. }
            | DragMode::Idle => EditorCommand::Redraw,
        }
    }

    pub fn insert_image(&mut self, data: ImageData, config: &AppConfig) {
        let Some(sel) = self.selection else {
            return;
        };
        let src_w = data.width.max(1) as f32;
        let src_h = data.height.max(1) as f32;
        let max_w = ((sel.w as f32) * 0.78).max(16.0);
        let max_h = ((sel.h as f32) * 0.78).max(16.0);
        let scale = (max_w / src_w).min(max_h / src_h).min(1.0);
        let w = (src_w * scale).round().max(16.0) as i32;
        let h = (src_h * scale).round().max(16.0) as i32;
        let x = sel.x + (sel.w - w) / 2;
        let y = sel.y + (sel.h - h) / 2;
        let rect = Rect::new(x, y, w, h).clamp_to(self.bounds());

        self.commit_active_text();
        self.history.push(Annotation::Image {
            rect,
            data: Arc::new(data),
        });
        self.selected_annotation = Some(self.history.items.len() - 1);
        self.active_tool = ToolKind::Select;
        self.set_toast(format!("Added image ({w}×{h}) · Drag corners to resize"));
        self.recompute_button_layout(config);
    }

    fn hit_test_selected_image_handle(&self, p: Point) -> Option<(usize, ResizeHandle, Rect, f32)> {
        let idx = self.selected_annotation?;
        let ann = self.history.items.get(idx)?;
        let rect = ann.image_rect()?;
        let aspect = ann.image_aspect()?;
        for (handle, hr) in image_corner_handles(rect, 14) {
            if hr.contains(p) {
                return Some((idx, handle, rect, aspect));
            }
        }
        None
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn on_mouse_wheel(&mut self, delta: i32) -> EditorCommand {
        let dir = if delta > 0 { 1.0 } else { -1.0 };
        if self.active_tool == ToolKind::Select {
            if let Some(idx) = self.selected_annotation {
                if let Some((old_rect, aspect)) = self
                    .history
                    .items
                    .get(idx)
                    .and_then(|a| Some((a.image_rect()?, a.image_aspect()?)))
                {
                    let factor = if delta > 0 { 1.08f32 } else { 1.0 / 1.08f32 };
                    let bounds = self.bounds();
                    let max_scale_w = bounds.w as f32 / old_rect.w.max(1) as f32;
                    let max_scale_h = bounds.h as f32 / old_rect.h.max(1) as f32;
                    let max_factor = max_scale_w.min(max_scale_h).max(1.0);
                    let f = factor.min(max_factor);
                    let mut nw = (old_rect.w as f32 * f).round() as i32;
                    let mut nh = (nw as f32 / aspect.max(0.05)).round() as i32;
                    if nw < 16 || nh < 16 {
                        if aspect >= 1.0 {
                            nh = 16;
                            nw = (16.0 * aspect).round().max(16.0) as i32;
                        } else {
                            nw = 16;
                            nh = (16.0 / aspect.max(0.05)).round().max(16.0) as i32;
                        }
                    }
                    nw = nw.min(bounds.w);
                    nh = nh.min(bounds.h);
                    let c = old_rect.center();
                    let new_rect = Rect::new(c.x - nw / 2, c.y - nh / 2, nw, nh)
                        .translate(0, 0, bounds);
                    if new_rect != old_rect {
                        let before_items = self.history.items.clone();
                        let before_step = self.history.next_step;
                        self.history.record_undo_snapshot(before_items, before_step);
                        if let Some(ann) = self.history.items.get_mut(idx) {
                            ann.set_image_rect(new_rect);
                        }
                        self.set_toast(format!("Image {}×{}", new_rect.w, new_rect.h));
                    }
                    return EditorCommand::Redraw;
                }
            }
        }
        match self.active_tool {
            ToolKind::Text => {
                self.font_size = (self.font_size + dir * 2.0).clamp(10.0, 96.0);
                if let Some(t) = &mut self.active_text {
                    t.font_size = self.font_size;
                }
                self.set_toast(format!("Font {}px", self.font_size as i32));
            }
            ToolKind::Pixelate | ToolKind::Blur => {
                let next = (self.pixelate_size as i32 + (dir as i32) * 2).clamp(4, 48);
                self.pixelate_size = next as u32;
                self.set_toast(format!("Strength {}px", self.pixelate_size));
            }
            _ => {
                self.stroke_width = (self.stroke_width + dir).clamp(1.0, 50.0);
                self.set_toast(format!("Stroke {}px", self.stroke_width as i32));
            }
        }
        EditorCommand::Redraw
    }

    pub fn on_key_down(
        &mut self,
        key: VirtualKey,
        mods: KeyModifiers,
        config: &AppConfig,
    ) -> EditorCommand {
        // Handle active on-canvas text editing first
        if let Some(text_state) = &mut self.active_text {
            match key {
                VirtualKey::Escape => {
                    self.active_text = None;
                    return EditorCommand::Redraw;
                }
                VirtualKey::Enter => {
                    if mods.ctrl {
                        self.commit_active_text();
                    } else {
                        text_state.text.push('\n');
                    }
                    return EditorCommand::Redraw;
                }
                VirtualKey::Backspace => {
                    text_state.text.pop();
                    return EditorCommand::Redraw;
                }
                VirtualKey::Char(ch) if !mods.ctrl && !mods.alt => {
                    if !ch.is_control() {
                        text_state.text.push(ch);
                    }
                    return EditorCommand::Redraw;
                }
                _ => {}
            }
        }

        match key {
            VirtualKey::Escape => {
                if self.in_progress.is_some() {
                    self.in_progress = None;
                    self.drag_mode = DragMode::Idle;
                    return EditorCommand::Redraw;
                }
                if self.selected_annotation.is_some() {
                    self.selected_annotation = None;
                    return EditorCommand::Redraw;
                }
                if self.selection.is_some() {
                    self.selection = None;
                    self.history.clear();
                    self.recompute_button_layout(config);
                    return EditorCommand::Redraw;
                }
                EditorCommand::Cancel
            }
            VirtualKey::Enter => {
                if self.selection.is_some() {
                    self.commit_active_text();
                    match config.workflow.enter_action {
                        EnterAction::CopyAndClose => EditorCommand::CopySelectionAndClose {
                            also_quick_save: config.workflow.auto_save_on_copy,
                        },
                        EnterAction::QuickSaveAndClose => EditorCommand::QuickSaveAndClose,
                        EnterAction::CopyAndQuickSave => {
                            EditorCommand::CopySelectionAndClose { also_quick_save: true }
                        }
                    }
                } else {
                    EditorCommand::None
                }
            }
            VirtualKey::Delete | VirtualKey::Backspace => {
                if let Some(idx) = self.selected_annotation {
                    if self.history.remove(idx) {
                        self.selected_annotation = None;
                        self.set_toast("Removed selected item (Ctrl+Z to undo)");
                        return EditorCommand::Redraw;
                    }
                    self.selected_annotation = None;
                }
                if key == VirtualKey::Delete && self.history.clear_undoable() {
                    self.selected_annotation = None;
                    self.set_toast("Cleared annotations");
                    return EditorCommand::Redraw;
                }
                EditorCommand::None
            }
            VirtualKey::Left | VirtualKey::Right | VirtualKey::Up | VirtualKey::Down => {
                let step = if mods.shift { 10 } else { 1 };
                let (dx, dy) = match key {
                    VirtualKey::Left => (-step, 0),
                    VirtualKey::Right => (step, 0),
                    VirtualKey::Up => (0, -step),
                    VirtualKey::Down => (0, step),
                    _ => (0, 0),
                };
                if let Some(idx) = self.selected_annotation {
                    if idx < self.history.items.len() {
                        let before_items = self.history.items.clone();
                        let before_step = self.history.next_step;
                        self.history.record_undo_snapshot(before_items, before_step);
                        self.history.items[idx].translate(dx, dy);
                        return EditorCommand::Redraw;
                    }
                    self.selected_annotation = None;
                }
                if let Some(sel) = self.selection {
                    self.selection = Some(sel.translate(dx, dy, self.bounds()));
                    self.recompute_button_layout(config);
                    return EditorCommand::Redraw;
                }
                EditorCommand::None
            }
            VirtualKey::Char(ch) => {
                let upper = ch.to_ascii_uppercase();
                if mods.ctrl {
                    match upper {
                        'C' => {
                            if self.selection.is_some() {
                                self.commit_active_text();
                                return EditorCommand::CopySelectionAndClose {
                                    also_quick_save: config.workflow.auto_save_on_copy,
                                };
                            }
                        }
                        'V' => {
                            if self.selection.is_some() {
                                self.commit_active_text();
                                return EditorCommand::PasteImageFromClipboard;
                            }
                        }
                        'O' => {
                            if self.selection.is_some() {
                                self.commit_active_text();
                                return EditorCommand::InsertImageFromFile;
                            }
                        }
                        'S' => {
                            if self.selection.is_some() {
                                self.commit_active_text();
                                return if mods.shift {
                                    EditorCommand::SaveAsDialog
                                } else {
                                    EditorCommand::QuickSaveAndClose
                                };
                            }
                        }
                        'P' => {
                            if self.selection.is_some() {
                                self.commit_active_text();
                                return EditorCommand::PinSelection;
                            }
                        }
                        'Z' => {
                            let changed = if mods.shift {
                                self.history.redo()
                            } else {
                                self.history.undo()
                            };
                            if changed {
                                self.selected_annotation = None;
                                return EditorCommand::Redraw;
                            }
                        }
                        'Y' => {
                            if self.history.redo() {
                                self.selected_annotation = None;
                                return EditorCommand::Redraw;
                            }
                        }
                        'A' => {
                            self.selection = Some(self.bounds());
                            self.recompute_button_layout(config);
                            return EditorCommand::Redraw;
                        }
                        _ => {}
                    }
                    return EditorCommand::None;
                }

                // Single-key shortcuts (no Ctrl)
                if upper == 'G' && self.selection.is_some() {
                    self.commit_active_text();
                    return EditorCommand::InsertImageFromFile;
                }
                if upper == 'C' {
                    return self.pick_color_at(self.cursor_pos, config);
                }
                if upper == 'F' {
                    self.rect_filled = !self.rect_filled;
                    self.set_toast(if self.rect_filled { "Shape Fill: ON" } else { "Shape Fill: OFF" });
                    return EditorCommand::Redraw;
                }
                if let Some(tool) = ToolKind::from_shortcut_key(upper) {
                    self.commit_active_text();
                    self.active_tool = tool;
                    self.set_toast(tool.label());
                    return EditorCommand::Redraw;
                }
                EditorCommand::None
            }
        }
    }

    pub fn commit_active_text(&mut self) {
        if let Some(state) = self.active_text.take() {
            if !state.text.trim().is_empty() {
                self.history.push(Annotation::Text {
                    pos: state.pos,
                    text: state.text,
                    color: state.color,
                    font_size: state.font_size,
                });
            }
        }
    }

    fn pick_color_at(&mut self, p: Point, config: &AppConfig) -> EditorCommand {
        if let Some(c) = self.get_raw_pixel(p) {
            let formatted = config.workflow.color_format.format_color(c);
            self.active_color = c;
            self.set_toast(format!("Copied {formatted}"));
            EditorCommand::CopyTextToClipboard(formatted)
        } else {
            EditorCommand::None
        }
    }

    pub fn get_raw_pixel(&self, p: Point) -> Option<Color> {
        if p.x < 0 || p.y < 0 || p.x >= self.width as i32 || p.y >= self.height as i32 {
            return None;
        }
        let idx = ((p.y as usize) * (self.width as usize) + (p.x as usize)) * 4;
        Some(Color::from_bgra_bytes([
            self.raw_bgra[idx],
            self.raw_bgra[idx + 1],
            self.raw_bgra[idx + 2],
            255,
        ]))
    }

    pub fn cursor_for_idle(&self, p: Point, mods: KeyModifiers) -> CursorKind {
        if self.hit_test_button(p).is_some() {
            return CursorKind::Arrow;
        }
        let Some(sel) = self.selection else {
            return CursorKind::Crosshair;
        };
        if let Some((_, h, _, _)) = self.hit_test_selected_image_handle(p) {
            return h.into();
        }
        if let Some(h) = ResizeHandle::hit_test_handles(sel, p, 14) {
            return h.into();
        }
        let tool = if mods.space {
            ToolKind::Select
        } else {
            self.active_tool
        };
        if tool == ToolKind::Select {
            if sel.contains(p) {
                CursorKind::Move
            } else {
                CursorKind::Crosshair
            }
        } else if tool == ToolKind::Text && sel.contains(p) {
            CursorKind::Text
        } else {
            CursorKind::Crosshair
        }
    }

    fn hit_test_button(&self, p: Point) -> Option<UiButtonId> {
        self.cached_buttons
            .iter()
            .find(|b| b.rect.contains(p))
            .map(|b| b.rect_id())
    }

    fn activate_button(&mut self, id: UiButtonId, config: &AppConfig) -> EditorCommand {
        match id {
            UiButtonId::Tool(t) => {
                self.active_tool = t;
                self.set_toast(t.label());
                EditorCommand::Redraw
            }
            UiButtonId::InsertImage => {
                self.commit_active_text();
                EditorCommand::InsertImageFromFile
            }
            UiButtonId::PasteImage => {
                self.commit_active_text();
                EditorCommand::PasteImageFromClipboard
            }
            UiButtonId::FillToggle => {
                self.rect_filled = !self.rect_filled;
                self.set_toast(if self.rect_filled { "Shape Fill: ON" } else { "Shape Fill: OFF" });
                EditorCommand::Redraw
            }
            UiButtonId::StrokeSize => {
                match self.active_tool {
                    ToolKind::Text => {
                        let next = match self.font_size.round() as i32 {
                            0..=18 => 22.0,
                            19..=26 => 30.0,
                            27..=36 => 42.0,
                            _ => 16.0,
                        };
                        self.font_size = next;
                        if let Some(t) = &mut self.active_text {
                            t.font_size = next;
                        }
                        self.set_toast(format!("Font {}px", next as i32));
                    }
                    ToolKind::Pixelate | ToolKind::Blur => {
                        let next = match self.pixelate_size {
                            0..=10 => 14,
                            11..=18 => 22,
                            _ => 8,
                        };
                        self.pixelate_size = next;
                        self.set_toast(format!("Strength {}px", next));
                    }
                    _ => {
                        let next = match self.stroke_width.round() as i32 {
                            0..=2 => 4.0,
                            3..=5 => 7.0,
                            6..=9 => 12.0,
                            _ => 2.0,
                        };
                        self.stroke_width = next;
                        self.set_toast(format!("Stroke {}px", next as i32));
                    }
                }
                EditorCommand::Redraw
            }
            UiButtonId::ColorSwatch(idx) => {
                if let Some(&c) = config.tools.palette.get(idx) {
                    self.active_color = c;
                    if let Some(t) = &mut self.active_text {
                        t.color = c;
                    }
                    self.set_toast(format!("Color {}", c.to_hex_rgb()));
                }
                EditorCommand::Redraw
            }
            UiButtonId::CustomColor => EditorCommand::PickCustomColor,
            UiButtonId::Undo => {
                self.history.undo();
                self.selected_annotation = None;
                EditorCommand::Redraw
            }
            UiButtonId::Redo => {
                self.history.redo();
                self.selected_annotation = None;
                EditorCommand::Redraw
            }
            UiButtonId::Copy => EditorCommand::CopySelectionAndClose {
                also_quick_save: config.workflow.auto_save_on_copy,
            },
            UiButtonId::QuickSave => EditorCommand::QuickSaveAndClose,
            UiButtonId::SaveAs => EditorCommand::SaveAsDialog,
            UiButtonId::Pin => EditorCommand::PinSelection,
            UiButtonId::Settings => EditorCommand::OpenSettings,
            UiButtonId::Close => EditorCommand::Cancel,
        }
    }

    fn toolbar_metrics(&self, config: &AppConfig) -> (i32, i32, i32, i32, i32, (i32, i32), (i32, i32)) {
        let scale = config.theme.toolbar_scale.clamp(0.85, 1.5);
        let btn = (32.0 * scale).round() as i32;
        let pad = (7.0 * scale).round() as i32;
        let gap = (4.0 * scale).round() as i32;
        let palette_len = config.tools.palette.len().min(10);
        let swatch_sz = (22.0 * scale).round() as i32;

        let tool_cols = 2i32;
        let tool_rows = ((ToolKind::ALL.len() as i32) + tool_cols - 1) / tool_cols;
        let swatch_rows = ((palette_len as i32) + 1) / 2;

        let v_w = pad * 2 + tool_cols * btn + (tool_cols - 1) * gap;
        let tools_h = (tool_rows + 2) * btn + (tool_rows + 1) * gap; // tools grid + Insert/Paste row + Fill/Size row
        let swatches_h = swatch_rows * swatch_sz + (swatch_rows - 1).max(0) * 6 + 6 + (swatch_sz + 2);
        let v_h = pad * 2 + tools_h + 15 + swatches_h;

        // 8 action buttons + 2 grouped vertical dividers (9px each)
        let div_extra = 2 * (9 + gap);
        let h_w = pad * 2 + 8 * btn + 7 * gap + div_extra;
        let h_h = btn + pad * 2;
        (btn, pad, gap, swatch_sz, palette_len as i32, (v_w, v_h), (h_w, h_h))
    }

    pub fn recompute_button_layout(&mut self, config: &AppConfig) {
        self.cached_buttons.clear();
        let Some(sel) = self.selection else {
            return;
        };
        let (btn, pad, gap, swatch_sz, palette_len, (v_w, v_h), (h_w, h_h)) =
            self.toolbar_metrics(config);

        let tool_cols = 2i32;
        let tool_rows = ((ToolKind::ALL.len() as i32) + tool_cols - 1) / tool_cols;
        let swatch_cols = 2i32;
        let swatch_rows = (palette_len + 1) / 2;

        let actions = [
            UiButtonId::Undo,
            UiButtonId::Redo,
            UiButtonId::Copy,
            UiButtonId::QuickSave,
            UiButtonId::SaveAs,
            UiButtonId::Pin,
            UiButtonId::Settings,
            UiButtonId::Close,
        ];

        let layout = compute_toolbar_layout(
            sel,
            self.bounds(),
            (v_w, v_h),
            (h_w, h_h),
            (130, 26),
            10,
        );

        let bx = layout.vertical_bar.x + pad;
        let by = layout.vertical_bar.y + pad;
        for (i, &tool) in ToolKind::ALL.iter().enumerate() {
            let col = (i as i32) % tool_cols;
            let row = (i as i32) / tool_cols;
            self.cached_buttons.push(HitButton {
                id: UiButtonId::Tool(tool),
                rect: Rect::new(bx + col * (btn + gap), by + row * (btn + gap), btn, btn),
            });
        }
        let mut cy = by + tool_rows * (btn + gap);
        self.cached_buttons.push(HitButton {
            id: UiButtonId::InsertImage,
            rect: Rect::new(bx, cy, btn, btn),
        });
        self.cached_buttons.push(HitButton {
            id: UiButtonId::PasteImage,
            rect: Rect::new(bx + btn + gap, cy, btn, btn),
        });
        cy += btn + gap;
        self.cached_buttons.push(HitButton {
            id: UiButtonId::FillToggle,
            rect: Rect::new(bx, cy, btn, btn),
        });
        self.cached_buttons.push(HitButton {
            id: UiButtonId::StrokeSize,
            rect: Rect::new(bx + btn + gap, cy, btn, btn),
        });
        cy += btn + 15;

        let grid_w = swatch_cols * swatch_sz + 8;
        let grid_x0 = layout.vertical_bar.x + (v_w - grid_w) / 2;
        for i in 0..(palette_len as usize) {
            let col = (i as i32) % swatch_cols;
            let row = (i as i32) / swatch_cols;
            self.cached_buttons.push(HitButton {
                id: UiButtonId::ColorSwatch(i),
                rect: Rect::new(
                    grid_x0 + col * (swatch_sz + 8),
                    cy + row * (swatch_sz + 6),
                    swatch_sz,
                    swatch_sz,
                ),
            });
        }
        let full_w = tool_cols * btn + (tool_cols - 1) * gap;
        let custom_y = cy + swatch_rows * swatch_sz + (swatch_rows - 1).max(0) * 6 + 6;
        self.cached_buttons.push(HitButton {
            id: UiButtonId::CustomColor,
            rect: Rect::new(bx, custom_y, full_w, swatch_sz + 2),
        });

        let mut hx = layout.horizontal_bar.x + pad;
        let hy = layout.horizontal_bar.y + pad;
        for (i, act) in actions.into_iter().enumerate() {
            if i == 2 || i == 6 {
                hx += 9 + gap;
            }
            self.cached_buttons.push(HitButton {
                id: act,
                rect: Rect::new(hx, hy, btn, btn),
            });
            hx += btn + gap;
        }
    }

    pub fn render_frame(
        &self,
        out: &mut Canvas<impl DerefMut<Target = [u8]>>,
        font: &FontRenderer,
        config: &AppConfig,
    ) {
        // 1. Copy precomputed dimmed full-screen backdrop
        out.copy_from_slice_bgra(&self.dimmed_bgra);

        let Some(sel) = self.selection else {
            // Pre-selection: highlight hovered window + crisp crosshair guide + hint pill
            if let Some(win) = &self.hovered_window {
                out.copy_rect_from(&self.raw_bgra, win.rect);
                out.stroke_rect_styled(
                    win.rect,
                    config.theme.border_width as i32,
                    config.theme.accent_color,
                    config.theme.border_style,
                );
                let label = if win.title.is_empty() {
                    format!("Click to capture {} x {}", win.rect.w, win.rect.h)
                } else {
                    let short: String = win.title.chars().take(36).collect();
                    format!("{short} ({}x{})", win.rect.w, win.rect.h)
                };
                self.draw_badge(
                    out,
                    font,
                    Point::new(win.rect.x + 8, (win.rect.y - 30).max(8)),
                    &label,
                    config,
                );
            } else {
                // Subtle full-screen crosshair guide lines
                let guide = config.theme.accent_color.with_alpha(95);
                out.fill_rect(Rect::new(self.cursor_pos.x, 0, 1, self.height as i32), guide);
                out.fill_rect(Rect::new(0, self.cursor_pos.y, self.width as i32, 1), guide);
            }

            if config.workflow.show_magnifier {
                self.draw_magnifier(out, font, config);
            }

            let hint = "Drag to select region  ·  Click window to snap  ·  Esc to cancel";
            let (hw, _) = font.measure_text(hint, BADGE_TEXT_SIZE);
            self.draw_badge(
                out,
                font,
                Point::new((self.width as i32 - hw - 2 * BADGE_PADDING_X) / 2, 18),
                hint,
                config,
            );
            return;
        };

        // 2. Restore bright crystal-clear pixels inside selection
        out.copy_rect_from(&self.raw_bgra, sel);

        // 3. Render committed annotations + live in-progress annotation + active text box
        for ann in &self.history.items {
            ann.render(out, font);
        }
        if let Some(live) = &self.in_progress {
            live.render(out, font);
        }
        if let Some(t) = &self.active_text {
            let display = format!("{}|", t.text);
            let (tw, th) = font.measure_text(&display, t.font_size);
            let box_rect = Rect::new(t.pos.x - 4, t.pos.y - 3, tw.max(24) + 10, th.max(20) + 6);
            out.fill_rounded_rect(box_rect, 4.0, Color::rgba(0, 0, 0, 90));
            out.stroke_rounded_rect(box_rect, 4.0, 1.2, config.theme.accent_color);
            font.draw_text(out, t.pos.x, t.pos.y, &display, t.font_size, t.color, true);
        }

        // 4. Selection border & 8 crisp resize handles
        out.stroke_rect_styled(
            sel,
            config.theme.border_width as i32,
            config.theme.accent_color,
            config.theme.border_style,
        );
        for (_, hr) in ResizeHandle::handle_rects(sel, 9) {
            out.fill_rounded_rect(hr.expand(2), 3.0, Color::rgba(0, 0, 0, 95));
            out.fill_rounded_rect(hr, 2.5, Color::WHITE);
            out.stroke_rounded_rect(hr, 2.5, 1.4, config.theme.accent_color);
        }

        // Selected image outline & 4 circular corner handles
        if let Some(idx) = self.selected_annotation {
            if let Some(img_rect) = self.history.items.get(idx).and_then(Annotation::image_rect) {
                out.stroke_rect(img_rect.expand(1), 1.0, Color::rgba(0, 0, 0, 150), false);
                out.stroke_rect(img_rect, 1.5, config.theme.accent_color, false);
                for (_, hr) in image_corner_handles(img_rect, 9) {
                    let hc = hr.center();
                    out.draw_circle(hc, 6.2, true, 1.0, Color::rgba(0, 0, 0, 110));
                    out.draw_circle(hc, 4.5, true, 1.0, Color::WHITE);
                    out.draw_circle(hc, 4.5, false, 1.5, config.theme.accent_color);
                }
            }
        }

        // 5. Dimension pill & toolbars
        let (btn, pad, gap, _, _, (v_w, v_h), (h_w, h_h)) = self.toolbar_metrics(config);

        let dim_label = format!("{} × {}", sel.w, sel.h);
        let (dw, dh) = font.measure_text_styled(&dim_label, BADGE_TEXT_SIZE, TextStyle::Mono);
        let layout = compute_toolbar_layout(
            sel,
            self.bounds(),
            (v_w, v_h),
            (h_w, h_h),
            (dw + 2 * BADGE_PADDING_X, dh + 2 * BADGE_PADDING_Y),
            10,
        );

        let rad = config.theme.corner_radius as f32;
        self.draw_badge_styled(
            out,
            font,
            Point::new(layout.size_pill.x, layout.size_pill.y),
            &dim_label,
            TextStyle::Mono,
            config,
        );

        // Draw floating panels unless currently dragging a selection resize/create
        if !matches!(self.drag_mode, DragMode::Selecting { .. }) {
            out.fill_panel_with_shadow(
                layout.vertical_bar,
                rad,
                config.theme.toolbar_bg,
                config.theme.toolbar_border,
                105,
            );
            out.fill_panel_with_shadow(
                layout.horizontal_bar,
                rad,
                config.theme.toolbar_bg,
                config.theme.toolbar_border,
                105,
            );

            // Subtle horizontal divider separating tools grid from color swatches
            let tool_rows = ((ToolKind::ALL.len() as i32) + 1) / 2;
            let v_div_y = layout.vertical_bar.y + pad + (tool_rows + 1) * (btn + gap) + btn + 7;
            out.fill_rect(
                Rect::new(
                    layout.vertical_bar.x + pad + 2,
                    v_div_y,
                    layout.vertical_bar.w - pad * 2 - 4,
                    1,
                ),
                config.theme.toolbar_border.with_alpha(120),
            );

            // Two subtle vertical dividers in horizontal action bar: [Undo,Redo] | [Copy..Pin] | [Settings,Close]
            let div1_x = layout.horizontal_bar.x + pad + 2 * btn + gap + (9 + gap) / 2;
            let div2_x = layout.horizontal_bar.x + pad + 6 * btn + 5 * gap + (9 + gap) + (9 + gap) / 2;
            let div_h = (btn - 10).max(14);
            let div_y = layout.horizontal_bar.y + pad + (btn - div_h) / 2;
            let div_col = config.theme.toolbar_border.with_alpha(130);
            out.fill_rect(Rect::new(div1_x, div_y, 1, div_h), div_col);
            out.fill_rect(Rect::new(div2_x, div_y, 1, div_h), div_col);

            for hb in &self.cached_buttons {
                self.draw_button(out, font, hb, config);
            }
        }

        // 6. Magnifier during selection drag, resize, or eyedropper
        if config.workflow.show_magnifier
            && (matches!(
                self.drag_mode,
                DragMode::Selecting { .. } | DragMode::ResizingSelection { .. }
            ) || self.active_tool == ToolKind::Eyedropper)
        {
            self.draw_magnifier(out, font, config);
        }

        // 7. Tooltip or toast
        if let Some((msg, _)) = &self.toast {
            let (tw, th) = font.measure_text(msg, BADGE_TEXT_SIZE);
            let pill = layout.size_pill;
            let x = pill.right() + 8;
            let toast_pos = if x + tw + 2 * BADGE_PADDING_X + 8 <= self.width as i32 {
                Point::new(x, pill.y)
            } else if pill.y >= th + 2 * BADGE_PADDING_Y + 16 {
                Point::new(pill.x, pill.y - th - 2 * BADGE_PADDING_Y - 8)
            } else {
                Point::new(pill.x, pill.bottom() + 8)
            };
            self.draw_badge(out, font, toast_pos, msg, config);
        } else if let Some(hovered) = self.hovered_button {
            let tip = hovered.tooltip();
            let pos = Point::new(self.cursor_pos.x + 14, self.cursor_pos.y - 38);
            self.draw_badge(out, font, pos, &tip, config);
        }
    }

    fn draw_button(
        &self,
        out: &mut Canvas<impl DerefMut<Target = [u8]>>,
        font: &FontRenderer,
        hb: &HitButton,
        config: &AppConfig,
    ) {
        let is_hovered = self.hovered_button == Some(hb.id);
        let is_active = match hb.id {
            UiButtonId::Tool(t) => self.active_tool == t,
            UiButtonId::FillToggle => self.rect_filled,
            _ => false,
        };

        if let UiButtonId::ColorSwatch(idx) = hb.id {
            if let Some(&c) = config.tools.palette.get(idx) {
                let selected = c == self.active_color;
                if selected {
                    out.stroke_rounded_rect(hb.rect.expand(2), 6.0, 2.0, Color::WHITE);
                    out.stroke_rounded_rect(hb.rect.expand(1), 5.0, 1.0, Color::rgba(0, 0, 0, 160));
                } else if is_hovered {
                    out.stroke_rounded_rect(hb.rect.expand(2), 6.0, 1.5, Color::rgba(255, 255, 255, 190));
                }
                out.fill_rounded_rect(hb.rect, 4.5, c);
                out.stroke_rounded_rect(hb.rect, 4.5, 1.0, Color::rgba(255, 255, 255, 45));
            }
            return;
        }

        if let UiButtonId::StrokeSize = hb.id {
            let bg = if is_hovered {
                config.theme.toolbar_hover
            } else {
                config.theme.toolbar_border.with_alpha(55)
            };
            out.fill_rounded_rect(hb.rect, 6.0, bg);
            out.stroke_rounded_rect(hb.rect, 6.0, 1.0, config.theme.toolbar_border.with_alpha(120));
            let val = match self.active_tool {
                ToolKind::Text => format!("{}", self.font_size.round() as i32),
                ToolKind::Pixelate | ToolKind::Blur => format!("{}", self.pixelate_size),
                _ => format!("{}", self.stroke_width.round() as i32),
            };
            font.draw_text_centered_in_rect(
                out,
                hb.rect,
                &val,
                11.5,
                TextStyle::Mono,
                config.theme.toolbar_text,
            );
            return;
        }

        if let UiButtonId::CustomColor = hb.id {
            out.fill_rounded_rect(
                hb.rect,
                6.0,
                if is_hovered {
                    config.theme.toolbar_hover
                } else {
                    self.active_color
                },
            );
            out.stroke_rounded_rect(
                hb.rect,
                6.0,
                1.0,
                if is_hovered {
                    config.theme.toolbar_text.with_alpha(140)
                } else {
                    Color::rgba(255, 255, 255, 70)
                },
            );
            let fg = if is_hovered {
                config.theme.toolbar_text
            } else {
                self.active_color.contrasting_fg()
            };
            font.draw_text_centered_in_rect(out, hb.rect, "+", 16.0, TextStyle::Semibold, fg);
            return;
        }

        let is_primary_copy = hb.id == UiButtonId::Copy;
        let is_close = hb.id == UiButtonId::Close;

        let fg = if is_active {
            out.fill_rounded_rect(hb.rect, 7.0, config.theme.accent_color);
            config.theme.accent_color.contrasting_fg()
        } else if is_close && is_hovered {
            out.fill_rounded_rect(hb.rect, 7.0, Color::rgb(220, 60, 60));
            Color::WHITE
        } else if is_primary_copy {
            let bg = if is_hovered {
                config.theme.accent_color
            } else {
                config.theme.accent_color.with_alpha(52)
            };
            out.fill_rounded_rect(hb.rect, 7.0, bg);
            out.stroke_rounded_rect(hb.rect, 7.0, 1.0, config.theme.accent_color.with_alpha(145));
            if is_hovered {
                config.theme.accent_color.contrasting_fg()
            } else {
                config.theme.toolbar_text
            }
        } else {
            if is_hovered {
                out.fill_rounded_rect(hb.rect, 7.0, config.theme.toolbar_hover);
            }
            config.theme.toolbar_text
        };

        let icon = match hb.id {
            UiButtonId::Tool(t) => IconKind::Tool(t),
            UiButtonId::InsertImage => IconKind::InsertImage,
            UiButtonId::PasteImage => IconKind::PasteImage,
            UiButtonId::FillToggle => IconKind::FillToggle(self.rect_filled),
            UiButtonId::Undo => IconKind::Undo,
            UiButtonId::Redo => IconKind::Redo,
            UiButtonId::Copy => IconKind::Copy,
            UiButtonId::QuickSave => IconKind::Save,
            UiButtonId::SaveAs => IconKind::SaveAs,
            UiButtonId::Pin => IconKind::Pin,
            UiButtonId::Settings => IconKind::Settings,
            UiButtonId::Close => IconKind::Close,
            UiButtonId::StrokeSize | UiButtonId::ColorSwatch(_) | UiButtonId::CustomColor => return,
        };
        let icon_sz = hb.rect.w.min(hb.rect.h) - 2;
        draw_icon(out, icon, hb.rect.center(), icon_sz, fg);
    }

    fn draw_badge(
        &self,
        out: &mut Canvas<impl DerefMut<Target = [u8]>>,
        font: &FontRenderer,
        pos: Point,
        text: &str,
        config: &AppConfig,
    ) {
        self.draw_badge_styled(out, font, pos, text, TextStyle::Regular, config);
    }

    fn draw_badge_styled(
        &self,
        out: &mut Canvas<impl DerefMut<Target = [u8]>>,
        font: &FontRenderer,
        pos: Point,
        text: &str,
        style: TextStyle,
        config: &AppConfig,
    ) {
        let inset = 8;
        let text = font.fit_label_styled(
            text,
            BADGE_TEXT_SIZE,
            self.width as i32 - 2 * (inset + BADGE_PADDING_X),
            style,
        );
        if text.is_empty() {
            return;
        }
        let (tw, th) = font.measure_text_styled(&text, BADGE_TEXT_SIZE, style);
        let width = tw + 2 * BADGE_PADDING_X;
        let height = (th + 2 * BADGE_PADDING_Y - 2).max(26);
        let x = pos.x.clamp(inset, (self.width as i32 - width - inset).max(inset));
        let y = pos.y.clamp(inset, (self.height as i32 - height - inset).max(inset));
        let r = Rect::new(x, y, width, height);
        out.fill_panel_with_shadow(
            r,
            7.0,
            config.theme.toolbar_bg,
            config.theme.toolbar_border,
            88,
        );
        font.draw_text_centered_in_rect(
            out,
            r,
            &text,
            BADGE_TEXT_SIZE,
            style,
            config.theme.toolbar_text,
        );
    }

    fn draw_magnifier(
        &self,
        out: &mut Canvas<impl DerefMut<Target = [u8]>>,
        font: &FontRenderer,
        config: &AppConfig,
    ) {
        let zoom = config.workflow.magnifier_zoom.clamp(4, 16) as i32;
        let sample_half = 5i32; // 11x11 sampled pixels
        let grid_px = (sample_half * 2 + 1) * zoom;
        let center_color = self.get_raw_pixel(self.cursor_pos).unwrap_or(Color::BLACK);
        let color_str = config.workflow.color_format.format_color(center_color);
        let coord = format!("{}, {}  ·  C copy", self.cursor_pos.x, self.cursor_pos.y);
        let (color_w, color_h) = font.measure_text_styled(&color_str, MAGNIFIER_COLOR_SIZE, TextStyle::Mono);
        let (coord_w, coord_h) = font.measure_text_styled(&coord, MAGNIFIER_POSITION_SIZE, TextStyle::Mono);
        let box_w = (grid_px + 14).max(146).max(color_w + 38).max(coord_w + 18);
        let box_h = grid_px + color_h.max(15) + coord_h + 24;

        let mut mx = self.cursor_pos.x + 22;
        let mut my = self.cursor_pos.y + 22;
        if mx + box_w + 8 > self.width as i32 {
            mx = self.cursor_pos.x - box_w - 22;
        }
        if my + box_h + 8 > self.height as i32 {
            my = self.cursor_pos.y - box_h - 22;
        }
        mx = mx.max(8);
        my = my.max(8);

        let panel = Rect::new(mx, my, box_w, box_h);
        out.fill_panel_with_shadow(
            panel,
            9.0,
            config.theme.toolbar_bg,
            config.theme.toolbar_border,
            110,
        );

        let gx0 = mx + (box_w - grid_px) / 2;
        let gy0 = my + 7;
        for dy in -sample_half..=sample_half {
            for dx in -sample_half..=sample_half {
                let c = self
                    .get_raw_pixel(Point::new(self.cursor_pos.x + dx, self.cursor_pos.y + dy))
                    .unwrap_or(Color::BLACK);
                let cell = Rect::new(
                    gx0 + (dx + sample_half) * zoom,
                    gy0 + (dy + sample_half) * zoom,
                    zoom,
                    zoom,
                );
                out.fill_rect(cell, c);
            }
        }
        if zoom >= 8 {
            let grid_line = Color::rgba(255, 255, 255, 24);
            for i in 1..(sample_half * 2 + 1) {
                out.fill_rect(Rect::new(gx0 + i * zoom, gy0, 1, grid_px), grid_line);
                out.fill_rect(Rect::new(gx0, gy0 + i * zoom, grid_px, 1), grid_line);
            }
        }
        out.stroke_rect(Rect::new(gx0, gy0, grid_px, grid_px), 1.0, config.theme.toolbar_border.with_alpha(150), false);

        // Dual-contrast center pixel reticle
        let center_cell = Rect::new(
            gx0 + sample_half * zoom,
            gy0 + sample_half * zoom,
            zoom,
            zoom,
        );
        out.stroke_rect(center_cell.expand(1), 1.0, Color::rgba(0, 0, 0, 180), false);
        out.stroke_rect(center_cell, 1.5, config.theme.accent_color, false);

        let readout_y = gy0 + grid_px + 7;
        let swatch = Rect::new(mx + 9, readout_y + (color_h.max(15) - 13) / 2, 13, 13);
        out.fill_rounded_rect(swatch, 3.0, center_color);
        out.stroke_rounded_rect(swatch, 3.0, 1.0, Color::rgba(255, 255, 255, 190));

        font.draw_text_styled(
            out,
            mx + 28,
            readout_y,
            &color_str,
            MAGNIFIER_COLOR_SIZE,
            TextStyle::Mono,
            config.theme.toolbar_text,
            false,
        );
        font.draw_text_styled(
            out,
            mx + 9,
            readout_y + color_h.max(15) + 2,
            &coord,
            MAGNIFIER_POSITION_SIZE,
            TextStyle::Mono,
            config.theme.toolbar_text.with_alpha(165),
            false,
        );
    }
}

impl HitButton {
    fn rect_id(self) -> UiButtonId {
        self.id
    }
}

fn image_corner_handles(rect: Rect, size: i32) -> [(ResizeHandle, Rect); 4] {
    let half = size / 2;
    let x0 = rect.x;
    let x1 = rect.right();
    let y0 = rect.y;
    let y1 = rect.bottom();
    [
        (ResizeHandle::TopLeft, Rect::new(x0 - half, y0 - half, size, size)),
        (ResizeHandle::TopRight, Rect::new(x1 - half, y0 - half, size, size)),
        (ResizeHandle::BottomRight, Rect::new(x1 - half, y1 - half, size, size)),
        (ResizeHandle::BottomLeft, Rect::new(x0 - half, y1 - half, size, size)),
    ]
}

fn resize_image_rect(
    initial: Rect,
    handle: ResizeHandle,
    dx: i32,
    dy: i32,
    aspect: f32,
    free_aspect: bool,
    bounds: Rect,
) -> Rect {
    let min_side = 16i32;
    let asp = aspect.max(0.05);

    if free_aspect {
        let mut left = initial.x;
        let mut top = initial.y;
        let mut right = initial.right();
        let mut bottom = initial.bottom();
        match handle {
            ResizeHandle::TopLeft => {
                left = (left + dx).min(right - min_side);
                top = (top + dy).min(bottom - min_side);
            }
            ResizeHandle::TopRight => {
                right = (right + dx).max(left + min_side);
                top = (top + dy).min(bottom - min_side);
            }
            ResizeHandle::BottomRight => {
                right = (right + dx).max(left + min_side);
                bottom = (bottom + dy).max(top + min_side);
            }
            ResizeHandle::BottomLeft => {
                left = (left + dx).min(right - min_side);
                bottom = (bottom + dy).max(top + min_side);
            }
            _ => return initial,
        }
        return Rect::new(left, top, right - left, bottom - top).clamp_to(bounds);
    }

    // Anchor opposite corner and keep aspect ratio without flipping/jumping
    let (ax, ay, sx, sy) = match handle {
        ResizeHandle::TopLeft => (initial.right(), initial.bottom(), -1, -1),
        ResizeHandle::TopRight => (initial.x, initial.bottom(), 1, -1),
        ResizeHandle::BottomRight => (initial.x, initial.y, 1, 1),
        ResizeHandle::BottomLeft => (initial.right(), initial.y, -1, 1),
        _ => return initial,
    };

    let raw_w = (initial.w + sx * dx).max(min_side);
    let raw_h = (initial.h + sy * dy).max(min_side);
    let max_w = if sx > 0 { bounds.right() - ax } else { ax - bounds.x }.max(min_side);
    let max_h = if sy > 0 { bounds.bottom() - ay } else { ay - bounds.y }.max(min_side);

    // Choose whichever axis changed more proportionally
    let scale_w = raw_w as f32 / initial.w.max(1) as f32;
    let scale_h = raw_h as f32 / initial.h.max(1) as f32;
    let (mut w, mut h) = if (scale_w - 1.0).abs() >= (scale_h - 1.0).abs() {
        let w = raw_w as f32;
        (w, w / asp)
    } else {
        let h = raw_h as f32;
        (h * asp, h)
    };

    // Enforce minimum side while preserving aspect ratio
    if w < min_side as f32 {
        w = min_side as f32;
        h = w / asp;
    }
    if h < min_side as f32 {
        h = min_side as f32;
        w = h * asp;
    }
    // Clamp to available space on the dragged side while preserving aspect ratio
    if w > max_w as f32 {
        w = max_w as f32;
        h = w / asp;
    }
    if h > max_h as f32 {
        h = max_h as f32;
        w = h * asp;
    }

    let iw = w.round().max(1.0) as i32;
    let ih = h.round().max(1.0) as i32;
    let x = if sx > 0 { ax } else { ax - iw };
    let y = if sy > 0 { ay } else { ay - ih };
    Rect::new(x, y, iw, ih).clamp_to(bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_editor_session_flow() {
        let mut raw = Canvas::new(640, 480);
        raw.clear(Color::rgb(30, 60, 90));
        raw.fill_rect(Rect::new(100, 100, 200, 150), Color::rgb(220, 80, 40));

        let cfg = AppConfig::default();
        let font = FontRenderer::load(None);
        let windows = vec![WindowCandidate {
            rect: Rect::new(100, 100, 200, 150),
            title: "Test App".to_string(),
        }];

        let mut session = CaptureSession::new(640, 480, raw.pixels, windows, &cfg, None);
        let mods = KeyModifiers::default();

        // Click on hovered window -> snaps selection
        session.on_mouse_move(Point::new(150, 150), mods, &cfg);
        assert!(session.hovered_window.is_some());
        session.on_mouse_down(Point::new(150, 150), mods, &cfg, &font);
        session.on_mouse_up(Point::new(150, 150), mods, &cfg);
        assert_eq!(session.selection, Some(Rect::new(100, 100, 200, 150)));

        // Switch to Arrow tool via 'A' and draw an arrow
        session.on_key_down(VirtualKey::Char('A'), mods, &cfg);
        assert_eq!(session.active_tool, ToolKind::Arrow);
        session.on_mouse_down(Point::new(120, 120), mods, &cfg, &font);
        session.on_mouse_move(Point::new(220, 180), mods, &cfg);
        session.on_mouse_up(Point::new(220, 180), mods, &cfg);
        assert_eq!(session.history.items.len(), 1);

        // Undo & Redo
        let ctrl = KeyModifiers {
            ctrl: true,
            ..Default::default()
        };
        session.on_key_down(VirtualKey::Char('Z'), ctrl, &cfg);
        assert_eq!(session.history.items.len(), 0);
        session.on_key_down(VirtualKey::Char('Y'), ctrl, &cfg);
        assert_eq!(session.history.items.len(), 1);

        // Eyedropper via 'C'
        session.on_mouse_move(Point::new(110, 110), mods, &cfg);
        let cmd = session.on_key_down(VirtualKey::Char('C'), mods, &cfg);
        assert_eq!(cmd, EditorCommand::CopyTextToClipboard("#DC5028".to_string()));

        // Stamp Checkmark ('K') and Cross ('X')
        session.on_key_down(VirtualKey::Char('K'), mods, &cfg);
        assert_eq!(session.active_tool, ToolKind::Checkmark);
        session.on_mouse_down(Point::new(140, 140), mods, &cfg, &font);
        session.on_key_down(VirtualKey::Char('X'), mods, &cfg);
        assert_eq!(session.active_tool, ToolKind::Cross);
        session.on_mouse_down(Point::new(180, 140), mods, &cfg, &font);
        assert_eq!(session.history.items.len(), 3);
        assert!(session.history.hit_test_top(Point::new(140, 140), &font).is_some());
        assert!(session.history.hit_test_top(Point::new(180, 140), &font).is_some());

        // Insert image, move it, corner-resize with aspect lock, delete only image, undo restore
        let mut sprite = Canvas::new(80, 40);
        sprite.clear(Color::rgb(20, 180, 220));
        session.insert_image(
            ImageData {
                width: 80,
                height: 40,
                bgra: sprite.pixels,
            },
            &cfg,
        );
        let img_idx = session.selected_annotation.expect("image should be selected");
        let r0 = session.history.items[img_idx].image_rect().unwrap();
        assert_eq!(r0.w, 80);
        assert_eq!(r0.h, 40);

        // Move image by (+10, +6)
        let center = r0.center();
        session.on_mouse_down(center, mods, &cfg, &font);
        session.on_mouse_move(Point::new(center.x + 10, center.y + 6), mods, &cfg);
        session.on_mouse_up(Point::new(center.x + 10, center.y + 6), mods, &cfg);
        let r1 = session.history.items[img_idx].image_rect().unwrap();
        assert_eq!(r1, Rect::new(r0.x + 10, r0.y + 6, r0.w, r0.h));

        // Resize bottom-right corner by (+40, +5) -> aspect ratio stays 2:1 (120x60)
        let br = Point::new(r1.right(), r1.bottom());
        session.on_mouse_down(br, mods, &cfg, &font);
        session.on_mouse_move(Point::new(br.x + 40, br.y + 5), mods, &cfg);
        session.on_mouse_up(Point::new(br.x + 40, br.y + 5), mods, &cfg);
        let r2 = session.history.items[img_idx].image_rect().unwrap();
        assert_eq!(r2.x, r1.x);
        assert_eq!(r2.y, r1.y);
        assert_eq!(r2.w, 120);
        assert_eq!(r2.h, 60);

        // Undo resize restores r1
        session.on_key_down(VirtualKey::Char('Z'), ctrl, &cfg);
        assert_eq!(session.history.items[img_idx].image_rect(), Some(r1));
        // Redo resize restores r2
        session.on_key_down(VirtualKey::Char('Y'), ctrl, &cfg);
        assert_eq!(session.history.items[img_idx].image_rect(), Some(r2));

        // Delete only the selected image (other 3 annotations remain)
        session.selected_annotation = Some(img_idx);
        session.on_key_down(VirtualKey::Delete, mods, &cfg);
        assert_eq!(session.history.items.len(), 3);
        assert_eq!(session.selected_annotation, None);

        // Undo restores the deleted image
        session.on_key_down(VirtualKey::Char('Z'), ctrl, &cfg);
        assert_eq!(session.history.items.len(), 4);

        // Render full overlay frame
        let mut frame = Canvas::new(640, 480);
        session.render_frame(&mut frame, &font, &cfg);
        assert_eq!(frame.pixels.len(), 640 * 480 * 4);

        if let Ok(out_dir) = std::env::var("SNAPLITE_DUMP_PREVIEWS") {
            let dir = std::path::Path::new(&out_dir);
            let _ = std::fs::create_dir_all(dir);
            let mut bg = Canvas::new(960, 620);
            bg.clear(Color::rgb(28, 42, 74));
            bg.fill_rounded_rect(Rect::new(60, 60, 560, 410), 12.0, Color::rgb(42, 54, 82));
            bg.fill_rect(Rect::new(60, 60, 560, 34), Color::rgb(52, 66, 98));
            font.draw_text_left_in_rect(
                &mut bg,
                Rect::new(76, 60, 300, 34),
                0,
                "Mock Application Window",
                13.5,
                TextStyle::Semibold,
                Color::rgb(230, 236, 248),
            );
            bg.fill_rounded_rect(Rect::new(96, 124, 210, 88), 8.0, Color::rgb(58, 76, 114));
            bg.fill_rounded_rect(Rect::new(334, 124, 246, 88), 8.0, Color::rgb(220, 96, 68));
            bg.fill_rounded_rect(Rect::new(96, 238, 484, 190), 8.0, Color::rgb(34, 44, 68));
            let mut ov = CaptureSession::new(
                960,
                620,
                bg.pixels,
                Vec::new(),
                &cfg,
                Some(Rect::new(110, 108, 520, 390)),
            );
            ov.active_tool = ToolKind::Select;
            ov.active_color = Color::rgb(52, 199, 89);
            ov.cursor_pos = Point::new(410, 168);
            ov.history.push(Annotation::Arrow {
                start: Point::new(250, 290),
                end: Point::new(370, 210),
                color: Color::rgb(255, 149, 0),
                thickness: 4.0,
            });
            ov.history.push(Annotation::Checkmark {
                center: Point::new(190, 170),
                size: 36.0,
                color: Color::rgb(52, 199, 89),
                thickness: 4.5,
            });
            ov.history.push(Annotation::Cross {
                center: Point::new(500, 310),
                size: 32.0,
                color: Color::rgb(255, 59, 48),
                thickness: 4.5,
            });
            // Synthetic transparent-corner RGBA badge inserted onto the screenshot
            let mut badge = Canvas::new(96, 64);
            badge.clear(Color::TRANSPARENT);
            badge.fill_rounded_rect(Rect::new(0, 0, 96, 64), 12.0, Color::rgb(34, 197, 94));
            badge.stroke_rounded_rect(Rect::new(1, 1, 94, 62), 11.0, 2.0, Color::rgba(255, 255, 255, 210));
            font.draw_text_centered_in_rect(
                &mut badge,
                Rect::new(0, 0, 96, 64),
                "STAMP",
                16.0,
                TextStyle::Semibold,
                Color::WHITE,
            );
            ov.history.push(Annotation::Image {
                rect: Rect::new(150, 366, 96, 64),
                data: Arc::new(ImageData {
                    width: 96,
                    height: 64,
                    bgra: badge.pixels,
                }),
            });
            ov.selected_annotation = Some(ov.history.items.len() - 1);
            ov.hovered_button = Some(UiButtonId::Copy);
            let mut out = Canvas::new(960, 620);
            ov.render_frame(&mut out, &font, &cfg);
            let _ = crate::export::save_canvas_to_file(
                &out,
                &dir.join("overlay_preview.png"),
                crate::config::ImageFormatKind::Png,
                95,
            );
        }
    }
}
