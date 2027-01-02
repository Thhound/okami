use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use gpui::RenderImage;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, ExtendedColorType, Frame, ImageEncoder, Rgba, RgbaImage};
use smallvec::SmallVec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    Pan,
    Arrow,
    Rect,
    Pixelate,
    Pen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawColor {
    Red,
    Ink,
    White,
    Yellow,
}

impl DrawColor {
    pub fn rgba(self) -> [u8; 4] {
        match self {
            Self::Red => [217, 38, 38, 255],
            Self::Ink => [20, 20, 20, 255],
            Self::White => [255, 255, 255, 255],
            Self::Yellow => [230, 168, 12, 255],
        }
    }

    pub fn hex(self) -> u32 {
        match self {
            Self::Red => 0xd92626,
            Self::Ink => 0x141414,
            Self::White => 0xffffff,
            Self::Yellow => 0xe6a80c,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Annotation {
    Arrow {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        color: [u8; 4],
        thickness: f32,
    },
    Rect {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        color: [u8; 4],
        thickness: f32,
    },
    Pixelate {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        block: u32,
    },
    Pen {
        points: Vec<(f32, f32)>,
        color: [u8; 4],
        thickness: f32,
    },
}

/// Rotate an annotation 90° clockwise from an image of dimensions `(old_w, old_h)`
/// into the rotated image of dimensions `(old_h, old_w)`.
pub fn rotate_annotation_cw(ann: &Annotation, old_w: f32, old_h: f32) -> Annotation {
    let rot_pt = |x: f32, y: f32| -> (f32, f32) { ((old_h - y).clamp(0.0, old_h), x.clamp(0.0, old_w)) };
    match ann {
        Annotation::Arrow {
            x0,
            y0,
            x1,
            y1,
            color,
            thickness,
        } => {
            let (nx0, ny0) = rot_pt(*x0, *y0);
            let (nx1, ny1) = rot_pt(*x1, *y1);
            Annotation::Arrow {
                x0: nx0,
                y0: ny0,
                x1: nx1,
                y1: ny1,
                color: *color,
                thickness: *thickness,
            }
        }
        Annotation::Rect {
            x0,
            y0,
            x1,
            y1,
            color,
            thickness,
        } => {
            let (nx0, ny0) = rot_pt(*x0, *y0);
            let (nx1, ny1) = rot_pt(*x1, *y1);
            Annotation::Rect {
                x0: nx0,
                y0: ny0,
                x1: nx1,
                y1: ny1,
                color: *color,
                thickness: *thickness,
            }
        }
        Annotation::Pixelate {
            x0,
            y0,
            x1,
            y1,
            block,
        } => {
            let (nx0, ny0) = rot_pt(*x0, *y0);
            let (nx1, ny1) = rot_pt(*x1, *y1);
            Annotation::Pixelate {
                x0: nx0,
                y0: ny0,
                x1: nx1,
                y1: ny1,
                block: *block,
            }
        }
        Annotation::Pen {
            points,
            color,
            thickness,
        } => Annotation::Pen {
            points: points.iter().map(|&(x, y)| rot_pt(x, y)).collect(),
            color: *color,
            thickness: *thickness,
        },
    }
}

pub fn is_image_file(p: &Path) -> bool {
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" | "tif" | "tiff" | "qoi"
    )
}

pub fn scan_sibling_images(path: &Path) -> (Vec<PathBuf>, usize) {
    let dir = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    };

    let mut imgs: Vec<PathBuf> = fs::read_dir(&dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_image_file(p))
        .collect();

    imgs.sort_by(|a, b| {
        let an = a
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let bn = b
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        an.cmp(&bn)
    });

    if path.is_file() {
        let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Some(pos) = imgs
            .iter()
            .position(|p| fs::canonicalize(p).unwrap_or_else(|_| p.clone()) == canon)
        {
            return (imgs, pos);
        }
        imgs.insert(0, path.to_path_buf());
        return (imgs, 0);
    }

    (imgs, 0)
}

/// Bounded `±1` neighbor cache (at most 3 decoded images: previous, current, next).
/// Any image outside `[idx-1 ..= idx+1]` is immediately dropped to free memory.
#[derive(Default)]
pub struct NeighborCache {
    entries: std::collections::HashMap<PathBuf, (RgbaImage, u64)>,
}

impl NeighborCache {
    pub fn get(&self, path: &Path) -> Option<&(RgbaImage, u64)> {
        self.entries.get(path)
    }

