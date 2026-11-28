use std::collections::HashSet;

use padbridge_core::pe::PeArch;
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
    pub arch: String,
    pub has_anticheat: Option<bool>,
    pub bridged: bool,
    pub dll_name: String,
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
            .find(|e| e.folder_path.eq_ignore_ascii_case(&folder));
        rows.push(GameRowView {
            key,
            name: g.name.clone(),
            folder_path: folder,
            exe_path: g.exe_path.to_string_lossy().to_string(),
            arch: g.arch.as_str().to_string(),
            has_anticheat: Some(g.has_anticheat),
            bridged: installed.is_some(),
            dll_name: installed
                .map(|e| e.dll_name.clone())
                .unwrap_or_else(|| "xinput1_4.dll · xinput1_3.dll · xinput9_1_0.dll".to_string()),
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
            arch: entry.arch.clone(),
            has_anticheat: entry.has_anticheat,
            bridged: true,
            dll_name: entry.dll_name.clone(),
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
        "Automatic Game Detection",
        "Auto-detects installed Steam games and deploys local XInput proxy DLLs with zero manual setup.",
    );

    // Top-right Auto-Attach toggle card
    let aa_card = Rect::new(x + cw - 308, y, 308, 54);
    ctx.surface_card(aa_card);
    ctx.canvas.draw_text(
        Rect::new(aa_card.x + 14, aa_card.y + 8, 224, 20),
        "Auto-Attach Active Game",
        13,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );
    ctx.canvas.draw_text(
        Rect::new(aa_card.x + 14, aa_card.y + 28, 224, 18),
        "Hooks non-anti-cheat games on launch",
        11,
        false,
        theme::ON_SURFACE_MUTED,
        TextAlign::Left,
    );
    ctx.toggle_switch(
        aa_card.x + aa_card.w - 58,
        aa_card.y + 15,
        state.auto_attach,
        UiAction::ToggleAutoAttach,
    );

    let mut cur_y = y + 66;
    if state.show_games_alert {
        ctx.alert_bar(
            Rect::new(x, cur_y, cw, 38),
            "Note: UWP / Game Pass titles are not supported. Avoid enabling PadBridge on online games with anti-cheat.",
            BadgeStyle::Warning,
            Some(UiAction::DismissGamesAlert),
        );
        cur_y += 50;
    }

    let rows = build_unified_games(state);
    let all_safe_enabled = !rows.is_empty()
        && rows
            .iter()
            .filter(|r| r.has_anticheat == Some(false))
            .all(|r| r.bridged);

    // Section header + toolbar
    ctx.section_header(x, cur_y + 4, "Detected Games", Some(rows.len()));
    if !state.last_active_exe.is_empty() {
        let active_txt = format!("Active now: {}", state.last_active_exe);
        ctx.canvas.draw_mono_text(
            Rect::new(x + 210, cur_y + 5, 320, 22),
            &active_txt,
            11,
            false,
            theme::ON_SUCCESS_CONTAINER,
            TextAlign::Left,
        );
    }

    ctx.button(
        Rect::new(x + cw - 348, cur_y, 82, 32),
        "Rescan",
        ButtonVariant::Secondary,
        UiAction::RescanGames,
    );
    ctx.button(
        Rect::new(x + cw - 258, cur_y, 140, 32),
        "+ Add Custom .exe",
        ButtonVariant::Secondary,
        UiAction::AddCustomGame,
    );
    if all_safe_enabled {
        ctx.button(
            Rect::new(x + cw - 110, cur_y, 110, 32),
            "Disable All",
            ButtonVariant::Secondary,
            UiAction::DisableAllGames,
        );
    } else {
        ctx.button(
            Rect::new(x + cw - 110, cur_y, 110, 32),
            "Enable All",
            ButtonVariant::Primary,
            UiAction::EnableAllGames,
        );
    }

    cur_y += 44;
    let max_bottom = h - theme::FOOTER_H - 16;

    if rows.is_empty() {
        let empty = Rect::new(x, cur_y, cw, 116);
        ctx.surface_card(empty);
        ctx.canvas.draw_text(
            Rect::new(empty.x + 24, empty.y + 30, empty.w - 48, 24),
            "No installed Steam games discovered yet",
            15,
            true,
            theme::ON_SURFACE,
            TextAlign::Center,
        );
        ctx.canvas.draw_text(
            Rect::new(empty.x + 24, empty.y + 60, empty.w - 48, 22),
            "Click Rescan, launch any game with Auto-Attach enabled, or click + Add Custom .exe.",
            12,
            false,
            theme::ON_SURFACE_VARIANT,
            TextAlign::Center,
        );
        return;
    }

    for row in &rows {
        let expanded = state.expanded_games.contains(&row.key);
        let card_h = if expanded { 108 } else { 74 };
        if cur_y + card_h > max_bottom {
            break;
        }
        draw_game_card(ctx, row, expanded, Rect::new(x, cur_y, cw, card_h));
        cur_y += card_h + 10;
    }

    let _ = PeArch::X64;
}

