//! Draws a crosshair into a small square bitmap (premultiplied 0xAARRGGBB, what Windows layered windows want).
//! Lines sit on whole pixels so they stay sharp; only the circle is anti-aliased.

use crate::config::Crosshair;

pub struct Image {
    pub size: i32,
    pub px: Vec<u32>,
}

enum Shape {
    Rect([f32; 4]),  // x0, y0, x1, y1
    Ring(f32, f32), // radius, half stroke width
}

impl Shape {
    fn grow(&self, o: f32) -> Shape {
        match *self {
            Shape::Rect([x0, y0, x1, y1]) => Shape::Rect([x0 - o, y0 - o, x1 + o, y1 + o]),
            Shape::Ring(r, hw) => Shape::Ring(r, hw + o),
        }
    }

    /// How much of pixel (x, y) the shape covers, 0..1. `m` = image center.
    fn cov(&self, x: f32, y: f32, m: f32) -> f32 {
        match *self {
            Shape::Rect([x0, y0, x1, y1]) => overlap(x, x0, x1) * overlap(y, y0, y1),
            Shape::Ring(r, hw) => {
                let d = ((x + 0.5 - m).powi(2) + (y + 0.5 - m).powi(2)).sqrt();
                (0.5 - ((d - r).abs() - hw)).clamp(0.0, 1.0)
            }
        }
    }
}

fn overlap(p: f32, a: f32, b: f32) -> f32 {
    (b.min(p + 1.0) - a.max(p)).clamp(0.0, 1.0)
}

pub fn size(c: &Crosshair) -> i32 {
    let t = c.thickness.max(1) as f32;
    let mut ext = t / 2.0 + if c.length > 0 { (c.gap + c.length) as f32 } else { 0.0 };
    if c.dot {
        ext = ext.max(c.dot_size as f32 / 2.0 + 1.0);
    }
    if c.circle {
        ext = ext.max(c.circle_radius as f32 + t / 2.0 + 1.0);
    }
    let mut s = 2 * (ext + c.outline as f32 + 2.0).ceil() as i32;
    // Same odd/even as the thickness, so the line edges land on whole pixels.
    if s % 2 != c.thickness.max(1) as i32 % 2 {
        s += 1;
    }
    s
}

pub fn render(c: &Crosshair) -> Image {
    let s = size(c);
    let m = s as f32 / 2.0;
    let t = c.thickness.max(1) as f32;
    let (b0, b1) = (m - t / 2.0, m + t / 2.0); // center box; gap is measured from its edge
    let (g, l) = (c.gap as f32, c.length as f32);

    let mut shapes = Vec::new();
    if c.length > 0 {
        shapes.push(Shape::Rect([b0 - g - l, b0, b0 - g, b1])); // left
        shapes.push(Shape::Rect([b1 + g, b0, b1 + g + l, b1])); // right
        shapes.push(Shape::Rect([b0, b1 + g, b1, b1 + g + l])); // bottom
        if !c.t_style {
            shapes.push(Shape::Rect([b0, b0 - g - l, b1, b0 - g])); // top
        }
    }
    if c.dot {
        let d = c.dot_size.max(1) as f32;
        let p = (m - d / 2.0).floor();
        shapes.push(Shape::Rect([p, p, p + d, p + d]));
    }
    if c.circle {
        shapes.push(Shape::Ring(c.circle_radius as f32, t / 2.0));
    }
    let o = c.outline as f32;
    let outlines: Vec<Shape> = if o > 0.0 { shapes.iter().map(|sh| sh.grow(o)).collect() } else { Vec::new() };

    let px = (0..s * s)
        .map(|i| {
            let (x, y) = ((i % s) as f32, (i / s) as f32);
            let cm = shapes.iter().map(|sh| sh.cov(x, y, m)).fold(0.0, f32::max);
            let co = outlines.iter().map(|sh| sh.cov(x, y, m)).fold(0.0, f32::max).min(1.0 - cm);
            pack(c.color, cm, c.outline_color, co)
        })
        .collect();
    Image { size: s, px }
}

/// Mix color `a` at coverage `ca` with outline `b` at `cb` (they never overlap) into premultiplied ARGB.
fn pack(a: [u8; 4], ca: f32, b: [u8; 4], cb: f32) -> u32 {
    let wa = a[3] as f32 / 255.0 * ca;
    let wb = b[3] as f32 / 255.0 * cb;
    let ch = |i: usize| (a[i] as f32 * wa + b[i] as f32 * wb).round().min(255.0) as u32;
    let alpha = ((wa + wb) * 255.0).round().min(255.0) as u32;
    alpha << 24 | ch(0) << 16 | ch(1) << 8 | ch(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: u32 = 0xFFFF0000;
    const BLACK: u32 = 0xFF000000;

    fn at(img: &Image, x: i32, y: i32) -> u32 {
        img.px[(y * img.size + x) as usize]
    }

    fn red() -> Crosshair {
        Crosshair { color: [255, 0, 0, 255], thickness: 2, length: 4, gap: 3, ..Default::default() }
    }

    #[test]
    fn crisp_cross_with_dot_and_outline() {
        let img = render(&Crosshair { dot: true, dot_size: 2, ..red() });
        let m = img.size / 2;
        assert_eq!(img.size % 2, 0);
        assert_eq!(at(&img, m, m), RED); // dot
        assert_eq!(at(&img, m - 1, m - 1), RED);
        // left arm covers pixels m-8..=m-5, outline at m-9, gap pixel m-3 is empty
        assert_eq!(at(&img, m - 5, m), RED);
        assert_eq!(at(&img, m - 8, m), RED);
        assert_eq!(at(&img, m - 9, m), BLACK);
        assert_eq!(at(&img, m - 3, m), 0);
        assert_eq!(at(&img, m, m - 5), RED); // top arm
        assert_eq!(at(&img, m + 4, m), RED); // right arm
        assert_eq!(at(&img, 0, 0), 0);
    }

    #[test]
    fn t_style_has_no_top() {
        let img = render(&Crosshair { t_style: true, outline: 0, ..red() });
        let m = img.size / 2;
        assert_eq!(at(&img, m, m - 5), 0);
        assert_eq!(at(&img, m, m + 4), RED);
    }

    #[test]
    fn odd_thickness_stays_crisp() {
        let img = render(&Crosshair { thickness: 1, outline: 0, ..red() });
        assert_eq!(img.size % 2, 1);
        let m = img.size / 2; // the center pixel
        assert_eq!(at(&img, m - 4, m), RED);
        assert_eq!(at(&img, m - 3, m), 0);
    }

    #[test]
    fn circle_and_opacity() {
        let c = Crosshair { length: 0, circle: true, circle_radius: 10, outline: 0, color: [255, 255, 255, 128], ..red() };
        let img = render(&c);
        let m = img.size / 2;
        assert_eq!(at(&img, m + 9, m), 0x80808080); // on the ring, half transparent, premultiplied
        assert_eq!(at(&img, m, m), 0);
    }
}
