use crate::canvas::{Canvas, FontRenderer};
use crate::color::Color;
use crate::geometry::{Point, Rect};
use std::ops::DerefMut;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageData {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Annotation {
    Freehand {
        points: Vec<Point>,
        color: Color,
        thickness: f32,
        highlighter: bool,
    },
    Line {
        start: Point,
        end: Point,
        color: Color,
        thickness: f32,
    },
    Arrow {
        start: Point,
        end: Point,
        color: Color,
        thickness: f32,
    },
    Rect {
        rect: Rect,
        color: Color,
        thickness: f32,
        filled: bool,
    },
    Ellipse {
        rect: Rect,
        color: Color,
        thickness: f32,
        filled: bool,
    },
    Text {
        pos: Point,
        text: String,
        color: Color,
        font_size: f32,
    },
    Step {
        center: Point,
        number: u32,
        color: Color,
        radius: f32,
    },
    Pixelate {
        rect: Rect,
        block_size: u32,
    },
    Blur {
        rect: Rect,
        radius: u32,
    },
    Checkmark {
        center: Point,
        size: f32,
        color: Color,
        thickness: f32,
    },
    Cross {
        center: Point,
        size: f32,
        color: Color,
        thickness: f32,
    },
    Image {
        rect: Rect,
        data: Arc<ImageData>,
    },
}

impl Annotation {
    pub fn image_rect(&self) -> Option<Rect> {
        match self {
            Self::Image { rect, .. } => Some(*rect),
            _ => None,
        }
    }

    pub fn image_aspect(&self) -> Option<f32> {
        match self {
            Self::Image { data, .. } => Some(data.width as f32 / data.height.max(1) as f32),
            _ => None,
        }
    }

    pub fn set_image_rect(&mut self, new_rect: Rect) -> bool {
        match self {
            Self::Image { rect, .. } => {
                *rect = new_rect;
                true
            }
            _ => false,
        }
    }

    pub fn render(&self, canvas: &mut Canvas<impl DerefMut<Target = [u8]>>, font: &FontRenderer) {
        match self {
            Self::Freehand {
                points,
                color,
                thickness,
                highlighter,
            } => {
                if *highlighter {
                    canvas.draw_highlighter(points, *thickness, *color);
                } else {
                    canvas.draw_polyline(points, *thickness, *color);
                }
            }
            Self::Line {
                start,
                end,
                color,
                thickness,
            } => {
                canvas.draw_aa_line(*start, *end, *thickness, *color);
            }
            Self::Arrow {
                start,
                end,
                color,
                thickness,
            } => {
                canvas.draw_arrow(*start, *end, *thickness, *color);
            }
            Self::Rect {
                rect,
                color,
                thickness,
                filled,
            } => {
                canvas.stroke_rect(*rect, *thickness, *color, *filled);
            }
            Self::Ellipse {
                rect,
                color,
                thickness,
                filled,
            } => {
                canvas.draw_ellipse(*rect, *thickness, *filled, *color);
            }
            Self::Text {
                pos,
                text,
                color,
                font_size,
            } => {
                font.draw_text(canvas, pos.x, pos.y, text, *font_size, *color, true);
            }
            Self::Step {
                center,
                number,
                color,
                radius,
            } => {
                canvas.draw_circle(*center, *radius + 1.5, true, 1.0, Color::rgba(0, 0, 0, 110));
                canvas.draw_circle(*center, *radius, true, 1.0, *color);
                canvas.draw_circle(*center, *radius, false, 1.8, Color::WHITE);
                let label = number.to_string();
                let font_sz = (*radius * 1.15).max(12.0);
                let (tw, th) = font.measure_text(&label, font_sz);
                let tx = center.x - tw / 2;
                let ty = center.y - th / 2 - 1;
                font.draw_text(canvas, tx, ty, &label, font_sz, color.contrasting_fg(), false);
            }
            Self::Pixelate { rect, block_size } => {
                canvas.pixelate_rect(*rect, *block_size);
            }
            Self::Blur { rect, radius } => {
                canvas.blur_rect(*rect, *radius);
            }
            Self::Checkmark {
                center,
                size,
                color,
                thickness,
            } => {
                let r = size * 0.5;
                let pts = [
                    Point::new((center.x as f32 - r * 0.85).round() as i32, (center.y as f32 + r * 0.05).round() as i32),
                    Point::new((center.x as f32 - r * 0.2).round() as i32, (center.y as f32 + r * 0.72).round() as i32),
                    Point::new((center.x as f32 + r * 0.9).round() as i32, (center.y as f32 - r * 0.72).round() as i32),
                ];
                let sh_pts = [
                    Point::new(pts[0].x + 1, pts[0].y + 1),
                    Point::new(pts[1].x + 1, pts[1].y + 1),
                    Point::new(pts[2].x + 1, pts[2].y + 1),
                ];
                canvas.draw_polyline(&sh_pts, *thickness, Color::rgba(0, 0, 0, 120));
                canvas.draw_polyline(&pts, *thickness, *color);
            }
            Self::Cross {
                center,
                size,
                color,
                thickness,
            } => {
                let r = (size * 0.42).round() as i32;
                let a = Point::new(center.x - r, center.y - r);
                let b = Point::new(center.x + r, center.y + r);
                let c = Point::new(center.x + r, center.y - r);
                let d = Point::new(center.x - r, center.y + r);
                let sh = Color::rgba(0, 0, 0, 120);
                canvas.draw_aa_line(Point::new(a.x + 1, a.y + 1), Point::new(b.x + 1, b.y + 1), *thickness, sh);
                canvas.draw_aa_line(Point::new(c.x + 1, c.y + 1), Point::new(d.x + 1, d.y + 1), *thickness, sh);
                canvas.draw_aa_line(a, b, *thickness, *color);
                canvas.draw_aa_line(c, d, *thickness, *color);
            }
            Self::Image { rect, data } => {
                canvas.blit_bgra_scaled(&data.bgra, data.width, data.height, *rect);
            }
        }
    }

    pub fn bounding_box(&self, font: &FontRenderer) -> Rect {
        match self {
            Self::Freehand {
                points, thickness, ..
            } => {
                if points.is_empty() {
                    return Rect::default();
                }
                let pad = (thickness.ceil() as i32) + 4;
                let mut x0 = i32::MAX;
                let mut y0 = i32::MAX;
                let mut x1 = i32::MIN;
                let mut y1 = i32::MIN;
                for p in points {
                    x0 = x0.min(p.x);
                    y0 = y0.min(p.y);
                    x1 = x1.max(p.x);
                    y1 = y1.max(p.y);
                }
                Rect::new(x0 - pad, y0 - pad, (x1 - x0) + pad * 2, (y1 - y0) + pad * 2)
            }
            Self::Line {
                start,
                end,
                thickness,
                ..
            }
            | Self::Arrow {
                start,
                end,
                thickness,
                ..
            } => {
                let pad = (thickness.ceil() as i32) + 10;
                Rect::from_points(*start, *end).expand(pad)
            }
            Self::Rect { rect, .. }
            | Self::Ellipse { rect, .. }
            | Self::Pixelate { rect, .. }
            | Self::Blur { rect, .. } => rect.expand(4),
            Self::Text {
                pos,
                text,
                font_size,
                ..
            } => {
                let (tw, th) = font.measure_text(text, *font_size);
                Rect::new(pos.x, pos.y, tw.max(20), th.max(18)).expand(6)
            }
            Self::Step { center, radius, .. } => {
                let r = radius.ceil() as i32 + 3;
                Rect::new(center.x - r, center.y - r, r * 2, r * 2)
            }
            Self::Checkmark { center, size, thickness, .. }
            | Self::Cross { center, size, thickness, .. } => {
                let r = (size * 0.5 + thickness * 0.5).ceil() as i32 + 3;
                Rect::new(center.x - r, center.y - r, r * 2, r * 2)
            }
            Self::Image { rect, .. } => *rect,
        }
    }

    pub fn hit_test(&self, p: Point, font: &FontRenderer) -> bool {
        match self {
            Self::Line { start, end, thickness, .. }
            | Self::Arrow { start, end, thickness, .. } => {
                point_to_segment_dist(p, *start, *end) <= (thickness * 0.5 + 7.0)
            }
            Self::Freehand { points, thickness, .. } => {
                let tol = thickness * 0.5 + 7.0;
                if points.len() == 1 {
                    return (p.distance_sq(points[0]) as f32).sqrt() <= tol;
                }
                points
                    .windows(2)
                    .any(|w| point_to_segment_dist(p, w[0], w[1]) <= tol)
            }
            Self::Step { center, radius, .. } => {
                (p.distance_sq(*center) as f32).sqrt() <= *radius + 4.0
            }
            _ => self.bounding_box(font).contains(p),
        }
    }

    pub fn translate(&mut self, dx: i32, dy: i32) {
        match self {
            Self::Freehand { points, .. } => {
                for p in points {
                    p.x += dx;
                    p.y += dy;
                }
            }
            Self::Line { start, end, .. } | Self::Arrow { start, end, .. } => {
                start.x += dx;
                start.y += dy;
                end.x += dx;
                end.y += dy;
            }
            Self::Rect { rect, .. }
            | Self::Ellipse { rect, .. }
            | Self::Pixelate { rect, .. }
            | Self::Blur { rect, .. }
            | Self::Image { rect, .. } => {
                rect.x += dx;
                rect.y += dy;
            }
            Self::Text { pos, .. } => {
                pos.x += dx;
                pos.y += dy;
            }
            Self::Step { center, .. }
            | Self::Checkmark { center, .. }
            | Self::Cross { center, .. } => {
                center.x += dx;
                center.y += dy;
            }
        }
    }
}

const MAX_UNDO_SNAPSHOTS: usize = 64;

#[derive(Debug, Clone, Default)]
pub struct AnnotationHistory {
    pub items: Vec<Annotation>,
    pub next_step: u32,
    undo_stack: Vec<(Vec<Annotation>, u32)>,
    redo_stack: Vec<(Vec<Annotation>, u32)>,
}

impl AnnotationHistory {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            next_step: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn record_undo_snapshot(&mut self, items: Vec<Annotation>, next_step: u32) {
        if self.undo_stack.len() >= MAX_UNDO_SNAPSHOTS {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push((items, next_step));
        self.redo_stack.clear();
    }

    pub fn push(&mut self, ann: Annotation) {
        let prev_items = self.items.clone();
        let prev_step = self.next_step;
        self.record_undo_snapshot(prev_items, prev_step);
        if let Annotation::Step { number, .. } = ann {
            self.next_step = self.next_step.max(number + 1);
        }
        self.items.push(ann);
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        let prev_items = self.items.clone();
        let prev_step = self.next_step;
        self.record_undo_snapshot(prev_items, prev_step);
        self.items.remove(index);
        true
    }

    pub fn clear_undoable(&mut self) -> bool {
        if self.items.is_empty() {
            return false;
        }
        let prev_items = self.items.clone();
        let prev_step = self.next_step;
        self.record_undo_snapshot(prev_items, prev_step);
        self.items.clear();
        self.next_step = 1;
        true
    }

    pub fn undo(&mut self) -> bool {
        if let Some((prev_items, prev_step)) = self.undo_stack.pop() {
            let cur = (std::mem::replace(&mut self.items, prev_items), self.next_step);
            self.next_step = prev_step;
            self.redo_stack.push(cur);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some((next_items, next_step)) = self.redo_stack.pop() {
            let cur = (std::mem::replace(&mut self.items, next_items), self.next_step);
            self.next_step = next_step;
            self.undo_stack.push(cur);
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.next_step = 1;
    }

    pub fn hit_test_top(&self, p: Point, font: &FontRenderer) -> Option<usize> {
        for idx in (0..self.items.len()).rev() {
            if self.items[idx].hit_test(p, font) {
                return Some(idx);
            }
        }
        None
    }
}

pub fn snap_45_deg(anchor: Point, target: Point) -> Point {
    let dx = (target.x - anchor.x) as f32;
    let dy = (target.y - anchor.y) as f32;
    let len = dx.hypot(dy);
    if len < 1.0 {
        return target;
    }
    let sector = (dy.atan2(dx) / std::f32::consts::FRAC_PI_4).round() as i32;
    match sector.rem_euclid(8) {
        0 | 4 => Point::new(target.x, anchor.y),
        2 | 6 => Point::new(anchor.x, target.y),
        _ => {
            let angle = (sector as f32) * std::f32::consts::FRAC_PI_4;
            Point::new(
                anchor.x + (angle.cos() * len).round() as i32,
                anchor.y + (angle.sin() * len).round() as i32,
            )
        }
    }
}

fn point_to_segment_dist(p: Point, a: Point, b: Point) -> f32 {
    let ax = a.x as f32;
    let ay = a.y as f32;
    let bx = b.x as f32;
    let by = b.y as f32;
    let px = p.x as f32;
    let py = p.y as f32;
    let abx = bx - ax;
    let aby = by - ay;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-6 {
        return (px - ax).hypot(py - ay);
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0);
    (px - (ax + t * abx)).hypot(py - (ay + t * aby))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_undo_redo_and_step_counter() {
        let mut h = AnnotationHistory::new();
        h.push(Annotation::Step {
            center: Point::new(50, 50),
            number: h.next_step,
            color: Color::rgb(255, 59, 48),
            radius: 14.0,
        });
        assert_eq!(h.next_step, 2);
        assert!(h.undo());
        assert_eq!(h.next_step, 1);
        assert!(h.redo());
        assert_eq!(h.next_step, 2);
    }

    #[test]
    fn hit_test_and_translate() {
        let font = FontRenderer::load(None);
        let mut h = AnnotationHistory::new();
        h.push(Annotation::Arrow {
            start: Point::new(10, 10),
            end: Point::new(110, 10),
            color: Color::WHITE,
            thickness: 3.0,
        });
        assert_eq!(h.hit_test_top(Point::new(60, 12), &font), Some(0));
        assert_eq!(h.hit_test_top(Point::new(60, 50), &font), None);
        h.items[0].translate(0, 40);
        assert_eq!(h.hit_test_top(Point::new(60, 50), &font), Some(0));
    }

    #[test]
    fn snap_45_degrees() {
        let p = snap_45_deg(Point::new(0, 0), Point::new(100, 12));
        assert_eq!(p.y, 0);
        assert_eq!(p.x, 100);
    }

    #[test]
    fn history_remove_and_undo_redo() {
        let data = Arc::new(ImageData {
            width: 2,
            height: 2,
            bgra: vec![255; 16],
        });
        let mut h = AnnotationHistory::new();
        h.push(Annotation::Image {
            rect: Rect::new(10, 10, 20, 20),
            data: Arc::clone(&data),
        });
        h.push(Annotation::Image {
            rect: Rect::new(40, 40, 20, 20),
            data,
        });
        assert_eq!(h.items.len(), 2);
        assert!(h.remove(0));
        assert_eq!(h.items.len(), 1);
        assert_eq!(h.items[0].image_rect(), Some(Rect::new(40, 40, 20, 20)));
        assert!(h.undo());
        assert_eq!(h.items.len(), 2);
        assert_eq!(h.items[0].image_rect(), Some(Rect::new(10, 10, 20, 20)));
        assert!(h.redo());
        assert_eq!(h.items.len(), 1);
    }
}
