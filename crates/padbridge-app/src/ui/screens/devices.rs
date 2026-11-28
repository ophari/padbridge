use padbridge_core::state::DeviceInfo;
use padbridge_ffi::{Rect, TextAlign};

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
        cw - 320,
        "Connected Controllers",
        "Manage detected USB DirectInput gamepads and toggle active virtual XInput slots.",
    );

    ctx.button(
        Rect::new(x + cw - 296, y + 8, 140, 36),
        "Refresh Devices",
        ButtonVariant::Secondary,
        UiAction::RefreshDevices,
    );
    ctx.button(
        Rect::new(x + cw - 146, y + 8, 146, 36),
        "Guided Calibrate",
        ButtonVariant::Primary,
        UiAction::StartWizard,
    );

    draw_summary_cards(ctx, state, x, y + 68, cw);

    let list_hdr_y = y + 174;
    ctx.section_header(
        x,
        list_hdr_y,
        "Detected Hardware",
        Some(state.devices.len()),
    );
    ctx.canvas.draw_text(
        Rect::new(x + cw - 360, list_hdr_y + 2, 360, 20),
        "Click a controller to select it for calibration & mapping",
        12,
        false,
        theme::ON_SURFACE_MUTED,
        TextAlign::Right,
    );

    draw_device_list(ctx, state, x, list_hdr_y + 36, cw);
}

fn draw_summary_cards(ctx: &mut UiCtx<'_, '_>, state: &AppState, x: i32, y: i32, cw: i32) {
    let gap = 16;
    let card_w = (cw - gap * 2) / 3;
    let card_h = 86;

    // Card 1: Output Engine
    let c1 = Rect::new(x, y, card_w, card_h);
    ctx.surface_card(c1);
    ctx.canvas.draw_text(
        Rect::new(c1.x + 18, c1.y + 14, c1.w - 36, 18),
        "OUTPUT ENGINE",
        11,
        true,
        theme::ON_SURFACE_MUTED,
        TextAlign::Left,
    );
    ctx.canvas.draw_text(
        Rect::new(c1.x + 18, c1.y + 34, c1.w - 110, 24),
        "XInput Proxy DLL",
        16,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );
    ctx.badge_pill(
        Rect::new(c1.x + c1.w - 92, c1.y + 34, 74, 22),
        "Vanilla",
        BadgeStyle::Success,
        false,
    );
    ctx.canvas.draw_text(
        Rect::new(c1.x + 18, c1.y + 60, c1.w - 36, 16),
        "Zero kernel drivers · Per-game local DLL",
        12,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Left,
    );

    // Card 2: Active Virtual Slots & Poll Rate
    let c2 = Rect::new(x + card_w + gap, y, card_w, card_h);
    ctx.surface_card(c2);
    ctx.canvas.draw_text(
        Rect::new(c2.x + 18, c2.y + 14, c2.w - 36, 18),
        "ACTIVE VIRTUAL SLOTS",
        11,
        true,
        theme::ON_SURFACE_MUTED,
        TextAlign::Left,
    );
    let active_count = state
        .devices
        .len()
        .min(4)
        .saturating_sub(state.disabled_slots.len());
    let slots_text = format!("{active_count} of 4 Slots");
    ctx.canvas.draw_text(
        Rect::new(c2.x + 18, c2.y + 34, c2.w - 110, 24),
        &slots_text,
        16,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );
    let hz_label = format!("{} Hz", state.poll_rate.hz());
    ctx.button(
        Rect::new(c2.x + c2.w - 86, c2.y + 30, 68, 28),
        &hz_label,
        ButtonVariant::Secondary,
        UiAction::CyclePollRate,
    );
    ctx.canvas.draw_text(
        Rect::new(c2.x + 18, c2.y + 60, c2.w - 36, 16),
        "Click poll rate to cycle 125 / 250 / 500 / 1000 Hz",
        12,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Left,
    );

    // Card 3: Mapper Service
    let c3 = Rect::new(x + (card_w + gap) * 2, y, cw - (card_w + gap) * 2, card_h);
    ctx.surface_card(c3);
    ctx.canvas.draw_text(
        Rect::new(c3.x + 18, c3.y + 14, c3.w - 36, 18),
        "BACKGROUND MAPPER",
        11,
        true,
        theme::ON_SURFACE_MUTED,
        TextAlign::Left,
    );
    let (mapper_label, mapper_style) = if state.mapper_running {
        ("Running", BadgeStyle::Success)
    } else {
        ("Stopped", BadgeStyle::Neutral)
    };
    ctx.badge_pill(
        Rect::new(c3.x + 18, c3.y + 34, 88, 24),
        mapper_label,
        mapper_style,
        true,
    );
    ctx.toggle_switch(
        c3.x + c3.w - 62,
        c3.y + 34,
        state.mapper_running,
        UiAction::ToggleMapper,
    );
    ctx.canvas.draw_text(
        Rect::new(c3.x + 18, c3.y + 60, c3.w - 36, 16),
        "Streams controller input to Shared Memory",
        12,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Left,
    );
}

