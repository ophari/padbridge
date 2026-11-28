use padbridge_core::mapping::{MappingProfile, PhysicalSource, StickConfig};
use padbridge_core::state::XboxButton;
use padbridge_ffi::{Rect, TextAlign};

use crate::ui::components::{ButtonVariant, UiCtx};
use crate::ui::state::{AppState, MappingTarget, StickParam, UiAction};
use crate::ui::theme;

const PAGE_SPLIT: usize = 11;

pub fn draw(ctx: &mut UiCtx<'_, '_>, state: &AppState) {
    let w = ctx.canvas.width();
    let h = ctx.canvas.height();
    let x = theme::PAD_X;
    let cw = w - theme::PAD_X * 2;
    let y = theme::CONTENT_TOP;

    let title = format!("Advanced Mapping Table — {}", state.active_device_name());
    ctx.page_header(
        x,
        y,
        cw - 210,
        &title,
        "Click any binding row to capture a physical input, or tune analog stick deadzones & curves.",
    );

    ctx.button(
        Rect::new(x + cw - 196, y + 8, 196, 36),
        "Guided Calibrate Wizard",
        ButtonVariant::Primary,
        UiAction::StartWizard,
    );

    let body_y = y + 66;
    let body_h = h - theme::FOOTER_H - 20 - body_y;
    let gap = 18;
    let left_w = (cw - gap) * 53 / 100;
    let right_x = x + left_w + gap;
    let right_w = cw - left_w - gap;

    draw_binding_table(ctx, state, Rect::new(x, body_y, left_w, body_h));
    draw_stick_column(ctx, state, Rect::new(right_x, body_y, right_w, body_h));
}

fn draw_binding_table(ctx: &mut UiCtx<'_, '_>, state: &AppState, card: Rect) {
    ctx.surface_card(card);

    // Table header bar + page switcher
    ctx.canvas.draw_text(
        Rect::new(card.x + 18, card.y + 12, 160, 24),
        "XBOX 360 TARGET",
        11,
        true,
        theme::ON_SURFACE_MUTED,
        TextAlign::Left,
    );
    ctx.canvas.draw_text(
        Rect::new(card.x + 185, card.y + 12, 180, 24),
        "PHYSICAL SOURCE",
        11,
        true,
        theme::ON_SURFACE_MUTED,
        TextAlign::Left,
    );

    let p0_var = if state.mapping_page == 0 {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Secondary
    };
    let p1_var = if state.mapping_page == 1 {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Secondary
    };
    ctx.button(
        Rect::new(card.x + card.w - 172, card.y + 10, 74, 26),
        "Buttons",
        p0_var,
        UiAction::SetMappingPage(0),
    );
    ctx.button(
        Rect::new(card.x + card.w - 92, card.y + 10, 78, 26),
        "D-Pad/Axis",
        p1_var,
        UiAction::SetMappingPage(1),
    );
    ctx.divider(card.x + 1, card.y + 44, card.w - 2);

    let slice = if state.mapping_page == 0 {
        &MappingTarget::TABLE_ROWS[..PAGE_SPLIT]
    } else {
        &MappingTarget::TABLE_ROWS[PAGE_SPLIT..]
    };

    let active_target = state.active_target();
    let row_h = ((card.h - 54) / PAGE_SPLIT as i32).clamp(32, 42);
    for (idx, target) in slice.iter().enumerate() {
        let ry = card.y + 48 + idx as i32 * row_h;
        let row_rect = Rect::new(card.x + 8, ry, card.w - 16, row_h - 2);
        let targeted = active_target == Some(*target);
        let hovered = ctx.is_hovered(row_rect);

        if targeted {
            ctx.canvas.draw_round_rect(
                row_rect,
                8,
                Some(theme::WARNING_CONTAINER),
                Some((theme::WARNING, 1)),
            );
        } else if hovered {
            ctx.canvas
                .draw_round_rect(row_rect, 8, Some(theme::SURFACE_HIGH), None);
        }

        ctx.canvas.draw_text(
            Rect::new(row_rect.x + 12, row_rect.y, 195, row_rect.h),
            target.label(),
            13,
            targeted,
            if targeted {
                theme::ON_WARNING_CONTAINER
            } else {
                theme::ON_SURFACE
            },
            TextAlign::Left,
        );

        let binding_text = if targeted {
            "Press physical input...".to_string()
        } else {
            describe_target_binding(&state.profile, *target)
        };
        let pill_rect = Rect::new(
            row_rect.x + row_rect.w - 196,
            row_rect.y + (row_rect.h - 24) / 2,
            184,
            24,
        );
        if targeted {
            ctx.canvas.draw_mono_text(
                pill_rect,
                &binding_text,
                11,
                true,
                theme::ON_WARNING_CONTAINER,
                TextAlign::Right,
            );
        } else {
            ctx.mono_badge(pill_rect, &binding_text);
        }

        ctx.register_hit(row_rect, UiAction::BeginCapture(*target));
        if idx + 1 < slice.len() {
            ctx.divider(card.x + 14, ry + row_h - 1, card.w - 28);
        }
    }
}

