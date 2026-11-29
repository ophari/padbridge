use padbridge_core::state::DeviceStatus;
use padbridge_ffi::{Rect, TextAlign};

use crate::ui::components::{BadgeStyle, ButtonVariant, UiCtx};
use crate::ui::state::{AppState, ScreenTab, UiAction};
use crate::ui::theme;

pub fn draw_header(ctx: &mut UiCtx<'_, '_>, state: &AppState) {
    let w = ctx.canvas.width();
    ctx.canvas
        .fill_rect(Rect::new(0, 0, w, theme::HEADER_H), theme::SURFACE_LOW);
    ctx.canvas.draw_line(
        0,
        theme::HEADER_H - 1,
        w,
        theme::HEADER_H - 1,
        theme::OUTLINE_VARIANT,
        1,
    );

    // Brand mark + title + status badge (left)
    let logo_rect = Rect::new(24, 14, 36, 36);
    if !ctx.canvas.draw_app_icon(logo_rect) {
        ctx.canvas
            .draw_round_rect(logo_rect, 10, Some(theme::PRIMARY), None);
        ctx.canvas.draw_text(
            logo_rect,
            "PB",
            13,
            true,
            theme::ON_PRIMARY,
            TextAlign::Center,
        );
    }
    ctx.canvas.draw_text(
        Rect::new(68, 18, 96, 28),
        "PadBridge",
        17,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );

    let has_connected = state
        .devices
        .iter()
        .any(|d| d.status == DeviceStatus::Connected);
    let (pill_label, pill_w, pill_style) = if !state.dinput_available || !state.mapper_running {
        ("Controller not detected", 162, BadgeStyle::Error)
    } else if has_connected {
        ("Ready to play", 112, BadgeStyle::Success)
    } else {
        ("Plug in controller", 132, BadgeStyle::Neutral)
    };
    ctx.badge_pill(Rect::new(166, 20, pill_w, 24), pill_label, pill_style, true);

    // Centered segmented tab navigation sized dynamically from ScreenTab::ALL
    let tab_widths: Vec<i32> = ScreenTab::ALL
        .iter()
        .map(|tab| (tab.label().len() as i32 * 8 + 26).max(84))
        .collect();
    let gaps = (ScreenTab::ALL.len().saturating_sub(1)) as i32;
    let total_tabs_w: i32 = tab_widths.iter().sum::<i32>() + gaps + 8;
    let nav_x = ((w - total_tabs_w) / 2).max(278);
    let nav_rect = Rect::new(nav_x, 12, total_tabs_w, 40);
    ctx.canvas.draw_round_rect(
        nav_rect,
        12,
        Some(theme::SURFACE_CONTAINER),
        Some((theme::OUTLINE_VARIANT, 1)),
    );

    let mut cx = nav_x + 4;
    for (tab, tw) in ScreenTab::ALL.iter().zip(tab_widths.iter()) {
        let item_rect = Rect::new(cx, 16, *tw, 32);
        let active = state.tab == *tab
            || (*tab == ScreenTab::Devices
                && matches!(state.tab, ScreenTab::Calibrate | ScreenTab::Mapping));
        let hovered = ctx.is_hovered(item_rect);
        if active {
            ctx.canvas
                .draw_round_rect(item_rect, 8, Some(theme::PRIMARY), None);
            ctx.canvas.draw_text(
                item_rect,
                tab.label(),
                13,
                true,
                theme::ON_PRIMARY,
                TextAlign::Center,
            );
        } else {
            if hovered {
                ctx.canvas
                    .draw_round_rect(item_rect, 8, Some(theme::SURFACE_HIGH), None);
            }
            ctx.canvas.draw_text(
                item_rect,
                tab.label(),
                13,
                false,
                if hovered {
                    theme::ON_SURFACE
                } else {
                    theme::ON_SURFACE_VARIANT
                },
                TextAlign::Center,
            );
        }
        ctx.register_hit(item_rect, UiAction::SelectTab(*tab));
        cx += *tw + 1;
    }

    // Right utility action: Hide to Tray
    ctx.button(
        Rect::new(w - 134, 15, 110, 34),
        "Hide to Tray",
        ButtonVariant::Secondary,
        UiAction::HideToTray,
    );
}

pub fn draw_footer(ctx: &mut UiCtx<'_, '_>, state: &AppState) {
    let w = ctx.canvas.width();
    let h = ctx.canvas.height();
    let y = h - theme::FOOTER_H;

    ctx.canvas
        .fill_rect(Rect::new(0, y, w, theme::FOOTER_H), theme::SURFACE_LOW);
    ctx.canvas.draw_line(0, y, w, y, theme::OUTLINE_VARIANT, 1);

    let has_connected = state
        .devices
        .iter()
        .any(|d| d.status == DeviceStatus::Connected);

    let (dot_color, left_text) = if !state.dinput_available || !state.mapper_running {
        (theme::ERROR, "Controller not detected")
    } else if has_connected {
        (theme::SUCCESS, "Ready to play")
    } else {
        (theme::OUTLINE, "Plug in your controller")
    };
    ctx.canvas
        .draw_ellipse(Rect::new(24, y + 16, 8, 8), Some(dot_color), None);

    ctx.canvas.draw_text(
        Rect::new(38, y, 260, theme::FOOTER_H),
        left_text,
        12,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Left,
    );

    ctx.canvas.draw_text(
        Rect::new(310, y, w - 334, theme::FOOTER_H),
        &state.status_message,
        12,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Right,
    );
}