fn draw_game_card(ctx: &mut UiCtx<'_, '_>, row: &GameRowView, expanded: bool, card: Rect) {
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
        Rect::new(card.x + 16, card.y + 16, 42, 42),
        icon_glyph,
        icon_bg,
        icon_fg,
    );

    let tx = card.x + 72;
    let name_w = (row.name.len() as i32 * 9).clamp(90, 260);
    ctx.canvas.draw_text(
        Rect::new(tx, card.y + 14, name_w, 22),
        &row.name,
        15,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );

    let arch_x = tx + name_w + 10;
    ctx.mono_badge(Rect::new(arch_x, card.y + 15, 44, 20), &row.arch);

    let (status_lbl, status_w, status_style) = status_badge_spec(row.has_anticheat, row.bridged);
    ctx.badge_pill(
        Rect::new(arch_x + 54, card.y + 14, status_w, 22),
        status_lbl,
        status_style,
        true,
    );

    ctx.canvas.draw_mono_text(
        Rect::new(tx, card.y + 42, card.w - 300, 18),
        &row.exe_path,
        11,
        false,
        theme::ON_SURFACE_MUTED,
        TextAlign::Left,
    );

    // Right actions: Details | Folder | Toggle Switch
    let details_lbl = if expanded { "Hide" } else { "Details" };
    ctx.button(
        Rect::new(card.x + card.w - 216, card.y + 22, 64, 30),
        details_lbl,
        ButtonVariant::Secondary,
        UiAction::ToggleGameDetails(row.key.clone()),
    );
    ctx.button(
        Rect::new(card.x + card.w - 144, card.y + 22, 64, 30),
        "Folder",
        ButtonVariant::Secondary,
        UiAction::OpenGameFolder(row.folder_path.clone()),
    );
    ctx.toggle_switch(
        card.x + card.w - 64,
        card.y + 25,
        row.bridged,
        UiAction::ToggleGameByKey(row.key.clone()),
    );

    if expanded {
        ctx.divider(card.x + 16, card.y + 72, card.w - 32);
        let detail = if row.bridged {
            format!(
                "Proxy DLLs deployed: xinput1_4.dll · xinput1_3.dll · xinput9_1_0.dll   |   Primary: {}   |   Profile: padbridge.cfg",
                row.dll_name
            )
        } else {
            "Not bridged yet — flip the toggle switch to deploy local XInput proxy DLLs into this game folder.".to_string()
        };
        ctx.canvas.draw_mono_text(
            Rect::new(card.x + 18, card.y + 78, card.w - 36, 22),
            &detail,
            11,
            false,
            theme::ON_SURFACE_VARIANT,
            TextAlign::Left,
        );
    }
}

fn status_badge_spec(
    has_anticheat: Option<bool>,
    bridged: bool,
) -> (&'static str, i32, BadgeStyle) {
    match has_anticheat {
        Some(true) => ("Anti-Cheat", 94, BadgeStyle::Warning),
        None => ("AC: Tidak diketahui", 142, BadgeStyle::Warning),
        Some(false) if bridged => ("Bridged", 86, BadgeStyle::Success),
        Some(false) => ("Disabled", 86, BadgeStyle::Neutral),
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
            dll_name: "xinput1_4.dll".to_string(),
            installed_date: "2026-11-28".to_string(),
            installed_files: vec!["xinput1_4.dll".to_string()],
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
            "AC: Tidak diketahui"
        );

        assert_eq!(rows[2].exe_path, "C:\\Games\\SafeGame\\Safe.exe");
        assert_eq!(rows[2].has_anticheat, Some(false));
        assert_eq!(
            status_badge_spec(rows[2].has_anticheat, rows[2].bridged).0,
            "Bridged"
        );
    }
}