fn draw_stick_column(ctx: &mut UiCtx<'_, '_>, state: &AppState, area: Rect) {
    let card_h = 204;
    let gap = 14;
    draw_stick_card(
        ctx,
        Rect::new(area.x, area.y, area.w, card_h),
        "Left Stick Settings",
        true,
        state.profile.left_stick,
    );
    draw_stick_card(
        ctx,
        Rect::new(area.x, area.y + card_h + gap, area.w, card_h),
        "Right Stick Settings",
        false,
        state.profile.right_stick,
    );

    // 3-column bottom action row: Save Profile | Reload | Reset Defaults
    let btn_y = area.y + (card_h + gap) * 2 + 4;
    let btn_gap = 10;
    let btn_w = (area.w - btn_gap * 2) / 3;
    let save_lbl = if state.profile_dirty {
        "Save Profile *"
    } else {
        "Save Profile"
    };
    ctx.button(
        Rect::new(area.x, btn_y, btn_w, 38),
        save_lbl,
        ButtonVariant::Primary,
        UiAction::SaveProfile,
    );
    ctx.button(
        Rect::new(area.x + btn_w + btn_gap, btn_y, btn_w, 38),
        "Reload",
        ButtonVariant::Secondary,
        UiAction::ReloadProfile,
    );
    ctx.button(
        Rect::new(
            area.x + (btn_w + btn_gap) * 2,
            btn_y,
            area.w - (btn_w + btn_gap) * 2,
            38,
        ),
        "Reset Defaults",
        ButtonVariant::Secondary,
        UiAction::ResetProfile,
    );
}

fn draw_stick_card(ctx: &mut UiCtx<'_, '_>, rect: Rect, title: &str, left: bool, cfg: StickConfig) {
    ctx.surface_card(rect);
    let inner_x = rect.x + 18;
    let inner_w = rect.w - 36;

    ctx.canvas.draw_text(
        Rect::new(inner_x, rect.y + 14, inner_w, 24),
        title,
        15,
        true,
        theme::ON_SURFACE,
        TextAlign::Left,
    );

    ctx.stepper_row(
        Rect::new(inner_x, rect.y + 44, inner_w, 32),
        "Deadzone",
        &format!("{:.0}%", cfg.deadzone * 100.0),
        UiAction::AdjustStick {
            left,
            param: StickParam::Deadzone,
            delta: -1,
        },
        UiAction::AdjustStick {
            left,
            param: StickParam::Deadzone,
            delta: 1,
        },
    );
    ctx.stepper_row(
        Rect::new(inner_x, rect.y + 80, inner_w, 32),
        "Anti-Deadzone",
        &format!("{:.0}%", cfg.anti_deadzone * 100.0),
        UiAction::AdjustStick {
            left,
            param: StickParam::AntiDeadzone,
            delta: -1,
        },
        UiAction::AdjustStick {
            left,
            param: StickParam::AntiDeadzone,
            delta: 1,
        },
    );
    ctx.stepper_row(
        Rect::new(inner_x, rect.y + 116, inner_w, 32),
        "Curve Exponent",
        &format!("{:.1}x", cfg.curve),
        UiAction::AdjustStick {
            left,
            param: StickParam::Exponent,
            delta: -1,
        },
        UiAction::AdjustStick {
            left,
            param: StickParam::Exponent,
            delta: 1,
        },
    );

    ctx.divider(inner_x, rect.y + 156, inner_w);

    let inv_y = rect.y + 166;
    let half = inner_w / 2;
    ctx.canvas.draw_text(
        Rect::new(inner_x, inv_y, 84, 24),
        "Invert X",
        13,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Left,
    );
    ctx.toggle_switch(
        inner_x + half - 58,
        inv_y,
        cfg.invert_x,
        UiAction::AdjustStick {
            left,
            param: StickParam::InvertX,
            delta: 0,
        },
    );

    ctx.canvas.draw_text(
        Rect::new(inner_x + half + 12, inv_y, 84, 24),
        "Invert Y",
        13,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Left,
    );
    ctx.toggle_switch(
        inner_x + inner_w - 44,
        inv_y,
        cfg.invert_y,
        UiAction::AdjustStick {
            left,
            param: StickParam::InvertY,
            delta: 0,
        },
    );
}

