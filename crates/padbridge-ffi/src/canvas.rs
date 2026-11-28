use std::marker::PhantomData;

use crate::raw::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreatePen, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteObject, DrawTextW, Ellipse, FW_BOLD, FW_NORMAL,
    FW_SEMIBOLD, FillRect, GetStockObject, HDC, HGDIOBJ, LineTo, MoveToEx, NULL_BRUSH,
    OUT_DEFAULT_PRECIS, POINT, PS_SOLID, Polygon, RECT, RoundRect, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT, rgb, to_wide_null,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    const fn to_colorref(self) -> u32 {
        rgb(self.r, self.g, self.b)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < (self.x + self.w) && py >= self.y && py < (self.y + self.h)
    }

    const fn to_win32(self) -> RECT {
        RECT {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

struct OwnedGdiObject(HGDIOBJ);

impl Drop for OwnedGdiObject {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is an owned GDI handle created for this draw call and no longer selected into any DC.
            unsafe {
                DeleteObject(self.0);
            }
        }
    }
}

struct SelectedGdiObject {
    hdc: HDC,
    previous: HGDIOBJ,
}

impl SelectedGdiObject {
    /// # Safety
    ///
    /// `hdc` must be a valid DC and `obj` must be a valid compatible GDI object that outlives this guard.
    unsafe fn select(hdc: HDC, obj: HGDIOBJ) -> Self {
        // SAFETY: Caller guarantees `hdc` and `obj` are valid; `SelectObject` returns the previous object.
        let previous = unsafe { SelectObject(hdc, obj) };
        Self { hdc, previous }
    }
}

impl Drop for SelectedGdiObject {
    fn drop(&mut self) {
        if !self.previous.is_null() {
            // SAFETY: Restores the original GDI object before the temporary object is deleted.
            unsafe {
                SelectObject(self.hdc, self.previous);
            }
        }
    }
}

pub struct Canvas<'a> {
    hdc: HDC,
    width: i32,
    height: i32,
    _marker: PhantomData<&'a mut ()>,
}

impl<'a> Canvas<'a> {
    /// # Safety
    ///
    /// `hdc` must be a valid GDI device context for the duration of `'a`.
    pub(crate) unsafe fn new(hdc: HDC, width: i32, height: i32) -> Self {
        Self {
            hdc,
            width,
            height,
            _marker: PhantomData,
        }
    }

    pub const fn width(&self) -> i32 {
        self.width
    }

    pub const fn height(&self) -> i32 {
        self.height
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        // SAFETY: `CreateSolidBrush` creates a temporary brush deleted when `_brush` drops.
        let brush = OwnedGdiObject(unsafe { CreateSolidBrush(color.to_colorref()) });
        if brush.0.is_null() {
            return;
        }
        let win_rect = rect.to_win32();
        // SAFETY: `self.hdc` and `brush.0` are valid for this call.
        unsafe {
            FillRect(self.hdc, &win_rect, brush.0);
        }
    }

