use padbridge_core::state::{DeviceInfo, DeviceStatus};
use padbridge_ffi::{Rect, TextAlign};

use crate::ui::components::{BadgeStyle, ButtonVariant, UiCtx};
use crate::ui::state::{AppState, UiAction};
use crate::ui::theme;

pub fn draw(ctx: &mut UiCtx<'_, '_>, state: &AppState) {
    let w = ctx.canvas.width();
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

    draw_status_banner(ctx, state, connected_count, x, y + 66, cw);

    let list_hdr_y = y + 150;
    ctx.section_header(x, list_hdr_y, "Daftar Stik", Some(state.devices.len()));
    draw_device_list(ctx, state, x, list_hdr_y + 36, cw);
}

fn draw_status_banner(
    ctx: &mut UiCtx<'_, '_>,
    state: &AppState,
    connected_count: usize,
    x: i32,
    y: i32,
    cw: i32,
) {
    let banner = Rect::new(x, y, cw, 64);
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
        Rect::new(banner.x + 20, banner.y + 18, banner.w - 160, 28),
        headline,
        16,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );
    ctx.badge_pill(
        Rect::new(banner.x + banner.w - 122, banner.y + 20, 102, 24),
        badge_label,
        badge_style,
        true,
    );
}

fn draw_device_list(ctx: &mut UiCtx<'_, '_>, state: &AppState, x: i32, y: i32, cw: i32) {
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
        return;
    }

    let row_h = 76;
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

    let icon_rect = Rect::new(card.x + 18, card.y + 16, 44, 44);
    let (icon_bg, icon_fg) = if selected {
        (theme::PRIMARY_CONTAINER, theme::PRIMARY)
    } else {
        (theme::SURFACE_HIGH, theme::ON_SURFACE_VARIANT)
    };
    ctx.icon_box(icon_rect, &format!("P{}", idx + 1), icon_bg, icon_fg);

    let text_x = card.x + 76;
    ctx.canvas.draw_text(
        Rect::new(text_x, card.y + 16, card.w - 300, 24),
        &dev.name,
        15,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );

    let sub_text = if connected {
        format!("Player {} · Siap dipakai di game", idx + 1)
    } else {
        "Terlepas — colok kembali untuk menyambung".to_string()
    };
    ctx.canvas.draw_text(
        Rect::new(text_x, card.y + 42, card.w - 300, 20),
        &sub_text,
        12,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Left,
    );

    let (status_label, status_style) = if connected {
        ("Terhubung", BadgeStyle::Success)
    } else {
        ("Terlepas", BadgeStyle::Neutral)
    };
    ctx.badge_pill(
        Rect::new(card.x + card.w - 216, card.y + 26, 104, 24),
        status_label,
        status_style,
        true,
    );

    if connected {
        ctx.badge_pill(
            Rect::new(card.x + card.w - 102, card.y + 26, 84, 24),
            "Xbox 360",
            BadgeStyle::Neutral,
            false,
        );
    }
}
