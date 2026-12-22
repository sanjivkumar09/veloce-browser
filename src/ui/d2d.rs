use std::collections::HashMap;

use windows::core::{w, Result};
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use crate::core::theme::colorref_to_rgb_f32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum TextStyle {
    Caption,
    Body,
    BodySemiBold,
    Title,
    Heading,
    Clock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum VectorIcon {
    Back,
    Forward,
    Reload,
    Stop,
    Lock,
    Globe,
    Shield,
    Star,
    StarFilled,
    Downloads,
    DevTools,
    TaskManager,
    Profile,
    Fullscreen,
    Settings,
    Menu,
    Plus,
    Close,
    ChevronLeft,
    ChevronRight,
    Search,
    Sidebar,
    Pin,
    Mute,
    Minimize,
    Maximize,
    Restore,
    History,
    Sliders,
    ArrowRight,
    ChevronUp,
    ChevronDown,
    Home,
    Checkmark,
    Pause,
    Play,
    Folder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrandImage {
    AppIcon,
    #[allow(dead_code)]
    Symbol,
    #[allow(dead_code)]
    SymbolLight,
    WordmarkDark,
    WordmarkLight,
}

fn decode_brand_png_once(png_bytes: &[u8], max_w: u32, max_h: u32) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut,
        WICDecodeMetadataCacheOnLoad,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(png_bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut sw = 0u32;
        let mut sh = 0u32;
        frame.GetSize(&mut sw, &mut sh).ok()?;
        if sw == 0 || sh == 0 {
            return None;
        }
        let scale = (max_w as f32 / sw as f32)
            .min(max_h as f32 / sh as f32)
            .min(1.0);
        let dw = ((sw as f32 * scale).round() as u32).max(1);
        let dh = ((sh as f32 * scale).round() as u32).max(1);

        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&frame, dw, dh, WICBitmapInterpolationModeFant)
            .ok()?;
        let conv = factory.CreateFormatConverter().ok()?;
        conv.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeMedianCut,
        )
        .ok()?;
        let mut buf = vec![0u8; (dw * dh * 4) as usize];
        conv.CopyPixels(std::ptr::null(), dw * 4, &mut buf).ok()?;
        Some((dw, dh, buf))
    }
}

fn brand_image_pixels(img: BrandImage) -> Option<&'static (u32, u32, Vec<u8>)> {
    use std::sync::OnceLock;
    static APP_ICON: OnceLock<Option<(u32, u32, Vec<u8>)>> = OnceLock::new();
    static SYMBOL: OnceLock<Option<(u32, u32, Vec<u8>)>> = OnceLock::new();
    static SYMBOL_LIGHT: OnceLock<Option<(u32, u32, Vec<u8>)>> = OnceLock::new();
    static WORDMARK_DARK: OnceLock<Option<(u32, u32, Vec<u8>)>> = OnceLock::new();
    static WORDMARK_LIGHT: OnceLock<Option<(u32, u32, Vec<u8>)>> = OnceLock::new();

    match img {
        BrandImage::AppIcon => APP_ICON
            .get_or_init(|| {
                decode_brand_png_once(
                    include_bytes!("../../assets/branding/veloce-app-icon.png"),
                    256,
                    256,
                )
            })
            .as_ref(),
        BrandImage::Symbol => SYMBOL
            .get_or_init(|| {
                decode_brand_png_once(
                    include_bytes!("../../assets/branding/veloce-symbol.png"),
                    256,
                    256,
                )
            })
            .as_ref(),
        BrandImage::SymbolLight => SYMBOL_LIGHT
            .get_or_init(|| {
                decode_brand_png_once(
                    include_bytes!("../../assets/branding/veloce-symbol-light.png"),
                    256,
                    256,
                )
            })
            .as_ref(),
        BrandImage::WordmarkDark => WORDMARK_DARK
            .get_or_init(|| {
                decode_brand_png_once(
                    include_bytes!("../../assets/branding/veloce-wordmark-dark.png"),
                    640,
                    200,
                )
            })
            .as_ref(),
        BrandImage::WordmarkLight => WORDMARK_LIGHT
            .get_or_init(|| {
                decode_brand_png_once(
                    include_bytes!("../../assets/branding/veloce-wordmark-light.png"),
                    640,
                    200,
                )
            })
            .as_ref(),
    }
}

pub fn d2d_color(colorref: u32, alpha: f32) -> D2D1_COLOR_F {
    let (r, g, b) = colorref_to_rgb_f32(colorref);
    D2D1_COLOR_F { r, g, b, a: alpha }
}

pub fn rect_to_d2d(r: RECT) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left as f32,
        top: r.top as f32,
        right: r.right as f32,
        bottom: r.bottom as f32,
    }
}

pub struct D2dRenderer {
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    target: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    bitmaps: HashMap<u64, ID2D1Bitmap>,
    fmt_caption: IDWriteTextFormat,
    fmt_body: IDWriteTextFormat,
    fmt_body_bold: IDWriteTextFormat,
    fmt_title: IDWriteTextFormat,
    fmt_heading: IDWriteTextFormat,
    fmt_clock: IDWriteTextFormat,
}

impl D2dRenderer {
    pub unsafe fn new() -> Result<Self> {
        let d2d_factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let dwrite_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

        let make_fmt = |size: f32,
                        weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
                        wrap: bool|
         -> Result<IDWriteTextFormat> {
            let fmt = dwrite_factory.CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-us"),
            )?;
            let _ = fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            if !wrap {
                if let Ok(sign) = dwrite_factory.CreateEllipsisTrimmingSign(&fmt) {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = fmt.SetTrimming(&trim, &sign);
                }
            }
            Ok(fmt)
        };

