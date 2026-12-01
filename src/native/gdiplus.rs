#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;
use std::sync::OnceLock;

use super::{Hdc, Hicon, load_library, load_proc, to_wide};

pub type GpStatus = i32;
pub type GpGraphics = *mut c_void;
pub type GpBitmap = *mut c_void;
pub type GpBrush = *mut c_void;
pub type GpPen = *mut c_void;
pub type GpPath = *mut c_void;
pub type GpFontFamily = *mut c_void;
pub type GpFont = *mut c_void;
pub type GpStringFormat = *mut c_void;

pub const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;
pub const SMOOTHING_MODE_ANTIALIAS: i32 = 4;
pub const TEXT_RENDERING_HINT_ANTIALIAS_GRID_FIT: i32 = 3;
pub const TEXT_RENDERING_HINT_CLEARTYPE_GRID_FIT: i32 = 5;
pub const UNIT_PIXEL: i32 = 2;
pub const FONT_STYLE_REGULAR: i32 = 0;
pub const FONT_STYLE_BOLD: i32 = 1;
pub const STRING_ALIGNMENT_NEAR: i32 = 0;
pub const STRING_ALIGNMENT_CENTER: i32 = 1;
pub const STRING_ALIGNMENT_FAR: i32 = 2;
pub const STRING_TRIMMING_ELLIPSIS_CHARACTER: i32 = 3;
pub const STRING_FORMAT_FLAGS_NO_WRAP: i32 = 0x1000;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PointF {
    pub x: f32,
    pub y: f32,
}

