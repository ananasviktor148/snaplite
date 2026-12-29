use crate::color::Color;
use crate::config::{BorderStyle, ToolKind};
use crate::geometry::{Point, Rect};
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use std::borrow::Cow;
use std::ops::DerefMut;
use std::path::Path;

/// Top-down 32-bit BGRA canvas matching Win32 top-down DIBSection memory layout.
#[derive(Debug, Clone)]
pub struct Canvas<P = Vec<u8>> {
    pub width: u32,
    pub height: u32,
    pub pixels: P,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize) * (height as usize) * 4;
        Self {
            width,
            height,
            pixels: vec![0; len],
        }
    }

    pub fn from_bgra(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        Self::with_pixels(width, height, pixels)
    }

    /// Precomputes the dimmed full-screen backdrop once when capture starts.
    pub fn build_dimmed_backdrop(raw_bgra: &[u8], dim_opacity: u8, tint: Color) -> Vec<u8> {
        let mut out = raw_bgra.to_vec();
        let alpha = ((dim_opacity.min(95) as u32) * 255) / 100;
        if alpha == 0 {
            return out;
        }
        let inv = 255 - alpha;
        let tb = tint.b as u32 * alpha;
        let tg = tint.g as u32 * alpha;
        let tr = tint.r as u32 * alpha;
        for px in out.chunks_exact_mut(4) {
            px[0] = ((px[0] as u32 * inv + tb + 127) / 255) as u8;
            px[1] = ((px[1] as u32 * inv + tg + 127) / 255) as u8;
            px[2] = ((px[2] as u32 * inv + tr + 127) / 255) as u8;
        }
        out
    }
}

impl<P: DerefMut<Target = [u8]>> Canvas<P> {
    pub fn with_pixels(width: u32, height: u32, pixels: P) -> Self {
        let expected = (width as usize) * (height as usize) * 4;
        assert_eq!(pixels.len(), expected, "BGRA buffer size mismatch");
        Self {
            width,
            height,
            pixels,
        }
    }