        let fmt_caption = make_fmt(11.5, DWRITE_FONT_WEIGHT_NORMAL, false)?;
        let fmt_body = make_fmt(13.0, DWRITE_FONT_WEIGHT_NORMAL, false)?;
        let fmt_body_bold = make_fmt(13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?;
        let fmt_title = make_fmt(16.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?;
        let fmt_heading = make_fmt(22.0, DWRITE_FONT_WEIGHT_BOLD, false)?;
        let fmt_clock = make_fmt(48.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?;

        Ok(Self {
            d2d_factory,
            dwrite_factory,
            target: None,
            brush: None,
            bitmaps: HashMap::new(),
            fmt_caption,
            fmt_body,
            fmt_body_bold,
            fmt_title,
            fmt_heading,
            fmt_clock,
        })
    }

    pub unsafe fn ensure_target(&mut self, hwnd: HWND, w: u32, h: u32) -> Result<()> {
        if self.target.is_some() {
            return Ok(());
        }
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES::default();
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: D2D_SIZE_U {
                width: w.max(1),
                height: h.max(1),
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        let target = self
            .d2d_factory
            .CreateHwndRenderTarget(&rt_props, &hwnd_props)?;
        // Draw in 1:1 physical pixels so Win32 hit-testing & layout match identically.
        target.SetDpi(96.0, 96.0);
        let brush = target.CreateSolidColorBrush(&d2d_color(0xFFFFFF, 1.0), None)?;
        self.target = Some(target);
        self.brush = Some(brush);
        Ok(())
    }

    pub unsafe fn resize(&mut self, w: u32, h: u32) {
        if let Some(ref target) = self.target {
            let sz = D2D_SIZE_U {
                width: w.max(1),
                height: h.max(1),
            };
            if target.Resize(&sz).is_err() {
                self.invalidate_target();
            }
        }
    }

    pub fn invalidate_target(&mut self) {
        self.bitmaps.clear();
        self.brush = None;
        self.target = None;
    }

    pub unsafe fn begin_draw(&mut self, hwnd: HWND, w: u32, h: u32) -> bool {
        if self.ensure_target(hwnd, w, h).is_err() {
            return false;
        }
        if let Some(ref target) = self.target {
            target.BeginDraw();
            true
        } else {
            false
        }
    }

    pub unsafe fn end_draw(&mut self) {
        let Some(ref target) = self.target else {
            return;
        };
        let res = target.EndDraw(None, None);
        if let Err(e) = res {
            if e.code() == D2DERR_RECREATE_TARGET {
                self.invalidate_target();
            }
        }
    }

    unsafe fn set_brush(&self, colorref: u32, alpha: f32) -> Option<&ID2D1SolidColorBrush> {
        let b = self.brush.as_ref()?;
        b.SetColor(&d2d_color(colorref, alpha));
        Some(b)
    }

    pub unsafe fn push_clip(&self, r: RECT) {
        if let Some(target) = self.target.as_ref() {
            target.PushAxisAlignedClip(&rect_to_d2d(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }

    pub unsafe fn pop_clip(&self) {
        if let Some(target) = self.target.as_ref() {
            target.PopAxisAlignedClip();
        }
    }

    pub unsafe fn fill_rect(&self, r: RECT, colorref: u32, alpha: f32) {
        let (Some(target), Some(brush)) = (self.target.as_ref(), self.set_brush(colorref, alpha))
        else {
            return;
        };
        target.FillRectangle(&rect_to_d2d(r), brush);
    }

    pub unsafe fn fill_rounded_rect(&self, r: RECT, radius: f32, colorref: u32, alpha: f32) {
        let (Some(target), Some(brush)) = (self.target.as_ref(), self.set_brush(colorref, alpha))
        else {
            return;
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: rect_to_d2d(r),
            radiusX: radius,
            radiusY: radius,
        };
        target.FillRoundedRectangle(&rr, brush);
    }

    pub unsafe fn stroke_rounded_rect(
        &self,
        r: RECT,
        radius: f32,
        colorref: u32,
        alpha: f32,
        stroke_w: f32,
    ) {
        let (Some(target), Some(brush)) = (self.target.as_ref(), self.set_brush(colorref, alpha))
        else {
            return;
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: r.left as f32 + stroke_w * 0.5,
                top: r.top as f32 + stroke_w * 0.5,
                right: r.right as f32 - stroke_w * 0.5,
                bottom: r.bottom as f32 - stroke_w * 0.5,
            },
            radiusX: radius,
            radiusY: radius,
        };
        target.DrawRoundedRectangle(&rr, brush, stroke_w, None);
    }

    pub unsafe fn fill_linear_gradient_rect(&self, r: RECT, top_cr: u32, bot_cr: u32) {
        let Some(target) = self.target.as_ref() else {
            return;
        };
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: d2d_color(top_cr, 1.0),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: d2d_color(bot_cr, 1.0),
            },
        ];
        let Ok(col) =
            target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        else {
            self.fill_rect(r, top_cr, 1.0);
            return;
        };
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: D2D_POINT_2F {
                x: r.left as f32,
                y: r.top as f32,
            },
            endPoint: D2D_POINT_2F {
                x: r.left as f32,
                y: r.bottom as f32,
            },
        };
        if let Ok(lgb) = target.CreateLinearGradientBrush(&props, None, &col) {
            target.FillRectangle(&rect_to_d2d(r), &lgb);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn fill_linear_gradient_rect_alpha(
        &self,
        r: RECT,
        top_cr: u32,
        top_a: f32,
        bot_cr: u32,
        bot_a: f32,
        radius: f32,
    ) {
        let Some(target) = self.target.as_ref() else {
            return;
        };
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: d2d_color(top_cr, top_a),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: d2d_color(bot_cr, bot_a),
            },
        ];
        let Ok(col) =
            target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        else {
            return;
        };
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: D2D_POINT_2F {
                x: r.left as f32,
                y: r.top as f32,
            },
            endPoint: D2D_POINT_2F {
                x: if radius > 0.0 {
                    r.right as f32
                } else {
                    r.left as f32
                },
                y: r.bottom as f32,
            },
        };
        if let Ok(lgb) = target.CreateLinearGradientBrush(&props, None, &col) {
            if radius > 0.0 {
                let rr = D2D1_ROUNDED_RECT {
                    rect: rect_to_d2d(r),
                    radiusX: radius,
                    radiusY: radius,
                };
                target.FillRoundedRectangle(&rr, &lgb);
            } else {
                target.FillRectangle(&rect_to_d2d(r), &lgb);
            }
        }
    }

    pub unsafe fn stroke_dashed_circle(
        &self,
        r: RECT,
        colorref: u32,
        alpha: f32,
        stroke_w: f32,
        _dpi_scale: f32,
    ) {
        let (Some(target), Some(brush)) = (self.target.as_ref(), self.set_brush(colorref, alpha))
        else {
            return;
        };
        let cx = (r.left + r.right) as f32 * 0.5;
        let cy = (r.top + r.bottom) as f32 * 0.5;
        let rad = ((r.right - r.left).min(r.bottom - r.top) as f32) * 0.5 - stroke_w * 0.5;
        let dashes = 18;
        let step = std::f32::consts::TAU / dashes as f32;
        for i in 0..dashes {
            let a0 = i as f32 * step;
            let a1 = a0 + step * 0.48;
            target.DrawLine(
                D2D_POINT_2F {
                    x: cx + a0.cos() * rad,
                    y: cy + a0.sin() * rad,
                },
                D2D_POINT_2F {
                    x: cx + a1.cos() * rad,
                    y: cy + a1.sin() * rad,
                },
                brush,
                stroke_w,
                None,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn stroke_arc_ring(
        &self,
        cx: f32,
        cy: f32,
        rad: f32,
        start_rad: f32,
        sweep_rad: f32,
        colorref: u32,
        alpha: f32,
        stroke_w: f32,
    ) {
        let (Some(target), Some(brush)) = (self.target.as_ref(), self.set_brush(colorref, alpha))
        else {
            return;
        };
        if sweep_rad.abs() <= 0.001 || rad <= 0.5 {
            return;
        }
        let segments = ((sweep_rad.abs() / std::f32::consts::TAU) * 48.0)
            .ceil()
            .max(4.0) as usize;
        let step = sweep_rad / segments as f32;
        for i in 0..segments {
            let a0 = start_rad + i as f32 * step;
            let a1 = start_rad + (i + 1) as f32 * step;
            target.DrawLine(
                D2D_POINT_2F {
                    x: cx + a0.cos() * rad,
                    y: cy + a0.sin() * rad,
                },
                D2D_POINT_2F {
                    x: cx + a1.cos() * rad,
                    y: cy + a1.sin() * rad,
                },
                brush,
                stroke_w,
                None,
            );
        }
    }

    pub unsafe fn fill_circle(&self, cx: f32, cy: f32, rad: f32, colorref: u32, alpha: f32) {
        let (Some(target), Some(brush)) = (self.target.as_ref(), self.set_brush(colorref, alpha))
        else {
            return;
        };
        let ell = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: rad,
            radiusY: rad,
        };
        target.FillEllipse(&ell, brush);
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn draw_line(
        &self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        colorref: u32,
        alpha: f32,
        stroke_w: f32,
    ) {
        let (Some(target), Some(brush)) = (self.target.as_ref(), self.set_brush(colorref, alpha))
        else {
            return;
        };
        target.DrawLine(
            D2D_POINT_2F { x: x1, y: y1 },
            D2D_POINT_2F { x: x2, y: y2 },
            brush,
            stroke_w,
            None,
        );
    }

    #[allow(dead_code)]
    pub unsafe fn draw_text(
        &self,
        text: &str,
        r: RECT,
        colorref: u32,
        alpha: f32,
        style: TextStyle,
        align: TextAlign,
    ) {
        self.draw_text_scaled(text, r, colorref, alpha, style, align, 1.0);
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn draw_text_scaled(
        &self,
        text: &str,
        r: RECT,
        colorref: u32,
        alpha: f32,
        style: TextStyle,
        align: TextAlign,
        dpi_scale: f32,
    ) {
        let (Some(target), Some(brush)) = (self.target.as_ref(), self.set_brush(colorref, alpha))
        else {
            return;
        };
        let base_fmt = match style {
            TextStyle::Caption => &self.fmt_caption,
            TextStyle::Body => &self.fmt_body,
            TextStyle::BodySemiBold => &self.fmt_body_bold,
            TextStyle::Title => &self.fmt_title,
            TextStyle::Heading => &self.fmt_heading,
            TextStyle::Clock => &self.fmt_clock,
        };
        let _ = base_fmt.SetTextAlignment(match align {
            TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
            TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
        });
        let _ = base_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);

        let wide: Vec<u16> = text.encode_utf16().collect();
        if (dpi_scale - 1.0).abs() > 0.05 {
            let base_sz = match style {
                TextStyle::Caption => 12.0,
                TextStyle::Body => 13.5,
                TextStyle::BodySemiBold => 13.5,
                TextStyle::Title => 18.0,
                TextStyle::Heading => 22.0,
                TextStyle::Clock => 46.0,
            };
            let weight = match style {
                TextStyle::BodySemiBold | TextStyle::Title | TextStyle::Clock => {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                }
                TextStyle::Heading => DWRITE_FONT_WEIGHT_BOLD,
                _ => DWRITE_FONT_WEIGHT_NORMAL,
            };
            if let Ok(fmt) = self.dwrite_factory.CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                base_sz * dpi_scale,
                w!("en-us"),
            ) {
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = fmt.SetTextAlignment(match align {
                    TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                    TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                });
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if let Ok(sign) = self.dwrite_factory.CreateEllipsisTrimmingSign(&fmt) {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = fmt.SetTrimming(&trim, &sign);
                }
                target.DrawText(
                    &wide,
                    &fmt,
                    &rect_to_d2d(r),
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    Default::default(),
                );
                return;
            }
        }
        let _ = DWRITE_PARAGRAPH_ALIGNMENT_NEAR;
        target.DrawText(
            &wide,
            base_fmt,
            &rect_to_d2d(r),
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            Default::default(),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn draw_text_sized(
        &self,
        text: &str,
        r: RECT,
        colorref: u32,
        alpha: f32,
        size_px: f32,
        light_weight: bool,
        align: TextAlign,
    ) {
        let (Some(target), Some(brush)) = (self.target.as_ref(), self.set_brush(colorref, alpha))
        else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        let weight = if light_weight {
            windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT(300)
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        if let Ok(fmt) = self.dwrite_factory.CreateTextFormat(
            w!("Segoe UI Variable Display"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size_px.max(9.0),
            w!("en-us"),
        ) {
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = fmt.SetTextAlignment(match align {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            if let Ok(sign) = self.dwrite_factory.CreateEllipsisTrimmingSign(&fmt) {
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = fmt.SetTrimming(&trim, &sign);
            }
            target.DrawText(
                &wide,
                &fmt,
                &rect_to_d2d(r),
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                Default::default(),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn draw_text_wrapped(
        &self,
        text: &str,
        r: RECT,
        colorref: u32,
        alpha: f32,
        style: TextStyle,
        align: TextAlign,
        dpi_scale: f32,
    ) {
        let (Some(target), Some(brush)) = (self.target.as_ref(), self.set_brush(colorref, alpha))
        else {
            return;
        };
        let base_sz = match style {
            TextStyle::Caption => 12.0,
            TextStyle::Body => 13.5,
            TextStyle::BodySemiBold => 13.5,
            TextStyle::Title => 18.0,
            TextStyle::Heading => 22.0,
            TextStyle::Clock => 46.0,
        };
        let weight = match style {
            TextStyle::BodySemiBold | TextStyle::Title | TextStyle::Clock => {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            }
            TextStyle::Heading => DWRITE_FONT_WEIGHT_BOLD,
            _ => DWRITE_FONT_WEIGHT_NORMAL,
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        if let Ok(fmt) = self.dwrite_factory.CreateTextFormat(
            w!("Segoe UI Variable Text"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            base_sz * dpi_scale.max(1.0),
            w!("en-us"),
        ) {
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            let _ = fmt.SetTextAlignment(match align {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            target.DrawText(
                &wide,
                &fmt,
                &rect_to_d2d(r),
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                Default::default(),
            );
        }
    }

    pub unsafe fn draw_bgra_bitmap(
        &mut self,
        cache_key: u64,
        w: u32,
        h: u32,
        bgra: &[u8],
        dest: RECT,
        alpha: f32,
    ) {
        let Some(target) = self.target.as_ref() else {
            return;
        };
        if !self.bitmaps.contains_key(&cache_key) {
            if self.bitmaps.len() >= 128 {
                self.bitmaps.clear();
            }
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            if let Ok(bmp) = target.CreateBitmap(
                D2D_SIZE_U {
                    width: w,
                    height: h,
                },
                Some(bgra.as_ptr() as *const core::ffi::c_void),
                w * 4,
                &props,
            ) {
                self.bitmaps.insert(cache_key, bmp);
            }
        }
        if let Some(bmp) = self.bitmaps.get(&cache_key) {
            target.DrawBitmap(
                bmp,
                Some(&rect_to_d2d(dest)),
                alpha,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn draw_bgra_bitmap_cropped(
        &mut self,
        cache_key: u64,
        w: u32,
        h: u32,
        bgra: &[u8],
        src: D2D_RECT_F,
        dest: D2D_RECT_F,
        alpha: f32,
    ) {
        let Some(target) = self.target.as_ref() else {
            return;
        };
        if !self.bitmaps.contains_key(&cache_key) {
            if self.bitmaps.len() >= 128 {
                self.bitmaps.clear();
            }
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            if let Ok(bmp) = target.CreateBitmap(
                D2D_SIZE_U {
                    width: w,
                    height: h,
                },
                Some(bgra.as_ptr() as *const core::ffi::c_void),
                w * 4,
                &props,
            ) {
                self.bitmaps.insert(cache_key, bmp);
            }
        }
        if let Some(bmp) = self.bitmaps.get(&cache_key) {
            target.DrawBitmap(
                bmp,
                Some(&dest),
                alpha,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                Some(&src),
            );
        }
    }

    pub unsafe fn draw_brand_wordmark_cropped(&mut self, dest: D2D_RECT_F, alpha: f32) {
        let Some((w, h, bgra)) = brand_image_pixels(BrandImage::WordmarkDark) else {
            return;
        };
        // Exact visible artwork bounds inside 2718x780 (3x of 906x260 SVG) scaled to decoded (w, h)
        let sx = *w as f32 / 2718.0;
        let sy = *h as f32 / 780.0;
        let src = D2D_RECT_F {
            left: 103.5 * sx,
            top: 137.1 * sy,
            right: (103.5 + 2508.0) * sx,
            bottom: (137.1 + 489.0) * sy,
        };
        self.draw_bgra_bitmap_cropped(0x5645_4C03, *w, *h, bgra, src, dest, alpha);
    }

    #[allow(dead_code)]
    pub unsafe fn draw_google_g_icon(&self, r: RECT, alpha: f32, dpi_scale: f32) {
        let cx = (r.left + r.right) as f32 * 0.5;
        let cy = (r.top + r.bottom) as f32 * 0.5;
        let rad = ((r.right - r.left).min(r.bottom - r.top) as f32 * 0.36).max(6.0);
        let sw = (2.8 * dpi_scale).max(2.0);
        // 4 Google brand arcs approximated cleanly with Direct2D lines/arcs
        let Some(target) = self.target.as_ref() else {
            return;
        };
        let seg = |a0_deg: f32, a1_deg: f32, cr: u32| {
            let Some(brush) = self.set_brush(cr, alpha) else {
                return;
            };
            let steps = 8;
            for i in 0..steps {
                let t0 = (a0_deg + (a1_deg - a0_deg) * (i as f32 / steps as f32)).to_radians();
                let t1 =
                    (a0_deg + (a1_deg - a0_deg) * ((i + 1) as f32 / steps as f32)).to_radians();
                target.DrawLine(
                    D2D_POINT_2F {
                        x: cx + t0.cos() * rad,
                        y: cy + t0.sin() * rad,
                    },
                    D2D_POINT_2F {
                        x: cx + t1.cos() * rad,
                        y: cy + t1.sin() * rad,
                    },
                    brush,
                    sw,
                    None,
                );
            }
        };
        // Red top-left, Yellow bottom-left, Green bottom-right, Blue right + crossbar
        seg(-145.0, -35.0, 0x003543EA); // #EA4335 in BGR
        seg(145.0, 215.0, 0x0005BCFB); // #FBBC05 in BGR
        seg(35.0, 145.0, 0x0053A834); // #34A853 in BGR
        seg(-5.0, 40.0, 0x00F48542); // #4285F4 in BGR
        if let Some(blue) = self.set_brush(0x00F48542, alpha) {
            target.DrawLine(
                D2D_POINT_2F { x: cx, y: cy },
                D2D_POINT_2F {
                    x: cx + rad * 1.02,
                    y: cy,
                },
                blue,
                sw,
                None,
            );
        }
    }

    pub unsafe fn draw_brand_image(&mut self, img: BrandImage, bounds: RECT, alpha: f32) {
        let Some((w, h, bgra)) = brand_image_pixels(img) else {
            return;
        };
        let bw = (bounds.right - bounds.left).max(1) as f32;
        let bh = (bounds.bottom - bounds.top).max(1) as f32;
        let scale = (bw / *w as f32).min(bh / *h as f32);
        let dw = ((*w as f32 * scale).round() as i32).max(1);
        let dh = ((*h as f32 * scale).round() as i32).max(1);
        let dx = bounds.left + ((bounds.right - bounds.left) - dw) / 2;
        let dy = bounds.top + ((bounds.bottom - bounds.top) - dh) / 2;
        let dest = RECT {
            left: dx,
            top: dy,
            right: dx + dw,
            bottom: dy + dh,
        };
        let key = match img {
            BrandImage::AppIcon => 0x5645_4C01,
            BrandImage::Symbol => 0x5645_4C02,
            BrandImage::WordmarkDark => 0x5645_4C03,
            BrandImage::SymbolLight => 0x5645_4C04,
            BrandImage::WordmarkLight => 0x5645_4C05,
        };
        self.draw_bgra_bitmap(key, *w, *h, bgra, dest, alpha);
    }

    pub unsafe fn draw_icon(
        &self,
        icon: VectorIcon,
        r: RECT,
        colorref: u32,
        alpha: f32,
        dpi_scale: f32,
    ) {
        let (Some(target), Some(brush)) = (self.target.as_ref(), self.set_brush(colorref, alpha))
        else {
            return;
        };
        let cx = (r.left + r.right) as f32 * 0.5;
        let cy = (r.top + r.bottom) as f32 * 0.5;
        let s = dpi_scale;
        let sw = (1.5 * s).max(1.2);
        let p = |dx: f32, dy: f32| D2D_POINT_2F {
            x: cx + dx * s,
            y: cy + dy * s,
        };

        match icon {
            VectorIcon::Back => {
                target.DrawLine(p(-5.0, 0.0), p(5.0, 0.0), brush, sw, None);
                target.DrawLine(p(-5.0, 0.0), p(-0.5, -4.5), brush, sw, None);
                target.DrawLine(p(-5.0, 0.0), p(-0.5, 4.5), brush, sw, None);
            }
            VectorIcon::Forward => {
                target.DrawLine(p(-5.0, 0.0), p(5.0, 0.0), brush, sw, None);
                target.DrawLine(p(5.0, 0.0), p(0.5, -4.5), brush, sw, None);
                target.DrawLine(p(5.0, 0.0), p(0.5, 4.5), brush, sw, None);
            }
            VectorIcon::Reload => {
                let rad = 5.2 * s;
                let ell = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: rad,
                    radiusY: rad,
                };
                target.DrawEllipse(&ell, brush, sw, None);
                target.DrawLine(p(3.5, -4.5), p(5.8, -1.5), brush, sw, None);
                target.DrawLine(p(2.2, -1.5), p(5.8, -1.5), brush, sw, None);
            }
            VectorIcon::Stop | VectorIcon::Close => {
                let d = if icon == VectorIcon::Close { 4.2 } else { 4.5 };
                target.DrawLine(p(-d, -d), p(d, d), brush, sw, None);
                target.DrawLine(p(d, -d), p(-d, d), brush, sw, None);
            }
            VectorIcon::Plus => {
                target.DrawLine(p(-4.5, 0.0), p(4.5, 0.0), brush, sw, None);
                target.DrawLine(p(0.0, -4.5), p(0.0, 4.5), brush, sw, None);
            }
            VectorIcon::ChevronLeft => {
                target.DrawLine(p(2.0, -4.5), p(-2.5, 0.0), brush, sw, None);
                target.DrawLine(p(-2.5, 0.0), p(2.0, 4.5), brush, sw, None);
            }
            VectorIcon::ChevronRight => {
                target.DrawLine(p(-2.0, -4.5), p(2.5, 0.0), brush, sw, None);
                target.DrawLine(p(2.5, 0.0), p(-2.0, 4.5), brush, sw, None);
            }
            VectorIcon::Lock => {
                let body = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 4.0 * s,
                        top: cy - 1.0 * s,
                        right: cx + 4.0 * s,
                        bottom: cy + 5.0 * s,
                    },
                    radiusX: 1.5 * s,
                    radiusY: 1.5 * s,
                };
                target.DrawRoundedRectangle(&body, brush, sw, None);
                let shackle = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: cx,
                        y: cy - 2.5 * s,
                    },
                    radiusX: 2.5 * s,
                    radiusY: 2.8 * s,
                };
                target.DrawEllipse(&shackle, brush, sw, None);
            }
            VectorIcon::Globe => {
                let ell = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: 5.2 * s,
                    radiusY: 5.2 * s,
                };
                target.DrawEllipse(&ell, brush, sw, None);
                target.DrawLine(p(-5.0, 0.0), p(5.0, 0.0), brush, sw * 0.8, None);
                let inner = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: 2.3 * s,
                    radiusY: 5.2 * s,
                };
                target.DrawEllipse(&inner, brush, sw * 0.8, None);
            }
            VectorIcon::Shield => {
                target.DrawLine(p(0.0, -5.8), p(5.0, -3.6), brush, sw, None);
                target.DrawLine(p(5.0, -3.6), p(4.5, 1.4), brush, sw, None);
                target.DrawLine(p(4.5, 1.4), p(0.0, 6.0), brush, sw, None);
                target.DrawLine(p(0.0, 6.0), p(-4.5, 1.4), brush, sw, None);
                target.DrawLine(p(-4.5, 1.4), p(-5.0, -3.6), brush, sw, None);
                target.DrawLine(p(-5.0, -3.6), p(0.0, -5.8), brush, sw, None);
            }
            VectorIcon::Star | VectorIcon::StarFilled => {
                let pts = [
                    p(0.0, -5.8),
                    p(1.7, -1.8),
                    p(5.8, -1.3),
                    p(2.6, 1.5),
                    p(3.6, 5.6),
                    p(0.0, 3.4),
                    p(-3.6, 5.6),
                    p(-2.6, 1.5),
                    p(-5.8, -1.3),
                    p(-1.7, -1.8),
                ];
                for i in 0..pts.len() {
                    let a = pts[i];
                    let b = pts[(i + 1) % pts.len()];
                    target.DrawLine(a, b, brush, sw, None);
                }
                if icon == VectorIcon::StarFilled {
                    let ell = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: cx, y: cy },
                        radiusX: 2.2 * s,
                        radiusY: 2.2 * s,
                    };
                    target.FillEllipse(&ell, brush);
                }
            }
            VectorIcon::Downloads => {
                target.DrawLine(p(0.0, -5.0), p(0.0, 3.0), brush, sw, None);
                target.DrawLine(p(-3.5, -0.5), p(0.0, 3.2), brush, sw, None);
                target.DrawLine(p(3.5, -0.5), p(0.0, 3.2), brush, sw, None);
                target.DrawLine(p(-5.0, 5.5), p(5.0, 5.5), brush, sw, None);
            }
            VectorIcon::DevTools => {
                target.DrawLine(p(-2.2, -3.5), p(-5.5, 0.0), brush, sw, None);
                target.DrawLine(p(-5.5, 0.0), p(-2.2, 3.5), brush, sw, None);
                target.DrawLine(p(2.2, -3.5), p(5.5, 0.0), brush, sw, None);
                target.DrawLine(p(5.5, 0.0), p(2.2, 3.5), brush, sw, None);
                target.DrawLine(p(1.0, -4.5), p(-1.0, 4.5), brush, sw, None);
            }
            VectorIcon::TaskManager => {
                let box_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 5.5 * s,
                        top: cy - 4.5 * s,
                        right: cx + 5.5 * s,
                        bottom: cy + 4.5 * s,
                    },
                    radiusX: 1.5 * s,
                    radiusY: 1.5 * s,
                };
                target.DrawRoundedRectangle(&box_rr, brush, sw, None);
                target.DrawLine(p(-4.0, 1.0), p(-1.5, 1.0), brush, sw, None);
                target.DrawLine(p(-1.5, 1.0), p(0.0, -2.5), brush, sw, None);
                target.DrawLine(p(0.0, -2.5), p(1.8, 2.5), brush, sw, None);
                target.DrawLine(p(1.8, 2.5), p(4.0, 0.0), brush, sw, None);
            }
            VectorIcon::Profile => {
                let head = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: cx,
                        y: cy - 2.2 * s,
                    },
                    radiusX: 2.3 * s,
                    radiusY: 2.3 * s,
                };
                target.DrawEllipse(&head, brush, sw, None);
                let body = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 4.5 * s,
                        top: cy + 1.5 * s,
                        right: cx + 4.5 * s,
                        bottom: cy + 5.5 * s,
                    },
                    radiusX: 2.0 * s,
                    radiusY: 2.0 * s,
                };
                target.DrawRoundedRectangle(&body, brush, sw, None);
            }
            VectorIcon::Fullscreen => {
                target.DrawLine(p(-5.0, -2.0), p(-5.0, -5.0), brush, sw, None);
                target.DrawLine(p(-5.0, -5.0), p(-2.0, -5.0), brush, sw, None);
                target.DrawLine(p(2.0, -5.0), p(5.0, -5.0), brush, sw, None);
                target.DrawLine(p(5.0, -5.0), p(5.0, -2.0), brush, sw, None);
                target.DrawLine(p(-5.0, 2.0), p(-5.0, 5.0), brush, sw, None);
                target.DrawLine(p(-5.0, 5.0), p(-2.0, 5.0), brush, sw, None);
                target.DrawLine(p(2.0, 5.0), p(5.0, 5.0), brush, sw, None);
                target.DrawLine(p(5.0, 5.0), p(5.0, 2.0), brush, sw, None);
            }
            VectorIcon::Settings => {
                let outer = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: 4.5 * s,
                    radiusY: 4.5 * s,
                };
                target.DrawEllipse(&outer, brush, sw, None);
                let inner = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: 1.6 * s,
                    radiusY: 1.6 * s,
                };
                target.DrawEllipse(&inner, brush, sw, None);
            }
            VectorIcon::Menu => {
                for dy in [-3.5f32, 0.0, 3.5] {
                    let ell = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: cx,
                            y: cy + dy * s,
                        },
                        radiusX: 1.1 * s,
                        radiusY: 1.1 * s,
                    };
                    target.FillEllipse(&ell, brush);
                }
            }
            VectorIcon::Search => {
                let ell = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: cx - 1.2 * s,
                        y: cy - 1.2 * s,
                    },
                    radiusX: 4.0 * s,
                    radiusY: 4.0 * s,
                };
                target.DrawEllipse(&ell, brush, sw, None);
                target.DrawLine(p(1.8, 1.8), p(5.2, 5.2), brush, sw, None);
            }
            VectorIcon::Sidebar => {
                let box_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 5.5 * s,
                        top: cy - 4.5 * s,
                        right: cx + 5.5 * s,
                        bottom: cy + 4.5 * s,
                    },
                    radiusX: 1.5 * s,
                    radiusY: 1.5 * s,
                };
                target.DrawRoundedRectangle(&box_rr, brush, sw, None);
                target.DrawLine(p(-1.8, -4.5), p(-1.8, 4.5), brush, sw, None);
            }
            VectorIcon::Pin => {
                target.DrawLine(p(-3.0, -4.0), p(3.0, -4.0), brush, sw, None);
                target.DrawLine(p(0.0, -4.0), p(0.0, 5.0), brush, sw, None);
                target.DrawLine(p(-4.0, 1.0), p(4.0, 1.0), brush, sw, None);
            }
            VectorIcon::Mute => {
                target.DrawLine(p(-4.5, -2.0), p(-2.0, -2.0), brush, sw, None);
                target.DrawLine(p(-2.0, -2.0), p(1.5, -5.0), brush, sw, None);
                target.DrawLine(p(1.5, -5.0), p(1.5, 5.0), brush, sw, None);
                target.DrawLine(p(1.5, 5.0), p(-2.0, 2.0), brush, sw, None);
                target.DrawLine(p(-2.0, 2.0), p(-4.5, 2.0), brush, sw, None);
                target.DrawLine(p(-4.5, 2.0), p(-4.5, -2.0), brush, sw, None);
                target.DrawLine(p(3.2, -2.0), p(5.8, 2.0), brush, sw, None);
                target.DrawLine(p(5.8, -2.0), p(3.2, 2.0), brush, sw, None);
            }
            VectorIcon::Minimize => {
                target.DrawLine(p(-5.0, 0.0), p(5.0, 0.0), brush, sw * 0.9, None);
            }
            VectorIcon::Maximize => {
                let box_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 4.5 * s,
                        top: cy - 4.5 * s,
                        right: cx + 4.5 * s,
                        bottom: cy + 4.5 * s,
                    },
                    radiusX: 1.0 * s,
                    radiusY: 1.0 * s,
                };
                target.DrawRoundedRectangle(&box_rr, brush, sw * 0.9, None);
            }
            VectorIcon::Restore => {
                let front = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 4.5 * s,
                        top: cy - 2.5 * s,
                        right: cx + 2.5 * s,
                        bottom: cy + 4.5 * s,
                    },
                    radiusX: 1.0 * s,
                    radiusY: 1.0 * s,
                };
                target.DrawRoundedRectangle(&front, brush, sw * 0.9, None);
                target.DrawLine(p(-2.5, -4.5), p(4.5, -4.5), brush, sw * 0.9, None);
                target.DrawLine(p(4.5, -4.5), p(4.5, 2.5), brush, sw * 0.9, None);
            }
            VectorIcon::History => {
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - 5.5 * s,
                        top: cy - 5.5 * s,
                        right: cx + 5.5 * s,
                        bottom: cy + 5.5 * s,
                    },
                    radiusX: 5.5 * s,
                    radiusY: 5.5 * s,
                };
                target.DrawRoundedRectangle(&rr, brush, sw * 0.9, None);
                target.DrawLine(p(0.0, -3.0), p(0.0, 0.5), brush, sw * 0.9, None);
                target.DrawLine(p(0.0, 0.5), p(2.8, 2.0), brush, sw * 0.9, None);
            }
            VectorIcon::Sliders => {
                for (yy, kx) in [(-3.5, -2.0), (0.0, 2.5), (3.5, -1.0)] {
                    target.DrawLine(p(-5.5, yy), p(5.5, yy), brush, sw * 0.85, None);
                    let kr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: cx + (kx - 1.5) * s,
                            top: cy + (yy - 1.5) * s,
                            right: cx + (kx + 1.5) * s,
                            bottom: cy + (yy + 1.5) * s,
                        },
                        radiusX: 1.5 * s,
                        radiusY: 1.5 * s,
                    };
                    target.FillRoundedRectangle(&kr, brush);
                }
            }
            VectorIcon::ArrowRight => {
                target.DrawLine(p(-5.0, 0.0), p(5.0, 0.0), brush, sw, None);
                target.DrawLine(p(1.0, -4.0), p(5.0, 0.0), brush, sw, None);
                target.DrawLine(p(1.0, 4.0), p(5.0, 0.0), brush, sw, None);
            }
            VectorIcon::Home => {
                target.DrawLine(p(-5.6, 0.2), p(0.0, -5.0), brush, sw, None);
                target.DrawLine(p(0.0, -5.0), p(5.6, 0.2), brush, sw, None);
                target.DrawLine(p(-4.0, -1.0), p(-4.0, 5.0), brush, sw, None);
                target.DrawLine(p(4.0, -1.0), p(4.0, 5.0), brush, sw, None);
                target.DrawLine(p(-4.0, 5.0), p(-1.5, 5.0), brush, sw, None);
                target.DrawLine(p(1.5, 5.0), p(4.0, 5.0), brush, sw, None);
                target.DrawLine(p(-1.5, 5.0), p(-1.5, 1.5), brush, sw, None);
                target.DrawLine(p(-1.5, 1.5), p(1.5, 1.5), brush, sw, None);
                target.DrawLine(p(1.5, 1.5), p(1.5, 5.0), brush, sw, None);
            }
            VectorIcon::ChevronUp => {
                target.DrawLine(p(-3.5, 1.5), p(0.0, -2.0), brush, sw * 0.9, None);
                target.DrawLine(p(0.0, -2.0), p(3.5, 1.5), brush, sw * 0.9, None);
            }
            VectorIcon::ChevronDown => {
                target.DrawLine(p(-3.5, -1.5), p(0.0, 2.0), brush, sw * 0.9, None);
                target.DrawLine(p(0.0, 2.0), p(3.5, -1.5), brush, sw * 0.9, None);
            }
            VectorIcon::Checkmark => {
                target.DrawLine(p(-4.5, 0.2), p(-1.2, 3.6), brush, sw * 1.1, None);
                target.DrawLine(p(-1.2, 3.6), p(4.8, -3.4), brush, sw * 1.1, None);
            }
            VectorIcon::Pause => {
                target.DrawLine(p(-2.3, -4.0), p(-2.3, 4.0), brush, sw * 1.25, None);
                target.DrawLine(p(2.3, -4.0), p(2.3, 4.0), brush, sw * 1.25, None);
            }
            VectorIcon::Play => {
                target.DrawLine(p(-2.5, -4.2), p(4.0, 0.0), brush, sw, None);
                target.DrawLine(p(4.0, 0.0), p(-2.5, 4.2), brush, sw, None);
                target.DrawLine(p(-2.5, 4.2), p(-2.5, -4.2), brush, sw, None);
            }
            VectorIcon::Folder => {
                target.DrawLine(p(-5.5, -4.0), p(-1.2, -4.0), brush, sw * 0.9, None);
                target.DrawLine(p(-1.2, -4.0), p(0.2, -2.5), brush, sw * 0.9, None);
                target.DrawLine(p(0.2, -2.5), p(5.5, -2.5), brush, sw * 0.9, None);
                target.DrawLine(p(5.5, -2.5), p(5.5, 4.2), brush, sw * 0.9, None);
                target.DrawLine(p(5.5, 4.2), p(-5.5, 4.2), brush, sw * 0.9, None);
                target.DrawLine(p(-5.5, 4.2), p(-5.5, -4.0), brush, sw * 0.9, None);
            }
        }
    }
}