fn draw_device_list(ctx: &mut UiCtx<'_, '_>, state: &AppState, x: i32, y: i32, cw: i32) {
    if state.devices.is_empty() {
        let empty = Rect::new(x, y, cw, 118);
        ctx.surface_card(empty);
        ctx.canvas.draw_text(
            Rect::new(empty.x + 24, empty.y + 30, empty.w - 48, 26),
            "No DirectInput gamepads detected",
            16,
            true,
            theme::ON_SURFACE,
            TextAlign::Center,
        );
        ctx.canvas.draw_text(
            Rect::new(empty.x + 24, empty.y + 62, empty.w - 48, 22),
            "Connect a USB controller and click Refresh Devices above.",
            13,
            false,
            theme::ON_SURFACE_VARIANT,
            TextAlign::Center,
        );
        return;
    }

    let row_h = 80;
    let gap = 12;
    for (idx, dev) in state.devices.iter().take(4).enumerate() {
        let card = Rect::new(x, y + idx as i32 * (row_h + gap), cw, row_h);
        draw_device_card(ctx, state, idx, dev, card);
    }
}

fn draw_device_card(
    ctx: &mut UiCtx<'_, '_>,
    state: &AppState,
    idx: usize,
    dev: &DeviceInfo,
    card: Rect,
) {
    let selected = idx == state.selected_device;
    let enabled = !state.disabled_slots.contains(&idx);
    let border = if selected {
        theme::PRIMARY
    } else if ctx.is_hovered(card) {
        theme::OUTLINE
    } else {
        theme::OUTLINE_VARIANT
    };
    ctx.card(card, theme::SURFACE_CONTAINER, border, theme::RADIUS_CARD);
    ctx.register_hit(card, UiAction::SelectDevice(idx));

    // Left slot icon box
    let icon_rect = Rect::new(card.x + 18, card.y + 18, 44, 44);
    let (icon_bg, icon_fg) = if selected {
        (theme::PRIMARY_CONTAINER, theme::PRIMARY)
    } else {
        (theme::SURFACE_HIGH, theme::ON_SURFACE_VARIANT)
    };
    ctx.icon_box(icon_rect, &format!("P{}", idx + 1), icon_bg, icon_fg);

    // Top row: Name + VID:PID mono badge + Slot badge
    let text_x = card.x + 76;
    let name_w = (dev.name.len() as i32 * 9).clamp(120, 280);
    ctx.canvas.draw_text(
        Rect::new(text_x, card.y + 16, name_w, 24),
        &dev.name,
        15,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );

    let vid_pid = format!("VID:{:04X} PID:{:04X}", dev.vid, dev.pid);
    let badge_x = text_x + name_w + 10;
    ctx.mono_badge(Rect::new(badge_x, card.y + 18, 134, 22), &vid_pid);

    let (slot_text, slot_style) = if enabled {
        (format!("Slot {} · Xbox 360", idx + 1), BadgeStyle::Success)
    } else {
        ("Paused".to_string(), BadgeStyle::Neutral)
    };
    ctx.badge_pill(
        Rect::new(badge_x + 144, card.y + 17, 136, 24),
        &slot_text,
        slot_style,
        true,
    );

    // Bottom row: capabilities + selection tag
    let caps = format!(
        "{} buttons · {} axes · {} POV · Polling {} Hz{}",
        dev.button_count,
        dev.axis_count,
        dev.pov_count,
        state.poll_rate.hz(),
        if selected {
            " · Active for Calibration"
        } else {
            ""
        }
    );
    ctx.canvas.draw_text(
        Rect::new(text_x, card.y + 44, card.w - 190, 20),
        &caps,
        12,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Left,
    );

    // Right side: Toggle Switch (registered AFTER card hit so click hits switch first)
    ctx.toggle_switch(
        card.x + card.w - 66,
        card.y + 28,
        enabled,
        UiAction::ToggleDeviceSlot(idx),
    );
}