    pub fn insert(&mut self, path: PathBuf, img: RgbaImage, size: u64) {
        self.entries.insert(path, (img, size));
    }

    pub fn retain_window(&mut self, siblings: &[PathBuf], idx: usize) {
        let mut keep = std::collections::HashSet::with_capacity(3);
        if let Some(cur) = siblings.get(idx) {
            keep.insert(cur.clone());
        }
        if idx > 0 {
            if let Some(prev) = siblings.get(idx - 1) {
                keep.insert(prev.clone());
            }
        }
        if let Some(next) = siblings.get(idx + 1) {
            keep.insert(next.clone());
        }
        self.entries.retain(|k, _| keep.contains(k));
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

pub fn load_rgba_image(path: &Path) -> Result<(RgbaImage, u64), String> {
    let size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    use image::ImageDecoder;
    let mut reader = image::ImageReader::open(path).map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > 32 * 1024 * 1024 || decoder.total_bytes() > 256 * 1024 * 1024 {
        return Err("Imagem excede o limite de memória do Miru".into());
    }
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let mut dyn_img = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    dyn_img.apply_orientation(orientation);
    Ok((dyn_img.into_rgba8(), size_bytes))
}

pub fn render_annotated_rgba(
    base: &RgbaImage,
    rotation_90: u8,
    annotations: &[Annotation],
    live: Option<&Annotation>,
) -> RgbaImage {
    let mut img = match rotation_90 % 4 {
        1 => image::imageops::rotate90(base),
        2 => image::imageops::rotate180(base),
        3 => image::imageops::rotate270(base),
        _ => base.clone(),
    };

    for ann in annotations {
        apply_annotation(&mut img, ann);
    }
    if let Some(ann) = live {
        apply_live_annotation(&mut img, ann);
    }
    img
}

/// Convert RGBA8 to GPUI's BGRA8 RenderImage for GPU display.
pub fn rgba_to_render_image(src: &RgbaImage) -> Arc<RenderImage> {
    into_render_image(src.clone())
}

pub fn into_render_image(mut bgra: RgbaImage) -> Arc<RenderImage> {
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    Arc::new(RenderImage::new(SmallVec::from_elem(Frame::new(bgra), 1)))
}

/// Fast zero-clone PNG encoding directly from `RgbaImage`.
pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::with_capacity((img.width() * img.height()) as usize));
    let encoder = PngEncoder::new_with_quality(&mut buf, CompressionType::Fast, FilterType::Sub);
    encoder
        .write_image(img.as_raw(), img.width(), img.height(), ExtendedColorType::Rgba8)
        .map_err(|e| format!("Falha ao codificar PNG: {e}"))?;
    Ok(buf.into_inner())
}

/// Encode `RgbaImage` as `"png"`, `"jpg"`, or `"webp"`.
pub fn encode_image(img: &RgbaImage, format: &str) -> Result<Vec<u8>, String> {
    match format.trim().to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => {
            let rgb = DynamicImage::ImageRgba8(img.clone()).into_rgb8();
            let mut buf = Cursor::new(Vec::with_capacity((img.width() * img.height()) as usize));
            let mut encoder = JpegEncoder::new_with_quality(&mut buf, 92);
            encoder
                .encode(rgb.as_raw(), rgb.width(), rgb.height(), ExtendedColorType::Rgb8)
                .map_err(|e| format!("Falha ao codificar JPG: {e}"))?;
            Ok(buf.into_inner())
        }
        "webp" => {
            let mut buf = Cursor::new(Vec::with_capacity((img.width() * img.height()) as usize));
            let encoder = WebPEncoder::new_lossless(&mut buf);
            encoder
                .encode(
                    img.as_raw(),
                    img.width(),
                    img.height(),
                    ExtendedColorType::Rgba8,
                )
                .map_err(|e| format!("Falha ao codificar WebP: {e}"))?;
            Ok(buf.into_inner())
        }
        _ => encode_png(img),
    }
}