#[repr(C)]
struct GdiplusStartupInput {
    gdiplus_version: u32,
    debug_event_callback: *mut c_void,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[derive(Clone, Copy)]
pub struct Argb(pub u32);

impl Argb {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self((0xFFu32 << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }

    pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> Self {
        Self(((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self((self.0 & 0x00FF_FFFF) | ((a as u32) << 24))
    }

    pub const fn to_bgr(self) -> u32 {
        let r = (self.0 >> 16) & 0xFF;
        let g = (self.0 >> 8) & 0xFF;
        let b = self.0 & 0xFF;
        (b << 16) | (g << 8) | r
    }
}

struct GdiPlusApi {
    startup: unsafe extern "system" fn(*mut usize, *const GdiplusStartupInput, *mut c_void) -> GpStatus,
    create_bitmap: unsafe extern "system" fn(i32, i32, i32, i32, *mut u8, *mut GpBitmap) -> GpStatus,
    dispose_image: unsafe extern "system" fn(GpBitmap) -> GpStatus,
    get_image_graphics: unsafe extern "system" fn(GpBitmap, *mut GpGraphics) -> GpStatus,
    create_from_hdc: unsafe extern "system" fn(Hdc, *mut GpGraphics) -> GpStatus,
    delete_graphics: unsafe extern "system" fn(GpGraphics) -> GpStatus,
    graphics_clear: unsafe extern "system" fn(GpGraphics, u32) -> GpStatus,
    set_smoothing_mode: unsafe extern "system" fn(GpGraphics, i32) -> GpStatus,
    set_text_rendering_hint: unsafe extern "system" fn(GpGraphics, i32) -> GpStatus,
    create_solid_fill: unsafe extern "system" fn(u32, *mut GpBrush) -> GpStatus,
    delete_brush: unsafe extern "system" fn(GpBrush) -> GpStatus,
    create_pen1: unsafe extern "system" fn(u32, f32, i32, *mut GpPen) -> GpStatus,
    delete_pen: unsafe extern "system" fn(GpPen) -> GpStatus,
    create_path: unsafe extern "system" fn(i32, *mut GpPath) -> GpStatus,
    delete_path: unsafe extern "system" fn(GpPath) -> GpStatus,
    add_path_arc: unsafe extern "system" fn(GpPath, f32, f32, f32, f32, f32, f32) -> GpStatus,
    close_path_figure: unsafe extern "system" fn(GpPath) -> GpStatus,
    fill_path: unsafe extern "system" fn(GpGraphics, GpBrush, GpPath) -> GpStatus,
    draw_path: unsafe extern "system" fn(GpGraphics, GpPen, GpPath) -> GpStatus,
    fill_ellipse: unsafe extern "system" fn(GpGraphics, GpBrush, f32, f32, f32, f32) -> GpStatus,
    fill_polygon: unsafe extern "system" fn(GpGraphics, GpBrush, *const PointF, i32, i32) -> GpStatus,
    draw_line: unsafe extern "system" fn(GpGraphics, GpPen, f32, f32, f32, f32) -> GpStatus,
    draw_arc: unsafe extern "system" fn(GpGraphics, GpPen, f32, f32, f32, f32, f32, f32) -> GpStatus,
    create_font_family: unsafe extern "system" fn(*const u16, *mut c_void, *mut GpFontFamily) -> GpStatus,
    delete_font_family: unsafe extern "system" fn(GpFontFamily) -> GpStatus,
    create_font: unsafe extern "system" fn(GpFontFamily, f32, i32, i32, *mut GpFont) -> GpStatus,
    delete_font: unsafe extern "system" fn(GpFont) -> GpStatus,
    create_string_format: unsafe extern "system" fn(i32, u16, *mut GpStringFormat) -> GpStatus,
    delete_string_format: unsafe extern "system" fn(GpStringFormat) -> GpStatus,
    set_string_format_align: unsafe extern "system" fn(GpStringFormat, i32) -> GpStatus,
    set_string_format_line_align: unsafe extern "system" fn(GpStringFormat, i32) -> GpStatus,
    set_string_format_trimming: unsafe extern "system" fn(GpStringFormat, i32) -> GpStatus,
    draw_string: unsafe extern "system" fn(
        GpGraphics,
        *const u16,
        i32,
        GpFont,
        *const RectF,
        GpStringFormat,
        GpBrush,
    ) -> GpStatus,
    create_hicon_from_bitmap: unsafe extern "system" fn(GpBitmap, *mut Hicon) -> GpStatus,
}

static API: OnceLock<Option<GdiPlusApi>> = OnceLock::new();
static TOKEN: OnceLock<usize> = OnceLock::new();

fn api() -> Option<&'static GdiPlusApi> {
    let loaded = API
        .get_or_init(|| unsafe {
            let m = load_library("gdiplus.dll");
            if m.is_null() {
                return None;
            }
            Some(GdiPlusApi {
                startup: load_proc(m, b"GdiplusStartup\0")?,
                create_bitmap: load_proc(m, b"GdipCreateBitmapFromScan0\0")?,
                dispose_image: load_proc(m, b"GdipDisposeImage\0")?,
                get_image_graphics: load_proc(m, b"GdipGetImageGraphicsContext\0")?,
                create_from_hdc: load_proc(m, b"GdipCreateFromHDC\0")?,
                delete_graphics: load_proc(m, b"GdipDeleteGraphics\0")?,
                graphics_clear: load_proc(m, b"GdipGraphicsClear\0")?,
                set_smoothing_mode: load_proc(m, b"GdipSetSmoothingMode\0")?,
                set_text_rendering_hint: load_proc(m, b"GdipSetTextRenderingHint\0")?,
                create_solid_fill: load_proc(m, b"GdipCreateSolidFill\0")?,
                delete_brush: load_proc(m, b"GdipDeleteBrush\0")?,
                create_pen1: load_proc(m, b"GdipCreatePen1\0")?,
                delete_pen: load_proc(m, b"GdipDeletePen\0")?,
                create_path: load_proc(m, b"GdipCreatePath\0")?,
                delete_path: load_proc(m, b"GdipDeletePath\0")?,
                add_path_arc: load_proc(m, b"GdipAddPathArc\0")?,
                close_path_figure: load_proc(m, b"GdipClosePathFigure\0")?,
                fill_path: load_proc(m, b"GdipFillPath\0")?,
                draw_path: load_proc(m, b"GdipDrawPath\0")?,
                fill_ellipse: load_proc(m, b"GdipFillEllipse\0")?,
                fill_polygon: load_proc(m, b"GdipFillPolygon\0")?,
                draw_line: load_proc(m, b"GdipDrawLine\0")?,
                draw_arc: load_proc(m, b"GdipDrawArc\0")?,
                create_font_family: load_proc(m, b"GdipCreateFontFamilyFromName\0")?,
                delete_font_family: load_proc(m, b"GdipDeleteFontFamily\0")?,
                create_font: load_proc(m, b"GdipCreateFont\0")?,
                delete_font: load_proc(m, b"GdipDeleteFont\0")?,
                create_string_format: load_proc(m, b"GdipCreateStringFormat\0")?,
                delete_string_format: load_proc(m, b"GdipDeleteStringFormat\0")?,
                set_string_format_align: load_proc(m, b"GdipSetStringFormatAlign\0")?,
                set_string_format_line_align: load_proc(m, b"GdipSetStringFormatLineAlign\0")?,
                set_string_format_trimming: load_proc(m, b"GdipSetStringFormatTrimming\0")?,
                draw_string: load_proc(m, b"GdipDrawString\0")?,
                create_hicon_from_bitmap: load_proc(m, b"GdipCreateHICONFromBitmap\0")?,
            })
        })
        .as_ref()?;

    TOKEN.get_or_init(|| {
        let mut token: usize = 0;
        let input = GdiplusStartupInput {
            gdiplus_version: 1,
            debug_event_callback: std::ptr::null_mut(),
            suppress_background_thread: 0,
            suppress_external_codecs: 0,
        };
        unsafe {
            let _ = (loaded.startup)(&mut token, &input, std::ptr::null_mut());
        }
        token
    });

    Some(loaded)
}

pub struct Canvas {
    g: GpGraphics,
    api: &'static GdiPlusApi,
}

impl Canvas {
    pub fn from_hdc(hdc: Hdc) -> Option<Self> {
        let api = api()?;
        let mut g: GpGraphics = std::ptr::null_mut();
        unsafe {
            if (api.create_from_hdc)(hdc, &mut g) != 0 || g.is_null() {
                return None;
            }
            let _ = (api.set_smoothing_mode)(g, SMOOTHING_MODE_ANTIALIAS);
            let _ = (api.set_text_rendering_hint)(g, TEXT_RENDERING_HINT_CLEARTYPE_GRID_FIT);
        }
        Some(Self { g, api })
    }

    pub fn set_text_hint_antialias(&self) {
        unsafe {
            let _ = (self.api.set_text_rendering_hint)(self.g, TEXT_RENDERING_HINT_ANTIALIAS_GRID_FIT);
        }
    }

    pub fn clear(&self, color: Argb) {
        unsafe {
            let _ = (self.api.graphics_clear)(self.g, color.0);
        }
    }

    pub fn fill_rounded_rect(&self, rect: RectF, radius: f32, color: Argb) {
        unsafe {
            let Some(path) = self.rounded_path(rect, radius) else {
                return;
            };
            let mut brush: GpBrush = std::ptr::null_mut();
            if (self.api.create_solid_fill)(color.0, &mut brush) == 0 && !brush.is_null() {
                let _ = (self.api.fill_path)(self.g, brush, path);
                let _ = (self.api.delete_brush)(brush);
            }
            let _ = (self.api.delete_path)(path);
        }
    }

    pub fn draw_rounded_rect(&self, rect: RectF, radius: f32, color: Argb, width: f32) {
        unsafe {
            let Some(path) = self.rounded_path(rect, radius) else {
                return;
            };
            let mut pen: GpPen = std::ptr::null_mut();
            if (self.api.create_pen1)(color.0, width, UNIT_PIXEL, &mut pen) == 0 && !pen.is_null() {
                let _ = (self.api.draw_path)(self.g, pen, path);
                let _ = (self.api.delete_pen)(pen);
            }
            let _ = (self.api.delete_path)(path);
        }
    }

    pub fn fill_ellipse(&self, rect: RectF, color: Argb) {
        unsafe {
            let mut brush: GpBrush = std::ptr::null_mut();
            if (self.api.create_solid_fill)(color.0, &mut brush) == 0 && !brush.is_null() {
                let _ = (self.api.fill_ellipse)(self.g, brush, rect.x, rect.y, rect.width, rect.height);
                let _ = (self.api.delete_brush)(brush);
            }
        }
    }

    pub fn fill_polygon(&self, points: &[PointF], color: Argb) {
        if points.is_empty() {
            return;
        }
        unsafe {
            let mut brush: GpBrush = std::ptr::null_mut();
            if (self.api.create_solid_fill)(color.0, &mut brush) == 0 && !brush.is_null() {
                let _ = (self.api.fill_polygon)(self.g, brush, points.as_ptr(), points.len() as i32, 0);
                let _ = (self.api.delete_brush)(brush);
            }
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, color: Argb, width: f32) {
        unsafe {
            let mut pen: GpPen = std::ptr::null_mut();
            if (self.api.create_pen1)(color.0, width, UNIT_PIXEL, &mut pen) == 0 && !pen.is_null() {
                let _ = (self.api.draw_line)(self.g, pen, x1, y1, x2, y2);
                let _ = (self.api.delete_pen)(pen);
            }
        }
    }

    pub fn draw_arc(&self, rect: RectF, start_angle: f32, sweep_angle: f32, color: Argb, width: f32) {
        unsafe {
            let mut pen: GpPen = std::ptr::null_mut();
            if (self.api.create_pen1)(color.0, width, UNIT_PIXEL, &mut pen) == 0 && !pen.is_null() {
                let _ = (self.api.draw_arc)(
                    self.g,
                    pen,
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    start_angle,
                    sweep_angle,
                );
                let _ = (self.api.delete_pen)(pen);
            }
        }
    }

    pub fn draw_text(
        &self,
        text: &str,
        font_name: &str,
        size_px: f32,
        bold: bool,
        color: Argb,
        rect: RectF,
        h_align: i32,
        v_align: i32,
        no_wrap: bool,
    ) {
        let wide_text: Vec<u16> = text.encode_utf16().collect();
        let wide_font = to_wide(font_name);
        unsafe {
            let mut family: GpFontFamily = std::ptr::null_mut();
            if (self.api.create_font_family)(wide_font.as_ptr(), std::ptr::null_mut(), &mut family) != 0
                || family.is_null()
            {
                let fallback = to_wide("Segoe UI");
                if (self.api.create_font_family)(fallback.as_ptr(), std::ptr::null_mut(), &mut family) != 0
                    || family.is_null()
                {
                    return;
                }
            }

            let style = if bold { FONT_STYLE_BOLD } else { FONT_STYLE_REGULAR };
            let mut font: GpFont = std::ptr::null_mut();
            if (self.api.create_font)(family, size_px, style, UNIT_PIXEL, &mut font) == 0 && !font.is_null() {
                let flags = if no_wrap { STRING_FORMAT_FLAGS_NO_WRAP } else { 0 };
                let mut fmt: GpStringFormat = std::ptr::null_mut();
                if (self.api.create_string_format)(flags, 0, &mut fmt) == 0 && !fmt.is_null() {
                    let _ = (self.api.set_string_format_align)(fmt, h_align);
                    let _ = (self.api.set_string_format_line_align)(fmt, v_align);
                    if no_wrap {
                        let _ = (self.api.set_string_format_trimming)(fmt, STRING_TRIMMING_ELLIPSIS_CHARACTER);
                    }
                    let mut brush: GpBrush = std::ptr::null_mut();
                    if (self.api.create_solid_fill)(color.0, &mut brush) == 0 && !brush.is_null() {
                        let _ = (self.api.draw_string)(
                            self.g,
                            wide_text.as_ptr(),
                            wide_text.len() as i32,
                            font,
                            &rect,
                            fmt,
                            brush,
                        );
                        let _ = (self.api.delete_brush)(brush);
                    }
                    let _ = (self.api.delete_string_format)(fmt);
                }
                let _ = (self.api.delete_font)(font);
            }
            let _ = (self.api.delete_font_family)(family);
        }
    }

    unsafe fn rounded_path(&self, r: RectF, radius: f32) -> Option<GpPath> {
        let mut path: GpPath = std::ptr::null_mut();
        if unsafe { (self.api.create_path)(0, &mut path) } != 0 || path.is_null() {
            return None;
        }
        let d = (radius * 2.0).min(r.width).min(r.height).max(0.5);
        unsafe {
            let _ = (self.api.add_path_arc)(path, r.x, r.y, d, d, 180.0, 90.0);
            let _ = (self.api.add_path_arc)(path, r.x + r.width - d, r.y, d, d, 270.0, 90.0);
            let _ = (self.api.add_path_arc)(path, r.x + r.width - d, r.y + r.height - d, d, d, 0.0, 90.0);
            let _ = (self.api.add_path_arc)(path, r.x, r.y + r.height - d, d, d, 90.0, 90.0);
            let _ = (self.api.close_path_figure)(path);
        }
        Some(path)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        if !self.g.is_null() {
            unsafe {
                let _ = (self.api.delete_graphics)(self.g);
            }
        }
    }
}

pub struct BitmapSurface {
    bmp: GpBitmap,
    _owned_pixels: Option<Vec<u32>>,
    api: &'static GdiPlusApi,
}

impl BitmapSurface {
    pub fn new(width: i32, height: i32) -> Option<Self> {
        let api = api()?;
        let mut bmp: GpBitmap = std::ptr::null_mut();
        unsafe {
            if (api.create_bitmap)(width, height, 0, PIXEL_FORMAT_32BPP_ARGB, std::ptr::null_mut(), &mut bmp) != 0
                || bmp.is_null()
            {
                return None;
            }
        }
        Some(Self { bmp, _owned_pixels: None, api })
    }

    pub fn from_argb_pixels(width: i32, height: i32, mut pixels: Vec<u32>) -> Option<Self> {
        if pixels.len() != (width * height) as usize {
            return None;
        }
        let api = api()?;
        let mut bmp: GpBitmap = std::ptr::null_mut();
        unsafe {
            if (api.create_bitmap)(
                width,
                height,
                width * 4,
                PIXEL_FORMAT_32BPP_ARGB,
                pixels.as_mut_ptr() as *mut u8,
                &mut bmp,
            ) != 0
                || bmp.is_null()
            {
                return None;
            }
        }
        Some(Self { bmp, _owned_pixels: Some(pixels), api })
    }

    pub fn canvas(&self) -> Option<Canvas> {
        let mut g: GpGraphics = std::ptr::null_mut();
        unsafe {
            if (self.api.get_image_graphics)(self.bmp, &mut g) != 0 || g.is_null() {
                return None;
            }
            let _ = (self.api.set_smoothing_mode)(g, SMOOTHING_MODE_ANTIALIAS);
            let _ = (self.api.set_text_rendering_hint)(g, TEXT_RENDERING_HINT_ANTIALIAS_GRID_FIT);
        }
        Some(Canvas { g, api: self.api })
    }

    pub fn to_hicon(&self) -> Option<Hicon> {
        let mut hicon: Hicon = std::ptr::null_mut();
        unsafe {
            if (self.api.create_hicon_from_bitmap)(self.bmp, &mut hicon) == 0 && !hicon.is_null() {
                Some(hicon)
            } else {
                None
            }
        }
    }
}

impl Drop for BitmapSurface {
    fn drop(&mut self) {
        if !self.bmp.is_null() {
            unsafe {
                let _ = (self.api.dispose_image)(self.bmp);
            }
        }
    }
}