    pub fn draw_round_rect(
        &mut self,
        rect: Rect,
        radius: i32,
        fill: Option<Color>,
        stroke: Option<(Color, i32)>,
    ) {
        let owned_brush = fill.map(|c| {
            // SAFETY: Creates an owned solid brush cleaned up on drop.
            OwnedGdiObject(unsafe { CreateSolidBrush(c.to_colorref()) })
        });
        let brush_handle = match &owned_brush {
            Some(b) if !b.0.is_null() => b.0,
            // SAFETY: `GetStockObject(NULL_BRUSH)` returns a static stock handle that must not be deleted.
            _ => unsafe { GetStockObject(NULL_BRUSH) },
        };

        let owned_pen = stroke.map(|(c, w)| {
            // SAFETY: Creates an owned solid pen cleaned up on drop.
            OwnedGdiObject(unsafe { CreatePen(PS_SOLID, w.max(1), c.to_colorref()) })
        });
        let pen_handle = match &owned_pen {
            Some(p) if !p.0.is_null() => p.0,
            _ => {
                let fallback = OwnedGdiObject(
                    // SAFETY: Creates a 1px pen matching the fill or neutral border, deleted on drop.
                    unsafe {
                        CreatePen(
                            PS_SOLID,
                            1,
                            fill.unwrap_or(Color::new(0, 0, 0)).to_colorref(),
                        )
                    },
                );
                let _guard_b = unsafe { SelectedGdiObject::select(self.hdc, brush_handle) };
                let _guard_p = unsafe { SelectedGdiObject::select(self.hdc, fallback.0) };
                // SAFETY: `self.hdc` has valid brush and pen selected for `RoundRect`.
                unsafe {
                    RoundRect(
                        self.hdc,
                        rect.x,
                        rect.y,
                        rect.x + rect.w,
                        rect.y + rect.h,
                        radius,
                        radius,
                    );
                }
                return;
            }
        };

        // SAFETY: Both handles outlive `_guard_b` and `_guard_p` because guards are declared after `owned_*`.
        let _guard_b = unsafe { SelectedGdiObject::select(self.hdc, brush_handle) };
        let _guard_p = unsafe { SelectedGdiObject::select(self.hdc, pen_handle) };
        // SAFETY: `self.hdc` is valid for the current paint pass.
        unsafe {
            RoundRect(
                self.hdc,
                rect.x,
                rect.y,
                rect.x + rect.w,
                rect.y + rect.h,
                radius,
                radius,
            );
        }
    }

    pub fn draw_ellipse(&mut self, rect: Rect, fill: Option<Color>, stroke: Option<(Color, i32)>) {
        let owned_brush = fill.map(|c| {
            // SAFETY: Creates an owned solid brush cleaned up on drop.
            OwnedGdiObject(unsafe { CreateSolidBrush(c.to_colorref()) })
        });
        let brush_handle = match &owned_brush {
            Some(b) if !b.0.is_null() => b.0,
            // SAFETY: Stock `NULL_BRUSH` is never deleted.
            _ => unsafe { GetStockObject(NULL_BRUSH) },
        };

        let fallback_pen = stroke.is_none().then(|| {
            // SAFETY: Temporary pen matching fill color, deleted on drop.
            OwnedGdiObject(unsafe {
                CreatePen(
                    PS_SOLID,
                    1,
                    fill.unwrap_or(Color::new(0, 0, 0)).to_colorref(),
                )
            })
        });
        let owned_pen = stroke.map(|(c, w)| {
            // SAFETY: Temporary stroke pen, deleted on drop.
            OwnedGdiObject(unsafe { CreatePen(PS_SOLID, w.max(1), c.to_colorref()) })
        });
        let pen_handle = owned_pen
            .as_ref()
            .or(fallback_pen.as_ref())
            .map(|p| p.0)
            .unwrap_or(std::ptr::null_mut());

        // SAFETY: Guards restore prior DC objects before owned GDI handles drop.
        let _guard_b = unsafe { SelectedGdiObject::select(self.hdc, brush_handle) };
        let _guard_p = unsafe { SelectedGdiObject::select(self.hdc, pen_handle) };
        // SAFETY: `self.hdc` is valid for the current paint pass.
        unsafe {
            Ellipse(self.hdc, rect.x, rect.y, rect.x + rect.w, rect.y + rect.h);
        }
    }

    pub fn draw_polygon(
        &mut self,
        points: &[(i32, i32)],
        fill: Option<Color>,
        stroke: Option<(Color, i32)>,
    ) {
        if points.len() < 3 {
            return;
        }
        let win_pts: Vec<POINT> = points.iter().map(|&(x, y)| POINT { x, y }).collect();
        let owned_brush = fill.map(|c| {
            // SAFETY: Creates an owned solid brush cleaned up on drop.
            OwnedGdiObject(unsafe { CreateSolidBrush(c.to_colorref()) })
        });
        let brush_handle = match &owned_brush {
            Some(b) if !b.0.is_null() => b.0,
            // SAFETY: Stock `NULL_BRUSH` is never deleted.
            _ => unsafe { GetStockObject(NULL_BRUSH) },
        };
        let fallback_pen = stroke.is_none().then(|| {
            // SAFETY: Temporary pen matching fill color, deleted on drop.
            OwnedGdiObject(unsafe {
                CreatePen(
                    PS_SOLID,
                    1,
                    fill.unwrap_or(Color::new(0, 0, 0)).to_colorref(),
                )
            })
        });
        let owned_pen = stroke.map(|(c, w)| {
            // SAFETY: Temporary stroke pen, deleted on drop.
            OwnedGdiObject(unsafe { CreatePen(PS_SOLID, w.max(1), c.to_colorref()) })
        });
        let pen_handle = owned_pen
            .as_ref()
            .or(fallback_pen.as_ref())
            .map(|p| p.0)
            .unwrap_or(std::ptr::null_mut());

        // SAFETY: Guards restore prior DC objects before owned GDI handles drop.
        let _guard_b = unsafe { SelectedGdiObject::select(self.hdc, brush_handle) };
        let _guard_p = unsafe { SelectedGdiObject::select(self.hdc, pen_handle) };
        // SAFETY: `self.hdc` and `win_pts` are valid for the duration of `Polygon`.
        unsafe {
            Polygon(self.hdc, win_pts.as_ptr(), win_pts.len() as i32);
        }
    }