/// Copy PNG bytes to Wayland clipboard via `wl-copy` with a bounded wait so the UI can never hang.
pub fn copy_png_to_clipboard(png_bytes: &[u8]) -> Result<(), String> {
    let mut child = Command::new("wl-copy")
        .args(["-t", "image/png"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao executar wl-copy: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(png_bytes)
            .map_err(|e| format!("Falha ao enviar PNG pro clipboard: {e}"))?;
        let _ = stdin.flush();
    }

    let deadline = Instant::now() + Duration::from_millis(1500);
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                if st.success() {
                    return Ok(());
                }
                return Err(format!("wl-copy retornou erro ({st})"));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    // wl-copy accepted all bytes; do not stall UI close if compositor is busy
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(format!("Erro ao aguardar wl-copy: {e}")),
        }
    }
}

pub fn apply_as_wallpaper(path: &Path) -> Result<String, String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let p_str = path.to_string_lossy();
    let hp_conf = PathBuf::from(&home).join(".config/hypr/hyprpaper.conf");
    let conf = format!(
        "splash = false\n\nwallpaper {{\n    monitor =\n    path = {p_str}\n    fit_mode = cover\n}}\n"
    );
    fs::write(&hp_conf, conf).map_err(|e| format!("Erro ao gravar hyprpaper.conf: {e}"))?;

    let ok = okami_core::wm::default_backend()
        .set_wallpaper(path)
        .is_ok();
    if !ok {
        let _ = Command::new("pkill").args(["-x", "hyprpaper"]).output();
        let _ = Command::new("hyprpaper")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    // Also update visual-settings.json wallpaper field if present (preserving trailing comma)
    let vis_path = PathBuf::from(&home).join(".config/hypr/visual-settings.json");
    if let Ok(raw) = fs::read_to_string(&vis_path) {
        let escaped = p_str.replace('\\', "\\\\").replace('"', "\\\"");
        let updated: Vec<String> = raw
            .lines()
            .map(|l| {
                if l.trim_start().starts_with("\"wallpaper\"") {
                    let comma = if l.trim_end().ends_with(',') { "," } else { "" };
                    format!("  \"wallpaper\": \"{escaped}\"{comma}")
                } else {
                    l.to_string()
                }
            })
            .collect();
        let _ = fs::write(&vis_path, updated.join("\n") + "\n");
    }

    Ok("✓ Wallpaper aplicado".into())
}

