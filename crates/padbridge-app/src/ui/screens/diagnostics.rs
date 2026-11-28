use padbridge_ffi::{Rect, TextAlign};
use padbridge_xinput::shm::SHARED_MEMORY_NAME;

use crate::ui::components::{BadgeStyle, ButtonVariant, UiCtx};
use crate::ui::state::{AppState, UiAction};
use crate::ui::theme;

pub fn draw(ctx: &mut UiCtx<'_, '_>, state: &AppState) {
    let w = ctx.canvas.width();
    let x = theme::PAD_X;
    let cw = w - theme::PAD_X * 2;
    let y = theme::CONTENT_TOP;

    ctx.page_header(
        x,
        y,
        cw - 190,
        "Diagnostics & Telemetry Policy",
        "Inspect runtime health, local Shared Memory slot heartbeats, and detected DirectInput devices.",
    );

    ctx.button(
        Rect::new(x + cw - 156, y + 8, 156, 36),
        "Copy Diagnostics",
        ButtonVariant::Secondary,
        UiAction::CopyDiagnostics,
    );

    draw_runtime_card(ctx, state, Rect::new(x, y + 64, cw, 146));
    draw_shm_slots_card(ctx, state, Rect::new(x, y + 220, cw, 168));
    draw_dinput_devices_card(ctx, state, Rect::new(x, y + 398, cw, 128));
}

fn draw_runtime_card(ctx: &mut UiCtx<'_, '_>, state: &AppState, card: Rect) {
    ctx.surface_card(card);
    let col_w = (card.w - 36) / 4;
    let base_x = card.x + 18;
    let metrics = [
        (
            "APP VERSION",
            format!("v{}", env!("CARGO_PKG_VERSION")),
            theme::ON_SURFACE,
        ),
        (
            "DIRECTINPUT",
            if state.dinput_available {
                "Available".to_string()
            } else {
                "Unavailable".to_string()
            },
            if state.dinput_available {
                theme::ON_SUCCESS_CONTAINER
            } else {
                theme::ON_ERROR_CONTAINER
            },
        ),
        (
            "POLL RATE",
            format!("{} Hz", state.poll_rate.hz()),
            theme::PRIMARY,
        ),
        (
            "PROXY DLLS",
            "x64 + x86 Local".to_string(),
            theme::ON_SURFACE,
        ),
    ];

    for (i, (label, val, color)) in metrics.iter().enumerate() {
        let mx = base_x + i as i32 * col_w;
        ctx.canvas.draw_text(
            Rect::new(mx, card.y + 14, col_w - 10, 16),
            label,
            10,
            true,
            theme::ON_SURFACE_MUTED,
            TextAlign::Left,
        );
        ctx.canvas.draw_text(
            Rect::new(mx, card.y + 32, col_w - 10, 22),
            val,
            15,
            true,
            *color,
            TextAlign::Left,
        );
    }

    ctx.divider(card.x + 18, card.y + 62, card.w - 36);

    let profiles_str = format!("Profiles Dir: {}", state.profiles_dir.display());
    let log_str = format!("Log File:     {}", state.log_path.display());
    ctx.canvas.draw_mono_text(
        Rect::new(base_x, card.y + 68, card.w - 36, 18),
        &profiles_str,
        11,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Left,
    );
    ctx.canvas.draw_mono_text(
        Rect::new(base_x, card.y + 88, card.w - 36, 18),
        &log_str,
        11,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Left,
    );

    ctx.alert_bar(
        Rect::new(base_x, card.y + 112, card.w - 36, 32),
        "Privacy Policy: Zero telemetry, zero network requests, zero Windows Registry edits, zero kernel drivers.",
        BadgeStyle::Success,
        None,
    );
}

