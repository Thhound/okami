use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, Hsla, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Render, RenderImage, ScrollDelta, ScrollEvent, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions, div, img,
    prelude::*, px, rgb, rgba, size,
};
use gpui_platform::application;
use image::RgbaImage;
use okami_theme::AppId;
use okami_ui::{
    UiPalette, app_brand_badge, translucent_bg, translucent_border,
    translucent_surface, with_alpha,
};

use crate::canvas_ops::{
    self, Annotation, DrawColor, ToolKind, apply_as_wallpaper, apply_live_annotation,
    copy_png_to_clipboard, encode_image, encode_png, fmt_size, is_image_file, load_rgba_image,
    move_file_to_trash, render_annotated_rgba, rgba_to_render_image, rotate_annotation_cw,
    scan_sibling_images,
};
use crate::settings::{
    CaptureMode, DELAY_OPTIONS, FORMAT_OPTIONS, MiruSettings, SAVE_DIR_PRESETS, capture_screenshot,
    open_dir_in_tana,
};
use crate::theme;

const WIN_W: f32 = 1080.0;
const WIN_H: f32 = 720.0;
const OUTER_BORDER_PX: f32 = 1.0;
const RAIL_PAD_PX: f32 = 8.0;
const STACK_GAP_PX: f32 = 6.0;
const CARD_BORDER_PX: f32 = 1.0;
const TOP_BAR_H: f32 = 40.0;
const ANN_BAR_H: f32 = 40.0;
const STATUS_BAR_H: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StrokeSize {
    Thin,
    Medium,
    Thick,
}

impl StrokeSize {
    fn label(self) -> &'static str {
        match self {
            Self::Thin => "Fino",
            Self::Medium => "Médio",
            Self::Thick => "Grosso",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Thin => Self::Medium,
            Self::Medium => Self::Thick,
            Self::Thick => Self::Thin,
        }
    }

    fn multiplier(self) -> f32 {
        match self {
            Self::Thin => 0.65,
            Self::Medium => 1.0,
            Self::Thick => 1.65,
        }
    }
}

#[derive(Clone, Debug)]
struct ViewportLayout {
    vp_x: f32,
    vp_y: f32,
    rel_x: f32,
    rel_y: f32,
    disp_w: f32,
    disp_h: f32,
    scale: f32,
    fit_scale_raw: f32,
}

fn compute_viewport_layout(
    win_w: f32,
    win_h: f32,
    iw: u32,
    ih: u32,
    annotate_mode: bool,
    fit_mode: bool,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
) -> ViewportLayout {
    let ann_block = if annotate_mode {
        ANN_BAR_H + STACK_GAP_PX
    } else {
        0.0
    };
    let vp_x = OUTER_BORDER_PX + RAIL_PAD_PX + CARD_BORDER_PX;
    let vp_y =
        OUTER_BORDER_PX + RAIL_PAD_PX + TOP_BAR_H + STACK_GAP_PX + ann_block + CARD_BORDER_PX;
    let bottom_chrome =
        CARD_BORDER_PX + STACK_GAP_PX + STATUS_BAR_H + RAIL_PAD_PX + OUTER_BORDER_PX;

    let vp_w = (win_w - 2.0 * vp_x).max(40.0);
    let vp_h = (win_h - vp_y - bottom_chrome).max(40.0);

    let pad = 28.0;
    let fit_scale_raw = ((vp_w - pad).max(32.0) / iw.max(1) as f32)
        .min((vp_h - pad).max(32.0) / ih.max(1) as f32)
        .clamp(0.1, 8.0);
    let fit_scale = fit_scale_raw.min(1.0);
    let scale = if fit_mode {
        fit_scale
    } else {
        zoom.clamp(0.1, 8.0)
    };
    let disp_w = iw as f32 * scale;
    let disp_h = ih as f32 * scale;
    let rel_x = (vp_w - disp_w) * 0.5 + pan_x;
    let rel_y = (vp_h - disp_h) * 0.5 + pan_y;

    ViewportLayout {
        vp_x,
        vp_y,
        rel_x,
        rel_y,
        disp_w,
        disp_h,
        scale,
        fit_scale_raw,
    }
}

#[derive(Clone, Debug)]
enum DragState {
    Pan {
        start_win_x: f32,
        start_win_y: f32,
        orig_pan_x: f32,
        orig_pan_y: f32,
    },
    Draw {
        tool: ToolKind,
        start_x: f32,
        start_y: f32,
        last_x: f32,
        last_y: f32,
        points: Vec<(f32, f32)>,
        last_preview: Instant,
    },
}

struct MiruView {
    focus_handle: FocusHandle,
    palette: UiPalette,
    theme_sig: u64,
    screenshot_mode: bool,

    settings: MiruSettings,
    settings_open: bool,
    capturing: bool,

    siblings: Vec<PathBuf>,
    current_idx: usize,
    current_path: Option<PathBuf>,
    file_size: u64,
    load_error: Option<String>,

    base_rgba: Option<RgbaImage>,
    baked_rgba: Option<RgbaImage>,
    render_img: Option<Arc<RenderImage>>,
    rotation_90: u8,

    fit_mode: bool,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,

    annotate_mode: bool,
    active_tool: ToolKind,
    active_color: DrawColor,
    stroke_size: StrokeSize,
    annotations: Vec<Annotation>,
    redo_stack: Vec<Annotation>,
    live_annotation: Option<Annotation>,
    drag: Option<DragState>,

    confirm_trash: bool,
    trash_gen: u64,

    toast: Option<(String, bool)>,
    toast_gen: u64,
}

impl MiruView {
    fn new(
        initial_path: Option<PathBuf>,
        annotate_start: bool,
        settings: MiruSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let palette = theme::palette();
        let theme_sig = theme::signature();

        // Live-reload automático do tema Okami enquanto o Miru estiver aberto
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;
                let sig = theme::signature();
                let keep_alive = this.update(cx, |v, cx| {
                    if v.theme_sig != sig {
                        v.theme_sig = sig;
                        v.palette = theme::palette();
                        cx.notify();
                    }
                });
                if keep_alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        let mut view = Self {
            focus_handle,
            palette,
            theme_sig,
            screenshot_mode: annotate_start,
            settings,
            settings_open: false,
            capturing: false,
            siblings: Vec::new(),
            current_idx: 0,
            current_path: None,
            file_size: 0,
            load_error: None,
            base_rgba: None,
            baked_rgba: None,
            render_img: None,
            rotation_90: 0,
            fit_mode: true,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            annotate_mode: annotate_start,
            active_tool: if annotate_start {
                ToolKind::Arrow
            } else {
                ToolKind::Pan
            },
            active_color: DrawColor::Red,
            stroke_size: StrokeSize::Medium,
            annotations: Vec::new(),
            redo_stack: Vec::new(),
            live_annotation: None,
            drag: None,
            confirm_trash: false,
            trash_gen: 0,
            toast: None,
            toast_gen: 0,
        };

        let target = initial_path.or_else(find_default_image);
        if let Some(p) = target {
            view.open_path(&p, window, cx);
        }

        if annotate_start && view.base_rgba.is_some() {
            view.set_toast(
                "Print pronto · desenhe e aperte Enter para copiar e fechar",
                false,
                cx,
            );
        }

        view
    }

    fn sync_palette(&mut self) {
        let sig = theme::signature();
        if sig != self.theme_sig {
            self.theme_sig = sig;
            self.palette = theme::palette();
        }
    }