pub fn move_file_to_trash(src: &Path) -> Result<(), String> {
    crate::trash::move_to_trash(src)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub fn fmt_size(b: u64) -> String {
    if b >= 1024 * 1024 {
        format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
    } else if b >= 1024 {
        format!("{:.0} KB", b as f64 / 1024.0)
    } else {
        format!("{b} B")
    }
}

// =============================================================================
// SOFTWARE RASTERIZER FOR CLEAN SCREENSHOT ANNOTATIONS
// =============================================================================

/// Renders an in-progress annotation while the user is actively dragging.
/// For `Pixelate`, also draws a thin crisp guide rectangle so the censor bounds are crystal clear.
pub fn apply_live_annotation(img: &mut RgbaImage, ann: &Annotation) {
    apply_annotation(img, ann);
    if let Annotation::Pixelate { x0, y0, x1, y1, .. } = ann {
        let lx = x0.min(*x1);
        let rx = x0.max(*x1);
        let ty = y0.min(*y1);
        let by = y0.max(*y1);
        draw_dashed_rect(img, lx, ty, rx, by);
    }
}

pub fn apply_annotation(img: &mut RgbaImage, ann: &Annotation) {
    match ann {
        Annotation::Rect {
            x0,
            y0,
            x1,
            y1,
            color,
            thickness,
        } => {
            let lx = x0.min(*x1);
            let rx = x0.max(*x1);
            let ty = y0.min(*y1);
            let by = y0.max(*y1);
            draw_thick_line(img, lx, ty, rx, ty, *thickness, *color);
            draw_thick_line(img, rx, ty, rx, by, *thickness, *color);
            draw_thick_line(img, rx, by, lx, by, *thickness, *color);
            draw_thick_line(img, lx, by, lx, ty, *thickness, *color);
        }
        Annotation::Arrow {
            x0,
            y0,
            x1,
            y1,
            color,
            thickness,
        } => {
            draw_thick_line(img, *x0, *y0, *x1, *y1, *thickness, *color);
            let dx = x1 - x0;
            let dy = y1 - y0;
            let len = (dx * dx + dy * dy).sqrt();
            if len > 4.0 {
                let ux = dx / len;
                let uy = dy / len;
                let head = (*thickness * 4.2).clamp(10.0, 32.0).min(len * 0.65);
                let wing = head * 0.58;
                let bx = x1 - ux * head;
                let by = y1 - uy * head;
                let px = -uy * wing;
                let py = ux * wing;
                draw_thick_line(img, *x1, *y1, bx + px, by + py, *thickness, *color);
                draw_thick_line(img, *x1, *y1, bx - px, by - py, *thickness, *color);
            }
        }
        Annotation::Pixelate {
            x0,
            y0,
            x1,
            y1,
            block,
        } => {
            let (w, h) = img.dimensions();
            let lx = (x0.min(*x1).max(0.0) as u32).min(w);
            let rx = (x0.max(*x1).max(0.0) as u32).min(w);
            let ty = (y0.min(*y1).max(0.0) as u32).min(h);
            let by = (y0.max(*y1).max(0.0) as u32).min(h);
            let step = (*block).max(6);
            let mut y = ty;
            while y < by {
                let mut x = lx;
                while x < rx {
                    let x_end = (x + step).min(rx);
                    let y_end = (y + step).min(by);
                    let mut sr = 0u64;
                    let mut sg = 0u64;
                    let mut sb = 0u64;
                    let mut sa = 0u64;
                    let mut cnt = 0u64;
                    for yy in y..y_end {
                        for xx in x..x_end {
                            let p = img.get_pixel(xx, yy).0;
                            sr += p[0] as u64;
                            sg += p[1] as u64;
                            sb += p[2] as u64;
                            sa += p[3] as u64;
                            cnt += 1;
                        }
                    }
                    if cnt > 0 {
                        let avg = Rgba([
                            (sr / cnt) as u8,
                            (sg / cnt) as u8,
                            (sb / cnt) as u8,
                            (sa / cnt) as u8,
                        ]);
                        for yy in y..y_end {
                            for xx in x..x_end {
                                img.put_pixel(xx, yy, avg);
                            }
                        }
                    }
                    x += step;
                }
                y += step;
            }
        }
        Annotation::Pen {
            points,
            color,
            thickness,
        } => {
            if points.len() == 1 {
                let p = points[0];
                draw_thick_line(img, p.0, p.1, p.0, p.1, *thickness, *color);
            } else {
                for w in points.windows(2) {
                    draw_thick_line(img, w[0].0, w[0].1, w[1].0, w[1].1, *thickness, *color);
                }
            }
        }
    }
}

fn draw_dashed_rect(img: &mut RgbaImage, lx: f32, ty: f32, rx: f32, by: f32) {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return;
    }
    let x0 = (lx.round() as i32).clamp(0, w as i32 - 1);
    let x1 = (rx.round() as i32).clamp(0, w as i32 - 1);
    let y0 = (ty.round() as i32).clamp(0, h as i32 - 1);
    let y1 = (by.round() as i32).clamp(0, h as i32 - 1);
    let dark = Rgba([20, 20, 20, 255]);
    let light = Rgba([255, 255, 255, 255]);

    for x in x0..=x1 {
        let col = if ((x - x0) / 5) % 2 == 0 { dark } else { light };
        img.put_pixel(x as u32, y0 as u32, col);
        img.put_pixel(x as u32, y1 as u32, col);
    }
    for y in y0..=y1 {
        let col = if ((y - y0) / 5) % 2 == 0 { dark } else { light };
        img.put_pixel(x0 as u32, y as u32, col);
        img.put_pixel(x1 as u32, y as u32, col);
    }
}

