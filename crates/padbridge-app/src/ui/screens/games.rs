use std::collections::HashSet;

use padbridge_ffi::{Rect, TextAlign};

use crate::ui::components::{BadgeStyle, ButtonVariant, UiCtx};
use crate::ui::state::{AppState, UiAction};
use crate::ui::theme;

#[derive(Clone)]
pub struct GameRowView {
    pub key: String,
    pub name: String,
    pub folder_path: String,
    pub exe_path: String,
    pub has_anticheat: bool,
    pub bridged: bool,
}

pub fn build_unified_games(state: &AppState) -> Vec<GameRowView> {
    let mut rows = Vec::new();
    let mut seen = HashSet::new();

    for g in &state.discovered_games {
        let folder = g.folder_path.to_string_lossy().to_string();
        let key = folder.to_ascii_lowercase();
        seen.insert(key.clone());
        let installed = state
            .installed_games
            .iter()
            .any(|e| e.folder_path.eq_ignore_ascii_case(&folder));
        rows.push(GameRowView {
            key,
            name: g.name.clone(),
            folder_path: folder,
            exe_path: g.exe_path.to_string_lossy().to_string(),
            has_anticheat: g.has_anticheat,
            bridged: installed,
        });
    }

    for entry in &state.installed_games {
        let key = entry.folder_path.to_ascii_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.insert(key.clone());
        rows.push(GameRowView {
            key,
            name: entry.name.clone(),
            folder_path: entry.folder_path.clone(),
            exe_path: entry.folder_path.clone(),
            has_anticheat: false,
            bridged: true,
        });
    }
    rows
}

pub fn draw(ctx: &mut UiCtx<'_, '_>, state: &AppState) {
    let w = ctx.canvas.width();
    let h = ctx.canvas.height();
    let x = theme::PAD_X;
    let cw = w - theme::PAD_X * 2;
    let y = theme::CONTENT_TOP;

    ctx.page_header(
        x,
        y,
        cw - 320,
        "Daftar Game",
        "Game lo otomatis kedetek, tinggal main.",
    );

    // Top-right Auto-Attach toggle card
    let aa_card = Rect::new(x + cw - 308, y, 308, 50);
    ctx.surface_card(aa_card);
    ctx.canvas.draw_text(
        Rect::new(aa_card.x + 16, aa_card.y + 14, 220, 22),
        "Auto-Attach Active Game",
        13,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );
    ctx.toggle_switch(
        aa_card.x + aa_card.w - 58,
        aa_card.y + 13,
        state.auto_attach,
        UiAction::ToggleAutoAttach,
    );

    let mut cur_y = y + 64;
    if state.show_games_alert {
        ctx.alert_bar(
            Rect::new(x, cur_y, cw, 38),
            "Game online ber-anti-cheat jangan diaktifin, bisa kena ban.",
            BadgeStyle::Warning,
            Some(UiAction::DismissGamesAlert),
        );
        cur_y += 50;
    }

    let rows = build_unified_games(state);

    ctx.section_header(x, cur_y + 4, "Game Terdeteksi", Some(rows.len()));
    if !state.last_active_exe.is_empty() {
        let active_txt = format!("Active now: {}", state.last_active_exe);
        ctx.canvas.draw_mono_text(
            Rect::new(x + 210, cur_y + 5, 340, 22),
            &active_txt,
            11,
            false,
            theme::ON_SUCCESS_CONTAINER,
            TextAlign::Left,
        );
    }

    ctx.button(
        Rect::new(x + cw - 150, cur_y, 150, 32),
        "+ Add Custom .exe",
        ButtonVariant::Secondary,
        UiAction::AddCustomGame,
    );

    cur_y += 44;
    let max_bottom = h - theme::FOOTER_H - 16;

    if rows.is_empty() {
        let empty = Rect::new(x, cur_y, cw, 112);
        ctx.surface_card(empty);
        ctx.canvas.draw_text(
            Rect::new(empty.x + 24, empty.y + 28, empty.w - 48, 24),
            "Belum ada game di daftar",
            15,
            true,
            theme::ON_SURFACE,
            TextAlign::Center,
        );
        ctx.canvas.draw_text(
            Rect::new(empty.x + 24, empty.y + 58, empty.w - 48, 22),
            "Buka game lo, nanti otomatis nyambung.",
            12,
            false,
            theme::ON_SURFACE_VARIANT,
            TextAlign::Center,
        );
        return;
    }

    let card_h = 68;
    for row in &rows {
        if cur_y + card_h > max_bottom {
            break;
        }
        draw_game_card(ctx, row, Rect::new(x, cur_y, cw, card_h));
        cur_y += card_h + 10;
    }
}

fn draw_game_card(ctx: &mut UiCtx<'_, '_>, row: &GameRowView, card: Rect) {
    let border = if row.bridged {
        theme::SUCCESS
    } else {
        theme::OUTLINE_VARIANT
    };
    ctx.card(card, theme::SURFACE_CONTAINER, border, theme::RADIUS_CARD);

    let (icon_glyph, icon_bg, icon_fg) = if row.has_anticheat {
        ("AC", theme::WARNING_CONTAINER, theme::ON_WARNING_CONTAINER)
    } else if row.bridged {
        ("OK", theme::SUCCESS_CONTAINER, theme::ON_SUCCESS_CONTAINER)
    } else {
        ("GM", theme::SURFACE_HIGH, theme::ON_SURFACE_VARIANT)
    };
    ctx.icon_box(
        Rect::new(card.x + 16, card.y + 13, 42, 42),
        icon_glyph,
        icon_bg,
        icon_fg,
    );

    let tx = card.x + 72;
    let name_w = (row.name.len() as i32 * 9).clamp(110, 320);
    ctx.canvas.draw_text(
        Rect::new(tx, card.y + 13, name_w, 22),
        &row.name,
        15,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );

    let (status_lbl, status_style) = if row.has_anticheat {
        ("Anti-Cheat", BadgeStyle::Warning)
    } else if row.bridged {
        ("Aktif", BadgeStyle::Success)
    } else {
        ("Nonaktif", BadgeStyle::Neutral)
    };
    ctx.badge_pill(
        Rect::new(tx + name_w + 12, card.y + 13, 96, 22),
        status_lbl,
        status_style,
        true,
    );

    ctx.canvas.draw_text(
        Rect::new(tx, card.y + 39, card.w - 170, 18),
        &row.folder_path,
        11,
        false,
        theme::ON_SURFACE_MUTED,
        TextAlign::Left,
    );

    ctx.toggle_switch(
        card.x + card.w - 64,
        card.y + 22,
        row.bridged,
        UiAction::ToggleGameByKey(row.key.clone()),
    );
}