pub fn describe_target_binding(profile: &MappingProfile, target: MappingTarget) -> String {
    let lookup_btn = |btn: XboxButton| -> String {
        profile
            .buttons
            .get(&btn)
            .copied()
            .unwrap_or(PhysicalSource::None)
            .describe()
    };
    let dpad_label = |btn: XboxButton, dir: &str| -> String {
        if let Some(src) = profile.buttons.get(&btn)
            && *src != PhysicalSource::None
        {
            return src.describe();
        }
        profile
            .dpad_pov
            .map(|p| format!("POV {} {dir}", p + 1))
            .unwrap_or_else(|| "Unassigned".to_string())
    };
    match target {
        MappingTarget::ButtonA => lookup_btn(XboxButton::A),
        MappingTarget::ButtonB => lookup_btn(XboxButton::B),
        MappingTarget::ButtonX => lookup_btn(XboxButton::X),
        MappingTarget::ButtonY => lookup_btn(XboxButton::Y),
        MappingTarget::LeftBumper => lookup_btn(XboxButton::LeftShoulder),
        MappingTarget::RightBumper => lookup_btn(XboxButton::RightShoulder),
        MappingTarget::Back => lookup_btn(XboxButton::Back),
        MappingTarget::Start => lookup_btn(XboxButton::Start),
        MappingTarget::Guide => lookup_btn(XboxButton::Guide),
        MappingTarget::LeftThumb => lookup_btn(XboxButton::LeftThumb),
        MappingTarget::RightThumb => lookup_btn(XboxButton::RightThumb),
        MappingTarget::DpadUp => dpad_label(XboxButton::DpadUp, "Up"),
        MappingTarget::DpadDown => dpad_label(XboxButton::DpadDown, "Down"),
        MappingTarget::DpadLeft => dpad_label(XboxButton::DpadLeft, "Left"),
        MappingTarget::DpadRight => dpad_label(XboxButton::DpadRight, "Right"),
        MappingTarget::LeftTrigger => profile.left_trigger.describe(),
        MappingTarget::RightTrigger => profile.right_trigger.describe(),
        MappingTarget::LeftStickX
        | MappingTarget::LeftStickLeft
        | MappingTarget::LeftStickRight => profile.left_x.describe(),
        MappingTarget::LeftStickY | MappingTarget::LeftStickUp | MappingTarget::LeftStickDown => {
            profile.left_y.describe()
        }
        MappingTarget::RightStickX
        | MappingTarget::RightStickLeft
        | MappingTarget::RightStickRight => profile.right_x.describe(),
        MappingTarget::RightStickY
        | MappingTarget::RightStickUp
        | MappingTarget::RightStickDown => profile.right_y.describe(),
    }
}