fn draw_thick_line(
    img: &mut RgbaImage,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    thickness: f32,
    color: [u8; 4],
) {
    let (w, h) = img.dimensions();
    let dx = x1 - x0;
    let dy = y1 - y0;
    let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
    let r = (thickness * 0.5).max(1.0);
    let r_ceil = r.ceil() as i32;
    let r_sq = r * r;
    let px_col = Rgba(color);

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let cx = x0 + dx * t;
        let cy = y0 + dy * t;
        let ix = cx.round() as i32;
        let iy = cy.round() as i32;
        for oy in -r_ceil..=r_ceil {
            for ox in -r_ceil..=r_ceil {
                if (ox * ox + oy * oy) as f32 <= r_sq {
                    let xx = ix + ox;
                    let yy = iy + oy;
                    if xx >= 0 && yy >= 0 && (xx as u32) < w && (yy as u32) < h {
                        img.put_pixel(xx as u32, yy as u32, px_col);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_annotation_four_times_is_identity() {
        let orig = Annotation::Arrow {
            x0: 15.0,
            y0: 25.0,
            x1: 80.0,
            y1: 45.0,
            color: DrawColor::Red.rgba(),
            thickness: 4.0,
        };
        let mut cur = orig.clone();
        let (mut w, mut h) = (100.0_f32, 60.0_f32);
        for _ in 0..4 {
            cur = rotate_annotation_cw(&cur, w, h);
            std::mem::swap(&mut w, &mut h);
        }
        match (orig, cur) {
            (
                Annotation::Arrow {
                    x0: ax0,
                    y0: ay0,
                    x1: ax1,
                    y1: ay1,
                    ..
                },
                Annotation::Arrow {
                    x0: bx0,
                    y0: by0,
                    x1: bx1,
                    y1: by1,
                    ..
                },
            ) => {
                assert!((ax0 - bx0).abs() < 1e-3);
                assert!((ay0 - by0).abs() < 1e-3);
                assert!((ax1 - bx1).abs() < 1e-3);
                assert!((ay1 - by1).abs() < 1e-3);
            }
            _ => panic!("unexpected variant"),
        }
    }

    #[test]
    fn all_annotations_and_png_encode_work() {
        let mut img = RgbaImage::from_pixel(120, 80, Rgba([240, 240, 240, 255]));
        apply_annotation(
            &mut img,
            &Annotation::Arrow {
                x0: 10.0,
                y0: 10.0,
                x1: 18.0,
                y1: 14.0,
                color: DrawColor::Red.rgba(),
                thickness: 4.0,
            },
        );
        apply_annotation(
            &mut img,
            &Annotation::Rect {
                x0: 90.0,
                y0: 70.0,
                x1: 20.0,
                y1: 20.0,
                color: DrawColor::Ink.rgba(),
                thickness: 3.0,
            },
        );
        apply_live_annotation(
            &mut img,
            &Annotation::Pixelate {
                x0: 30.0,
                y0: 30.0,
                x1: 60.0,
                y1: 55.0,
                block: 10,
            },
        );
        apply_annotation(
            &mut img,
            &Annotation::Pen {
                points: vec![(50.0, 40.0)],
                color: DrawColor::Yellow.rgba(),
                thickness: 5.0,
            },
        );

        let png = encode_png(&img).expect("png encode");
        assert!(png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        let decoded = image::load_from_memory(&png).expect("png decode");
        assert_eq!(decoded.width(), 120);
        assert_eq!(decoded.height(), 80);
    }

    #[test]
    fn trash_link_roundtrip() {
        let dir=std::env::temp_dir().join(format!("miru-test-{}",std::process::id()));
        if std::env::var_os("MIRU_TRASH_FIXTURE").is_none() {
            fs::create_dir(&dir).unwrap();
            let status=Command::new(std::env::current_exe().unwrap())
                .current_dir(&dir).env("HOME",&dir).env("MIRU_TRASH_FIXTURE",&dir)
                .arg("trash_link_roundtrip").status().unwrap();
            fs::remove_dir_all(dir).unwrap();
            assert!(status.success());
            return;
        }
        assert_eq!(std::env::var_os("HOME"),std::env::var_os("MIRU_TRASH_FIXTURE"));
        assert_eq!(std::env::current_dir().unwrap(),PathBuf::from(std::env::var_os("HOME").unwrap()));
        fs::write("original.png",b"original").unwrap();
        std::os::unix::fs::symlink("original.png","link.png").unwrap();
        move_file_to_trash(Path::new("link.png")).unwrap();
        assert_eq!(fs::read("original.png").unwrap(),b"original");
        assert!(!Path::new("link.png").is_symlink());
        crate::trash::restore_from_trash(&["link.png".to_string()]).unwrap();
        assert_eq!(fs::read_link("link.png").unwrap(),Path::new("original.png"));
    }

    #[test]
    fn pixelate_censor_destroys_pixels_and_exports_atomically() {
        let dir = std::env::temp_dir().join(format!("miru-export-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // High-contrast checkerboard image representing sensitive details
        let base = RgbaImage::from_fn(64, 64, |x, y| {
            if (x + y) % 2 == 0 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        });
        let censor = Annotation::Pixelate {
            x0: 8.0,
            y0: 8.0,
            x1: 56.0,
            y1: 56.0,
            block: 12,
        };
        let rendered = render_annotated_rgba(&base, 0, &[censor], None);
        // Adjacent pixels inside a 12x12 block must now be identical (original checkerboard destroyed)
        let p0 = *rendered.get_pixel(12, 12);
        let p1 = *rendered.get_pixel(13, 12);
        assert_eq!(p0, p1);
        assert_ne!(p0, image::Rgba([255, 0, 0, 255]));
        assert_ne!(p0, image::Rgba([0, 0, 255, 255]));

        for (fmt, ext) in [("png", "png"), ("jpeg", "jpg"), ("webp", "webp")] {
            let bytes = encode_image(&rendered, fmt).expect("encode");
            let out = dir.join(format!("censor.{ext}"));
            okami_core::atomic::write_atomic(&out, &bytes).expect("atomic write");
            let decoded = image::open(&out).expect("decode exported").to_rgba8();
            assert_eq!(decoded.dimensions(), (64, 64));
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn undo_redo_stack_restores_exact_rendered_state() {
        let base = RgbaImage::from_pixel(48, 48, image::Rgba([20, 20, 20, 255]));
        let a1 = Annotation::Rect {
            x0: 4.0,
            y0: 4.0,
            x1: 20.0,
            y1: 20.0,
            color: DrawColor::Red.rgba(),
            thickness: 2.0,
        };
        let a2 = Annotation::Arrow {
            x0: 10.0,
            y0: 10.0,
            x1: 40.0,
            y1: 40.0,
            color: DrawColor::Yellow.rgba(),
            thickness: 2.0,
        };
        let mut active = vec![a1.clone(), a2.clone()];
        let mut redo = Vec::new();
        let before_undo = render_annotated_rgba(&base, 0, &active, None);

        // Undo
        let popped = active.pop().unwrap();
        redo.push(popped);
        let after_undo = render_annotated_rgba(&base, 0, &active, None);
        assert_ne!(after_undo.as_raw(), before_undo.as_raw());

        // Redo restores exact pixels
        active.push(redo.pop().unwrap());
        let after_redo = render_annotated_rgba(&base, 0, &active, None);
        assert_eq!(after_redo.as_raw(), before_undo.as_raw());
    }

    #[test]
    fn neighbor_cache_retains_only_plus_minus_one_window() {
        let siblings: Vec<PathBuf> = (0..10).map(|i| PathBuf::from(format!("/img/{i}.png"))).collect();
        let mut cache = NeighborCache::default();
        for (idx, path) in siblings.iter().enumerate() {
            cache.insert(path.clone(), RgbaImage::new(4, 4), 64);
            cache.retain_window(&siblings, idx);
            assert!(cache.len() <= 3, "cache exceeded ±1 window at idx={idx}");
            assert!(cache.get(path).is_some());
        }
        assert!(cache.get(&siblings[0]).is_none());
        assert!(cache.get(&siblings[8]).is_some());
        assert!(cache.get(&siblings[9]).is_some());
    }
}

#[test]
fn rejects_oversized_or_truncated_pnm() {
    let path = std::env::temp_dir().join(format!("miru-limit-{}.ppm",std::process::id()));
    for header in ["P6\n8000 8000\n255\n","P6\n2 2\n255\n"] {
        std::fs::write(&path,header).unwrap();
        assert!(load_rgba_image(&path).is_err());
    }
    std::fs::write(&path,b"P6\n1 1\n255\nabc").unwrap();
    assert_eq!(load_rgba_image(&path).unwrap().0.dimensions(),(1,1));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn jpeg_exif_all_orientations() {
    let path = std::env::temp_dir().join(format!("miru-exif-{}.jpg", std::process::id()));
    let img = image::RgbImage::from_fn(32, 16, |x, y| {
        image::Rgb([if x < 16 { 0 } else { 255 }, if y < 8 { 0 } else { 255 }, 0])
    });
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 100)
        .encode_image(&img).unwrap();
    // Number the source corners by their red and green channels.
    let corners = [[0,1,2,3],[1,0,3,2],[3,2,1,0],[2,3,0,1],
                   [0,2,1,3],[2,0,3,1],[3,1,2,0],[1,3,0,2]];
    for (i, expected) in corners.iter().enumerate() {
        let mut bytes = jpg[..2].to_vec();
        bytes.extend_from_slice(b"\xff\xe1\x00\x22Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0");
        bytes.extend_from_slice(&[i as u8 + 1,0,0,0,0,0,0,0]);
        bytes.extend_from_slice(&jpg[2..]);
        std::fs::write(&path, bytes).unwrap();
        let (rgba, _) = load_rgba_image(&path).unwrap();
        let (w,h) = rgba.dimensions();
        assert_eq!((w,h), if i < 4 {(32,16)} else {(16,32)});
        let actual = [(0,0),(w-1,0),(0,h-1),(w-1,h-1)].map(|(x,y)| {
            let p = rgba.get_pixel(x,y);
            u8::from(p[0]>127) + 2*u8::from(p[1]>127)
        });
        assert_eq!(&actual, expected, "orientation {}", i+1);
    }
    std::fs::remove_file(path).unwrap();
}

#[derive(Clone, Copy, Default)]
pub(crate) struct CropSelection {
    pub start: (f32, f32),
    pub end: (f32, f32),
}

impl CropSelection {
    pub fn bounds(self, (width, height): (u32, u32)) -> (u32, u32, u32, u32) {
        let axis = |a: f32, b: f32, limit: u32| {
            let a = (a.round() as u32).min(limit);
            let b = (b.round() as u32).min(limit);
            (a.min(b), a.abs_diff(b))
        };
        let (x, w) = axis(self.start.0, self.end.0, width);
        let (y, h) = axis(self.start.1, self.end.1, height);
        (x, y, w, h)
    }
}

pub(crate) fn crop_rgba_region(src: &RgbaImage, selection: CropSelection) -> Option<RgbaImage> {
    let (x, y, w, h) = selection.bounds(src.dimensions());
    (w >= 8 && h >= 8).then(|| image::imageops::crop_imm(src, x, y, w, h).to_image())
}

#[test]
fn crop_rgba_region_clamps_and_crops_cleanly() {
    let src = RgbaImage::from_fn(20, 16, |x, y| Rgba([x as u8, y as u8, 42, 127]));
    let crop = |start, end| crop_rgba_region(&src, CropSelection { start, end });
    let exact = crop((11., 13.), (3., 5.)).unwrap();
    assert_eq!(exact.dimensions(), (8, 8));
    for (x, y, pixel) in exact.enumerate_pixels() {
        assert_eq!(pixel, src.get_pixel(x + 3, y + 5));
    }
    assert_eq!(crop((-3., -2.), (21., 40.)).unwrap(), src);
    assert!(crop((13., 0.), (30., 12.)).is_none());
    assert!(crop((0., 1.), (10., 8.)).is_none());
    assert!(crop((5., 5.), (5., 5.)).is_none());
}