    fn update_settings(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut MiruSettings),
    ) {
        f(&mut self.settings);
        self.settings.normalize();
        if let Err(e) = self.settings.save() {
            self.set_toast(format!("Erro ao salvar configurações: {e}"), true, cx);
        } else {
            cx.notify();
        }
    }

    fn open_save_dir_in_tana(&mut self, cx: &mut Context<Self>) {
        let dir = self.settings.resolved_save_dir();
        match open_dir_in_tana(&dir) {
            Ok(()) => self.set_toast("Abrindo pasta de capturas no Tana…", false, cx),
            Err(e) => self.set_toast(e, true, cx),
        }
    }

    fn trigger_capture(
        &mut self,
        mode: CaptureMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.capturing {
            return;
        }
        self.cancel_trash_confirm();
        self.settings_open = false;
        self.capturing = true;
        let label = match mode {
            CaptureMode::Full => "Capturando tela inteira…",
            CaptureMode::Region => "Selecione a região para capturar…",
        };
        self.set_toast(label, false, cx);

        let settings = self.settings.clone();
        let win_handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { capture_screenshot(mode, &settings) })
                .await;
            let _ = cx.update(|cx| {
                let _ = win_handle.update(cx, |_, window, cx| {
                    let _ = this.update(cx, |view, cx| {
                        view.capturing = false;
                        match result {
                            Ok(path) => {
                                view.screenshot_mode = true;
                                view.annotate_mode = true;
                                view.active_tool = ToolKind::Arrow;
                                view.open_path(&path, window, cx);
                                let msg = if view.settings.auto_copy {
                                    "✓ Captura salva e copiada · Enter para concluir"
                                } else {
                                    "✓ Captura salva · Enter para copiar e fechar"
                                };
                                view.set_toast(msg, false, cx);
                            }
                            Err(e) => {
                                view.set_toast(e, true, cx);
                            }
                        }
                    });
                });
            });
        })
        .detach();
    }

    fn close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drag = None;
        self.live_annotation = None;
        self.confirm_trash = false;
        window.remove_window();
        cx.notify();
    }

    fn cancel_trash_confirm(&mut self) {
        if self.confirm_trash {
            self.confirm_trash = false;
            self.trash_gen = self.trash_gen.wrapping_add(1);
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>, is_err: bool, cx: &mut Context<Self>) {
        self.toast_gen = self.toast_gen.wrapping_add(1);
        let my_gen = self.toast_gen;
        self.toast = Some((msg.into(), is_err));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2800))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.toast_gen == my_gen {
                    v.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn set_render_image(&mut self, next: Option<Arc<RenderImage>>, window: &mut Window) {
        if let Some(old) = self.render_img.take() {
            let _ = window.drop_image(old);
        }
        self.render_img = next;
    }

    fn open_path(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let (siblings, idx) = scan_sibling_images(path);
        self.siblings = siblings;
        self.current_idx = idx;
        if let Some(p) = self.siblings.get(idx).cloned() {
            self.load_current_file(p, window, cx);
        } else if path.is_file() {
            self.load_current_file(path.to_path_buf(), window, cx);
        } else {
            self.current_path = None;
            self.base_rgba = None;
            self.baked_rgba = None;
            self.set_render_image(None, window);
            self.load_error = Some("Nenhuma imagem encontrada nesta pasta.".into());
            window.set_window_title("miru");
            cx.notify();
        }
    }

    fn load_current_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        self.current_path = Some(path.clone());
        self.rotation_90 = 0;
        self.annotations.clear();
        self.redo_stack.clear();
        self.live_annotation = None;
        self.drag = None;
        self.fit_mode = true;
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;

        let fname = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "miru".into());
        window.set_window_title(&format!("miru — {fname}"));

        match load_rgba_image(&path) {
            Ok((rgba, sz)) => {
                self.file_size = sz;
                self.load_error = None;
                self.base_rgba = Some(rgba);
                self.rebake_image(window);
            }
            Err(e) => {
                self.file_size = 0;
                self.base_rgba = None;
                self.baked_rgba = None;
                self.set_render_image(None, window);
                self.load_error = Some(e);
            }
        }
        cx.notify();
    }

    fn rebake_image(&mut self, window: &mut Window) {
        let Some(base) = &self.base_rgba else {
            self.baked_rgba = None;
            self.set_render_image(None, window);
            return;
        };
        let baked = render_annotated_rgba(base, self.rotation_90, &self.annotations, None);
        let rimg = if let Some(live) = &self.live_annotation {
            let mut with_live = baked.clone();
            apply_live_annotation(&mut with_live, live);
            canvas_ops::into_render_image(with_live)
        } else {
            rgba_to_render_image(&baked)
        };
        self.baked_rgba = Some(baked);
        self.set_render_image(Some(rimg), window);
    }

    fn refresh_live_preview(&mut self, window: &mut Window) {
        let Some(baked) = &self.baked_rgba else {
            return;
        };
        let rimg = if let Some(live) = &self.live_annotation {
            let mut tmp = baked.clone();
            apply_live_annotation(&mut tmp, live);
            canvas_ops::into_render_image(tmp)
        } else {
            rgba_to_render_image(baked)
        };
        self.set_render_image(Some(rimg), window);
    }

    fn image_dims(&self) -> Option<(u32, u32)> {
        self.baked_rgba.as_ref().map(|i| i.dimensions())
    }

    fn viewport_layout(&self, window: &Window) -> Option<ViewportLayout> {
        let (iw, ih) = self.image_dims()?;
        let win_sz = window.viewport_size();
        Some(compute_viewport_layout(
            f32::from(win_sz.width),
            f32::from(win_sz.height),
            iw,
            ih,
            self.annotate_mode,
            self.fit_mode,
            self.zoom,
            self.pan_x,
            self.pan_y,
        ))
    }

    fn is_inside_image(&self, window: &Window, wx: f32, wy: f32) -> bool {
        let Some(ly) = self.viewport_layout(window) else {
            return false;
        };
        let x0 = ly.vp_x + ly.rel_x;
        let y0 = ly.vp_y + ly.rel_y;
        // Give a 6px forgiving halo around the image edge so edge annotations feel natural
        let margin = 6.0;
        wx >= x0 - margin
            && wx <= x0 + ly.disp_w + margin
            && wy >= y0 - margin
            && wy <= y0 + ly.disp_h + margin
    }

    fn win_to_img_coords(&self, window: &Window, wx: f32, wy: f32) -> Option<(f32, f32)> {
        let layout = self.viewport_layout(window)?;
        let (iw, ih) = self.image_dims()?;
        let img_x = (wx - (layout.vp_x + layout.rel_x)) / layout.scale;
        let img_y = (wy - (layout.vp_y + layout.rel_y)) / layout.scale;
        Some((
            img_x.clamp(0.0, iw as f32),
            img_y.clamp(0.0, ih as f32),
        ))
    }

    fn effective_thickness(&self) -> f32 {
        let base = if let Some((iw, ih)) = self.image_dims() {
            (iw.max(ih) as f32 * 0.0036).clamp(3.0, 10.0)
        } else {
            4.5
        };
        (base * self.stroke_size.multiplier()).clamp(2.0, 18.0)
    }

    fn effective_pixelate_block(&self) -> u32 {
        if let Some((iw, ih)) = self.image_dims() {
            ((iw.max(ih) as f32 * 0.012 * self.stroke_size.multiplier()) as u32).clamp(8, 40)
        } else {
            16
        }
    }

    fn step_sibling(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.siblings.len() <= 1 {
            return;
        }
        // Navigating away from the captured screenshot switches off screenshot overwrite safety
        self.screenshot_mode = false;
        let len = self.siblings.len() as isize;
        let next = (self.current_idx as isize + delta).rem_euclid(len) as usize;
        self.current_idx = next;
        let p = self.siblings[next].clone();
        self.load_current_file(p, window, cx);
    }

    fn zoom_by(&mut self, factor: f32, window: &Window, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        let cur = self
            .viewport_layout(window)
            .map(|l| l.scale)
            .unwrap_or(self.zoom);
        self.fit_mode = false;
        self.zoom = (cur * factor).clamp(0.1, 8.0);
        cx.notify();
    }

    fn zoom_fit(&mut self, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        self.fit_mode = true;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        cx.notify();
    }

    fn zoom_100(&mut self, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        self.fit_mode = false;
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        cx.notify();
    }

    /// Smart toggle for the zoom percentage button so it ALWAYS performs a visible action,
    /// including on small screenshots where `fit_scale == 1.0`.
    fn toggle_zoom_smart(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        let Some(ly) = self.viewport_layout(window) else {
            return;
        };
        let is_near_100 = (ly.scale - 1.0).abs() < 0.02;
        let is_panned = self.pan_x.abs() > 2.0 || self.pan_y.abs() > 2.0;

        if is_panned {
            self.pan_x = 0.0;
            self.pan_y = 0.0;
            cx.notify();
            return;
        }

        if !is_near_100 {
            self.zoom_100(cx);
        } else if ly.fit_scale_raw < 0.98 {
            // Large image currently at 100% -> fit whole image in viewport
            self.zoom_fit(cx);
        } else if ly.fit_scale_raw > 1.08 {
            // Small screenshot currently at 100% -> comfortably enlarge to fit viewport (up to 2.5x)
            self.fit_mode = false;
            self.zoom = ly.fit_scale_raw.min(2.5);
            self.pan_x = 0.0;
            self.pan_y = 0.0;
            cx.notify();
        } else {
            self.zoom_fit(cx);
        }
    }

    fn rotate_90(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        let Some((old_w, old_h)) = self.image_dims() else {
            return;
        };
        let ow = old_w as f32;
        let oh = old_h as f32;
        self.rotation_90 = (self.rotation_90 + 1) % 4;
        // Preserve all annotations and redo history by rotating their coordinates 90° clockwise
        self.annotations = self
            .annotations
            .iter()
            .map(|a| rotate_annotation_cw(a, ow, oh))
            .collect();
        self.redo_stack = self
            .redo_stack
            .iter()
            .map(|a| rotate_annotation_cw(a, ow, oh))
            .collect();
        self.live_annotation = None;
        self.drag = None;
        self.fit_mode = true;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.rebake_image(window);
        self.set_toast("Girado 90°", false, cx);
    }

    fn toggle_annotate(&mut self, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        self.annotate_mode = !self.annotate_mode;
        if self.annotate_mode && self.active_tool == ToolKind::Pan {
            self.active_tool = ToolKind::Arrow;
        } else if !self.annotate_mode {
            self.active_tool = ToolKind::Pan;
            self.live_annotation = None;
            self.drag = None;
        }
        cx.notify();
    }

    fn undo_annotation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        if let Some(popped) = self.annotations.pop() {
            self.redo_stack.push(popped);
            self.rebake_image(window);
            let left = self.annotations.len();
            if left == 0 {
                self.set_toast("Desfeito (sem marcações)", false, cx);
            } else {
                self.set_toast(format!("Desfeito (restam {left})"), false, cx);
            }
        }
    }

    fn redo_annotation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        if let Some(restored) = self.redo_stack.pop() {
            self.annotations.push(restored);
            self.rebake_image(window);
            self.set_toast(format!("Refeito ({})", self.annotations.len()), false, cx);
        }
    }

    fn clear_annotations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        if !self.annotations.is_empty() {
            self.annotations.clear();
            self.redo_stack.clear();
            self.live_annotation = None;
            self.drag = None;
            self.rebake_image(window);
            self.set_toast("Marcações limpas", false, cx);
        }
    }

    fn copy_current_to_clipboard(&mut self, cx: &mut Context<Self>) -> bool {
        self.cancel_trash_confirm();
        let Some(img) = &self.baked_rgba else {
            return false;
        };
        match encode_png(img).and_then(|bytes| copy_png_to_clipboard(&bytes)) {
            Ok(()) => {
                self.set_toast("✓ Imagem copiada pro clipboard", false, cx);
                true
            }
            Err(e) => {
                self.set_toast(e, true, cx);
                false
            }
        }
    }

    fn compute_save_target(&self, overwrite_in_screenshot_mode: bool) -> Option<PathBuf> {
        let path = self.current_path.as_ref()?;
        if overwrite_in_screenshot_mode && self.screenshot_mode {
            return Some(path.clone());
        }
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "imagem".into());
        let ext = self.settings.normalized_format();
        let mut candidate = parent.join(format!("{stem}_edit.{ext}"));
        let mut n = 2u32;
        while candidate.exists() {
            candidate = parent.join(format!("{stem}_edit_{n}.{ext}"));
            n += 1;
        }
        Some(candidate)
    }

    fn save_current(&mut self, overwrite_in_screenshot_mode: bool, cx: &mut Context<Self>) -> bool {
        self.cancel_trash_confirm();
        let Some(img) = &self.baked_rgba else {
            return false;
        };
        let Some(target) = self.compute_save_target(overwrite_in_screenshot_mode) else {
            return false;
        };
        let ext = target
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_else(|| self.settings.normalized_format());

        match encode_image(img, ext) {
            Ok(bytes) => {
                let len = bytes.len() as u64;
                match fs::write(&target, bytes) {
                    Ok(()) => {
                        if self.current_path.as_ref() == Some(&target) {
                            self.file_size = len;
                        }
                        if self.settings.auto_copy {
                            if let Ok(png_bytes) = encode_png(img) {
                                let _ = copy_png_to_clipboard(&png_bytes);
                            }
                        }
                        let name = target
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| format!("imagem.{ext}"));
                        self.set_toast(format!("✓ Salvo em {name}"), false, cx);
                        true
                    }
                    Err(e) => {
                        self.set_toast(format!("Erro ao salvar: {e}"), true, cx);
                        false
                    }
                }
            }
            Err(e) => {
                self.set_toast(e, true, cx);
                false
            }
        }
    }

    fn copy_save_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        self.drag = None;
        self.live_annotation = None;

        if let Some(img) = &self.baked_rgba {
            if self.screenshot_mode && (!self.annotations.is_empty() || self.rotation_90 != 0) {
                if let Some(target) = self.compute_save_target(true) {
                    let ext = target
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or_else(|| self.settings.normalized_format());
                    if let Ok(file_bytes) = encode_image(img, ext) {
                        let _ = fs::write(&target, &file_bytes);
                    }
                }
            }
            if let Ok(png_bytes) = encode_png(img) {
                let _ = copy_png_to_clipboard(&png_bytes);
            }
        }
        self.close_window(window, cx);
    }

    fn set_wallpaper_action(&mut self, cx: &mut Context<Self>) {
        self.cancel_trash_confirm();
        if self.screenshot_mode {
            return;
        }
        let Some(path) = self.current_path.clone() else {
            return;
        };
        match apply_as_wallpaper(&path) {
            Ok(msg) => self.set_toast(msg, false, cx),
            Err(e) => self.set_toast(e, true, cx),
        }
    }

    fn request_or_confirm_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.current_path.is_none() {
            return;
        }
        if !self.confirm_trash {
            self.confirm_trash = true;
            self.trash_gen = self.trash_gen.wrapping_add(1);
            let my_gen = self.trash_gen;
            self.set_toast(
                "Clique novamente em Confirmar (ou Delete) para mover à Lixeira",
                true,
                cx,
            );
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(3500))
                    .await;
                let _ = this.update(cx, |v, cx| {
                    if v.trash_gen == my_gen && v.confirm_trash {
                        v.confirm_trash = false;
                        cx.notify();
                    }
                });
            })
            .detach();
            return;
        }
        self.confirm_trash = false;
        self.trash_current_now(window, cx);
    }

    fn trash_current_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.current_path.clone() else {
            return;
        };
        match move_file_to_trash(&path) {
            Ok(()) => {
                // Deleting the captured screenshot exits screenshot_mode so old screenshots are never overwritten
                self.screenshot_mode = false;
                if !self.siblings.is_empty() && self.current_idx < self.siblings.len() {
                    self.siblings.remove(self.current_idx);
                }
                if self.siblings.is_empty() {
                    self.current_path = None;
                    self.base_rgba = None;
                    self.baked_rgba = None;
                    self.set_render_image(None, window);
                    self.load_error = Some("Imagem movida para a Lixeira.".into());
                    window.set_window_title("miru");
                    self.set_toast("Movida para a Lixeira", false, cx);
                } else {
                    if self.current_idx >= self.siblings.len() {
                        self.current_idx = self.siblings.len() - 1;
                    }
                    let next = self.siblings[self.current_idx].clone();
                    self.load_current_file(next, window, cx);
                    self.set_toast("Movida para a Lixeira", false, cx);
                }
            }
            Err(e) => self.set_toast(format!("Erro na Lixeira: {e}"), true, cx),
        }
    }

    fn build_annotation(
        &self,
        tool: ToolKind,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        points: &[(f32, f32)],
    ) -> Option<Annotation> {
        let color = self.active_color.rgba();
        let thickness = self.effective_thickness();
        match tool {
            ToolKind::Pan => None,
            ToolKind::Arrow => Some(Annotation::Arrow {
                x0,
                y0,
                x1,
                y1,
                color,
                thickness,
            }),
            ToolKind::Rect => Some(Annotation::Rect {
                x0,
                y0,
                x1,
                y1,
                color,
                thickness,
            }),
            ToolKind::Pixelate => Some(Annotation::Pixelate {
                x0,
                y0,
                x1,
                y1,
                block: self.effective_pixelate_block(),
            }),
            ToolKind::Pen => Some(Annotation::Pen {
                points: points.to_vec(),
                color,
                thickness,
            }),
        }
    }

    fn finish_drag(
        &mut self,
        end_wx_wy: Option<(f32, f32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if let DragState::Draw {
            tool,
            start_x,
            start_y,
            last_x,
            last_y,
            mut points,
            ..
        } = drag
        {
            let (ix, iy) = end_wx_wy
                .and_then(|(wx, wy)| self.win_to_img_coords(window, wx, wy))
                .unwrap_or((last_x, last_y));
            if tool == ToolKind::Pen {
                let push = points
                    .last()
                    .map(|&(lx, ly)| (ix - lx) * (ix - lx) + (iy - ly) * (iy - ly) >= 1.0)
                    .unwrap_or(true);
                if push {
                    points.push((ix, iy));
                }
            }
            let dist_ok = if tool == ToolKind::Pen {
                !points.is_empty()
            } else {
                (ix - start_x).abs() >= 3.0 || (iy - start_y).abs() >= 3.0
            };
            if dist_ok {
                if let Some(ann) = self.build_annotation(tool, start_x, start_y, ix, iy, &points) {
                    self.annotations.push(ann);
                    self.redo_stack.clear();
                }
            }
            self.live_annotation = None;
            self.rebake_image(window);
            cx.notify();
        }
    }

    fn handle_mouse_down(
        &mut self,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_handle.focus(window, cx);
        self.cancel_trash_confirm();
        if self.base_rgba.is_none() {
            return;
        }
        let wx = f32::from(ev.position.x);
        let wy = f32::from(ev.position.y);

        // Middle mouse or Pan tool always pans
        if ev.button == MouseButton::Middle
            || (!self.annotate_mode || self.active_tool == ToolKind::Pan)
        {
            self.drag = Some(DragState::Pan {
                start_win_x: wx,
                start_win_y: wy,
                orig_pan_x: self.pan_x,
                orig_pan_y: self.pan_y,
            });
            return;
        }

        if ev.button == MouseButton::Left {
            // Do not start drawing when clicking the empty backdrop far outside the image
            if !self.is_inside_image(window, wx, wy) {
                return;
            }
            if let Some((ix, iy)) = self.win_to_img_coords(window, wx, wy) {
                let tool = self.active_tool;
                let pts = if tool == ToolKind::Pen {
                    vec![(ix, iy)]
                } else {
                    Vec::new()
                };
                self.drag = Some(DragState::Draw {
                    tool,
                    start_x: ix,
                    start_y: iy,
                    last_x: ix,
                    last_y: iy,
                    points: pts,
                    last_preview: Instant::now() - Duration::from_millis(50),
                });
                if tool == ToolKind::Pen {
                    self.live_annotation =
                        self.build_annotation(tool, ix, iy, ix, iy, &[(ix, iy)]);
                    self.refresh_live_preview(window);
                    cx.notify();
                }
            }
        }
    }

    fn handle_mouse_move(
        &mut self,
        ev: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ref cur_drag) = self.drag else {
            return;
        };
        // CRITICAL: if the mouse button was released outside the window or no longer matches
        // the active drag button, finalize the drag immediately so it can NEVER get stuck!
        let still_held = match cur_drag {
            DragState::Draw { .. } => ev.pressed_button == Some(MouseButton::Left),
            DragState::Pan { .. } => matches!(
                ev.pressed_button,
                Some(MouseButton::Left) | Some(MouseButton::Middle)
            ),
        };
        if !still_held {
            self.finish_drag(None, window, cx);
            return;
        }

        let Some(drag) = self.drag.take() else {
            return;
        };
        let wx = f32::from(ev.position.x);
        let wy = f32::from(ev.position.y);

        match drag {
            DragState::Pan {
                start_win_x,
                start_win_y,
                orig_pan_x,
                orig_pan_y,
            } => {
                self.pan_x = orig_pan_x + (wx - start_win_x);
                self.pan_y = orig_pan_y + (wy - start_win_y);
                self.drag = Some(DragState::Pan {
                    start_win_x,
                    start_win_y,
                    orig_pan_x,
                    orig_pan_y,
                });
                cx.notify();
            }
            DragState::Draw {
                tool,
                start_x,
                start_y,
                mut last_x,
                mut last_y,
                mut points,
                mut last_preview,
            } => {
                if let Some((ix, iy)) = self.win_to_img_coords(window, wx, wy) {
                    last_x = ix;
                    last_y = iy;
                    if tool == ToolKind::Pen {
                        let add = points
                            .last()
                            .map(|&(lx, ly)| {
                                (ix - lx) * (ix - lx) + (iy - ly) * (iy - ly) >= 2.25
                            })
                            .unwrap_or(true);
                        if add {
                            points.push((ix, iy));
                        }
                    }
                    if last_preview.elapsed() >= Duration::from_millis(16) {
                        self.live_annotation =
                            self.build_annotation(tool, start_x, start_y, ix, iy, &points);
                        self.refresh_live_preview(window);
                        last_preview = Instant::now();
                        cx.notify();
                    }
                }
                self.drag = Some(DragState::Draw {
                    tool,
                    start_x,
                    start_y,
                    last_x,
                    last_y,
                    points,
                    last_preview,
                });
            }
        }
    }

    fn handle_mouse_up(
        &mut self,
        ev: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let wx = f32::from(ev.position.x);
        let wy = f32::from(ev.position.y);
        self.finish_drag(Some((wx, wy)), window, cx);
    }

    fn handle_scroll(&mut self, ev: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        let dy = match ev.delta {
            ScrollDelta::Lines(p) => p.y,
            ScrollDelta::Pixels(p) => f32::from(p.y) / 40.0,
        };
        if dy > 0.05 {
            self.zoom_by(1.15, window, cx);
        } else if dy < -0.05 {
            self.zoom_by(1.0 / 1.15, window, cx);
        }
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key_lower = ev.keystroke.key.to_ascii_lowercase();
        let key = key_lower.as_str();
        let ctrl = ev.keystroke.modifiers.control;
        let shift = ev.keystroke.modifiers.shift;

        if key == "escape" {
            if self.settings_open {
                self.settings_open = false;
                cx.notify();
                return;
            }
            if self.drag.is_some() {
                self.drag = None;
                self.live_annotation = None;
                self.refresh_live_preview(window);
                cx.notify();
                return;
            }
            if self.confirm_trash {
                self.cancel_trash_confirm();
                self.set_toast("Exclusão cancelada", false, cx);
                return;
            }
            self.close_window(window, cx);
            return;
        }
        if self.settings_open {
            return;
        }
        if ctrl && key == "q" {
            self.close_window(window, cx);
            return;
        }
        if ctrl && key == "c" {
            self.copy_current_to_clipboard(cx);
            return;
        }
        if ctrl && key == "s" {
            self.save_current(true, cx);
            return;
        }
        if ctrl && ((key == "z" && shift) || key == "y") {
            self.redo_annotation(window, cx);
            return;
        }
        if ctrl && key == "z" {
            self.undo_annotation(window, cx);
            return;
        }

        match key {
            "left" => self.step_sibling(-1, window, cx),
            "right" => self.step_sibling(1, window, cx),
            "+" | "=" => self.zoom_by(1.2, window, cx),
            "-" => self.zoom_by(1.0 / 1.2, window, cx),
            "0" | "f" => self.zoom_fit(cx),
            "r" => self.rotate_90(window, cx),
            "a" => self.toggle_annotate(cx),
            "w" if !self.screenshot_mode => self.set_wallpaper_action(cx),
            "delete" => self.request_or_confirm_trash(window, cx),
            "enter" | "kp_enter" if self.annotate_mode || self.screenshot_mode => {
                self.copy_save_and_close(window, cx);
            }
            "v" if self.annotate_mode => {
                self.active_tool = ToolKind::Pan;
                cx.notify();
            }
            "1" => {
                if self.annotate_mode {
                    self.active_tool = ToolKind::Arrow;
                    cx.notify();
                } else {
                    self.zoom_100(cx);
                }
            }
            "2" if self.annotate_mode => {
                self.active_tool = ToolKind::Rect;
                cx.notify();
            }
            "3" if self.annotate_mode => {
                self.active_tool = ToolKind::Pixelate;
                cx.notify();
            }
            "4" if self.annotate_mode => {
                self.active_tool = ToolKind::Pen;
                cx.notify();
            }
            _ => {}
        }
    }

    fn render_top_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        let fname = self
            .current_path
            .as_ref()
            .and_then(|pt| pt.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Sem imagem".into());
        let counter = if self.siblings.len() > 1 {
            format!("{} / {}", self.current_idx + 1, self.siblings.len())
        } else {
            String::new()
        };
        let zoom_pct = self
            .viewport_layout(window)
            .map(|l| (l.scale * 100.0).round() as u32)
            .unwrap_or((self.zoom * 100.0).round() as u32);

        let nav_enabled = self.siblings.len() > 1;
        let has_img = self.base_rgba.is_some();
        let show_wall = !self.screenshot_mode;
        let confirming_trash = self.confirm_trash;

        div()
            .h(px(TOP_BAR_H))
            .w_full()
            .flex_shrink_0()
            .px(px(4.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            // Left: Okami brand badge (top-left) + nav + filename
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .min_w_0()
                    .flex_1()
                    .child(app_brand_badge(AppId::Miru, &p))
                    .child(div().w(px(1.0)).h(px(16.0)).bg(p.border_subtle).flex_shrink_0())
                    .when(nav_enabled, |d| {
                        d.child(
                            div()
                                .id("btn-prev")
                                .flex_shrink_0()
                                .px(px(8.0))
                                .py(px(3.5))
                                .rounded(px(p.radius))
                                .bg(translucent_surface(&p))
                                .border_1()
                                .border_color(translucent_border(&p))
                                .text_size(okami_ui::typeface::text_px(12.0))
                                .text_color(p.text)
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover).border_color(p.border))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.step_sibling(-1, w, cx);
                                    cx.stop_propagation();
                                }))
                                .child("‹"),
                        )
                        .child(
                            div()
                                .id("btn-next")
                                .flex_shrink_0()
                                .px(px(8.0))
                                .py(px(3.5))
                                .rounded(px(p.radius))
                                .bg(translucent_surface(&p))
                                .border_1()
                                .border_color(translucent_border(&p))
                                .text_size(okami_ui::typeface::text_px(12.0))
                                .text_color(p.text)
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover).border_color(p.border))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.step_sibling(1, w, cx);
                                    cx.stop_propagation();
                                }))
                                .child("›"),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .text_color(p.text_muted)
                                .child(counter),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(okami_ui::typeface::text_px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child(fname),
                    ),
            )
            // Center: zoom controls
            .when(has_img, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(3.0))
                        .p(px(2.0))
                        .rounded(px(p.radius))
                        .bg(translucent_surface(&p))
                        .border_1()
                        .border_color(translucent_border(&p))
                        .child(
                            div()
                                .id("btn-zout")
                                .px(px(7.0))
                                .py(px(2.5))
                                .rounded(px((p.radius - 2.0).max(4.0)))
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .text_color(p.text)
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.zoom_by(1.0 / 1.2, w, cx);
                                    cx.stop_propagation();
                                }))
                                .child("−"),
                        )
                        .child(
                            div()
                                .id("btn-zfit")
                                .px(px(8.0))
                                .py(px(2.5))
                                .rounded(px((p.radius - 2.0).max(4.0)))
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.text)
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.toggle_zoom_smart(w, cx);
                                    cx.stop_propagation();
                                }))
                                .child(format!("{zoom_pct}%")),
                        )
                        .child(
                            div()
                                .id("btn-zin")
                                .px(px(7.0))
                                .py(px(2.5))
                                .rounded(px((p.radius - 2.0).max(4.0)))
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .text_color(p.text)
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.zoom_by(1.2, w, cx);
                                    cx.stop_propagation();
                                }))
                                .child("+"),
                        ),
                )
            })
            // Right: actions (all reliable .on_click)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .id("btn-cap-full")
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(p.radius))
                            .bg(translucent_surface(&p))
                            .border_1()
                            .border_color(translucent_border(&p))
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .text_color(p.text)
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.focus_handle.focus(w, cx);
                                this.trigger_capture(CaptureMode::Full, w, cx);
                                cx.stop_propagation();
                            }))
                            .child("󰹑 Tela"),
                    )
                    .child(
                        div()
                            .id("btn-cap-region")
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(p.radius))
                            .bg(translucent_surface(&p))
                            .border_1()
                            .border_color(translucent_border(&p))
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .text_color(p.text)
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.focus_handle.focus(w, cx);
                                this.trigger_capture(CaptureMode::Region, w, cx);
                                cx.stop_propagation();
                            }))
                            .child("󰩭 Seleção"),
                    )
                    .when(has_img, |d| {
                        let ann_on = self.annotate_mode;
                        d.child(
                            div()
                                .id("btn-rot")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(p.radius))
                                .bg(translucent_surface(&p))
                                .border_1()
                                .border_color(translucent_border(&p))
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .text_color(p.text)
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover).border_color(p.border))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.rotate_90(w, cx);
                                    cx.stop_propagation();
                                }))
                                .child("󰑖 Girar"),
                        )
                        .child(
                            div()
                                .id("btn-ann")
                                .px(px(9.0))
                                .py(px(4.0))
                                .rounded(px(p.radius))
                                .bg(if ann_on {
                                    Hsla::from(p.accent)
                                } else {
                                    translucent_surface(&p)
                                })
                                .text_color(if ann_on { p.accent_fg } else { p.text })
                                .border_1()
                                .border_color(if ann_on {
                                    Hsla::from(p.accent)
                                } else {
                                    translucent_border(&p)
                                })
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .hover(move |s| {
                                    if ann_on {
                                        s
                                    } else {
                                        s.bg(p.hover).border_color(p.border)
                                    }
                                })
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.toggle_annotate(cx);
                                    cx.stop_propagation();
                                }))
                                .child("󰏫 Anotar"),
                        )
                        .child(
                            div()
                                .id("btn-copy")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(p.radius))
                                .bg(translucent_surface(&p))
                                .border_1()
                                .border_color(translucent_border(&p))
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .text_color(p.text)
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover).border_color(p.border))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.copy_current_to_clipboard(cx);
                                    cx.stop_propagation();
                                }))
                                .child("󰆏 Copiar"),
                        )
                        .child(
                            div()
                                .id("btn-save")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(p.radius))
                                .bg(translucent_surface(&p))
                                .border_1()
                                .border_color(translucent_border(&p))
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .text_color(p.text)
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover).border_color(p.border))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.save_current(true, cx);
                                    cx.stop_propagation();
                                }))
                                .child("󰆓 Salvar"),
                        )
                        .when(show_wall, |d2| {
                            d2.child(
                                div()
                                    .id("btn-wall")
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .rounded(px(p.radius))
                                    .bg(translucent_surface(&p))
                                    .border_1()
                                    .border_color(translucent_border(&p))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .text_color(p.text)
                                    .whitespace_nowrap()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.hover).border_color(p.border))
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        this.focus_handle.focus(w, cx);
                                        this.set_wallpaper_action(cx);
                                        cx.stop_propagation();
                                    }))
                                    .child("󰸉 Fundo"),
                            )
                        })
                        .child(
                            div()
                                .id("btn-trash")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(p.radius))
                                .bg(if confirming_trash {
                                    Hsla::from(p.danger)
                                } else {
                                    translucent_surface(&p)
                                })
                                .border_1()
                                .border_color(if confirming_trash {
                                    Hsla::from(p.danger)
                                } else {
                                    translucent_border(&p)
                                })
                                .text_color(if confirming_trash {
                                    p.accent_fg
                                } else {
                                    p.danger
                                })
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .font_weight(if confirming_trash {
                                    FontWeight::BOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .hover(move |s| {
                                    if confirming_trash {
                                        s
                                    } else {
                                        s.bg(p.danger_bg).border_color(p.danger)
                                    }
                                })
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.request_or_confirm_trash(w, cx);
                                    cx.stop_propagation();
                                }))
                                .child(if confirming_trash {
                                    "󰩺 Confirmar?"
                                } else {
                                    "󰩺"
                                }),
                        )
                    })
                    .child({
                        let cfg_open = self.settings_open;
                        div()
                            .id("btn-settings")
                            .px(px(9.0))
                            .py(px(4.0))
                            .rounded(px(p.radius))
                            .bg(if cfg_open {
                                Hsla::from(p.accent)
                            } else {
                                translucent_surface(&p)
                            })
                            .border_1()
                            .border_color(if cfg_open {
                                Hsla::from(p.accent)
                            } else {
                                translucent_border(&p)
                            })
                            .text_size(okami_ui::typeface::text_px(12.0))
                            .text_color(if cfg_open { p.accent_fg } else { p.text })
                            .cursor_pointer()
                            .hover(move |s| {
                                if cfg_open {
                                    s
                                } else {
                                    s.bg(p.hover).border_color(p.border)
                                }
                            })
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.focus_handle.focus(w, cx);
                                this.cancel_trash_confirm();
                                this.settings_open = !this.settings_open;
                                cx.notify();
                                cx.stop_propagation();
                            }))
                            .child("⚙")
                    })
                    .child(
                        div()
                            .id("btn-close")
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(p.radius))
                            .bg(translucent_surface(&p))
                            .border_1()
                            .border_color(translucent_border(&p))
                            .text_size(okami_ui::typeface::text_px(12.0))
                            .text_color(p.text_muted)
                            .cursor_pointer()
                            .hover(move |s| {
                                s.bg(p.danger_bg).border_color(p.danger).text_color(p.danger)
                            })
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.close_window(w, cx);
                                cx.stop_propagation();
                            }))
                            .child("✕"),
                    ),
            )
    }

    fn render_annotate_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        let ctrl_r = (p.radius - 1.0).max(4.0);
        let tools = [
            (ToolKind::Pan, "󰆾 Mover", "V"),
            (ToolKind::Arrow, "󰁔 Seta", "1"),
            (ToolKind::Rect, "󰄱 Caixa", "2"),
            (ToolKind::Pixelate, "󰘔 Censurar", "3"),
            (ToolKind::Pen, "󰏫 Caneta", "4"),
        ];
        let colors = [
            DrawColor::Red,
            DrawColor::Ink,
            DrawColor::White,
            DrawColor::Yellow,
        ];
        let has_anns = !self.annotations.is_empty();
        let has_redo = !self.redo_stack.is_empty();
        let is_pixelate = self.active_tool == ToolKind::Pixelate;
        let stroke_prefix = if is_pixelate { "Bloco" } else { "Traço" };
        let undo_lbl = if has_anns {
            format!("↩ {}", self.annotations.len())
        } else {
            "↩".into()
        };

        div()
            .h(px(ANN_BAR_H))
            .w_full()
            .flex_shrink_0()
            .rounded(px(p.radius))
            .bg(translucent_bg(&p))
            .border_1()
            .border_color(translucent_border(&p))
            .px(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            // Left: tool buttons + colors + stroke size
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(4.0))
                    .children(tools.into_iter().enumerate().map(|(i, (tool, lbl, key))| {
                        let active = self.active_tool == tool;
                        div()
                            .id(("tool", i))
                            .px(px(8.0))
                            .py(px(3.5))
                            .rounded(px(ctrl_r))
                            .bg(if active {
                                Hsla::from(p.accent)
                            } else {
                                translucent_surface(&p)
                            })
                            .text_color(if active { p.accent_fg } else { p.text })
                            .border_1()
                            .border_color(if active {
                                Hsla::from(p.accent)
                            } else {
                                translucent_border(&p)
                            })
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .font_weight(if active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .hover(move |s| {
                                if active {
                                    s
                                } else {
                                    s.bg(p.hover).border_color(p.border)
                                }
                            })
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.focus_handle.focus(w, cx);
                                this.cancel_trash_confirm();
                                this.active_tool = tool;
                                cx.notify();
                                cx.stop_propagation();
                            }))
                            .child(format!("{lbl} [{key}]"))
                    }))
                    .child(div().w(px(1.0)).h(px(18.0)).bg(p.border_subtle).mx(px(3.0)))
                    .children(colors.into_iter().enumerate().map(|(i, col)| {
                        let active = self.active_color == col && !is_pixelate;
                        div()
                            .id(("col", i))
                            .w(px(22.0))
                            .h(px(22.0))
                            .p(px(2.5))
                            .rounded(px(99.0))
                            .border_1()
                            .border_color(if active { p.accent } else { p.border_subtle })
                            .bg(if active { p.selected } else { p.surface })
                            .opacity(if is_pixelate { 0.35 } else { 1.0 })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.focus_handle.focus(w, cx);
                                this.cancel_trash_confirm();
                                this.active_color = col;
                                if this.active_tool == ToolKind::Pixelate {
                                    this.active_tool = ToolKind::Arrow;
                                }
                                cx.notify();
                                cx.stop_propagation();
                            }))
                            .child(
                                div()
                                    .size_full()
                                    .rounded(px(99.0))
                                    .bg(rgb(col.hex()))
                                    .border_1()
                                    .border_color(p.border_subtle),
                            )
                    }))
                    .child(
                        div()
                            .id("btn-stroke")
                            .ml(px(3.0))
                            .px(px(8.0))
                            .py(px(3.5))
                            .rounded(px(ctrl_r))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(p.text)
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.focus_handle.focus(w, cx);
                                this.cancel_trash_confirm();
                                this.stroke_size = this.stroke_size.next();
                                cx.notify();
                                cx.stop_propagation();
                            }))
                            .child(format!("{stroke_prefix}: {}", self.stroke_size.label())),
                    ),
            )
            // Right: Undo + Redo + Clear + Copy & Close
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .id("btn-undo")
                            .px(px(8.0))
                            .py(px(3.5))
                            .rounded(px(ctrl_r))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(if has_anns { p.text } else { p.text_muted })
                            .whitespace_nowrap()
                            .when(has_anns, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(p.hover).border_color(p.border))
                            })
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.focus_handle.focus(w, cx);
                                this.undo_annotation(w, cx);
                                cx.stop_propagation();
                            }))
                            .child(undo_lbl),
                    )
                    .child(
                        div()
                            .id("btn-redo")
                            .px(px(8.0))
                            .py(px(3.5))
                            .rounded(px(ctrl_r))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(if has_redo { p.text } else { p.text_muted })
                            .whitespace_nowrap()
                            .when(has_redo, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(p.hover).border_color(p.border))
                            })
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.focus_handle.focus(w, cx);
                                this.redo_annotation(w, cx);
                                cx.stop_propagation();
                            }))
                            .child("↪"),
                    )
                    .child(
                        div()
                            .id("btn-clear")
                            .px(px(8.0))
                            .py(px(3.5))
                            .rounded(px(ctrl_r))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(if has_anns { p.text } else { p.text_muted })
                            .whitespace_nowrap()
                            .when(has_anns, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(p.hover).border_color(p.border))
                            })
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.focus_handle.focus(w, cx);
                                this.clear_annotations(w, cx);
                                cx.stop_propagation();
                            }))
                            .child("Limpar"),
                    )
                    .child(
                        div()
                            .id("btn-done")
                            .px(px(11.0))
                            .py(px(3.5))
                            .rounded(px(99.0))
                            .bg(p.accent)
                            .text_color(p.accent_fg)
                            .border_1()
                            .border_color(p.accent)
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.copy_save_and_close(w, cx);
                                cx.stop_propagation();
                            }))
                            .child("✓ Copiar & Fechar"),
                    ),
            )
    }

    fn render_viewport(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        let layout = self.viewport_layout(window);
        let render_img = self.render_img.clone();
        let err = self.load_error.clone();

        div()
            .id("miru-viewport")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(translucent_bg(&p))
            .border_1()
            .border_color(translucent_border(&p))
            .rounded(px(p.card_radius))
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, w, cx| {
                    this.handle_mouse_down(ev, w, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, ev: &MouseDownEvent, w, cx| {
                    this.handle_mouse_down(ev, w, cx);
                }),
            )
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, w, cx| {
                this.handle_scroll(ev, w, cx);
            }))
            .when_some(layout.zip(render_img), |d, (ly, rimg)| {
                d.child(
                    div()
                        .absolute()
                        .left(px(ly.rel_x - 1.0))
                        .top(px(ly.rel_y - 1.0))
                        .w(px(ly.disp_w + 2.0))
                        .h(px(ly.disp_h + 2.0))
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border)
                        .child(img(rimg).w(px(ly.disp_w)).h(px(ly.disp_h))),
                )
            })
            .when(self.render_img.is_none(), |d| {
                let msg = err.unwrap_or_else(|| {
                    "Nenhuma imagem aberta. Abra uma imagem pelo tana ou tire um print com Print."
                        .into()
                });
                d.flex().items_center().justify_center().child(
                    div()
                        .px(px(20.0))
                        .py(px(16.0))
                        .rounded(px(p.card_radius))
                        .bg(translucent_surface(&p))
                        .border_1()
                        .border_color(translucent_border(&p))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(okami_ui::typeface::text_px(13.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.text)
                                .child("miru · Visualizador & Anotador"),
                        )
                        .child(
                            div()
                                .text_size(okami_ui::typeface::text_px(11.5))
                                .text_color(p.text_muted)
                                .child(msg),
                        ),
                )
            })
    }

    fn render_status_bar(&self, window: &Window) -> impl IntoElement + use<> {
        let p = self.palette;
        let home = std::env::var("HOME").unwrap_or_default();
        let path_lbl = self
            .current_path
            .as_ref()
            .map(|pt| {
                let s = pt.to_string_lossy().into_owned();
                if !home.is_empty() && s.starts_with(&home) {
                    format!("~{}", &s[home.len()..])
                } else {
                    s
                }
            })
            .unwrap_or_else(|| "—".into());

        let meta = if let Some((w, h)) = self.image_dims() {
            let pct = self
                .viewport_layout(window)
                .map(|l| (l.scale * 100.0).round() as u32)
                .unwrap_or(100);
            let ann_str = if !self.annotations.is_empty() {
                format!(" · {} marcações", self.annotations.len())
            } else {
                String::new()
            };
            format!("{w}×{h} · {} · {pct}%{ann_str}", fmt_size(self.file_size))
        } else {
            String::new()
        };

        let right_text = if let Some((msg, is_err)) = &self.toast {
            (
                msg.clone(),
                if *is_err { p.danger } else { p.accent },
                true,
            )
        } else if self.annotate_mode {
            (
                "1-4 ferramentas · Ctrl+Z/Y desfazer/refazer · Enter copiar+fechar · Esc sair"
                    .into(),
                p.text_muted,
                false,
            )
        } else {
            (
                "←/→ navegar · Scroll zoom · R girar · A anotar · W fundo · Esc sair".into(),
                p.text_muted,
                false,
            )
        };

        div()
            .h(px(STATUS_BAR_H))
            .w_full()
            .flex_shrink_0()
            .rounded(px(p.radius))
            .bg(translucent_bg(&p))
            .border_1()
            .border_color(translucent_border(&p))
            .px(px(10.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(p.text)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(path_lbl),
                    )
                    .when(!meta.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .text_color(p.text_muted)
                                .whitespace_nowrap()
                                .child(meta),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .text_color(right_text.1)
                    .font_weight(if right_text.2 {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .whitespace_nowrap()
                    .child(right_text.0),
            )
    }

    fn render_settings_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        let ctrl_r = (p.radius - 1.0).max(4.0);
        let cur_dir = self.settings.save_dir.clone();
        let cur_fmt = self.settings.normalized_format().to_string();
        let cur_delay = self.settings.delay_secs;
        let auto_copy = self.settings.auto_copy;
        let include_cursor = self.settings.include_cursor;

        div()
            .id("miru-settings-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .bg(with_alpha(p.rail, 0.45))
            .flex()
            .items_start()
            .justify_end()
            .pt(px(TOP_BAR_H + RAIL_PAD_PX + 10.0))
            .pr(px(RAIL_PAD_PX + 6.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.focus_handle.focus(w, cx);
                    this.settings_open = false;
                    cx.notify();
                    cx.stop_propagation();
                }),
            )
            .child(
                div()
                    .id("miru-settings-card")
                    .occlude()
                    .relative()
                    .w(px(440.0))
                    .rounded(px(p.card_radius))
                    .bg(rgba(0x00000000))
                    .border_1()
                    .border_color(translucent_border(&p))
                    .overflow_hidden()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| {
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .bg(translucent_bg(&p))
                            .p(px(14.0))
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            // Header
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .pb(px(8.0))
                                    .border_b_1()
                                    .border_color(translucent_border(&p))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(6.0))
                                            .text_size(okami_ui::typeface::text_px(12.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text)
                                            .child("⚙")
                                            .child("Configurações de Captura"),
                                    )
                                    .child(
                                        div()
                                            .id("settings-close-btn")
                                            .px(px(8.0))
                                            .py(px(2.5))
                                            .rounded(px(ctrl_r))
                                            .bg(translucent_surface(&p))
                                            .border_1()
                                            .border_color(translucent_border(&p))
                                            .text_size(okami_ui::typeface::text_px(11.0))
                                            .text_color(p.text_muted)
                                            .cursor_pointer()
                                            .hover(move |s| {
                                                s.bg(p.hover)
                                                    .border_color(p.border)
                                                    .text_color(p.text)
                                            })
                                            .on_click(cx.listener(|this, _, w, cx| {
                                                this.focus_handle.focus(w, cx);
                                                this.settings_open = false;
                                                cx.notify();
                                                cx.stop_propagation();
                                            }))
                                            .child("✕"),
                                    ),
                            )
                            // Quick capture actions
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_muted)
                                            .child("NOVA CAPTURA"),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_row()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .id("settings-cap-full")
                                                    .flex_1()
                                                    .px(px(10.0))
                                                    .py(px(6.0))
                                                    .rounded(px(p.radius))
                                                    .bg(p.accent)
                                                    .text_color(p.accent_fg)
                                                    .text_size(okami_ui::typeface::text_px(11.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _, w, cx| {
                                                        this.focus_handle.focus(w, cx);
                                                        this.trigger_capture(
                                                            CaptureMode::Full,
                                                            w,
                                                            cx,
                                                        );
                                                        cx.stop_propagation();
                                                    }))
                                                    .child("󰹑 Capturar Tela"),
                                            )
                                            .child(
                                                div()
                                                    .id("settings-cap-region")
                                                    .flex_1()
                                                    .px(px(10.0))
                                                    .py(px(6.0))
                                                    .rounded(px(p.radius))
                                                    .bg(translucent_surface(&p))
                                                    .border_1()
                                                    .border_color(translucent_border(&p))
                                                    .text_color(p.text)
                                                    .text_size(okami_ui::typeface::text_px(11.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .hover(move |s| {
                                                        s.bg(p.hover).border_color(p.accent)
                                                    })
                                                    .on_click(cx.listener(|this, _, w, cx| {
                                                        this.focus_handle.focus(w, cx);
                                                        this.trigger_capture(
                                                            CaptureMode::Region,
                                                            w,
                                                            cx,
                                                        );
                                                        cx.stop_propagation();
                                                    }))
                                                    .child("󰩭 Capturar Seleção"),
                                            ),
                                    ),
                            )
                            // Save directory
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(okami_ui::typeface::text_px(10.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(p.text_muted)
                                                    .child("PASTA DE SALVAMENTO"),
                                            )
                                            .child(
                                                div()
                                                    .id("settings-open-tana")
                                                    .px(px(8.0))
                                                    .py(px(2.5))
                                                    .rounded(px(ctrl_r))
                                                    .bg(translucent_surface(&p))
                                                    .border_1()
                                                    .border_color(translucent_border(&p))
                                                    .text_size(okami_ui::typeface::text_px(10.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(p.accent)
                                                    .cursor_pointer()
                                                    .hover(move |s| {
                                                        s.bg(p.hover).border_color(p.accent)
                                                    })
                                                    .on_click(cx.listener(|this, _, w, cx| {
                                                        this.focus_handle.focus(w, cx);
                                                        this.open_save_dir_in_tana(cx);
                                                        cx.stop_propagation();
                                                    }))
                                                    .child("󰉋 Abrir pasta no Tana"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .px(px(8.0))
                                            .py(px(5.0))
                                            .rounded(px(ctrl_r))
                                            .bg(translucent_surface(&p))
                                            .border_1()
                                            .border_color(translucent_border(&p))
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .text_color(p.text)
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child(cur_dir.clone()),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap(px(4.0))
                                            .children(SAVE_DIR_PRESETS.into_iter().enumerate().map(
                                                |(i, preset)| {
                                                    let active = cur_dir == preset;
                                                    let short = preset
                                                        .strip_prefix("~/")
                                                        .unwrap_or(preset);
                                                    div()
                                                        .id(("settings-dir", i))
                                                        .px(px(8.0))
                                                        .py(px(3.0))
                                                        .rounded(px(99.0))
                                                        .bg(if active {
                                                            Hsla::from(p.accent)
                                                        } else {
                                                            translucent_surface(&p)
                                                        })
                                                        .border_1()
                                                        .border_color(if active {
                                                            Hsla::from(p.accent)
                                                        } else {
                                                            translucent_border(&p)
                                                        })
                                                        .text_size(okami_ui::typeface::text_px(9.5))
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(if active {
                                                            p.accent_fg
                                                        } else {
                                                            p.text_muted
                                                        })
                                                        .cursor_pointer()
                                                        .hover(move |s| {
                                                            if active {
                                                                s
                                                            } else {
                                                                s.bg(p.hover)
                                                                    .border_color(p.border)
                                                                    .text_color(p.text)
                                                            }
                                                        })
                                                        .on_click(cx.listener(
                                                            move |this, _, w, cx| {
                                                                this.focus_handle.focus(w, cx);
                                                                this.update_settings(cx, |s| {
                                                                    s.save_dir = preset.to_string();
                                                                });
                                                                cx.stop_propagation();
                                                            },
                                                        ))
                                                        .child(short)
                                                },
                                            )),
                                    ),
                            )
                            // Format + Delay row
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .child(
                                                div()
                                                    .text_size(okami_ui::typeface::text_px(10.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(p.text_muted)
                                                    .child("FORMATO"),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .gap(px(4.0))
                                                    .children(
                                                        FORMAT_OPTIONS.into_iter().enumerate().map(
                                                            |(i, fmt)| {
                                                                let active = cur_fmt == fmt;
                                                                div()
                                                                    .id(("settings-fmt", i))
                                                                    .px(px(10.0))
                                                                    .py(px(3.5))
                                                                    .rounded(px(99.0))
                                                                    .bg(if active {
                                                                        Hsla::from(p.accent)
                                                                    } else {
                                                                        translucent_surface(&p)
                                                                    })
                                                                    .border_1()
                                                                    .border_color(if active {
                                                                        Hsla::from(p.accent)
                                                                    } else {
                                                                        translucent_border(&p)
                                                                    })
                                                                    .text_size(okami_ui::typeface::text_px(10.0))
                                                                    .font_weight(FontWeight::BOLD)
                                                                    .text_color(if active {
                                                                        p.accent_fg
                                                                    } else {
                                                                        p.text_muted
                                                                    })
                                                                    .cursor_pointer()
                                                                    .hover(move |s| {
                                                                        if active {
                                                                            s
                                                                        } else {
                                                                            s.bg(p.hover)
                                                                                .border_color(
                                                                                    p.border,
                                                                                )
                                                                                .text_color(p.text)
                                                                        }
                                                                    })
                                                                    .on_click(cx.listener(
                                                                        move |this, _, w, cx| {
                                                                            this.focus_handle
                                                                                .focus(w, cx);
                                                                            this.update_settings(
                                                                                cx,
                                                                                |s| {
                                                                                    s.format = fmt
                                                                                        .to_string(
                                                                                        );
                                                                                },
                                                                            );
                                                                            cx.stop_propagation();
                                                                        },
                                                                    ))
                                                                    .child(fmt.to_ascii_uppercase())
                                                            },
                                                        ),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .child(
                                                div()
                                                    .text_size(okami_ui::typeface::text_px(10.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(p.text_muted)
                                                    .child("ATRASO"),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .gap(px(4.0))
                                                    .children(
                                                        DELAY_OPTIONS.into_iter().enumerate().map(
                                                            |(i, secs)| {
                                                                let active = cur_delay == secs;
                                                                div()
                                                                    .id(("settings-delay", i))
                                                                    .px(px(10.0))
                                                                    .py(px(3.5))
                                                                    .rounded(px(99.0))
                                                                    .bg(if active {
                                                                        Hsla::from(p.accent)
                                                                    } else {
                                                                        translucent_surface(&p)
                                                                    })
                                                                    .border_1()
                                                                    .border_color(if active {
                                                                        Hsla::from(p.accent)
                                                                    } else {
                                                                        translucent_border(&p)
                                                                    })
                                                                    .text_size(okami_ui::typeface::text_px(10.0))
                                                                    .font_weight(FontWeight::BOLD)
                                                                    .text_color(if active {
                                                                        p.accent_fg
                                                                    } else {
                                                                        p.text_muted
                                                                    })
                                                                    .cursor_pointer()
                                                                    .hover(move |s| {
                                                                        if active {
                                                                            s
                                                                        } else {
                                                                            s.bg(p.hover)
                                                                                .border_color(
                                                                                    p.border,
                                                                                )
                                                                                .text_color(p.text)
                                                                        }
                                                                    })
                                                                    .on_click(cx.listener(
                                                                        move |this, _, w, cx| {
                                                                            this.focus_handle
                                                                                .focus(w, cx);
                                                                            this.update_settings(
                                                                                cx,
                                                                                |s| {
                                                                                    s.delay_secs =
                                                                                        secs;
                                                                                },
                                                                            );
                                                                            cx.stop_propagation();
                                                                        },
                                                                    ))
                                                                    .child(format!("{secs}s"))
                                                            },
                                                        ),
                                                    ),
                                            ),
                                    ),
                            )
                            // Toggles: auto_copy + include_cursor
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .w_full()
                                            .px(px(9.0))
                                            .py(px(6.0))
                                            .rounded(px(p.radius))
                                            .bg(translucent_surface(&p))
                                            .border_1()
                                            .border_color(translucent_border(&p))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(okami_ui::typeface::text_px(10.5))
                                                    .text_color(p.text)
                                                    .child("Copiar automaticamente pro clipboard"),
                                            )
                                            .child(
                                                div()
                                                    .id("settings-autocopy")
                                                    .px(px(10.0))
                                                    .py(px(2.5))
                                                    .rounded(px(99.0))
                                                    .bg(if auto_copy {
                                                        Hsla::from(p.accent)
                                                    } else {
                                                        translucent_bg(&p)
                                                    })
                                                    .border_1()
                                                    .border_color(if auto_copy {
                                                        Hsla::from(p.accent)
                                                    } else {
                                                        translucent_border(&p)
                                                    })
                                                    .text_size(okami_ui::typeface::text_px(9.5))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(if auto_copy {
                                                        p.accent_fg
                                                    } else {
                                                        p.text_muted
                                                    })
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _, w, cx| {
                                                        this.focus_handle.focus(w, cx);
                                                        this.update_settings(cx, |s| {
                                                            s.auto_copy = !s.auto_copy;
                                                        });
                                                        cx.stop_propagation();
                                                    }))
                                                    .child(if auto_copy { "ON" } else { "OFF" }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .px(px(9.0))
                                            .py(px(6.0))
                                            .rounded(px(p.radius))
                                            .bg(translucent_surface(&p))
                                            .border_1()
                                            .border_color(translucent_border(&p))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(okami_ui::typeface::text_px(10.5))
                                                    .text_color(p.text)
                                                    .child("Incluir cursor na captura (grim -c)"),
                                            )
                                            .child(
                                                div()
                                                    .id("settings-cursor")
                                                    .px(px(10.0))
                                                    .py(px(2.5))
                                                    .rounded(px(99.0))
                                                    .bg(if include_cursor {
                                                        Hsla::from(p.accent)
                                                    } else {
                                                        translucent_bg(&p)
                                                    })
                                                    .border_1()
                                                    .border_color(if include_cursor {
                                                        Hsla::from(p.accent)
                                                    } else {
                                                        translucent_border(&p)
                                                    })
                                                    .text_size(okami_ui::typeface::text_px(9.5))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(if include_cursor {
                                                        p.accent_fg
                                                    } else {
                                                        p.text_muted
                                                    })
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _, w, cx| {
                                                        this.focus_handle.focus(w, cx);
                                                        this.update_settings(cx, |s| {
                                                            s.include_cursor = !s.include_cursor;
                                                        });
                                                        cx.stop_propagation();
                                                    }))
                                                    .child(if include_cursor {
                                                        "ON"
                                                    } else {
                                                        "OFF"
                                                    }),
                                            ),
                                    ),
                            )
                            // Footer hint
                            .child(
                                div()
                                    .w_full()
                                    .pt(px(4.0))
                                    .border_t_1()
                                    .border_color(translucent_border(&p))
                                    .text_size(okami_ui::typeface::text_px(9.5))
                                    .text_color(p.text_muted)
                                    .child("Salvo em ~/.config/okami/miru.json · Esc para fechar"),
                            ),
                    ),
            )
    }
}

