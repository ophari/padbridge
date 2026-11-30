use std::collections::HashSet;

use padbridge_ffi::{Rect, TextAlign};

use crate::ui::components::{BadgeStyle, ButtonVariant, UiCtx};
use crate::ui::state::{AppState, UiAction};
use crate::ui::theme;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameRowView {
    pub key: String,
    pub name: String,
    pub folder_path: String,
    pub exe_path: String,
    pub has_anticheat: Option<bool>,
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
            has_anticheat: Some(g.has_anticheat),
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
            exe_path: entry
                .exe_path
                .clone()
                .unwrap_or_else(|| entry.folder_path.clone()),
            has_anticheat: entry.has_anticheat,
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
        "Games",
        "Enable a game below to play. All files are removed when you close PadBridge.",
    );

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
            "Do not enable online games with anti-cheat — you could be banned.",
            BadgeStyle::Warning,
            Some(UiAction::DismissGamesAlert),
        );
        cur_y += 50;
    }

    let rows = build_unified_games(state);

    ctx.section_header(x, cur_y + 4, "Detected Games", Some(rows.len()));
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
            "No games in list yet",
            15,
            true,
            theme::ON_SURFACE,
            TextAlign::Center,
        );
        ctx.canvas.draw_text(
            Rect::new(empty.x + 24, empty.y + 58, empty.w - 48, 22),
            "Click + Add Custom .exe to pick a game, or toggle a detected game above.",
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

    let (icon_glyph, icon_bg, icon_fg) = match row.has_anticheat {
        Some(true) => ("AC", theme::WARNING_CONTAINER, theme::ON_WARNING_CONTAINER),
        None => ("?", theme::WARNING_CONTAINER, theme::ON_WARNING_CONTAINER),
        Some(false) if row.bridged => ("OK", theme::SUCCESS_CONTAINER, theme::ON_SUCCESS_CONTAINER),
        Some(false) => ("GM", theme::SURFACE_HIGH, theme::ON_SURFACE_VARIANT),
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

    let (status_lbl, status_w, status_style) = status_badge_spec(row.has_anticheat, row.bridged);
    ctx.badge_pill(
        Rect::new(tx + name_w + 12, card.y + 13, status_w, 22),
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

fn status_badge_spec(
    has_anticheat: Option<bool>,
    bridged: bool,
) -> (&'static str, i32, BadgeStyle) {
    match has_anticheat {
        Some(true) => ("Anti-Cheat", 96, BadgeStyle::Warning),
        None => ("AC: Unknown", 108, BadgeStyle::Warning),
        Some(false) if bridged => ("Active", 80, BadgeStyle::Success),
        Some(false) => ("Inactive", 84, BadgeStyle::Neutral),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use padbridge_core::game::GameEntry;

    fn sample_entry(name: &str, exe: Option<&str>, ac: Option<bool>) -> GameEntry {
        GameEntry {
            name: name.to_string(),
            folder_path: format!("C:\\Games\\{name}"),
            exe_path: exe.map(str::to_string),
            arch: "x64".to_string(),
            dll_name: "default".to_string(),
            installed_date: "2026-11-28".to_string(),
            installed_files: vec!["game.cfg".to_string()],
            has_anticheat: ac,
        }
    }

    #[test]
    fn installed_only_games_preserve_exe_path_and_anticheat_status() {
        let mut state = AppState::new("profiles".into(), "padbridge.log".into());
        state.installed_games = vec![
            sample_entry("AcGame", Some("C:\\Games\\AcGame\\Ac.exe"), Some(true)),
            sample_entry("LegacyGame", None, None),
            sample_entry(
                "SafeGame",
                Some("C:\\Games\\SafeGame\\Safe.exe"),
                Some(false),
            ),
        ];

        let rows = build_unified_games(&state);
        assert_eq!(rows.len(), 3);

        assert_eq!(rows[0].exe_path, "C:\\Games\\AcGame\\Ac.exe");
        assert_eq!(rows[0].has_anticheat, Some(true));
        assert_eq!(
            status_badge_spec(rows[0].has_anticheat, rows[0].bridged).0,
            "Anti-Cheat"
        );

        assert_eq!(rows[1].exe_path, "C:\\Games\\LegacyGame");
        assert_eq!(rows[1].has_anticheat, None);
        assert_eq!(
            status_badge_spec(rows[1].has_anticheat, rows[1].bridged).0,
            "AC: Unknown"
        );

        assert_eq!(rows[2].exe_path, "C:\\Games\\SafeGame\\Safe.exe");
        assert_eq!(rows[2].has_anticheat, Some(false));
        assert_eq!(
            status_badge_spec(rows[2].has_anticheat, rows[2].bridged).0,
            "Active"
        );
    }
}
