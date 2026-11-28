use padbridge_ffi::{Canvas, Color, Rect, TextAlign};

use crate::ui::state::UiAction;
use crate::ui::theme;

#[allow(dead_code)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Warning,
    Danger,
    Ghost,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BadgeStyle {
    Success,
    Warning,
    Error,
    Primary,
    Neutral,
}

pub struct UiCtx<'a, 'b> {
    pub canvas: &'b mut Canvas<'a>,
    pub hit_regions: &'b mut Vec<(Rect, UiAction)>,
    pub hover: Option<(i32, i32)>,
}

impl<'a, 'b> UiCtx<'a, 'b> {
    pub fn is_hovered(&self, rect: Rect) -> bool {
        self.hover.is_some_and(|(hx, hy)| rect.contains(hx, hy))
    }

    pub fn register_hit(&mut self, rect: Rect, action: UiAction) {
        self.hit_regions.push((rect, action));
    }

    pub fn card(&mut self, rect: Rect, fill: Color, border: Color, radius: i32) {
        self.canvas
            .draw_round_rect(rect, radius, Some(fill), Some((border, 1)));
    }

    pub fn surface_card(&mut self, rect: Rect) {
        self.card(
            rect,
            theme::SURFACE_CONTAINER,
            theme::OUTLINE_VARIANT,
            theme::RADIUS_CARD,
        );
    }

    pub fn low_card(&mut self, rect: Rect) {
        self.card(
            rect,
            theme::SURFACE_LOW,
            theme::OUTLINE_SUBTLE,
            theme::RADIUS_SUBCARD,
        );
    }

    pub fn divider(&mut self, x: i32, y: i32, w: i32) {
        self.canvas
            .draw_line(x, y, x + w, y, theme::OUTLINE_SUBTLE, 1);
    }

    pub fn button(&mut self, rect: Rect, label: &str, variant: ButtonVariant, action: UiAction) {
        let hovered = self.is_hovered(rect);
        let (fill, border, fg, bold) = match variant {
            ButtonVariant::Primary => (
                if hovered {
                    theme::PRIMARY_HOVER
                } else {
                    theme::PRIMARY
                },
                theme::PRIMARY,
                theme::ON_PRIMARY,
                true,
            ),
            ButtonVariant::Secondary => (
                if hovered {
                    theme::SURFACE_HIGH_HOVER
                } else {
                    theme::SURFACE_HIGH
                },
                theme::OUTLINE_VARIANT,
                theme::ON_SURFACE,
                false,
            ),
            ButtonVariant::Warning => (
                theme::WARNING_CONTAINER,
                theme::WARNING,
                theme::ON_WARNING_CONTAINER,
                true,
            ),
            ButtonVariant::Danger => (
                theme::ERROR_CONTAINER,
                theme::ERROR_BORDER,
                theme::ON_ERROR_CONTAINER,
                true,
            ),
            ButtonVariant::Ghost => (
                if hovered {
                    theme::SURFACE_HIGH
                } else {
                    theme::SURFACE_CONTAINER
                },
                if hovered {
                    theme::OUTLINE_VARIANT
                } else {
                    theme::SURFACE_CONTAINER
                },
                theme::ON_SURFACE_VARIANT,
                false,
            ),
        };
        self.canvas
            .draw_round_rect(rect, theme::RADIUS_BTN, Some(fill), Some((border, 1)));
        self.canvas
            .draw_text(rect, label, 13, bold, fg, TextAlign::Center);
        self.register_hit(rect, action);
    }

    pub fn badge_pill(&mut self, rect: Rect, label: &str, style: BadgeStyle, dot: bool) {
        let (bg, fg, dot_color) = badge_colors(style);
        let radius = rect.h.min(24);
        self.canvas
            .draw_round_rect(rect, radius, Some(bg), Some((bg, 1)));
        if dot {
            let dot_size = 7;
            let dx = rect.x + 10;
            let dy = rect.y + (rect.h - dot_size) / 2;
            self.canvas
                .draw_ellipse(Rect::new(dx, dy, dot_size, dot_size), Some(dot_color), None);
            let text_rect = Rect::new(dx + 12, rect.y, rect.w - 22, rect.h);
            self.canvas
                .draw_text(text_rect, label, 12, true, fg, TextAlign::Left);
        } else {
            self.canvas
                .draw_text(rect, label, 12, true, fg, TextAlign::Center);
        }
    }

    pub fn mono_badge(&mut self, rect: Rect, label: &str) {
        self.canvas.draw_round_rect(
            rect,
            theme::RADIUS_BADGE,
            Some(theme::SURFACE_HIGH),
            Some((theme::OUTLINE_SUBTLE, 1)),
        );
        self.canvas.draw_mono_text(
            rect,
            label,
            11,
            false,
            theme::ON_SURFACE_VARIANT,
            TextAlign::Center,
        );
    }

    pub fn numeric_badge(&mut self, x: i32, y: i32, count: usize) {
        let text = count.to_string();
        let w = (16 + text.len() as i32 * 7).max(24);
        let rect = Rect::new(x, y, w, 22);
        self.canvas.draw_round_rect(
            rect,
            14,
            Some(theme::SURFACE_HIGH),
            Some((theme::OUTLINE_SUBTLE, 1)),
        );
        self.canvas.draw_text(
            rect,
            &text,
            12,
            true,
            theme::ON_SURFACE_VARIANT,
            TextAlign::Center,
        );
    }

