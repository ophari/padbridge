use padbridge_core::state::{DeviceInfo, DeviceStatus};
use padbridge_ffi::{Rect, TextAlign};

use crate::ui::components::{BadgeStyle, ButtonVariant, UiCtx};
use crate::ui::gamepad;
use crate::ui::state::{AppState, UiAction};
use crate::ui::theme;

pub fn draw(ctx: &mut UiCtx<'_, '_>, state: &AppState) {
    let w = ctx.canvas.width();
    let h = ctx.canvas.height();
    let x = theme::PAD_X;
    let cw = w - theme::PAD_X * 2;
    let y = theme::CONTENT_TOP;

    let connected_count = state
        .devices
        .iter()
        .filter(|d| d.status == DeviceStatus::Connected)
        .count();

    let (title, subtitle) = if connected_count > 0 {
        ("Stik Terhubung", "Stik lo terhubung, siap main.")
    } else {
        (
            "Colok Stik Lo",
            "Sambungkan stik USB, nanti langsung kedetek.",
        )
    };

    ctx.page_header(x, y, cw - 340, title, subtitle);

    ctx.button(
        Rect::new(x + cw - 332, y + 8, 128, 36),
        "Cari Ulang",
        ButtonVariant::Secondary,
        UiAction::RefreshDevices,
    );
    ctx.button(
        Rect::new(x + cw - 194, y + 8, 194, 36),
        "Stik ngaco? Perbaiki",
        ButtonVariant::Primary,
        UiAction::StartWizard,
    );

    draw_status_banner(ctx, state, connected_count, x, y + 58, cw);

    let list_hdr_y = y + 122;
    ctx.section_header(x, list_hdr_y, "Daftar Stik", Some(state.devices.len()));
    let after_list_y = draw_device_list(ctx, state, x, list_hdr_y + 30, cw);

    // Live interactive gamepad preview right on the main screen so users can test buttons immediately
    if !state.devices.is_empty() {
        let avail_h = h - theme::FOOTER_H - 14 - after_list_y;
        if avail_h >= 240 {
            gamepad::draw_interactive_gamepad(ctx, state, Rect::new(x, after_list_y, cw, avail_h));
        }
    }
}

fn draw_status_banner(
    ctx: &mut UiCtx<'_, '_>,
    state: &AppState,
    connected_count: usize,
    x: i32,
    y: i32,
    cw: i32,
) {
    let banner = Rect::new(x, y, cw, 52);
    ctx.surface_card(banner);

    let (headline, badge_label, badge_style) = if !state.dinput_available {
        ("Stik tidak terdeteksi", "Kendala", BadgeStyle::Error)
    } else if connected_count > 0 {
        (
            "Stik terhubung — siap main",
            "Siap Main",
            BadgeStyle::Success,
        )
    } else {
        (
            "Colok stik lo untuk mulai main",
            "Menunggu",
            BadgeStyle::Neutral,
        )
    };

    ctx.canvas.draw_text(
        Rect::new(banner.x + 20, banner.y + 12, banner.w - 160, 28),
        headline,
        15,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );
    ctx.badge_pill(
        Rect::new(banner.x + banner.w - 122, banner.y + 14, 102, 24),
        badge_label,
        badge_style,
        true,
    );
}

fn draw_device_list(ctx: &mut UiCtx<'_, '_>, state: &AppState, x: i32, y: i32, cw: i32) -> i32 {
    if state.devices.is_empty() {
        let empty = Rect::new(x, y, cw, 118);
        ctx.surface_card(empty);
        ctx.canvas.draw_text(
            Rect::new(empty.x + 24, empty.y + 30, empty.w - 48, 26),
            "Belum ada stik yang terpasang",
            16,
            true,
            theme::ON_SURFACE,
            TextAlign::Center,
        );
        ctx.canvas.draw_text(
            Rect::new(empty.x + 24, empty.y + 62, empty.w - 48, 22),
            "Colok stik USB ke komputer, lalu klik Cari Ulang bila belum muncul.",
            13,
            false,
            theme::ON_SURFACE_VARIANT,
            TextAlign::Center,
        );
        return y + 130;
    }

    let count = state.devices.len().min(4);
    let cols = if count == 1 { 1 } else { 2 };
    let gap = 12;
    let card_w = (cw - gap * (cols - 1)) / cols;
    let card_h = 62;

    for (idx, dev) in state.devices.iter().take(4).enumerate() {
        let col = (idx as i32) % cols;
        let row = (idx as i32) / cols;
        let card = Rect::new(
            x + col * (card_w + gap),
            y + row * (card_h + gap),
            card_w,
            card_h,
        );
        draw_device_card(ctx, state, idx, dev, card);
    }

    let rows = (count as i32 + cols - 1) / cols;
    y + rows * card_h + rows * gap
}

fn draw_device_card(
    ctx: &mut UiCtx<'_, '_>,
    state: &AppState,
    idx: usize,
    dev: &DeviceInfo,
    card: Rect,
) {
    let selected = idx == state.selected_device;
    let connected = dev.status == DeviceStatus::Connected;
    let border = if selected {
        theme::PRIMARY
    } else if ctx.is_hovered(card) {
        theme::OUTLINE
    } else {
        theme::OUTLINE_VARIANT
    };
    ctx.card(card, theme::SURFACE_CONTAINER, border, theme::RADIUS_CARD);
    ctx.register_hit(card, UiAction::SelectDevice(idx));

    let icon_rect = Rect::new(card.x + 14, card.y + 11, 40, 40);
    let (icon_bg, icon_fg) = if selected {
        (theme::PRIMARY_CONTAINER, theme::PRIMARY)
    } else {
        (theme::SURFACE_HIGH, theme::ON_SURFACE_VARIANT)
    };
    ctx.icon_box(icon_rect, &format!("P{}", idx + 1), icon_bg, icon_fg);

    let text_x = card.x + 66;
    let right_reserved = if connected { 206 } else { 116 };
    ctx.canvas.draw_text(
        Rect::new(
            text_x,
            card.y + 11,
            (card.w - 66 - right_reserved).max(80),
            22,
        ),
        &dev.name,
        14,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );

    let sub_text = if connected {
        format!("Player {} · Pencet tombol untuk tes di bawah", idx + 1)
    } else {
        "Terlepas — colok kembali untuk menyambung".to_string()
    };
    ctx.canvas.draw_text(
        Rect::new(
            text_x,
            card.y + 34,
            (card.w - 66 - right_reserved).max(80),
            18,
        ),
        &sub_text,
        11,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Left,
    );

    let (status_label, status_style) = if connected {
        ("Terhubung", BadgeStyle::Success)
    } else {
        ("Terlepas", BadgeStyle::Neutral)
    };
    let status_x = if connected {
        card.x + card.w - 196
    } else {
        card.x + card.w - 110
    };
    ctx.badge_pill(
        Rect::new(status_x, card.y + 19, 98, 24),
        status_label,
        status_style,
        true,
    );

    if connected {
        ctx.badge_pill(
            Rect::new(card.x + card.w - 90, card.y + 19, 78, 24),
            "Xbox 360",
            BadgeStyle::Neutral,
            false,
        );
    }
}