    #[inline]
    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width as i32, self.height as i32)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.pixels
    }

    pub fn copy_from_slice_bgra(&mut self, src: &[u8]) {
        let n = self.pixels.len().min(src.len());
        self.pixels[..n].copy_from_slice(&src[..n]);
    }

    pub fn clear(&mut self, color: Color) {
        let px = color.to_bgra_bytes();
        for chunk in self.pixels.chunks_exact_mut(4) {
            chunk.copy_from_slice(&px);
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[inline]
    pub fn get_pixel(&self, x: i32, y: i32) -> Option<Color> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return None;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        Some(Color::from_bgra_bytes([
            self.pixels[idx],
            self.pixels[idx + 1],
            self.pixels[idx + 2],
            self.pixels[idx + 3],
        ]))
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, color: Color) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 || color.a == 0 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let dst: &mut [u8; 4] = (&mut self.pixels[idx..idx + 4]).try_into().unwrap();
        Color::blend_bgra_in_place(dst, color);
    }

    /// Fast row-wise copy of `rect` from another full-canvas-sized BGRA buffer.
    pub fn copy_rect_from(&mut self, src: &[u8], rect: Rect) {
        let r = rect.clamp_to(self.bounds());
        if r.is_empty() {
            return;
        }
        let stride = (self.width as usize) * 4;
        let row_bytes = (r.w as usize) * 4;
        for row in r.y..r.bottom() {
            let offset = (row as usize) * stride + (r.x as usize) * 4;
            self.pixels[offset..offset + row_bytes]
                .copy_from_slice(&src[offset..offset + row_bytes]);
        }
    }

    /// Alpha-safe blitting of a top-down BGRA image into `dst` with scaling.
    ///
    /// Uses direct pixel copy for 1:1 blits, premultiplied box downsampling for
    /// heavy downscales (>2x), and premultiplied bilinear filtering otherwise so
    /// transparent edges never pick up dark fringes.
    pub fn blit_bgra_scaled(
        &mut self,
        src_bgra: &[u8],
        src_w: u32,
        src_h: u32,
        dst: Rect,
    ) {
        if src_w == 0 || src_h == 0 || dst.is_empty() {
            return;
        }
        let expected = (src_w as usize) * (src_h as usize) * 4;
        if src_bgra.len() < expected {
            return;
        }
        let clip = dst.intersect(self.bounds());
        if clip.is_empty() {
            return;
        }

        let sw = src_w as usize;
        let sh = src_h as usize;
        let dst_stride = (self.width as usize) * 4;

        // 1:1 fast path
        if dst.w == src_w as i32 && dst.h == src_h as i32 {
            for y in clip.y..clip.bottom() {
                let sy = (y - dst.y) as usize;
                let s_row = sy * sw * 4;
                let d_row = (y as usize) * dst_stride;
                for x in clip.x..clip.right() {
                    let sx = (x - dst.x) as usize;
                    let si = s_row + sx * 4;
                    let a = src_bgra[si + 3];
                    if a == 255 {
                        let di = d_row + (x as usize) * 4;
                        self.pixels[di..di + 4].copy_from_slice(&src_bgra[si..si + 4]);
                    } else if a > 0 {
                        let col = Color::from_bgra_bytes([
                            src_bgra[si],
                            src_bgra[si + 1],
                            src_bgra[si + 2],
                            a,
                        ]);
                        self.blend_pixel(x, y, col);
                    }
                }
            }
            return;
        }

        // Heavy downscale path (>2x): premultiplied box filter capped at 4x4 taps
        if (src_w as i32) > dst.w * 2 || (src_h as i32) > dst.h * 2 {
            let dw_f = dst.w as f32;
            let dh_f = dst.h as f32;
            let sw_f = src_w as f32;
            let sh_f = src_h as f32;

            for y in clip.y..clip.bottom() {
                let ly = (y - dst.y) as f32;
                let sy0 = ((ly * sh_f) / dh_f).floor().clamp(0.0, (sh - 1) as f32) as usize;
                let sy1 = (((ly + 1.0) * sh_f) / dh_f)
                    .ceil()
                    .clamp((sy0 + 1) as f32, sh as f32) as usize;
                let y_step = (((sy1 - sy0) + 3) / 4).max(1);
                let d_row = (y as usize) * dst_stride;

                for x in clip.x..clip.right() {
                    let lx = (x - dst.x) as f32;
                    let sx0 = ((lx * sw_f) / dw_f).floor().clamp(0.0, (sw - 1) as f32) as usize;
                    let sx1 = (((lx + 1.0) * sw_f) / dw_f)
                        .ceil()
                        .clamp((sx0 + 1) as f32, sw as f32) as usize;
                    let x_step = (((sx1 - sx0) + 3) / 4).max(1);

                    let mut pb = 0.0f32;
                    let mut pg = 0.0f32;
                    let mut pr = 0.0f32;
                    let mut pa = 0.0f32;
                    let mut count = 0u32;

                    let mut sy = sy0;
                    while sy < sy1 {
                        let s_row = sy * sw * 4;
                        let mut sx = sx0;
                        while sx < sx1 {
                            let si = s_row + sx * 4;
                            let a = src_bgra[si + 3] as f32 / 255.0;
                            pb += src_bgra[si] as f32 * a;
                            pg += src_bgra[si + 1] as f32 * a;
                            pr += src_bgra[si + 2] as f32 * a;
                            pa += a;
                            count += 1;
                            sx += x_step;
                        }
                        sy += y_step;
                    }

                    if count == 0 || pa <= 0.0 {
                        continue;
                    }
                    let inv_c = 1.0 / count as f32;
                    let a_norm = (pa * inv_c).clamp(0.0, 1.0);
                    let inv_a = 1.0 - a_norm;
                    let di = d_row + (x as usize) * 4;
                    self.pixels[di] =
                        (pb * inv_c + self.pixels[di] as f32 * inv_a).round().clamp(0.0, 255.0) as u8;
                    self.pixels[di + 1] =
                        (pg * inv_c + self.pixels[di + 1] as f32 * inv_a).round().clamp(0.0, 255.0) as u8;
                    self.pixels[di + 2] =
                        (pr * inv_c + self.pixels[di + 2] as f32 * inv_a).round().clamp(0.0, 255.0) as u8;
                    self.pixels[di + 3] = 255;
                }
            }
            return;
        }

        // Premultiplied bilinear path (upscale & <=2x downscale)
        let dw_f = dst.w as f32;
        let dh_f = dst.h as f32;
        let sw_f = src_w as f32;
        let sh_f = src_h as f32;
        let max_sx = (sw - 1) as isize;
        let max_sy = (sh - 1) as isize;

        for y in clip.y..clip.bottom() {
            let fy = (((y - dst.y) as f32 + 0.5) * sh_f / dh_f) - 0.5;
            let sy0_i = fy.floor() as isize;
            let wy = fy - sy0_i as f32;
            let sy0 = sy0_i.clamp(0, max_sy) as usize;
            let sy1 = (sy0_i + 1).clamp(0, max_sy) as usize;
            let wy0 = 1.0 - wy;
            let wy1 = wy;
            let d_row = (y as usize) * dst_stride;

            for x in clip.x..clip.right() {
                let fx = (((x - dst.x) as f32 + 0.5) * sw_f / dw_f) - 0.5;
                let sx0_i = fx.floor() as isize;
                let wx = fx - sx0_i as f32;
                let sx0 = sx0_i.clamp(0, max_sx) as usize;
                let sx1 = (sx0_i + 1).clamp(0, max_sx) as usize;
                let wx0 = 1.0 - wx;
                let wx1 = wx;

                let i00 = (sy0 * sw + sx0) * 4;
                let i10 = (sy0 * sw + sx1) * 4;
                let i01 = (sy1 * sw + sx0) * 4;
                let i11 = (sy1 * sw + sx1) * 4;

                let w00 = wx0 * wy0;
                let w10 = wx1 * wy0;
                let w01 = wx0 * wy1;
                let w11 = wx1 * wy1;

                let k00 = w00 * (src_bgra[i00 + 3] as f32 / 255.0);
                let k10 = w10 * (src_bgra[i10 + 3] as f32 / 255.0);
                let k01 = w01 * (src_bgra[i01 + 3] as f32 / 255.0);
                let k11 = w11 * (src_bgra[i11 + 3] as f32 / 255.0);

                let a_norm = (k00 + k10 + k01 + k11).clamp(0.0, 1.0);
                if a_norm <= 0.0 {
                    continue;
                }
                let pb = src_bgra[i00] as f32 * k00
                    + src_bgra[i10] as f32 * k10
                    + src_bgra[i01] as f32 * k01
                    + src_bgra[i11] as f32 * k11;
                let pg = src_bgra[i00 + 1] as f32 * k00
                    + src_bgra[i10 + 1] as f32 * k10
                    + src_bgra[i01 + 1] as f32 * k01
                    + src_bgra[i11 + 1] as f32 * k11;
                let pr = src_bgra[i00 + 2] as f32 * k00
                    + src_bgra[i10 + 2] as f32 * k10
                    + src_bgra[i01 + 2] as f32 * k01
                    + src_bgra[i11 + 2] as f32 * k11;

                let inv_a = 1.0 - a_norm;
                let di = d_row + (x as usize) * 4;
                self.pixels[di] =
                    (pb + self.pixels[di] as f32 * inv_a).round().clamp(0.0, 255.0) as u8;
                self.pixels[di + 1] =
                    (pg + self.pixels[di + 1] as f32 * inv_a).round().clamp(0.0, 255.0) as u8;
                self.pixels[di + 2] =
                    (pr + self.pixels[di + 2] as f32 * inv_a).round().clamp(0.0, 255.0) as u8;
                self.pixels[di + 3] = 255;
            }
        }
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        let r = rect.clamp_to(self.bounds());
        if r.is_empty() || color.a == 0 {
            return;
        }
        let stride = (self.width as usize) * 4;
        if color.a == 255 {
            let px = color.to_bgra_bytes();
            for y in r.y..r.bottom() {
                let row_start = (y as usize) * stride + (r.x as usize) * 4;
                let row_end = row_start + (r.w as usize) * 4;
                for dst in self.pixels[row_start..row_end].chunks_exact_mut(4) {
                    dst.copy_from_slice(&px);
                }
            }
        } else {
            for y in r.y..r.bottom() {
                let row_start = (y as usize) * stride + (r.x as usize) * 4;
                let row_end = row_start + (r.w as usize) * 4;
                for dst in self.pixels[row_start..row_end].chunks_exact_mut(4) {
                    let arr: &mut [u8; 4] = dst.try_into().unwrap();
                    Color::blend_bgra_in_place(arr, color);
                }
            }
        }
    }

    pub fn fill_rounded_rect(&mut self, rect: Rect, radius: f32, color: Color) {
        let r = rect.clamp_to(self.bounds());
        if r.is_empty() || color.a == 0 {
            return;
        }
        let max_r = (rect.w.min(rect.h) as f32) * 0.5;
        let rad = radius.clamp(0.0, max_r);
        let half_w = rect.w as f32 * 0.5;
        let half_h = rect.h as f32 * 0.5;
        let cx = rect.x as f32 + half_w;
        let cy = rect.y as f32 + half_h;
        let inner_w = (half_w - rad).max(0.0);
        let inner_h = (half_h - rad).max(0.0);

        for y in r.y..r.bottom() {
            let py = y as f32 + 0.5;
            let dy = (py - cy).abs() - inner_h;
            for x in r.x..r.right() {
                let px = x as f32 + 0.5;
                let dx = (px - cx).abs() - inner_w;
                let dist = rounded_rect_distance(dx, dy, rad);
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color.scale_alpha(cov));
                }
            }
        }
    }

    pub fn fill_panel_with_shadow(
        &mut self,
        rect: Rect,
        radius: f32,
        bg: Color,
        border: Color,
        shadow_alpha: u8,
    ) {
        if shadow_alpha > 0 {
            let ambient = (shadow_alpha as u32 / 3).min(255) as u8;
            let contact = ((shadow_alpha as u32 * 2) / 3).min(255) as u8;
            self.fill_rounded_rect(
                Rect::new(rect.x - 1, rect.y + 4, rect.w + 2, rect.h + 1),
                radius + 2.0,
                Color::rgba(0, 0, 0, ambient),
            );
            self.fill_rounded_rect(
                Rect::new(rect.x, rect.y + 2, rect.w, rect.h),
                radius + 1.0,
                Color::rgba(0, 0, 0, contact),
            );
        }
        self.fill_rounded_rect(rect, radius, bg);
        if bg.luminance() < 0.35 && rect.w > 12 && rect.h > 6 {
            let inset = (radius.ceil() as i32).clamp(2, rect.w / 2);
            let sheen_w = (rect.w - inset * 2).max(0);
            if sheen_w > 0 {
                self.fill_rect(
                    Rect::new(rect.x + inset, rect.y + 1, sheen_w, 1),
                    Color::rgba(255, 255, 255, 22),
                );
            }
        }
        self.stroke_rounded_rect(rect, radius, 1.0, border);
    }

    pub fn stroke_rounded_rect(&mut self, rect: Rect, radius: f32, thickness: f32, color: Color) {
        if rect.is_empty() || color.a == 0 || thickness <= 0.0 {
            return;
        }
        let pad = (thickness.ceil() as i32) + 1;
        let r = rect.expand(pad).clamp_to(self.bounds());
        let max_r = (rect.w.min(rect.h) as f32) * 0.5;
        let rad = radius.clamp(0.0, max_r);
        let half_w = rect.w as f32 * 0.5;
        let half_h = rect.h as f32 * 0.5;
        let cx = rect.x as f32 + half_w;
        let cy = rect.y as f32 + half_h;
        let inner_w = (half_w - rad).max(0.0);
        let inner_h = (half_h - rad).max(0.0);
        let half_t = thickness * 0.5;
        // Pixels this far inside the straight edges cannot contribute to the stroke.
        let interior = rect.expand(-((rad + thickness + 1.0).ceil() as i32));

        for y in r.y..r.bottom() {
            let py = y as f32 + 0.5;
            let dy = (py - cy).abs() - inner_h;
            let spans = if !interior.is_empty() && y >= interior.y && y < interior.bottom() {
                [r.x..r.right().min(interior.x), r.x.max(interior.right())..r.right()]
            } else {
                [r.x..r.right(), 0..0]
            };
            for span in spans {
                for x in span {
                    let px = x as f32 + 0.5;
                    let dx = (px - cx).abs() - inner_w;
                    let sdf = rounded_rect_distance(dx, dy, rad);
                    let ring_dist = (sdf + half_t).abs() - half_t;
                    let cov = (0.5 - ring_dist).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_pixel(x, y, color.scale_alpha(cov));
                    }
                }
            }
        }
    }

    pub fn stroke_rect(&mut self, rect: Rect, thickness: f32, color: Color, filled: bool) {
        if filled {
            self.fill_rect(rect, color);
            return;
        }
        self.stroke_rounded_rect(rect, 0.0, thickness, color);
    }

    pub fn stroke_rect_styled(
        &mut self,
        rect: Rect,
        thickness: i32,
        color: Color,
        style: BorderStyle,
    ) {
        if rect.is_empty() {
            return;
        }
        let t = thickness.max(1);
        match style {
            BorderStyle::Solid => {
                self.fill_rect(Rect::new(rect.x, rect.y, rect.w, t), color);
                self.fill_rect(Rect::new(rect.x, rect.bottom() - t, rect.w, t), color);
                self.fill_rect(Rect::new(rect.x, rect.y, t, rect.h), color);
                self.fill_rect(Rect::new(rect.right() - t, rect.y, t, rect.h), color);
            }
            BorderStyle::Glow => {
                self.stroke_rounded_rect(rect.expand(2), 2.0, 2.0, color.with_alpha(70));
                self.stroke_rounded_rect(rect.expand(1), 1.0, 1.5, color.with_alpha(130));
                self.stroke_rect_styled(rect, t, color, BorderStyle::Solid);
            }
            BorderStyle::Dashed => {
                let dash = 6i32;
                let gap = 4i32;
                let step = dash + gap;
                // Top and bottom edges
                let mut x = rect.x;
                while x < rect.right() {
                    let seg_w = dash.min(rect.right() - x);
                    self.fill_rect(Rect::new(x, rect.y, seg_w, t), color);
                    self.fill_rect(Rect::new(x, rect.bottom() - t, seg_w, t), color);
                    x += step;
                }
                // Left and right edges
                let mut y = rect.y;
                while y < rect.bottom() {
                    let seg_h = dash.min(rect.bottom() - y);
                    self.fill_rect(Rect::new(rect.x, y, t, seg_h), color);
                    self.fill_rect(Rect::new(rect.right() - t, y, t, seg_h), color);
                    y += step;
                }
            }
        }
    }

    pub fn draw_aa_line(&mut self, p0: Point, p1: Point, thickness: f32, color: Color) {
        if color.a == 0 {
            return;
        }
        let radius = (thickness * 0.5).max(0.5);
        let pad = radius.ceil() as i32 + 2;
        let min_x = p0.x.min(p1.x) - pad;
        let max_x = p0.x.max(p1.x) + pad;
        let min_y = p0.y.min(p1.y) - pad;
        let max_y = p0.y.max(p1.y) + pad;

        let bounds = self.bounds();
        let x0 = min_x.max(bounds.x);
        let x1 = max_x.min(bounds.right() - 1);
        let y0 = min_y.max(bounds.y);
        let y1 = max_y.min(bounds.bottom() - 1);

        let ax = p0.x as f32 + 0.5;
        let ay = p0.y as f32 + 0.5;
        let bx = p1.x as f32 + 0.5;
        let by = p1.y as f32 + 0.5;
        let abx = bx - ax;
        let aby = by - ay;
        let ab_len_sq = abx * abx + aby * aby;

        for y in y0..=y1 {
            let py = y as f32 + 0.5;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let t = if ab_len_sq <= 1e-6 {
                    0.0
                } else {
                    (((px - ax) * abx + (py - ay) * aby) / ab_len_sq).clamp(0.0, 1.0)
                };
                let cx = ax + t * abx;
                let cy = ay + t * aby;
                let dist = (px - cx).hypot(py - cy) - radius;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color.scale_alpha(cov));
                }
            }
        }
    }

    pub fn draw_polyline(&mut self, points: &[Point], thickness: f32, color: Color) {
        if points.is_empty() {
            return;
        }
        if points.len() == 1 {
            self.draw_aa_line(points[0], points[0], thickness, color);
            return;
        }
        for pair in points.windows(2) {
            self.draw_aa_line(pair[0], pair[1], thickness, color);
        }
    }

    /// Renders a highlighter stroke with uniform coverage across overlapping segments.
    pub fn draw_highlighter(&mut self, points: &[Point], thickness: f32, color: Color) {
        if points.is_empty() {
            return;
        }
        let radius = (thickness * 0.5).max(2.0);
        let pad = radius.ceil() as i32 + 2;
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for p in points {
            min_x = min_x.min(p.x - pad);
            min_y = min_y.min(p.y - pad);
            max_x = max_x.max(p.x + pad);
            max_y = max_y.max(p.y + pad);
        }
        let region = Rect::new(min_x, min_y, max_x - min_x + 1, max_y - min_y + 1)
            .clamp_to(self.bounds());
        if region.is_empty() {
            return;
        }

        let mask_w = region.w as usize;
        let mask_h = region.h as usize;
        let mut coverage = vec![0.0f32; mask_w * mask_h];

        let seg_count = points.len().saturating_sub(1).max(1);
        for i in 0..seg_count {
            let p0 = points[i];
            let p1 = if points.len() == 1 { points[0] } else { points[i + 1] };
            let ax = p0.x as f32 + 0.5;
            let ay = p0.y as f32 + 0.5;
            let bx = p1.x as f32 + 0.5;
            let by = p1.y as f32 + 0.5;
            let abx = bx - ax;
            let aby = by - ay;
            let ab_len_sq = abx * abx + aby * aby;

            let sx0 = (p0.x.min(p1.x) - pad).max(region.x);
            let sx1 = (p0.x.max(p1.x) + pad).min(region.right() - 1);
            let sy0 = (p0.y.min(p1.y) - pad).max(region.y);
            let sy1 = (p0.y.max(p1.y) + pad).min(region.bottom() - 1);

            for y in sy0..=sy1 {
                let py = y as f32 + 0.5;
                let row_off = ((y - region.y) as usize) * mask_w;
                for x in sx0..=sx1 {
                    let px = x as f32 + 0.5;
                    let t = if ab_len_sq <= 1e-6 {
                        0.0
                    } else {
                        (((px - ax) * abx + (py - ay) * aby) / ab_len_sq).clamp(0.0, 1.0)
                    };
                    let dist = (px - (ax + t * abx)).hypot(py - (ay + t * aby)) - radius;
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        let idx = row_off + (x - region.x) as usize;
                        if cov > coverage[idx] {
                            coverage[idx] = cov;
                        }
                    }
                }
            }
        }

        let hi_color = color.with_alpha(95);
        for ly in 0..mask_h {
            let y = region.y + ly as i32;
            let row_off = ly * mask_w;
            for lx in 0..mask_w {
                let cov = coverage[row_off + lx];
                if cov > 0.0 {
                    self.blend_pixel(region.x + lx as i32, y, hi_color.scale_alpha(cov));
                }
            }
        }
    }

    pub fn draw_arrow(&mut self, start: Point, end: Point, thickness: f32, color: Color) {
        let dx = (end.x - start.x) as f32;
        let dy = (end.y - start.y) as f32;
        let len = dx.hypot(dy);
        if len < 2.0 {
            self.draw_aa_line(start, end, thickness, color);
            return;
        }
        let ux = dx / len;
        let uy = dy / len;
        let head_len = (thickness * 3.6 + 9.0).min(len * 0.65);
        let head_half_w = head_len * 0.52;

        let tip = (end.x as f32 + 0.5, end.y as f32 + 0.5);
        let base_cx = tip.0 - ux * head_len;
        let base_cy = tip.1 - uy * head_len;
        let shaft_end = Point::new(
            (tip.0 - ux * (head_len * 0.72)).round() as i32,
            (tip.1 - uy * (head_len * 0.72)).round() as i32,
        );
        self.draw_aa_line(start, shaft_end, thickness, color);

        let left = (base_cx - uy * head_half_w, base_cy + ux * head_half_w);
        let right = (base_cx + uy * head_half_w, base_cy - ux * head_half_w);
        self.draw_filled_triangle_aa(tip, left, right, color);
    }

    pub fn draw_filled_triangle_aa(
        &mut self,
        a: (f32, f32),
        b: (f32, f32),
        c: (f32, f32),
        color: Color,
    ) {
        if color.a == 0 {
            return;
        }
        let min_x = (a.0.min(b.0).min(c.0).floor() as i32 - 2).max(0);
        let max_x = (a.0.max(b.0).max(c.0).ceil() as i32 + 2).min(self.width as i32 - 1);
        let min_y = (a.1.min(b.1).min(c.1).floor() as i32 - 2).max(0);
        let max_y = (a.1.max(b.1).max(c.1).ceil() as i32 + 2).min(self.height as i32 - 1);

        let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        if area.abs() < 1e-4 {
            return;
        }
        let sign = if area > 0.0 { 1.0 } else { -1.0 };

        let edge_dist = |p: (f32, f32), e0: (f32, f32), e1: (f32, f32)| -> f32 {
            let ex = e1.0 - e0.0;
            let ey = e1.1 - e0.1;
            let elen = ex.hypot(ey).max(1e-5);
            (((p.0 - e0.0) * ey - (p.1 - e0.1) * ex) * (-sign)) / elen
        };

        for y in min_y..=max_y {
            let py = y as f32 + 0.5;
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let d0 = edge_dist((px, py), a, b);
                let d1 = edge_dist((px, py), b, c);
                let d2 = edge_dist((px, py), c, a);
                let min_d = d0.min(d1).min(d2);
                let cov = (min_d + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color.scale_alpha(cov));
                }
            }
        }
    }

    pub fn draw_ellipse(&mut self, rect: Rect, thickness: f32, filled: bool, color: Color) {
        if rect.w <= 0 || rect.h <= 0 || color.a == 0 {
            return;
        }
        let pad = (thickness.ceil() as i32) + 2;
        let bounds = rect.expand(pad).clamp_to(self.bounds());
        let rx = (rect.w as f32 * 0.5).max(0.5);
        let ry = (rect.h as f32 * 0.5).max(0.5);
        let cx = rect.x as f32 + rx;
        let cy = rect.y as f32 + ry;
        let half_t = thickness * 0.5;

        for y in bounds.y..bounds.bottom() {
            let dy = (y as f32 + 0.5 - cy) / ry;
            for x in bounds.x..bounds.right() {
                let dx = (x as f32 + 0.5 - cx) / rx;
                let norm = dx.hypot(dy);
                // Approximate Euclidean distance to ellipse boundary
                let grad = (dx / rx).hypot(dy / ry).max(1e-5);
                let sdf = if norm < 1e-5 {
                    -rx.min(ry)
                } else {
                    (norm - 1.0) * (norm / grad)
                };
                let cov = if filled {
                    (0.5 - sdf).clamp(0.0, 1.0)
                } else {
                    let ring = sdf.abs() - half_t;
                    (0.5 - ring).clamp(0.0, 1.0)
                };
                if cov > 0.0 {
                    self.blend_pixel(x, y, color.scale_alpha(cov));
                }
            }
        }
    }

    pub fn draw_circle(
        &mut self,
        center: Point,
        radius: f32,
        filled: bool,
        thickness: f32,
        color: Color,
    ) {
        let r = radius.ceil() as i32 + thickness.ceil() as i32 + 2;
        let bounds = Rect::new(center.x - r, center.y - r, r * 2 + 1, r * 2 + 1)
            .clamp_to(self.bounds());
        let cx = center.x as f32 + 0.5;
        let cy = center.y as f32 + 0.5;
        let half_t = thickness * 0.5;

        for y in bounds.y..bounds.bottom() {
            let dy = y as f32 + 0.5 - cy;
            for x in bounds.x..bounds.right() {
                let dx = x as f32 + 0.5 - cx;
                let sdf = dx.hypot(dy) - radius;
                let cov = if filled {
                    (0.5 - sdf).clamp(0.0, 1.0)
                } else {
                    (0.5 - (sdf.abs() - half_t)).clamp(0.0, 1.0)
                };
                if cov > 0.0 {
                    self.blend_pixel(x, y, color.scale_alpha(cov));
                }
            }
        }
    }

    pub fn pixelate_rect(&mut self, rect: Rect, block_size: u32) {
        let r = rect.clamp_to(self.bounds());
        if r.is_empty() {
            return;
        }
        let step = (block_size.max(2) as i32).min(128);
        let stride = (self.width as usize) * 4;

        let mut by = r.y;
        while by < r.bottom() {
            let bh = step.min(r.bottom() - by);
            let mut bx = r.x;
            while bx < r.right() {
                let bw = step.min(r.right() - bx);
                let mut sum_b = 0u64;
                let mut sum_g = 0u64;
                let mut sum_r = 0u64;
                let count = (bw * bh) as u64;

                for y in by..(by + bh) {
                    let row = (y as usize) * stride;
                    for x in bx..(bx + bw) {
                        let idx = row + (x as usize) * 4;
                        sum_b += self.pixels[idx] as u64;
                        sum_g += self.pixels[idx + 1] as u64;
                        sum_r += self.pixels[idx + 2] as u64;
                    }
                }

                let avg = [
                    (sum_b / count) as u8,
                    (sum_g / count) as u8,
                    (sum_r / count) as u8,
                    255,
                ];
                for y in by..(by + bh) {
                    let row = (y as usize) * stride;
                    for x in bx..(bx + bw) {
                        let idx = row + (x as usize) * 4;
                        self.pixels[idx..idx + 4].copy_from_slice(&avg);
                    }
                }
                bx += step;
            }
            by += step;
        }
    }

    pub fn blur_rect(&mut self, rect: Rect, radius: u32) {
        let r = rect.clamp_to(self.bounds());
        if r.is_empty() || radius == 0 {
            return;
        }
        let rad = (radius.min(32)) as i32;
        let w = r.w as usize;
        let h = r.h as usize;
        let stride = (self.width as usize) * 4;
        let mut temp = vec![0u8; w * h * 4];

        // Pass 1: horizontal box blur
        for ly in 0..h {
            let y = r.y + ly as i32;
            let src_row = (y as usize) * stride + (r.x as usize) * 4;
            for lx in 0..w {
                let x0 = (lx as i32 - rad).max(0) as usize;
                let x1 = (lx as i32 + rad).min(w as i32 - 1) as usize;
                let count = (x1 - x0 + 1) as u32;
                let mut sb = 0u32;
                let mut sg = 0u32;
                let mut sr = 0u32;
                for sx in x0..=x1 {
                    let idx = src_row + sx * 4;
                    sb += self.pixels[idx] as u32;
                    sg += self.pixels[idx + 1] as u32;
                    sr += self.pixels[idx + 2] as u32;
                }
                let dst = (ly * w + lx) * 4;
                temp[dst] = (sb / count) as u8;
                temp[dst + 1] = (sg / count) as u8;
                temp[dst + 2] = (sr / count) as u8;
                temp[dst + 3] = 255;
            }
        }

        // Pass 2: vertical box blur
        for ly in 0..h {
            let y0 = (ly as i32 - rad).max(0) as usize;
            let y1 = (ly as i32 + rad).min(h as i32 - 1) as usize;
            let count = (y1 - y0 + 1) as u32;
            let dst_row = ((r.y + ly as i32) as usize) * stride + (r.x as usize) * 4;
            for lx in 0..w {
                let mut sb = 0u32;
                let mut sg = 0u32;
                let mut sr = 0u32;
                for sy in y0..=y1 {
                    let idx = (sy * w + lx) * 4;
                    sb += temp[idx] as u32;
                    sg += temp[idx + 1] as u32;
                    sr += temp[idx + 2] as u32;
                }
                let dst = dst_row + lx * 4;
                self.pixels[dst] = (sb / count) as u8;
                self.pixels[dst + 1] = (sg / count) as u8;
                self.pixels[dst + 2] = (sr / count) as u8;
                self.pixels[dst + 3] = 255;
            }
        }
    }
}