    pub fn toggle_switch(&mut self, x: i32, y: i32, on: bool, action: UiAction) {
        let track = Rect::new(x, y, 44, 24);
        let bg = if on {
            theme::SUCCESS
        } else {
            theme::SURFACE_HIGHEST
        };
        let border = if self.is_hovered(track) {
            theme::PRIMARY
        } else if on {
            theme::SUCCESS
        } else {
            theme::OUTLINE_VARIANT
        };
        self.canvas
            .draw_round_rect(track, 24, Some(bg), Some((border, 1)));
        let knob_x = if on { x + 23 } else { x + 3 };
        self.canvas.draw_ellipse(
            Rect::new(knob_x, y + 3, 18, 18),
            Some(theme::KNOB_WHITE),
            None,
        );
        self.register_hit(track, action);
    }

    pub fn icon_box(&mut self, rect: Rect, glyph: &str, bg: Color, fg: Color) {
        self.canvas
            .draw_round_rect(rect, 10, Some(bg), Some((theme::OUTLINE_SUBTLE, 1)));
        self.canvas
            .draw_text(rect, glyph, 15, true, fg, TextAlign::Center);
    }

    pub fn page_header(&mut self, x: i32, y: i32, w: i32, title: &str, subtitle: &str) {
        self.canvas.draw_text(
            Rect::new(x, y, w, 30),
            title,
            24,
            true,
            theme::ON_SURFACE,
            TextAlign::Left,
        );
        if !subtitle.is_empty() {
            self.canvas.draw_text(
                Rect::new(x, y + 32, w, 20),
                subtitle,
                13,
                false,
                theme::ON_SURFACE_VARIANT,
                TextAlign::Left,
            );
        }
    }

    pub fn section_header(&mut self, x: i32, y: i32, title: &str, count: Option<usize>) {
        let title_w = (title.len() as i32 * 9 + 14).clamp(90, 320);
        self.canvas.draw_text(
            Rect::new(x, y, title_w, 24),
            title,
            15,
            true,
            theme::ON_SURFACE,
            TextAlign::Left,
        );
        if let Some(n) = count {
            self.numeric_badge(x + title_w + 4, y + 1, n);
        }
    }

    pub fn alert_bar(
        &mut self,
        rect: Rect,
        message: &str,
        style: BadgeStyle,
        dismiss: Option<UiAction>,
    ) {
        let (bg, fg, border) = match style {
            BadgeStyle::Warning => (
                theme::WARNING_CONTAINER,
                theme::ON_WARNING_CONTAINER,
                theme::WARNING,
            ),
            BadgeStyle::Success => (
                theme::SUCCESS_CONTAINER,
                theme::ON_SUCCESS_CONTAINER,
                theme::SUCCESS,
            ),
            BadgeStyle::Error => (
                theme::ERROR_CONTAINER,
                theme::ON_ERROR_CONTAINER,
                theme::ERROR_BORDER,
            ),
            _ => (
                theme::SURFACE_CONTAINER,
                theme::ON_SURFACE_VARIANT,
                theme::OUTLINE_VARIANT,
            ),
        };
        self.canvas
            .draw_round_rect(rect, theme::RADIUS_SUBCARD, Some(bg), Some((border, 1)));
        let text_w = if dismiss.is_some() {
            rect.w - 56
        } else {
            rect.w - 28
        };
        self.canvas.draw_text(
            Rect::new(rect.x + 14, rect.y, text_w, rect.h),
            message,
            13,
            false,
            fg,
            TextAlign::Left,
        );
        if let Some(action) = dismiss {
            let close_rect = Rect::new(rect.x + rect.w - 32, rect.y + (rect.h - 24) / 2, 24, 24);
            self.button(close_rect, "X", ButtonVariant::Ghost, action);
        }
    }

    pub fn stepper_row(
        &mut self,
        rect: Rect,
        label: &str,
        value_text: &str,
        dec_action: UiAction,
        inc_action: UiAction,
    ) {
        let right_x = rect.x + rect.w;
        self.canvas.draw_text(
            Rect::new(rect.x, rect.y, rect.w - 138, rect.h),
            label,
            13,
            false,
            theme::ON_SURFACE_VARIANT,
            TextAlign::Left,
        );
        let dec_rect = Rect::new(right_x - 130, rect.y + 3, 28, rect.h - 6);
        let val_rect = Rect::new(right_x - 98, rect.y, 66, rect.h);
        let inc_rect = Rect::new(right_x - 28, rect.y + 3, 28, rect.h - 6);
        self.button(dec_rect, "-", ButtonVariant::Secondary, dec_action);
        self.canvas.draw_mono_text(
            val_rect,
            value_text,
            12,
            true,
            theme::ON_SURFACE,
            TextAlign::Center,
        );
        self.button(inc_rect, "+", ButtonVariant::Secondary, inc_action);
    }
}

fn badge_colors(style: BadgeStyle) -> (Color, Color, Color) {
    match style {
        BadgeStyle::Success => (
            theme::SUCCESS_CONTAINER,
            theme::ON_SUCCESS_CONTAINER,
            theme::ON_SUCCESS_CONTAINER,
        ),
        BadgeStyle::Warning => (
            theme::WARNING_CONTAINER,
            theme::ON_WARNING_CONTAINER,
            theme::ON_WARNING_CONTAINER,
        ),
        BadgeStyle::Error => (
            theme::ERROR_CONTAINER,
            theme::ON_ERROR_CONTAINER,
            theme::ON_ERROR_CONTAINER,
        ),
        BadgeStyle::Primary => (theme::PRIMARY_CONTAINER, theme::PRIMARY, theme::PRIMARY),
        BadgeStyle::Neutral => (
            theme::SURFACE_HIGH,
            theme::ON_SURFACE_VARIANT,
            theme::OUTLINE,
        ),
    }
}