impl Render for MiruView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_palette();
        let p = self.palette;
        let top = self.render_top_bar(window, cx);
        let ann = if self.annotate_mode {
            Some(self.render_annotate_bar(cx))
        } else {
            None
        };
        let vp = self.render_viewport(window, cx);
        let status = self.render_status_bar(window);
        let settings_overlay = if self.settings_open {
            Some(self.render_settings_panel(cx))
        } else {
            None
        };

        div()
            .id("miru-root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            // Track mouse move & mouse up on the ENTIRE window so releasing outside the canvas
            // (e.g. over the toolbars) ALWAYS finishes the drag cleanly.
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, w, cx| {
                this.handle_mouse_move(ev, w, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, w, cx| {
                    this.handle_mouse_up(ev, w, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, ev: &MouseUpEvent, w, cx| {
                    this.handle_mouse_up(ev, w, cx);
                }),
            )
            .size_full()
            .bg(rgba(0x00000000))
            .text_color(p.text)
            .font_family(p.font_family)
            .border_1()
            .border_color(translucent_border(&p))
            .child(
                div()
                    .relative()
                    .size_full()
                    .p(px(RAIL_PAD_PX))
                    .flex()
                    .flex_col()
                    .gap(px(STACK_GAP_PX))
                    .child(top)
                    .when_some(ann, |d, bar| d.child(bar))
                    .child(vp)
                    .child(status),
            )
            .when_some(settings_overlay, |d, panel| d.child(panel))
    }
}

fn find_default_image() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let candidates = [
        PathBuf::from(&home).join("Imagens/Screenshots"),
        PathBuf::from(&home).join("Imagens"),
        PathBuf::from(&home).join("Pictures"),
        PathBuf::from(&home).join(".config/hypr"),
    ];
    for dir in candidates {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        let mut imgs: Vec<(std::time::SystemTime, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.is_file() && is_image_file(&p) {
                    let mt = e
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    Some((mt, p))
                } else {
                    None
                }
            })
            .collect();
        imgs.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some((_, newest)) = imgs.into_iter().next() {
            return Some(newest);
        }
    }
    None
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Extrai argumentos do Miru tanto via symlink (`miru ...`) quanto via multicall
/// (`okami miru ...` ou `okami --app miru ...`).
fn extract_app_args(raw: &[String]) -> &[String] {
    if raw.is_empty() {
        return &[];
    }
    let invoked = Path::new(&raw[0])
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if invoked.eq_ignore_ascii_case("miru") {
        return &raw[1..];
    }
    if raw.get(1).is_some_and(|s| s == "--app")
        && raw.get(2).is_some_and(|s| s.eq_ignore_ascii_case("miru"))
    {
        return &raw[3..];
    }
    if raw.get(1).is_some_and(|s| s.eq_ignore_ascii_case("miru")) {
        return &raw[2..];
    }
    &raw[1..]
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CliOptions {
    annotate_start: bool,
    file_arg: Option<PathBuf>,
    capture_mode: Option<CaptureMode>,
}

fn parse_cli_args(raw: &[String]) -> CliOptions {
    let mut annotate_start = false;
    let mut file_arg: Option<PathBuf> = None;
    let mut capture_mode: Option<CaptureMode> = None;

    for arg in extract_app_args(raw) {
        match arg.as_str() {
            "--annotate" | "-a" => annotate_start = true,
            "--capture-full" => {
                capture_mode = Some(CaptureMode::Full);
                annotate_start = true;
            }
            "--capture-region" => {
                capture_mode = Some(CaptureMode::Region);
                annotate_start = true;
            }
            _ if arg.starts_with('-') => {}
            _ => {
                if file_arg.is_none() {
                    let cleaned = if let Some(rest) = arg.strip_prefix("file://") {
                        percent_decode(rest)
                    } else {
                        arg.clone()
                    };
                    file_arg = Some(PathBuf::from(cleaned));
                }
            }
        }
    }

    CliOptions {
        annotate_start,
        file_arg,
        capture_mode,
    }
}

pub fn run() {
    let raw_args: Vec<String> = std::env::args().collect();
    let cli = parse_cli_args(&raw_args);
    let settings = MiruSettings::load();

    let (annotate_start, file_arg) = if let Some(mode) = cli.capture_mode {
        match capture_screenshot(mode, &settings) {
            Ok(path) => (true, Some(path)),
            Err(e) => {
                eprintln!("miru: {e}");
                return;
            }
        }
    } else {
        (cli.annotate_start, cli.file_arg)
    };

    application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(WIN_W), px(WIN_H)), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Transparent,
            app_id: Some("miru".into()),
            titlebar: None,
            focus: true,
            show: true,
            ..Default::default()
        };

        let cfg = settings.clone();
        cx.open_window(opts, move |window, cx| {
            window.set_window_title("miru");
            cx.activate(true);
            cx.new(|cx| MiruView::new(file_arg.clone(), annotate_start, cfg.clone(), window, cx))
        })
        .detach_and_log_err(cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cli_args_handles_symlink_and_multicall() {
        let sym = vec![
            "/usr/local/bin/miru".into(),
            "--annotate".into(),
            "/tmp/x.png".into(),
        ];
        assert_eq!(
            parse_cli_args(&sym),
            CliOptions {
                annotate_start: true,
                file_arg: Some(PathBuf::from("/tmp/x.png")),
                capture_mode: None,
            }
        );

        let sub = vec![
            "okami".into(),
            "miru".into(),
            "-a".into(),
            "file:///tmp/my%20shot.png".into(),
        ];
        assert_eq!(
            parse_cli_args(&sub),
            CliOptions {
                annotate_start: true,
                file_arg: Some(PathBuf::from("/tmp/my shot.png")),
                capture_mode: None,
            }
        );

        let flag = vec![
            "/usr/bin/okami".into(),
            "--app".into(),
            "miru".into(),
            "/tmp/img.png".into(),
        ];
        assert_eq!(
            parse_cli_args(&flag),
            CliOptions {
                annotate_start: false,
                file_arg: Some(PathBuf::from("/tmp/img.png")),
                capture_mode: None,
            }
        );

        let bare = vec!["okami".into(), "miru".into()];
        assert_eq!(
            parse_cli_args(&bare),
            CliOptions {
                annotate_start: false,
                file_arg: None,
                capture_mode: None,
            }
        );
    }

    #[test]
    fn parse_cli_args_handles_capture_modes() {
        let full = vec!["/usr/local/bin/miru".into(), "--capture-full".into()];
        assert_eq!(
            parse_cli_args(&full),
            CliOptions {
                annotate_start: true,
                file_arg: None,
                capture_mode: Some(CaptureMode::Full),
            }
        );

        let region = vec![
            "okami".into(),
            "miru".into(),
            "--capture-region".into(),
        ];
        assert_eq!(
            parse_cli_args(&region),
            CliOptions {
                annotate_start: true,
                file_arg: None,
                capture_mode: Some(CaptureMode::Region),
            }
        );

        let app_flag = vec![
            "/usr/bin/okami".into(),
            "--app".into(),
            "miru".into(),
            "--capture-region".into(),
        ];
        assert_eq!(
            parse_cli_args(&app_flag),
            CliOptions {
                annotate_start: true,
                file_arg: None,
                capture_mode: Some(CaptureMode::Region),
            }
        );
    }

    #[test]
    fn viewport_layout_shifts_cleanly_in_annotate_mode() {
        let normal = compute_viewport_layout(1080.0, 720.0, 800, 600, false, true, 1.0, 0.0, 0.0);
        let annot = compute_viewport_layout(1080.0, 720.0, 800, 600, true, true, 1.0, 0.0, 0.0);
        assert!((annot.vp_y - normal.vp_y - (ANN_BAR_H + STACK_GAP_PX)).abs() < 1e-3);
        assert!((annot.vp_x - normal.vp_x).abs() < 1e-3);
    }
}