#[inline]
fn rounded_rect_distance(dx: f32, dy: f32, radius: f32) -> f32 {
    let distance = if dx > 0.0 && dy > 0.0 {
        dx.hypot(dy)
    } else {
        dx.max(dy)
    };
    distance - radius
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    Regular,
    Semibold,
    Mono,
}

/// Loads system Regular, Semibold, and Monospace TTF fonts when available,
/// falling back to an embedded 5x7 pixel font.
pub struct FontRenderer {
    regular: Option<FontVec>,
    semibold: Option<FontVec>,
    mono: Option<FontVec>,
}

fn load_first_font(candidates: &[&str]) -> Option<FontVec> {
    for path_str in candidates {
        let path = Path::new(path_str);
        if path.is_file() {
            if let Ok(bytes) = std::fs::read(path) {
                if let Ok(font) = FontVec::try_from_vec(bytes) {
                    return Some(font);
                }
            }
        }
    }
    None
}

impl FontRenderer {
    pub fn load(custom_path: Option<&str>) -> Self {
        let mut reg_candidates: Vec<&str> = Vec::new();
        if let Some(p) = custom_path {
            if !p.trim().is_empty() {
                reg_candidates.push(p.trim());
            }
        }
        reg_candidates.extend_from_slice(&[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
            r"C:\Windows\Fonts\calibri.ttf",
            "/usr/share/fonts/truetype/lato/Lato-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]);
        let regular = load_first_font(&reg_candidates);
        let semibold = load_first_font(&[
            r"C:\Windows\Fonts\seguisb.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
            "/usr/share/fonts/truetype/lato/Lato-Semibold.ttf",
            "/usr/share/fonts/truetype/lato/Lato-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        ]);
        let mono = load_first_font(&[
            r"C:\Windows\Fonts\consola.ttf",
            r"C:\Windows\Fonts\lucon.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        ]);

        Self {
            regular,
            semibold,
            mono,
        }
    }

    fn font_for(&self, style: TextStyle) -> Option<&FontVec> {
        match style {
            TextStyle::Regular => self.regular.as_ref(),
            TextStyle::Semibold => self.semibold.as_ref().or(self.regular.as_ref()),
            TextStyle::Mono => self.mono.as_ref().or(self.regular.as_ref()),
        }
    }

    pub fn measure_text(&self, text: &str, px_size: f32) -> (i32, i32) {
        self.measure_text_styled(text, px_size, TextStyle::Regular)
    }

    pub fn measure_text_styled(&self, text: &str, px_size: f32, style: TextStyle) -> (i32, i32) {
        let size = px_size.max(8.0);
        if let Some(font) = self.font_for(style) {
            let scaled = font.as_scaled(PxScale::from(size));
            let line_h = (scaled.ascent() - scaled.descent() + scaled.line_gap())
                .ceil()
                .max(size);
            let mut max_w = 0.0f32;
            let mut line_count = 0;
            for line in text.split('\n') {
                line_count += 1;
                let mut w = 0.0f32;
                let mut prev = None;
                for ch in line.chars() {
                    let gid = scaled.glyph_id(ch);
                    if let Some(p) = prev {
                        w += scaled.kern(p, gid);
                    }
                    w += scaled.h_advance(gid);
                    prev = Some(gid);
                }
                if w > max_w {
                    max_w = w;
                }
            }
            let total_h = line_count as f32 * line_h;
            (max_w.ceil() as i32, total_h.ceil() as i32)
        } else {
            let scale = ((size / 8.0).round() as i32).max(1);
            let lines = text.split('\n');
            let max_chars = lines.clone().map(|l| l.chars().count()).max().unwrap_or(0) as i32;
            let w = (max_chars * 6 * scale).max(0);
            let h = lines.count() as i32 * 9 * scale;
            (w, h)
        }
    }

    pub fn fit_label<'a>(&self, text: &'a str, size: f32, width: i32) -> Cow<'a, str> {
        self.fit_label_styled(text, size, width, TextStyle::Regular)
    }

    pub fn fit_label_styled<'a>(
        &self,
        text: &'a str,
        size: f32,
        width: i32,
        style: TextStyle,
    ) -> Cow<'a, str> {
        if self.measure_text_styled(text, size, style).0 <= width {
            return Cow::Borrowed(text);
        }
        let suffix = if self.font_for(style).is_some() {
            "…"
        } else {
            "..."
        };
        if self.measure_text_styled(suffix, size, style).0 > width {
            return Cow::Borrowed("");
        }

        let mut ends: Vec<_> = text.char_indices().map(|(index, _)| index).collect();
        ends.push(text.len());
        let count = ends.partition_point(|&end| {
            self.measure_text_styled(&format!("{}{suffix}", &text[..end]), size, style)
                .0
                <= width
        });
        let idx = count.saturating_sub(1);
        Cow::Owned(format!("{}{suffix}", &text[..ends[idx]]))
    }

    /// Computes top-Y coordinate that optically centers single-line text vertically inside `rect`
    /// using cap-height (`~0.70 * ascent`) so glyphs never appear sunken below center.
    fn optical_top_y(&self, rect: Rect, px_size: f32, style: TextStyle) -> i32 {
        let size = px_size.max(8.0);
        if let Some(font) = self.font_for(style) {
            let scaled = font.as_scaled(PxScale::from(size));
            let ascent = scaled.ascent();
            let cap_h = ascent * 0.70;
            let baseline = rect.y as f32 + (rect.h as f32 + cap_h) * 0.5;
            (baseline - ascent).round() as i32
        } else {
            let (_, th) = self.measure_text_styled("A", size, style);
            rect.y + (rect.h - th) / 2
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_centered_in_rect(
        &self,
        canvas: &mut Canvas<impl DerefMut<Target = [u8]>>,
        rect: Rect,
        text: &str,
        px_size: f32,
        style: TextStyle,
        color: Color,
    ) {
        let (tw, _) = self.measure_text_styled(text, px_size, style);
        let tx = rect.x + (rect.w - tw) / 2;
        let ty = self.optical_top_y(rect, px_size, style);
        self.draw_text_styled(canvas, tx, ty, text, px_size, style, color, false);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_left_in_rect(
        &self,
        canvas: &mut Canvas<impl DerefMut<Target = [u8]>>,
        rect: Rect,
        pad_x: i32,
        text: &str,
        px_size: f32,
        style: TextStyle,
        color: Color,
    ) {
        let tx = rect.x + pad_x;
        let ty = self.optical_top_y(rect, px_size, style);
        self.draw_text_styled(canvas, tx, ty, text, px_size, style, color, false);
    }

    pub fn draw_text(
        &self,
        canvas: &mut Canvas<impl DerefMut<Target = [u8]>>,
        x: i32,
        y: i32,
        text: &str,
        px_size: f32,
        color: Color,
        shadow: bool,
    ) {
        self.draw_text_styled(canvas, x, y, text, px_size, TextStyle::Regular, color, shadow);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_styled(
        &self,
        canvas: &mut Canvas<impl DerefMut<Target = [u8]>>,
        x: i32,
        y: i32,
        text: &str,
        px_size: f32,
        style: TextStyle,
        color: Color,
        shadow: bool,
    ) {
        if text.is_empty() || color.a == 0 {
            return;
        }
        if shadow {
            let sh = Color::rgba(0, 0, 0, ((color.a as u32 * 165) / 255) as u8);
            self.draw_text_inner(canvas, x + 1, y + 1, text, px_size, style, sh);
        }
        self.draw_text_inner(canvas, x, y, text, px_size, style, color);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_inner(
        &self,
        canvas: &mut Canvas<impl DerefMut<Target = [u8]>>,
        x: i32,
        y: i32,
        text: &str,
        px_size: f32,
        style: TextStyle,
        color: Color,
    ) {
        let size = px_size.max(8.0);
        if let Some(font) = self.font_for(style) {
            let scaled = font.as_scaled(PxScale::from(size));
            let line_h = (scaled.ascent() - scaled.descent() + scaled.line_gap())
                .ceil()
                .max(size);
            for (line_idx, line) in text.split('\n').enumerate() {
                let mut pen_x = x as f32;
                let baseline_y = y as f32 + scaled.ascent() + (line_idx as f32) * line_h;
                let mut prev = None;
                for ch in line.chars() {
                    let gid = scaled.glyph_id(ch);
                    if let Some(p) = prev {
                        pen_x += scaled.kern(p, gid);
                    }
                    let glyph = gid.with_scale_and_position(
                        PxScale::from(size),
                        ab_glyph::point(pen_x, baseline_y),
                    );
                    if let Some(outlined) = font.outline_glyph(glyph) {
                        let bb = outlined.px_bounds();
                        let ox = bb.min.x.floor() as i32;
                        let oy = bb.min.y.floor() as i32;
                        outlined.draw(|gx, gy, cov| {
                            if cov > 0.01 {
                                canvas.blend_pixel(
                                    ox + gx as i32,
                                    oy + gy as i32,
                                    color.scale_alpha(cov),
                                );
                            }
                        });
                    }
                    pen_x += scaled.h_advance(gid);
                    prev = Some(gid);
                }
            }
        } else {
            let scale = ((size / 8.0).round() as i32).max(1);
            for (line_idx, line) in text.split('\n').enumerate() {
                let ly = y + (line_idx as i32) * 9 * scale;
                for (ci, ch) in line.chars().enumerate() {
                    draw_bitmap_char(canvas, x + (ci as i32) * 6 * scale, ly, ch, scale, color);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Tool(ToolKind),
    Undo,
    Redo,
    Copy,
    Save,
    SaveAs,
    Pin,
    Settings,
    Close,
    FillToggle(bool),
    InsertImage,
    PasteImage,
    BrandLogo,
    SidebarAppearance,
    SidebarHotkeys,
    SidebarWorkflow,
    SidebarOutput,
    SidebarTools,
    CaptureCrosshair,
    CaptureFullscreen,
    CaptureWindow,
}

pub fn draw_icon(
    canvas: &mut Canvas<impl DerefMut<Target = [u8]>>,
    icon: IconKind,
    center: Point,
    size: i32,
    color: Color,
) {
    let r = (size as f32 * 0.36).max(4.0);
    let ri = r.round() as i32;
    let t = (size as f32 * 0.11).clamp(1.4, 2.6);

    match icon {
        IconKind::Tool(ToolKind::Select) => {
            let tip = (center.x as f32 - r * 0.45, center.y as f32 - r * 0.75);
            let left = (tip.0, tip.1 + r * 1.45);
            let right = (tip.0 + r * 1.05, tip.1 + r * 0.92);
            canvas.draw_filled_triangle_aa(tip, left, right, color);
            canvas.draw_aa_line(
                Point::new((tip.0 + r * 0.45) as i32, (tip.1 + r * 0.85) as i32),
                Point::new((tip.0 + r * 0.85) as i32, (tip.1 + r * 1.5) as i32),
                t,
                color,
            );
        }
        IconKind::Tool(ToolKind::Pen) => {
            canvas.draw_polyline(
                &[
                    Point::new(center.x - ri, center.y + ri / 2),
                    Point::new(center.x - ri / 3, center.y - ri / 2),
                    Point::new(center.x + ri / 3, center.y + ri / 3),
                    Point::new(center.x + ri, center.y - ri / 2),
                ],
                t,
                color,
            );
        }
        IconKind::Tool(ToolKind::Line) => {
            canvas.draw_aa_line(
                Point::new(center.x - ri, center.y + ri),
                Point::new(center.x + ri, center.y - ri),
                t,
                color,
            );
        }
        IconKind::Tool(ToolKind::Arrow) => {
            canvas.draw_arrow(
                Point::new(center.x - ri, center.y + ri),
                Point::new(center.x + ri, center.y - ri),
                t,
                color,
            );
        }
        IconKind::Tool(ToolKind::Rect) => {
            let rr = Rect::new(center.x - ri, center.y - ri + 1, ri * 2, (ri * 2 - 2).max(4));
            canvas.stroke_rounded_rect(rr, 2.0, t, color);
        }
        IconKind::Tool(ToolKind::Ellipse) => {
            let rr = Rect::new(center.x - ri, center.y - ri + 1, ri * 2, (ri * 2 - 2).max(4));
            canvas.draw_ellipse(rr, t, false, color);
        }
        IconKind::Tool(ToolKind::Highlighter) => {
            canvas.draw_aa_line(
                Point::new(center.x - ri, center.y + ri / 2),
                Point::new(center.x + ri, center.y - ri / 2),
                t * 2.4,
                color.with_alpha(150),
            );
            canvas.draw_aa_line(
                Point::new(center.x - ri, center.y + ri),
                Point::new(center.x + ri, center.y + ri),
                1.4,
                color,
            );
        }
        IconKind::Tool(ToolKind::Text) => {
            canvas.draw_aa_line(
                Point::new(center.x - ri, center.y - ri),
                Point::new(center.x + ri, center.y - ri),
                t,
                color,
            );
            canvas.draw_aa_line(
                Point::new(center.x, center.y - ri),
                Point::new(center.x, center.y + ri),
                t,
                color,
            );
        }
        IconKind::Tool(ToolKind::StepCounter) => {
            canvas.draw_circle(center, r, false, t, color);
            canvas.draw_aa_line(
                Point::new(center.x, center.y - (ri / 2).max(2)),
                Point::new(center.x, center.y + (ri / 2).max(2)),
                t,
                color,
            );
        }
        IconKind::Tool(ToolKind::Pixelate) => {
            let cell = (ri / 2).max(3);
            let ox = center.x - cell * 2;
            let oy = center.y - cell * 2;
            for gy in 0..3 {
                for gx in 0..3 {
                    let c = if (gx + gy) % 2 == 0 {
                        color
                    } else {
                        color.with_alpha(95)
                    };
                    canvas.fill_rect(
                        Rect::new(ox + gx * cell + 1, oy + gy * cell + 1, cell - 1, cell - 1),
                        c,
                    );
                }
            }
        }
        IconKind::Tool(ToolKind::Blur) => {
            canvas.draw_circle(center, r, false, 1.2, color.with_alpha(110));
            canvas.draw_circle(center, r * 0.62, false, 1.4, color.with_alpha(190));
            canvas.draw_circle(center, r * 0.25, true, 1.0, color);
        }
        IconKind::Tool(ToolKind::Eyedropper) => {
            canvas.draw_aa_line(
                Point::new(center.x - ri, center.y + ri),
                Point::new(center.x + ri / 2, center.y - ri / 2),
                t * 1.2,
                color,
            );
            canvas.draw_circle(
                Point::new(center.x + ri / 2, center.y - ri / 2),
                (r * 0.35).max(2.5),
                true,
                1.0,
                color,
            );
        }
        IconKind::Tool(ToolKind::Checkmark) => {
            canvas.draw_polyline(
                &[
                    Point::new(center.x - ri, center.y + (ri / 5)),
                    Point::new(center.x - (ri / 4), center.y + (ri * 4 / 5)),
                    Point::new(center.x + ri, center.y - (ri * 3 / 4)),
                ],
                t * 1.25,
                color,
            );
        }
        IconKind::Tool(ToolKind::Cross) => {
            let d = (ri * 4 / 5).max(3);
            canvas.draw_aa_line(
                Point::new(center.x - d, center.y - d),
                Point::new(center.x + d, center.y + d),
                t * 1.25,
                color,
            );
            canvas.draw_aa_line(
                Point::new(center.x + d, center.y - d),
                Point::new(center.x - d, center.y + d),
                t * 1.25,
                color,
            );
        }
        IconKind::Undo => {
            canvas.draw_arrow(
                Point::new(center.x + ri, center.y + 1),
                Point::new(center.x - ri, center.y + 1),
                t,
                color,
            );
            canvas.draw_aa_line(
                Point::new(center.x + ri, center.y + 1),
                Point::new(center.x + ri, center.y + ri / 2 + 2),
                t,
                color,
            );
        }
        IconKind::Redo => {
            canvas.draw_arrow(
                Point::new(center.x - ri, center.y + 1),
                Point::new(center.x + ri, center.y + 1),
                t,
                color,
            );
            canvas.draw_aa_line(
                Point::new(center.x - ri, center.y + 1),
                Point::new(center.x - ri, center.y + ri / 2 + 2),
                t,
                color,
            );
        }
        IconKind::Copy => {
            let back = Rect::new(center.x - ri + 3, center.y - ri, ri + 4, ri + 5);
            let front = Rect::new(center.x - ri, center.y - ri + 4, ri + 4, ri + 5);
            canvas.stroke_rounded_rect(back, 1.5, 1.5, color.with_alpha(170));
            canvas.stroke_rounded_rect(front, 1.5, 1.6, color);
        }
        IconKind::Save => {
            let outer = Rect::new(center.x - ri, center.y - ri, ri * 2, ri * 2);
            canvas.stroke_rounded_rect(outer, 2.0, 1.6, color);
            canvas.fill_rect(
                Rect::new(center.x - ri / 2, center.y - ri + 1, ri, (ri / 2).max(3)),
                color,
            );
            canvas.draw_aa_line(
                Point::new(center.x - ri / 2, center.y + ri / 2),
                Point::new(center.x + ri / 2, center.y + ri / 2),
                1.5,
                color,
            );
        }
        IconKind::SaveAs => {
            canvas.draw_arrow(
                Point::new(center.x, center.y - ri),
                Point::new(center.x, center.y + ri / 2),
                t,
                color,
            );
            canvas.draw_aa_line(
                Point::new(center.x - ri, center.y + ri),
                Point::new(center.x + ri, center.y + ri),
                t,
                color,
            );
        }
        IconKind::Pin => {
            canvas.draw_circle(
                Point::new(center.x + ri / 3, center.y - ri / 3),
                (r * 0.45).max(3.0),
                true,
                1.0,
                color,
            );
            canvas.draw_aa_line(
                Point::new(center.x + ri / 4, center.y - ri / 4),
                Point::new(center.x - ri, center.y + ri),
                t,
                color,
            );
        }
        IconKind::Settings => {
            let outer_r = (r * 0.96).max(5.0);
            let body_r = outer_r * 0.71;
            let hole_r = outer_r * 0.44;
            let tooth_hw = outer_r * 0.145;
            let tooth_cr = (outer_r * 0.065).clamp(0.45, 0.95);
            let sector = std::f32::consts::TAU / 8.0;

            let pad = outer_r.ceil() as i32 + 2;
            let bounds = Rect::new(center.x - pad, center.y - pad, pad * 2 + 1, pad * 2 + 1)
                .clamp_to(canvas.bounds());
            let cx = center.x as f32 + 0.5;
            let cy = center.y as f32 + 0.5;

            let tx = outer_r * 0.5;
            let hx = (outer_r * 0.5 - tooth_cr).max(0.0);
            let hy = (tooth_hw - tooth_cr).max(0.0);

            for y in bounds.y..bounds.bottom() {
                let dy = y as f32 + 0.5 - cy;
                for x in bounds.x..bounds.right() {
                    let dx = x as f32 + 0.5 - cx;
                    let dist = dx.hypot(dy);
                    let ang = dy.atan2(dx);
                    let a_fold = (ang + sector * 0.5).rem_euclid(sector) - sector * 0.5;
                    let lx = dist * a_fold.cos();
                    let ly = (dist * a_fold.sin()).abs();

                    let qx = (lx - tx).abs() - hx;
                    let qy = ly - hy;
                    let d_tooth = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - tooth_cr;
                    let d_body = dist - body_r;
                    let d_outer = d_body.min(d_tooth);
                    let d_gear = d_outer.max(hole_r - dist);

                    let cov = (0.5 - d_gear).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        canvas.blend_pixel(x, y, color.scale_alpha(cov));
                    }
                }
            }
        }
        IconKind::Close => {
            canvas.draw_aa_line(
                Point::new(center.x - ri + 1, center.y - ri + 1),
                Point::new(center.x + ri - 1, center.y + ri - 1),
                t * 1.15,
                color,
            );
            canvas.draw_aa_line(
                Point::new(center.x + ri - 1, center.y - ri + 1),
                Point::new(center.x - ri + 1, center.y + ri - 1),
                t * 1.15,
                color,
            );
        }
        IconKind::FillToggle(filled) => {
            let rr = Rect::new(center.x - ri + 1, center.y - ri + 1, (ri - 1) * 2, (ri - 1) * 2);
            if filled {
                canvas.fill_rounded_rect(rr, 2.0, color);
            } else {
                canvas.stroke_rounded_rect(rr, 2.0, 1.6, color);
            }
        }
        IconKind::InsertImage => {
            let frame_h = (ri * 8 / 5).max(8);
            let frame = Rect::new(center.x - ri, center.y - frame_h / 2, ri * 2, frame_h);
            canvas.stroke_rounded_rect(frame, 2.2, 1.7, color);
            // Sun dot upper-left
            let sun_r = (r * 0.19).max(1.5);
            canvas.draw_circle(
                Point::new(frame.x + (ri * 9 / 16).max(4), frame.y + (frame_h * 5 / 16).max(4)),
                sun_r,
                true,
                1.0,
                color,
            );
            // Two crisp AA mountain peaks inside bottom of frame
            let base_y = (frame.bottom() - 2) as f32;
            let p1_apex = (frame.x as f32 + frame.w as f32 * 0.36, frame.y as f32 + frame.h as f32 * 0.48);
            let p1_l = (frame.x as f32 + 2.0, base_y);
            let p1_r = (frame.x as f32 + frame.w as f32 * 0.72, base_y);
            canvas.draw_filled_triangle_aa(p1_apex, p1_l, p1_r, color.with_alpha(200));
            let p2_apex = (frame.x as f32 + frame.w as f32 * 0.68, frame.y as f32 + frame.h as f32 * 0.38);
            let p2_l = (frame.x as f32 + frame.w as f32 * 0.38, base_y);
            let p2_r = (frame.right() as f32 - 2.0, base_y);
            canvas.draw_filled_triangle_aa(p2_apex, p2_l, p2_r, color);
        }
        IconKind::PasteImage => {
            let bw = (ri * 8 / 5).max(10);
            let bh = (ri * 2 - 1).max(12);
            let board = Rect::new(center.x - bw / 2, center.y - bh / 2 + 1, bw, bh - 1);
            canvas.stroke_rounded_rect(board, 2.0, 1.6, color);
            let clip_w = (bw / 2).max(6);
            let clip_r = Rect::new(center.x - clip_w / 2, board.y - 2, clip_w, 4);
            canvas.fill_rounded_rect(clip_r, 1.5, color);
            // Centered '+' mark inside clipboard
            let d = (ri / 3).max(3);
            let cy = board.center().y + 1;
            canvas.draw_aa_line(Point::new(center.x - d, cy), Point::new(center.x + d, cy), 1.6, color);
            canvas.draw_aa_line(Point::new(center.x, cy - d), Point::new(center.x, cy + d), 1.6, color);
        }
        IconKind::BrandLogo => {
            let rr = Rect::new(center.x - ri, center.y - ri, ri * 2, ri * 2);
            let corner = (ri * 2 / 3).max(3);
            let bt = t.max(1.8);
            // 4 crisp viewfinder corners
            canvas.draw_aa_line(Point::new(rr.x, rr.y), Point::new(rr.x + corner, rr.y), bt, color);
            canvas.draw_aa_line(Point::new(rr.x, rr.y), Point::new(rr.x, rr.y + corner), bt, color);
            canvas.draw_aa_line(Point::new(rr.right(), rr.y), Point::new(rr.right() - corner, rr.y), bt, color);
            canvas.draw_aa_line(Point::new(rr.right(), rr.y), Point::new(rr.right(), rr.y + corner), bt, color);
            canvas.draw_aa_line(Point::new(rr.x, rr.bottom()), Point::new(rr.x + corner, rr.bottom()), bt, color);
            canvas.draw_aa_line(Point::new(rr.x, rr.bottom()), Point::new(rr.x, rr.bottom() - corner), bt, color);
            canvas.draw_aa_line(Point::new(rr.right(), rr.bottom()), Point::new(rr.right() - corner, rr.bottom()), bt, color);
            canvas.draw_aa_line(Point::new(rr.right(), rr.bottom()), Point::new(rr.right(), rr.bottom() - corner), bt, color);
            canvas.draw_circle(center, (r * 0.36).max(2.6), true, 1.0, color);
        }
        IconKind::SidebarAppearance => {
            canvas.draw_circle(center, r * 0.9, false, t, color);
            let dot = (r * 0.22).max(1.6);
            canvas.draw_circle(Point::new(center.x - (ri / 3), center.y - (ri / 4)), dot, true, 1.0, color);
            canvas.draw_circle(Point::new(center.x + (ri / 3), center.y - (ri / 4)), dot, true, 1.0, color);
            canvas.draw_circle(Point::new(center.x, center.y + (ri / 3)), dot, true, 1.0, color);
        }
        IconKind::SidebarHotkeys => {
            let rr = Rect::new(center.x - ri, center.y - (ri * 2 / 3), ri * 2, (ri * 4 / 3).max(6));
            canvas.stroke_rounded_rect(rr, 2.0, t * 0.95, color);
            let y1 = center.y - (ri / 5).max(1);
            let y2 = center.y + (ri / 3).max(2);
            for dx in [-ri / 2, 0, ri / 2] {
                canvas.fill_rect(Rect::new(center.x + dx - 1, y1, 2, 2), color);
            }
            canvas.draw_aa_line(
                Point::new(center.x - ri / 2, y2),
                Point::new(center.x + ri / 2, y2),
                (t * 0.85).max(1.3),
                color,
            );
        }
        IconKind::SidebarWorkflow => {
            let dy = (ri * 2 / 3).max(4);
            for (row_y, knob_off) in [(center.y - dy, -ri / 3), (center.y, ri / 3), (center.y + dy, -ri / 5)] {
                canvas.draw_aa_line(
                    Point::new(center.x - ri, row_y),
                    Point::new(center.x + ri, row_y),
                    (t * 0.8).max(1.2),
                    color.with_alpha(175),
                );
                canvas.draw_circle(Point::new(center.x + knob_off, row_y), (r * 0.27).max(2.0), true, 1.0, color);
            }
        }
        IconKind::SidebarOutput => {
            let rr = Rect::new(center.x - ri, center.y - (ri * 3 / 5), ri * 2, (ri * 7 / 5).max(7));
            canvas.stroke_rounded_rect(rr, 2.0, t * 0.95, color);
            canvas.draw_aa_line(
                Point::new(center.x - ri + 1, center.y - (ri * 3 / 5)),
                Point::new(center.x - (ri / 4), center.y - (ri * 3 / 5)),
                t * 1.15,
                color,
            );
            canvas.draw_aa_line(
                Point::new(center.x - ri + 2, center.y - (ri / 5)),
                Point::new(center.x + ri - 2, center.y - (ri / 5)),
                (t * 0.7).max(1.0),
                color.with_alpha(150),
            );
        }
        IconKind::SidebarTools => {
            canvas.draw_aa_line(
                Point::new(center.x - ri, center.y + ri),
                Point::new(center.x + ri, center.y - ri),
                t * 1.15,
                color,
            );
            canvas.draw_circle(Point::new(center.x - ri + 1, center.y + ri - 1), (r * 0.2).max(1.6), true, 1.0, color);
        }
        IconKind::CaptureCrosshair => {
            let gap = (ri / 3).max(2);
            canvas.draw_circle(center, r * 0.75, false, t, color);
            canvas.draw_aa_line(Point::new(center.x - ri - 1, center.y), Point::new(center.x - gap, center.y), t, color);
            canvas.draw_aa_line(Point::new(center.x + gap, center.y), Point::new(center.x + ri + 1, center.y), t, color);
            canvas.draw_aa_line(Point::new(center.x, center.y - ri - 1), Point::new(center.x, center.y - gap), t, color);
            canvas.draw_aa_line(Point::new(center.x, center.y + gap), Point::new(center.x, center.y + ri + 1), t, color);
        }
        IconKind::CaptureFullscreen => {
            let rr = Rect::new(center.x - ri, center.y - (ri * 3 / 4), ri * 2, (ri * 3 / 2).max(6));
            canvas.stroke_rounded_rect(rr, 1.5, t, color);
            canvas.fill_rect(Rect::new(center.x - ri / 2, center.y - ri / 4, ri, (ri / 2).max(2)), color.with_alpha(110));
        }
        IconKind::CaptureWindow => {
            let rr = Rect::new(center.x - ri, center.y - (ri * 3 / 4), ri * 2, (ri * 3 / 2).max(6));
            canvas.stroke_rounded_rect(rr, 2.0, t, color);
            canvas.fill_rect(Rect::new(rr.x + 1, rr.y + 1, rr.w - 2, (ri / 3).max(3)), color);
        }
    }
}

fn draw_bitmap_char(
    canvas: &mut Canvas<impl DerefMut<Target = [u8]>>,
    x: i32,
    y: i32,
    ch: char,
    scale: i32,
    color: Color,
) {
    let rows = bitmap_5x7(ch);
    for (ry, bits) in rows.iter().enumerate() {
        for rx in 0..5 {
            if (bits >> (4 - rx)) & 1 == 1 {
                canvas.fill_rect(
                    Rect::new(x + rx * scale, y + (ry as i32) * scale, scale, scale),
                    color,
                );
            }
        }
    }
}

/// Compact 5x7 ASCII bitmap fallback when no system TTF is installed.
fn bitmap_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        ' ' => [0; 7],
        _ => [0b00000, 0b01110, 0b01010, 0b01010, 0b01010, 0b01110, 0b00000],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_label_keeps_unicode_characters_intact() {
        let font = FontRenderer {
            regular: None,
            semibold: None,
            mono: None,
        };
        assert_eq!(font.fit_label("Short", 16.0, 60), "Short");
        assert_eq!(font.fit_label("日本語日本語", 16.0, 60), "日本...");
        assert!(font.fit_label("Short", 16.0, 12).is_empty());
    }

    #[test]
    fn rounded_stroke_on_borrowed_pixels_matches_full_rasterization() {
        let color = Color::rgba(100, 150, 200, 190);
        for (rect, radius, thickness) in [
            (Rect::new(-8, 8, 112, 55), 7.0_f32, 1.5_f32),
            (Rect::new(6, -7, 67, 82), 2.0, 4.0),
            (Rect::new(10, 10, 5, 6), 9.0, 3.0),
        ] {
            let mut reference = Canvas::new(96, 72);
            let rad = radius.min(rect.w.min(rect.h) as f32 * 0.5);
            let half_w = rect.w as f32 * 0.5;
            let half_h = rect.h as f32 * 0.5;
            let area = rect.expand(thickness.ceil() as i32 + 1).clamp_to(reference.bounds());
            for y in area.y..area.bottom() {
                for x in area.x..area.right() {
                    let dx = (x as f32 + 0.5 - (rect.x as f32 + half_w)).abs() - (half_w - rad);
                    let dy = (y as f32 + 0.5 - (rect.y as f32 + half_h)).abs() - (half_h - rad);
                    let sdf = dx.max(0.0).hypot(dy.max(0.0))
                        + dx.min(0.0).max(dy.min(0.0))
                        - rad;
                    let half_t = thickness * 0.5;
                    let coverage = (0.5 - ((sdf + half_t).abs() - half_t)).clamp(0.0, 1.0);
                    reference.blend_pixel(x, y, color.scale_alpha(coverage));
                }
            }

            let mut pixels = vec![0; reference.pixels.len()];
            Canvas::with_pixels(96, 72, pixels.as_mut_slice())
                .stroke_rounded_rect(rect, radius, thickness, color);
            assert_eq!(pixels, reference.pixels, "{rect:?}");
        }
    }

    #[test]
    fn dimmed_backdrop_and_copy_rect() {
        let raw = vec![200u8, 200, 200, 255].repeat(100);
        let dimmed = Canvas::build_dimmed_backdrop(&raw, 50, Color::BLACK);
        assert!(dimmed[0] >= 98 && dimmed[0] <= 102);

        let mut c = Canvas::from_bgra(10, 10, dimmed);
        c.copy_rect_from(&raw, Rect::new(2, 2, 4, 4));
        assert_eq!(c.get_pixel(3, 3), Some(Color::rgb(200, 200, 200)));
        assert_ne!(c.get_pixel(0, 0), Some(Color::rgb(200, 200, 200)));
    }

    #[test]
    fn highlighter_does_not_stack_opacity_in_single_stroke() {
        let mut c = Canvas::new(40, 40);
        c.clear(Color::WHITE);
        let pts = vec![Point::new(10, 20), Point::new(25, 20), Point::new(10, 20)];
        c.draw_highlighter(&pts, 10.0, Color::rgb(255, 230, 0));
        let p = c.get_pixel(15, 20).unwrap();
        // Blue channel should reflect single blend (alpha ~95/255), not double-blended
        assert!(p.b > 140 && p.b < 180, "unexpected blue channel {}", p.b);
    }

    #[test]
    fn pixelate_and_blur_modify_pixels() {
        let mut c = Canvas::new(32, 32);
        c.clear(Color::BLACK);
        c.fill_rect(Rect::new(0, 0, 16, 16), Color::WHITE);
        c.pixelate_rect(Rect::new(0, 0, 32, 32), 16);
        // Top-left 16x16 block was all white
        assert_eq!(c.get_pixel(5, 5), Some(Color::WHITE));

        c.blur_rect(Rect::new(0, 0, 32, 32), 4);
        let boundary = c.get_pixel(16, 8).unwrap();
        assert!(boundary.r > 20 && boundary.r < 235);
    }

    #[test]
    fn font_renderer_measures_and_draws() {
        let font = FontRenderer::load(None);
        let (w, h) = font.measure_text("1280 x 720", 14.0);
        assert!(w > 20 && h >= 10);
        let mut c = Canvas::new(160, 40);
        c.clear(Color::BLACK);
        font.draw_text(&mut c, 8, 8, "Hello", 16.0, Color::WHITE, true);
        let any_lit = c.pixels.chunks_exact(4).any(|px| px[2] > 50);
        assert!(any_lit);
    }

    #[test]
    fn blit_bgra_scaled_preserves_alpha_and_scales() {
        let mut dst = Canvas::new(40, 40);
        dst.clear(Color::rgb(255, 255, 255));

        // 4x4 sprite: left half opaque red, right half transparent black
        let mut src = Canvas::new(4, 4);
        src.clear(Color::TRANSPARENT);
        src.fill_rect(Rect::new(0, 0, 2, 4), Color::rgb(255, 0, 0));

        // 1:1 blit preserves transparent half and copies opaque half
        dst.blit_bgra_scaled(&src.pixels, 4, 4, Rect::new(2, 2, 4, 4));
        assert_eq!(dst.get_pixel(2, 2), Some(Color::rgb(255, 0, 0)));
        assert_eq!(dst.get_pixel(5, 2), Some(Color::rgb(255, 255, 255)));

        // Upscale bilinear blit: boundary should NOT show dark halo from transparent black
        dst.clear(Color::rgb(255, 255, 255));
        dst.blit_bgra_scaled(&src.pixels, 4, 4, Rect::new(0, 0, 12, 12));
        let edge = dst.get_pixel(5, 5).unwrap();
        assert!(edge.r >= 245, "red channel dipped at transparent edge: {edge:?}");
        assert!(edge.g >= edge.b.saturating_sub(2));
        assert_eq!(dst.get_pixel(10, 5), Some(Color::rgb(255, 255, 255)));

        // Heavy downscale (>2x): 20x20 sprite into 6x6 destination
        let mut big = Canvas::new(20, 20);
        big.clear(Color::rgb(0, 128, 255));
        dst.clear(Color::rgb(0, 0, 0));
        dst.blit_bgra_scaled(&big.pixels, 20, 20, Rect::new(10, 10, 6, 6));
        assert_eq!(dst.get_pixel(12, 12), Some(Color::rgb(0, 128, 255)));
        assert_eq!(dst.get_pixel(9, 12), Some(Color::rgb(0, 0, 0)));
    }
}
