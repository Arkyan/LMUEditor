//! `render_region`: a PNG of part of the texture, with the overlays asked for.

use image::{ImageBuffer, Rgba, RgbaImage as Img, imageops};
use lmueditor_core::cache::LayerCache;
use lmueditor_core::compose::{Composite, is_wire};
use lmueditor_core::overlays::{OUTLINE, material_color};
use lmueditor_core::pieces::{Material, Pieces};
use lmueditor_core::pins::Pin;

/// Overlays the caller can ask for.
#[derive(Debug, Default, Clone, Copy)]
pub struct Overlays {
    pub wire: bool,
    pub materials: bool,
    pub pieces: bool,
    pub pins: bool,
    pub axis: bool,
    pub annotations: bool,
}

impl Overlays {
    pub fn parse(names: &[String]) -> Result<Self, String> {
        let mut o = Overlays::default();
        for n in names {
            match n.as_str() {
                "wire" => o.wire = true,
                "materials" => o.materials = true,
                "pieces" => o.pieces = true,
                "pins" => o.pins = true,
                "axis" => o.axis = true,
                "annotations" => o.annotations = true,
                other => {
                    return Err(format!(
                        "unknown overlay {other:?} (wire, materials, pieces, pins, axis, annotations)"
                    ));
                }
            }
        }
        Ok(o)
    }
}

fn blend(dst: &mut Rgba<u8>, src: [u8; 4]) {
    let a = src[3] as u32;
    for c in 0..3 {
        dst[c] = ((src[c] as u32 * a + dst[c] as u32 * (255 - a) + 127) / 255) as u8;
    }
    dst[3] = 255;
}

pub struct RenderInput<'a> {
    pub composite: &'a Composite,
    pub cache: &'a LayerCache,
    pub pieces: Option<&'a Pieces>,
    /// Material map to show instead of the template's (a livery's region map).
    pub materials: Option<&'a [u8]>,
    pub pins: &'a [Pin],
    /// The user's strokes.
    pub annotations: &'a [lmueditor_core::annotations::Annotation],
    pub rect: [u32; 4],
    pub overlays: Overlays,
    pub max_size: u32,
}