    pub fn draw_line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, color: Color, width: i32) {
        // SAFETY: Creates a temporary pen deleted on drop.
        let pen = OwnedGdiObject(unsafe { CreatePen(PS_SOLID, width.max(1), color.to_colorref()) });
        if pen.0.is_null() {
            return;
        }
        // SAFETY: Guard restores previous pen before `pen` drops.
        let _guard = unsafe { SelectedGdiObject::select(self.hdc, pen.0) };
        // SAFETY: `self.hdc` is valid for drawing.
        unsafe {
            MoveToEx(self.hdc, x1, y1, std::ptr::null_mut());
            LineTo(self.hdc, x2, y2);
        }
    }

    pub fn draw_text(
        &mut self,
        rect: Rect,
        text: &str,
        size: i32,
        bold: bool,
        color: Color,
        align: TextAlign,
    ) {
        self.draw_text_internal(rect, text, "Segoe UI", size, bold, color, align, false);
    }

    pub fn draw_mono_text(
        &mut self,
        rect: Rect,
        text: &str,
        size: i32,
        bold: bool,
        color: Color,
        align: TextAlign,
    ) {
        self.draw_text_internal(rect, text, "Consolas", size, bold, color, align, false);
    }

    pub fn draw_text_wrapped(
        &mut self,
        rect: Rect,
        text: &str,
        size: i32,
        bold: bool,
        color: Color,
        align: TextAlign,
    ) {
        self.draw_text_internal(rect, text, "Segoe UI", size, bold, color, align, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_internal(
        &mut self,
        rect: Rect,
        text: &str,
        face_name: &str,
        size: i32,
        bold: bool,
        color: Color,
        align: TextAlign,
        wrapped: bool,
    ) {
        let face = to_wide_null(face_name);
        let weight = if bold {
            FW_BOLD
        } else if size >= 15 {
            FW_SEMIBOLD
        } else {
            FW_NORMAL
        };
        // SAFETY: `CreateFontW` creates a temporary font deleted when `_font` drops.
        let font = OwnedGdiObject(unsafe {
            CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                DEFAULT_PITCH,
                face.as_ptr(),
            )
        });
        if font.0.is_null() {
            return;
        }

        // SAFETY: `_guard` restores the previous font before `font` is dropped.
        let _guard = unsafe { SelectedGdiObject::select(self.hdc, font.0) };
        let wide: Vec<u16> = text.encode_utf16().collect();
        if wide.is_empty() {
            return;
        }

        let mut flags = DT_NOPREFIX
            | match align {
                TextAlign::Left => DT_LEFT,
                TextAlign::Center => DT_CENTER,
                TextAlign::Right => DT_RIGHT,
            };
        if wrapped {
            flags |= DT_WORDBREAK;
        } else {
            flags |= DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
        }

        let mut win_rect = rect.to_win32();
        // SAFETY: `self.hdc` and `wide` buffer are valid for the duration of `DrawTextW`.
        unsafe {
            SetBkMode(self.hdc, TRANSPARENT);
            SetTextColor(self.hdc, color.to_colorref());
            DrawTextW(
                self.hdc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut win_rect,
                flags,
            );
        }
    }
}