fn draw_shm_slots_card(ctx: &mut UiCtx<'_, '_>, state: &AppState, card: Rect) {
    ctx.surface_card(card);
    ctx.canvas.draw_text(
        Rect::new(card.x + 18, card.y + 12, 260, 22),
        "Shared Memory Slots",
        14,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );
    ctx.mono_badge(
        Rect::new(card.x + card.w - 252, card.y + 12, 234, 22),
        SHARED_MEMORY_NAME,
    );
    ctx.divider(card.x + 1, card.y + 42, card.w - 2);

    let row_h = 30;
    for (idx, slot) in state.telemetry.slots.iter().enumerate() {
        let ry = card.y + 44 + idx as i32 * row_h;
        let slot_lbl = format!("Slot {}", idx + 1);
        let dev_lbl = if slot.connected && !slot.device_name.is_empty() {
            slot.device_name.clone()
        } else {
            "Unassigned".to_string()
        };
        let pkt_lbl = format!(
            "pkt #{:<8}  rumble=({},{})",
            slot.packet_number, slot.rumble_left, slot.rumble_right
        );

        ctx.canvas.draw_mono_text(
            Rect::new(card.x + 18, ry, 72, row_h),
            &slot_lbl,
            12,
            true,
            theme::ON_SURFACE,
            TextAlign::Left,
        );
        ctx.canvas.draw_text(
            Rect::new(card.x + 96, ry, 250, row_h),
            &dev_lbl,
            12,
            false,
            if slot.connected {
                theme::ON_SURFACE
            } else {
                theme::ON_SURFACE_MUTED
            },
            TextAlign::Left,
        );
        ctx.canvas.draw_mono_text(
            Rect::new(card.x + 360, ry, 290, row_h),
            &pkt_lbl,
            11,
            false,
            theme::ON_SURFACE_VARIANT,
            TextAlign::Left,
        );

        let (badge_txt, badge_style, badge_w) = if slot.proxy_active {
            ("Heartbeat OK (In-Game)", BadgeStyle::Success, 178)
        } else if slot.connected {
            ("Connected", BadgeStyle::Primary, 98)
        } else {
            ("Idle", BadgeStyle::Neutral, 64)
        };
        ctx.badge_pill(
            Rect::new(card.x + card.w - 18 - badge_w, ry + 5, badge_w, 22),
            badge_txt,
            badge_style,
            true,
        );

        if idx + 1 < state.telemetry.slots.len() {
            ctx.divider(card.x + 18, ry + row_h - 1, card.w - 36);
        }
    }
}

fn draw_dinput_devices_card(ctx: &mut UiCtx<'_, '_>, state: &AppState, card: Rect) {
    ctx.surface_card(card);
    ctx.section_header(
        card.x + 18,
        card.y + 10,
        "Detected DirectInput Devices",
        Some(state.devices.len()),
    );
    ctx.divider(card.x + 1, card.y + 40, card.w - 2);

    if state.devices.is_empty() {
        ctx.canvas.draw_text(
            Rect::new(card.x + 18, card.y + 56, card.w - 36, 24),
            "No DirectInput controllers currently attached.",
            13,
            false,
            theme::ON_SURFACE_MUTED,
            TextAlign::Center,
        );
        return;
    }

    let row_h = 28;
    for (idx, dev) in state.devices.iter().take(3).enumerate() {
        let ry = card.y + 44 + idx as i32 * row_h;
        ctx.canvas.draw_text(
            Rect::new(card.x + 18, ry, 220, row_h),
            &dev.name,
            12,
            true,
            theme::ON_SURFACE,
            TextAlign::Left,
        );
        ctx.canvas.draw_mono_text(
            Rect::new(card.x + 246, ry, 140, row_h),
            &format!("VID:{:04X} PID:{:04X}", dev.vid, dev.pid),
            11,
            false,
            theme::ON_SURFACE_VARIANT,
            TextAlign::Left,
        );
        ctx.canvas.draw_mono_text(
            Rect::new(card.x + 394, ry, card.w - 520, row_h),
            &dev.guid,
            11,
            false,
            theme::ON_SURFACE_MUTED,
            TextAlign::Left,
        );
        ctx.badge_pill(
            Rect::new(card.x + card.w - 114, ry + 3, 96, 22),
            "Connected",
            BadgeStyle::Success,
            true,
        );
        if idx + 1 < state.devices.len().min(3) {
            ctx.divider(card.x + 18, ry + row_h - 1, card.w - 36);
        }
    }
}