/// Renders the region and returns PNG bytes, plus the scale applied (output px per texture px).
pub fn render_region(inp: &RenderInput) -> Result<(Vec<u8>, f32), String> {
    let size = inp.composite.size;
    let [x0, y0, x1, y1] = inp.rect;
    if x0 >= x1 || y0 >= y1 || x1 > size || y1 > size {
        return Err(format!(
            "invalid region ({x0}, {y0}, {x1}, {y1}) on a {size} px texture"
        ));
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let src = &inp.composite.image.levels[0];
    let mut img: Img = ImageBuffer::from_fn(w, h, |x, y| {
        let p = (((y0 + y) * size + x0 + x) * 4) as usize;
        let a = src[p + 3] as u32;
        // Transparent areas on a dark grey background, like the viewer.
        let bg = 15u32;
        Rgba([
            ((src[p] as u32 * a + bg * (255 - a)) / 255) as u8,
            ((src[p + 1] as u32 * a + bg * (255 - a)) / 255) as u8,
            ((src[p + 2] as u32 * a + bg * (255 - a)) / 255) as u8,
            255,
        ])
    });

    if inp.overlays.materials
        && let Some(p) = inp.pieces
    {
        for (x, y, px) in img.enumerate_pixels_mut() {
            let map = inp.materials.unwrap_or(&p.materials);
            let i = ((y0 + y) * size + x0 + x) as usize;
            // On the pieces only, as in the editor: outside them nothing is on the car.
            if p.labels[i] == 0 {
                continue;
            }
            let m = map[i];
            let m = match m {
                1 => Material::Carbon,
                2 => Material::Other,
                3 => Material::Sticker,
                _ => Material::Paint,
            };
            blend(px, material_color(m));
        }
    }
    if inp.overlays.wire
        && let Some(l) = inp.cache.layers.iter().find(|l| l.has_pixels && is_wire(l))
        && let Ok(Some(wire)) = inp.cache.layer_image(l.index)
    {
        let [lx, ly, ..] = l.bbox;
        for (x, y, px) in img.enumerate_pixels_mut() {
            let (sx, sy) = ((x0 + x) as i32 - lx, (y0 + y) as i32 - ly);
            if sx < 0 || sy < 0 || sx >= wire.width as i32 || sy >= wire.height as i32 {
                continue;
            }
            let s = &wire.pixels[((sy as u32 * wire.width + sx as u32) * 4) as usize..][..4];
            let a = s[0].max(s[1]).max(s[2]) as u32 * s[3] as u32 / 255;
            if a > 0 {
                blend(px, [s[0], s[1], s[2], a as u8]);
            }
        }
    }
    if inp.overlays.pieces
        && let Some(p) = inp.pieces
    {
        let l = &p.labels;
        let n = size as usize;
        for (x, y, px) in img.enumerate_pixels_mut() {
            let (gx, gy) = ((x0 + x) as usize, (y0 + y) as usize);
            let v = l[gy * n + gx];
            if v == 0 {
                continue;
            }
            let edge = gx == 0
                || gy == 0
                || gx + 1 == n
                || gy + 1 == n
                || l[gy * n + gx - 1] != v
                || l[gy * n + gx + 1] != v
                || l[(gy - 1) * n + gx] != v
                || l[(gy + 1) * n + gx] != v;
            if edge {
                blend(px, OUTLINE);
            }
        }
    }

    // Scale down to fit max_size; a small region (256 texels or less) is enlarged by a whole
    // factor, each texel a sharp square, to check a drawing to the texel. Then the thin marks
    // are drawn at output resolution.
    let longest = w.max(h).max(1);
    let zoom = if longest <= 256 {
        (inp.max_size / longest).clamp(1, 16)
    } else {
        1
    };
    let scale = if zoom > 1 {
        zoom as f32
    } else {
        (inp.max_size as f32 / longest as f32).min(1.0)
    };
    if zoom > 1 {
        img = imageops::resize(&img, w * zoom, h * zoom, imageops::FilterType::Nearest);
    } else if scale < 1.0 {
        let (ow, oh) = (
            ((w as f32 * scale).round() as u32).max(1),
            ((h as f32 * scale).round() as u32).max(1),
        );
        img = imageops::resize(&img, ow, oh, imageops::FilterType::Triangle);
    }
    let to_out = |tx: f32, ty: f32| ((tx - x0 as f32) * scale, (ty - y0 as f32) * scale);
    let (ow, oh) = img.dimensions();
    let put = |img: &mut Img, x: i32, y: i32, c: [u8; 4]| {
        if x >= 0 && y >= 0 && (x as u32) < ow && (y as u32) < oh {
            blend(img.get_pixel_mut(x as u32, y as u32), c);
        }
    };

    if inp.overlays.axis
        && let Some(p) = inp.pieces
    {
        let ay = p.axis2 as f32 / 2.0;
        let (_, oy) = to_out(0.0, ay);
        let oy = oy.round() as i32;
        for x in 0..ow as i32 {
            if (x / 6) % 2 == 0 {
                put(&mut img, x, oy, [242, 169, 59, 255]);
            }
        }
    }
    if inp.overlays.annotations {
        // Thick magenta strokes with a dark edge, a disc where each one starts.
        let w = 2.5f32;
        for a in inp.annotations {
            let pts: Vec<(f32, f32)> = a.points.iter().map(|p| to_out(p[0], p[1])).collect();
            for (rad, color) in [(w + 1.5, [20u8, 20, 24, 255]), (w, [255, 40, 200, 255])] {
                let segs: Vec<((f32, f32), (f32, f32))> = if pts.len() == 1 {
                    vec![(pts[0], pts[0])]
                } else {
                    pts.windows(2).map(|s| (s[0], s[1])).collect()
                };
                for (p, q) in segs {
                    let (x0, x1) = (p.0.min(q.0) - rad - 1.0, p.0.max(q.0) + rad + 1.0);
                    let (y0, y1) = (p.1.min(q.1) - rad - 1.0, p.1.max(q.1) + rad + 1.0);
                    for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(oh as i32) {
                        for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(ow as i32) {
                            let c = (x as f32 + 0.5, y as f32 + 0.5);
                            let (vx, vy) = (q.0 - p.0, q.1 - p.1);
                            let l2 = vx * vx + vy * vy;
                            let t = if l2 > 0.0 {
                                (((c.0 - p.0) * vx + (c.1 - p.1) * vy) / l2).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            let (dx, dy) = (c.0 - p.0 - t * vx, c.1 - p.1 - t * vy);
                            if (dx * dx + dy * dy).sqrt() <= rad {
                                put(&mut img, x, y, color);
                            }
                        }
                    }
                }
            }
            if let Some(&(sx, sy)) = pts.first() {
                for dy in -6i32..=6 {
                    for dx in -6i32..=6 {
                        let d = ((dx * dx + dy * dy) as f32).sqrt();
                        if d <= 6.0 {
                            let c = if d > 4.5 {
                                [20, 20, 24, 255]
                            } else {
                                [255, 40, 200, 255]
                            };
                            put(&mut img, sx as i32 + dx, sy as i32 + dy, c);
                        }
                    }
                }
            }
        }
    }
    if inp.overlays.pins {
        for pin in inp.pins {
            let (ox, oy) = to_out(pin.x as f32 + 0.5, pin.y as f32 + 0.5);
            let (cx, cy) = (ox.round() as i32, oy.round() as i32);
            // Ring with a dark outline and a centre dot: the exact point stays visible.
            for dy in -9i32..=9 {
                for dx in -9i32..=9 {
                    let d = ((dx * dx + dy * dy) as f32).sqrt();
                    if (6.0..=8.0).contains(&d) {
                        put(&mut img, cx + dx, cy + dy, [242, 169, 59, 255]);
                    } else if (8.0..=9.2).contains(&d) || (5.0..6.0).contains(&d) {
                        put(&mut img, cx + dx, cy + dy, [15, 16, 18, 255]);
                    }
                }
            }
            put(&mut img, cx, cy, [242, 169, 59, 255]);
        }
    }

    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok((png, scale))
}
