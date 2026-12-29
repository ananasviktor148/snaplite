/// 2D integer point in canvas or virtual-screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    #[inline]
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn distance_sq(self, other: Self) -> i64 {
        let dx = (self.x - other.x) as i64;
        let dy = (self.y - other.y) as i64;
        dx * dx + dy * dy
    }
}

/// Axis-aligned rectangle with non-negative width and height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    #[inline]
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            x,
            y,
            w: if w < 0 { 0 } else { w },
            h: if h < 0 { 0 } else { h },
        }
    }

    pub fn from_points(a: Point, b: Point) -> Self {
        let x0 = a.x.min(b.x);
        let y0 = a.y.min(b.y);
        let x1 = a.x.max(b.x);
        let y1 = a.y.max(b.y);
        Self::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn from_points_square(anchor: Point, cursor: Point) -> Self {
        let dx = cursor.x - anchor.x;
        let dy = cursor.y - anchor.y;
        let side = dx.abs().max(dy.abs());
        let x = if dx < 0 { anchor.x - side } else { anchor.x };
        let y = if dy < 0 { anchor.y - side } else { anchor.y };
        Self::new(x, y, side, side)
    }

    #[inline]
    pub const fn right(self) -> i32 {
        self.x + self.w
    }

    #[inline]
    pub const fn bottom(self) -> i32 {
        self.y + self.h
    }

    #[inline]
    pub const fn center(self) -> Point {
        Point::new(self.x + self.w / 2, self.y + self.h / 2)
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    #[inline]
    pub const fn contains(self, p: Point) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }

    pub fn intersect(self, other: Self) -> Self {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        if x1 <= x0 || y1 <= y0 {
            Self::new(x0, y0, 0, 0)
        } else {
            Self::new(x0, y0, x1 - x0, y1 - y0)
        }
    }

    pub fn clamp_to(self, bounds: Self) -> Self {
        let x0 = self.x.clamp(bounds.x, bounds.right());
        let y0 = self.y.clamp(bounds.y, bounds.bottom());
        let x1 = self.right().clamp(x0, bounds.right());
        let y1 = self.bottom().clamp(y0, bounds.bottom());
        Self::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn translate(self, dx: i32, dy: i32, bounds: Self) -> Self {
        let max_x = (bounds.right() - self.w).max(bounds.x);
        let max_y = (bounds.bottom() - self.h).max(bounds.y);
        let nx = (self.x + dx).clamp(bounds.x, max_x);
        let ny = (self.y + dy).clamp(bounds.y, max_y);
        Self::new(nx, ny, self.w.min(bounds.w), self.h.min(bounds.h))
    }

    pub fn expand(self, pad: i32) -> Self {
        Self::new(
            self.x - pad,
            self.y - pad,
            (self.w + pad * 2).max(0),
            (self.h + pad * 2).max(0),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

impl ResizeHandle {
    pub fn handle_rects(selection: Rect, handle_size: i32) -> [(Self, Rect); 8] {
        let half = handle_size / 2;
        let x0 = selection.x;
        let xc = selection.x + selection.w / 2;
        let x1 = selection.right();
        let y0 = selection.y;
        let yc = selection.y + selection.h / 2;
        let y1 = selection.bottom();

        [
            (Self::TopLeft, Rect::new(x0 - half, y0 - half, handle_size, handle_size)),
            (Self::Top, Rect::new(xc - half, y0 - half, handle_size, handle_size)),
            (Self::TopRight, Rect::new(x1 - half, y0 - half, handle_size, handle_size)),
            (Self::Right, Rect::new(x1 - half, yc - half, handle_size, handle_size)),
            (Self::BottomRight, Rect::new(x1 - half, y1 - half, handle_size, handle_size)),
            (Self::Bottom, Rect::new(xc - half, y1 - half, handle_size, handle_size)),
            (Self::BottomLeft, Rect::new(x0 - half, y1 - half, handle_size, handle_size)),
            (Self::Left, Rect::new(x0 - half, yc - half, handle_size, handle_size)),
        ]
    }

    pub fn hit_test_handles(selection: Rect, p: Point, tolerance: i32) -> Option<Self> {
        let rects = Self::handle_rects(selection, tolerance);
        for (kind, r) in rects {
            if r.contains(p) {
                return Some(kind);
            }
        }
        None
    }

    pub fn apply_resize(
        initial: Rect,
        handle: Self,
        dx: i32,
        dy: i32,
        lock_square: bool,
        bounds: Rect,
    ) -> Rect {
        let mut left = initial.x;
        let mut top = initial.y;
        let mut right = initial.right();
        let mut bottom = initial.bottom();

        match handle {
            Self::TopLeft => {
                left += dx;
                top += dy;
            }
            Self::Top => {
                top += dy;
            }
            Self::TopRight => {
                right += dx;
                top += dy;
            }
            Self::Right => {
                right += dx;
            }
            Self::BottomRight => {
                right += dx;
                bottom += dy;
            }
            Self::Bottom => {
                bottom += dy;
            }
            Self::BottomLeft => {
                left += dx;
                bottom += dy;
            }
            Self::Left => {
                left += dx;
            }
        }

        if lock_square {
            let w = (right - left).abs();
            let h = (bottom - top).abs();
            let side = w.max(h).max(1);
            match handle {
                Self::TopLeft => {
                    left = right - side;
                    top = bottom - side;
                }
                Self::TopRight => {
                    right = left + side;
                    top = bottom - side;
                }
                Self::BottomRight => {
                    right = left + side;
                    bottom = top + side;
                }
                Self::BottomLeft => {
                    left = right - side;
                    bottom = top + side;
                }
                Self::Top => {
                    top = bottom - side;
                    right = left + side;
                }
                Self::Bottom => {
                    bottom = top + side;
                    right = left + side;
                }
                Self::Left => {
                    left = right - side;
                    bottom = top + side;
                }
                Self::Right => {
                    right = left + side;
                    bottom = top + side;
                }
            }
        }

        let min_x = left.min(right);
        let max_x = left.max(right);
        let min_y = top.min(bottom);
        let max_y = top.max(bottom);

        Rect::new(min_x, min_y, (max_x - min_x).max(1), (max_y - min_y).max(1)).clamp_to(bounds)
    }
}

/// Positioned rectangles for the Lightshot-inspired dual floating bars + size pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolbarLayout {
    pub vertical_bar: Rect,
    pub horizontal_bar: Rect,
    pub size_pill: Rect,
}

/// Computes non-overlapping, always-on-screen placement for the vertical tool strip,
/// horizontal action bar, and dimension pill around `selection`.
pub fn compute_toolbar_layout(
    selection: Rect,
    canvas_bounds: Rect,
    v_bar_size: (i32, i32),
    h_bar_size: (i32, i32),
    pill_size: (i32, i32),
    gap: i32,
) -> ToolbarLayout {
    let (vw, vh) = v_bar_size;
    let (hw, hh) = h_bar_size;
    let (pw, ph) = pill_size;

    // Horizontal action bar: prefer directly below bottom-right of selection.
    let mut hx = (selection.right() - hw).max(canvas_bounds.x + gap);
    if hx + hw > canvas_bounds.right() - gap {
        hx = (canvas_bounds.right() - gap - hw).max(canvas_bounds.x + gap);
    }

    let mut hy = selection.bottom() + gap;
    if hy + hh > canvas_bounds.bottom() - gap {
        if selection.y - gap - hh >= canvas_bounds.y + gap {
            hy = selection.y - gap - hh;
        } else {
            hy = (selection.bottom() - gap - hh).clamp(
                canvas_bounds.y + gap,
                (canvas_bounds.bottom() - gap - hh).max(canvas_bounds.y + gap),
            );
        }
    }
    let horizontal_bar = Rect::new(hx, hy, hw, hh);

    // Vertical tool strip: prefer right outer edge, flipping left or inside if near edge.
    let mut vx = selection.right() + gap;
    if vx + vw > canvas_bounds.right() - gap {
        if selection.x - gap - vw >= canvas_bounds.x + gap {
            vx = selection.x - gap - vw;
        } else {
            vx = (selection.right() - gap - vw).clamp(
                canvas_bounds.x + gap,
                (canvas_bounds.right() - gap - vw).max(canvas_bounds.x + gap),
            );
        }
    }

    let mut vy = (selection.bottom() - vh).max(canvas_bounds.y + gap);
    if vy + vh > canvas_bounds.bottom() - gap {
        vy = (canvas_bounds.bottom() - gap - vh).max(canvas_bounds.y + gap);
    }
    let mut vertical_bar = Rect::new(vx, vy, vw, vh);
    let mut horizontal_bar = horizontal_bar;

    // Prevent overlap between vertical and horizontal bars in tight/corner selections.
    if !vertical_bar.intersect(horizontal_bar).is_empty() {
        let above_y = horizontal_bar.y - gap - vh;
        let below_y = horizontal_bar.bottom() + gap;
        let left_x = vertical_bar.x - gap - hw;
        let right_x = vertical_bar.right() + gap;

        if above_y >= canvas_bounds.y + gap {
            vertical_bar.y = above_y;
        } else if below_y + vh <= canvas_bounds.bottom() - gap {
            vertical_bar.y = below_y;
        } else if left_x >= canvas_bounds.x + gap {
            horizontal_bar.x = left_x;
        } else if right_x + hw <= canvas_bounds.right() - gap {
            horizontal_bar.x = right_x;
        }
    }

    let size_pill = compute_size_pill(selection, canvas_bounds, pw, ph, gap);

    ToolbarLayout {
        vertical_bar,
        horizontal_bar,
        size_pill,
    }
}

fn compute_size_pill(
    selection: Rect,
    canvas_bounds: Rect,
    pw: i32,
    ph: i32,
    gap: i32,
) -> Rect {
    let px = selection
        .x
        .clamp(canvas_bounds.x + gap, (canvas_bounds.right() - gap - pw).max(canvas_bounds.x + gap));
    let mut py = selection.y - ph - gap;
    if py < canvas_bounds.y + gap {
        py = selection.y + gap;
    }
    Rect::new(px, py, pw, ph)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_operations_and_square_drag() {
        let r = Rect::from_points(Point::new(300, 200), Point::new(100, 50));
        assert_eq!(r, Rect::new(100, 50, 200, 150));

        let sq = Rect::from_points_square(Point::new(100, 100), Point::new(40, 20));
        assert_eq!(sq, Rect::new(20, 20, 80, 80));

        let bounds = Rect::new(0, 0, 1920, 1080);
        let moved = r.translate(2000, 50, bounds);
        assert_eq!(moved, Rect::new(1720, 100, 200, 150));
    }

    #[test]
    fn resize_handles_and_aspect_lock() {
        let bounds = Rect::new(0, 0, 1920, 1080);
        let sel = Rect::new(200, 200, 400, 300);
        assert_eq!(
            ResizeHandle::hit_test_handles(sel, Point::new(200, 200), 12),
            Some(ResizeHandle::TopLeft)
        );
        assert_eq!(
            ResizeHandle::hit_test_handles(sel, Point::new(600, 500), 12),
            Some(ResizeHandle::BottomRight)
        );

        let resized = ResizeHandle::apply_resize(sel, ResizeHandle::BottomRight, 100, 50, false, bounds);
        assert_eq!(resized, Rect::new(200, 200, 500, 350));

        let locked = ResizeHandle::apply_resize(sel, ResizeHandle::BottomRight, 100, 20, true, bounds);
        assert_eq!(locked.w, locked.h);
        assert_eq!(locked.w, 500);
    }

    #[test]
    fn toolbar_layout_never_clips_or_overlaps() {
        let canvas = Rect::new(0, 0, 1920, 1080);
        let cases = [
            Rect::new(200, 200, 500, 400),
            Rect::new(0, 0, 1920, 1080),       // fullscreen
            Rect::new(1700, 900, 220, 180),    // bottom-right corner
            Rect::new(0, 0, 180, 120),         // top-left corner
        ];
        for sel in cases {
            let layout = compute_toolbar_layout(sel, canvas, (44, 420), (360, 40), (110, 26), 8);
            assert!(canvas.contains(Point::new(layout.vertical_bar.x, layout.vertical_bar.y)));
            assert!(layout.vertical_bar.right() <= canvas.right());
            assert!(layout.vertical_bar.bottom() <= canvas.bottom());
            assert!(canvas.contains(Point::new(layout.horizontal_bar.x, layout.horizontal_bar.y)));
            assert!(layout.horizontal_bar.right() <= canvas.right());
            assert!(layout.horizontal_bar.bottom() <= canvas.bottom());
            assert!(layout.vertical_bar.intersect(layout.horizontal_bar).is_empty());
        }
    }
}
