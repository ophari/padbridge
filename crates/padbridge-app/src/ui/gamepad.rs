use padbridge_ffi::{Color, Rect, TextAlign};
use padbridge_xinput::{
    XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_DPAD_DOWN,
    XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP,
    XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_LEFT_THUMB, XINPUT_GAMEPAD_RIGHT_SHOULDER,
    XINPUT_GAMEPAD_RIGHT_THUMB, XINPUT_GAMEPAD_START, XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y,
};

use crate::ui::components::UiCtx;
use crate::ui::state::{AppState, MappingTarget, UiAction};
use crate::ui::theme;

const XINPUT_GAMEPAD_GUIDE: u16 = 0x0400;

pub fn draw_interactive_gamepad(ctx: &mut UiCtx<'_, '_>, state: &AppState, area: Rect) {
    ctx.surface_card(area);

    let active_target = state.active_target();
    let pad = &state.mapped_state;

    // Top shoulder/trigger bar
    draw_shoulders(ctx, state, active_target, area);

    // Symmetrical DualShock / F310 controller silhouette
    let cx = area.x + area.w / 2;
    let cy = area.y + (area.h - 68) / 2 + 12;
    draw_body_silhouette(ctx, cx, cy);

    // Left top: D-Pad
    draw_dpad(ctx, cx - 156, cy - 30, pad.w_buttons, active_target);

    // Right top: Color-coded ABXY
    draw_abxy(ctx, cx + 156, cy - 30, pad.w_buttons, active_target);

    // Center row: BACK, HOME, START
    draw_center_buttons(ctx, cx, cy - 26, pad.w_buttons, active_target);

    // Bottom symmetrical sticks + LX/LY/L3 & RX/RY/R3 pills
    draw_stick_cluster(
        ctx,
        cx - 78,
        cy + 56,
        pad.s_thumb_lx,
        pad.s_thumb_ly,
        (pad.w_buttons & XINPUT_GAMEPAD_LEFT_THUMB) != 0,
        active_target,
        true,
    );
    draw_stick_cluster(
        ctx,
        cx + 78,
        cy + 56,
        pad.s_thumb_rx,
        pad.s_thumb_ry,
        (pad.w_buttons & XINPUT_GAMEPAD_RIGHT_THUMB) != 0,
        active_target,
        false,
    );

    // Bottom live telemetry readout bar
    let bar = Rect::new(area.x + 18, area.y + area.h - 64, area.w - 36, 48);
    draw_telemetry_bar(ctx, state, bar);
}

fn draw_shoulders(
    ctx: &mut UiCtx<'_, '_>,
    state: &AppState,
    active_target: Option<MappingTarget>,
    area: Rect,
) {
    let pad = &state.mapped_state;
    let bw = 206;
    let lx = area.x + 28;
    let rx = area.x + area.w - 28 - bw;
    let ty = area.y + 18;

    draw_trigger_btn(
        ctx,
        Rect::new(lx, ty, bw, 32),
        "LT",
        pad.b_left_trigger,
        active_target == Some(MappingTarget::LeftTrigger),
        MappingTarget::LeftTrigger,
    );
    draw_bumper_btn(
        ctx,
        Rect::new(lx, ty + 38, bw, 28),
        "LB / L1",
        (pad.w_buttons & XINPUT_GAMEPAD_LEFT_SHOULDER) != 0,
        active_target == Some(MappingTarget::LeftBumper),
        MappingTarget::LeftBumper,
    );

    draw_trigger_btn(
        ctx,
        Rect::new(rx, ty, bw, 32),
        "RT",
        pad.b_right_trigger,
        active_target == Some(MappingTarget::RightTrigger),
        MappingTarget::RightTrigger,
    );
    draw_bumper_btn(
        ctx,
        Rect::new(rx, ty + 38, bw, 28),
        "RB / R1",
        (pad.w_buttons & XINPUT_GAMEPAD_RIGHT_SHOULDER) != 0,
        active_target == Some(MappingTarget::RightBumper),
        MappingTarget::RightBumper,
    );

    let hint = if let Some(t) = active_target {
        format!("Waiting for input -> {}", t.label())
    } else {
        "Click any control on the controller to capture".to_string()
    };
    let hint_color = if active_target.is_some() {
        theme::ON_WARNING_CONTAINER
    } else {
        theme::ON_SURFACE_MUTED
    };
    ctx.canvas.draw_text(
        Rect::new(lx + bw + 12, ty + 14, rx - (lx + bw) - 24, 24),
        &hint,
        12,
        active_target.is_some(),
        hint_color,
        TextAlign::Center,
    );
}

fn draw_trigger_btn(
    ctx: &mut UiCtx<'_, '_>,
    rect: Rect,
    name: &str,
    value: u8,
    targeted: bool,
    target: MappingTarget,
) {
    let pressed = value > 20;
    let hovered = ctx.is_hovered(rect);
    let (fill, border, fg) = control_style(pressed, targeted, hovered, theme::PRIMARY);
    ctx.canvas.draw_round_rect(
        rect,
        8,
        Some(fill),
        Some((border, if targeted { 2 } else { 1 })),
    );

    // Subtle analog fill bar along the bottom edge
    if value > 0 {
        let bar_w = ((rect.w - 8) as u32 * value as u32 / 255) as i32;
        if bar_w > 2 {
            ctx.canvas.fill_rect(
                Rect::new(rect.x + 4, rect.y + rect.h - 4, bar_w, 2),
                if pressed {
                    theme::ON_PRIMARY
                } else {
                    theme::PRIMARY
                },
            );
        }
    }

    let label = format!("{name} (Click to Map)  {value}/255");
    ctx.canvas
        .draw_mono_text(rect, &label, 11, pressed || targeted, fg, TextAlign::Center);
    ctx.register_hit(rect, UiAction::BeginCapture(target));
}

fn draw_bumper_btn(
    ctx: &mut UiCtx<'_, '_>,
    rect: Rect,
    label: &str,
    pressed: bool,
    targeted: bool,
    target: MappingTarget,
) {
    let hovered = ctx.is_hovered(rect);
    let (fill, border, fg) = control_style(pressed, targeted, hovered, theme::PRIMARY);
    ctx.canvas.draw_round_rect(
        rect,
        8,
        Some(fill),
        Some((border, if targeted { 2 } else { 1 })),
    );
    ctx.canvas
        .draw_text(rect, label, 12, true, fg, TextAlign::Center);
    ctx.register_hit(rect, UiAction::BeginCapture(target));
}

fn draw_body_silhouette(ctx: &mut UiCtx<'_, '_>, cx: i32, cy: i32) {
    // Left and right smooth angled grips tucked cleanly under the rounded shoulder lobes
    let left_grip = [
        (cx - 214, cy - 8),
        (cx - 148, cy - 8),
        (cx - 168, cy + 124),
        (cx - 208, cy + 132),
        (cx - 242, cy + 94),
    ];
    let right_grip = [
        (cx + 148, cy - 8),
        (cx + 214, cy - 8),
        (cx + 242, cy + 94),
        (cx + 208, cy + 132),
        (cx + 168, cy + 124),
    ];
    ctx.canvas.draw_polygon(
        &left_grip,
        Some(theme::SURFACE_LOW),
        Some((theme::OUTLINE_VARIANT, 2)),
    );
    ctx.canvas.draw_polygon(
        &right_grip,
        Some(theme::SURFACE_LOW),
        Some((theme::OUTLINE_VARIANT, 2)),
    );

    // Central bridge & rounded shoulder lobes
    ctx.canvas.draw_round_rect(
        Rect::new(cx - 216, cy - 100, 432, 174),
        84,
        Some(theme::SURFACE_LOW),
        Some((theme::OUTLINE_VARIANT, 2)),
    );
    // Symmetrical lower stick housing bridge
    ctx.canvas.draw_round_rect(
        Rect::new(cx - 150, cy + 10, 300, 120),
        44,
        Some(theme::SURFACE_LOW),
        Some((theme::OUTLINE_VARIANT, 2)),
    );
    // Inner seamless fills to blend grips and lobes without interior seam lines
    ctx.canvas.draw_round_rect(
        Rect::new(cx - 212, cy - 96, 424, 166),
        80,
        Some(theme::SURFACE_LOW),
        None,
    );
    ctx.canvas.draw_round_rect(
        Rect::new(cx - 146, cy + 10, 292, 116),
        40,
        Some(theme::SURFACE_LOW),
        None,
    );
}

fn draw_dpad(
    ctx: &mut UiCtx<'_, '_>,
    cx: i32,
    cy: i32,
    mask: u16,
    active_target: Option<MappingTarget>,
) {
    // Center hub
    ctx.canvas.draw_round_rect(
        Rect::new(cx - 16, cy - 16, 32, 32),
        6,
        Some(theme::SURFACE_HIGH),
        Some((theme::OUTLINE_SUBTLE, 1)),
    );

    let arms = [
        (
            Rect::new(cx - 16, cy - 50, 32, 34),
            "^",
            XINPUT_GAMEPAD_DPAD_UP,
            MappingTarget::DpadUp,
        ),
        (
            Rect::new(cx - 16, cy + 16, 32, 34),
            "v",
            XINPUT_GAMEPAD_DPAD_DOWN,
            MappingTarget::DpadDown,
        ),
        (
            Rect::new(cx - 50, cy - 16, 34, 32),
            "<",
            XINPUT_GAMEPAD_DPAD_LEFT,
            MappingTarget::DpadLeft,
        ),
        (
            Rect::new(cx + 16, cy - 16, 34, 32),
            ">",
            XINPUT_GAMEPAD_DPAD_RIGHT,
            MappingTarget::DpadRight,
        ),
    ];
    for (rect, glyph, bit, target) in arms {
        let pressed = (mask & bit) != 0;
        let targeted = active_target == Some(target);
        let hovered = ctx.is_hovered(rect);
        let (fill, border, fg) = control_style(pressed, targeted, hovered, theme::PRIMARY);
        ctx.canvas.draw_round_rect(
            rect,
            7,
            Some(fill),
            Some((border, if targeted { 2 } else { 1 })),
        );
        ctx.canvas
            .draw_text(rect, glyph, 13, true, fg, TextAlign::Center);
        ctx.register_hit(rect, UiAction::BeginCapture(target));
    }
}

fn draw_abxy(
    ctx: &mut UiCtx<'_, '_>,
    cx: i32,
    cy: i32,
    mask: u16,
    active_target: Option<MappingTarget>,
) {
    let items = [
        (
            cx,
            cy - 36,
            "Y",
            XINPUT_GAMEPAD_Y,
            MappingTarget::ButtonY,
            theme::ON_WARNING_CONTAINER,
        ),
        (
            cx - 36,
            cy,
            "X",
            XINPUT_GAMEPAD_X,
            MappingTarget::ButtonX,
            theme::PRIMARY,
        ),
        (
            cx + 36,
            cy,
            "B",
            XINPUT_GAMEPAD_B,
            MappingTarget::ButtonB,
            theme::ERROR,
        ),
        (
            cx,
            cy + 36,
            "A",
            XINPUT_GAMEPAD_A,
            MappingTarget::ButtonA,
            theme::ON_SUCCESS_CONTAINER,
        ),
    ];
    for (bx, by, label, bit, target, accent) in items {
        let rect = Rect::new(bx - 19, by - 19, 38, 38);
        let pressed = (mask & bit) != 0;
        let targeted = active_target == Some(target);
        let hovered = ctx.is_hovered(rect);
        let fill = if targeted {
            theme::WARNING_CONTAINER
        } else if pressed {
            accent
        } else if hovered {
            theme::SURFACE_HIGH_HOVER
        } else {
            theme::SURFACE_HIGH
        };
        let border = if targeted { theme::WARNING } else { accent };
        let fg = if pressed && !targeted {
            theme::ON_PRIMARY
        } else if targeted {
            theme::ON_WARNING_CONTAINER
        } else {
            accent
        };
        ctx.canvas.draw_ellipse(
            rect,
            Some(fill),
            Some((border, if targeted { 3 } else { 2 })),
        );
        ctx.canvas
            .draw_text(rect, label, 14, true, fg, TextAlign::Center);
        ctx.register_hit(rect, UiAction::BeginCapture(target));
    }
}

fn draw_center_buttons(
    ctx: &mut UiCtx<'_, '_>,
    cx: i32,
    cy: i32,
    mask: u16,
    active_target: Option<MappingTarget>,
) {
    let back_rect = Rect::new(cx - 76, cy - 11, 46, 22);
    let guide_rect = Rect::new(cx - 15, cy - 15, 30, 30);
    let start_rect = Rect::new(cx + 30, cy - 11, 46, 22);

    for (rect, label, bit, target, round) in [
        (
            back_rect,
            "BACK",
            XINPUT_GAMEPAD_BACK,
            MappingTarget::Back,
            false,
        ),
        (
            guide_rect,
            "H",
            XINPUT_GAMEPAD_GUIDE,
            MappingTarget::Guide,
            true,
        ),
        (
            start_rect,
            "START",
            XINPUT_GAMEPAD_START,
            MappingTarget::Start,
            false,
        ),
    ] {
        let pressed = (mask & bit) != 0;
        let targeted = active_target == Some(target);
        let hovered = ctx.is_hovered(rect);
        let (fill, border, fg) = control_style(pressed, targeted, hovered, theme::PRIMARY);
        if round {
            ctx.canvas.draw_ellipse(
                rect,
                Some(fill),
                Some((border, if targeted { 2 } else { 1 })),
            );
        } else {
            ctx.canvas.draw_round_rect(
                rect,
                11,
                Some(fill),
                Some((border, if targeted { 2 } else { 1 })),
            );
        }
        ctx.canvas
            .draw_text(rect, label, 10, true, fg, TextAlign::Center);
        ctx.register_hit(rect, UiAction::BeginCapture(target));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_stick_cluster(
    ctx: &mut UiCtx<'_, '_>,
    cx: i32,
    cy: i32,
    axis_x: i16,
    axis_y: i16,
    clicked: bool,
    active_target: Option<MappingTarget>,
    is_left: bool,
) {
    let (tx, ty, t3, lx_lbl, ly_lbl, l3_lbl) = if is_left {
        (
            MappingTarget::LeftStickX,
            MappingTarget::LeftStickY,
            MappingTarget::LeftThumb,
            "LX",
            "LY",
            "L3",
        )
    } else {
        (
            MappingTarget::RightStickX,
            MappingTarget::RightStickY,
            MappingTarget::RightThumb,
            "RX",
            "RY",
            "R3",
        )
    };

    let well_r = 34;
    let well = Rect::new(cx - well_r, cy - well_r, well_r * 2, well_r * 2);
    let any_targeted =
        active_target == Some(tx) || active_target == Some(ty) || active_target == Some(t3);
    let well_border = if any_targeted {
        theme::WARNING
    } else if clicked {
        theme::PRIMARY
    } else {
        theme::OUTLINE_VARIANT
    };
    ctx.canvas.draw_ellipse(
        well,
        Some(theme::SURFACE_LOWEST),
        Some((well_border, if any_targeted || clicked { 2 } else { 1 })),
    );
    ctx.canvas.draw_line(
        cx - well_r + 6,
        cy,
        cx + well_r - 6,
        cy,
        theme::OUTLINE_SUBTLE,
        1,
    );
    ctx.canvas.draw_line(
        cx,
        cy - well_r + 6,
        cx,
        cy + well_r - 6,
        theme::OUTLINE_SUBTLE,
        1,
    );

    let dx = (axis_x as f32 / 32767.0 * 21.0) as i32;
    let dy = (-axis_y as f32 / 32767.0 * 21.0) as i32;
    let knob = Rect::new(cx + dx - 11, cy + dy - 11, 22, 22);
    ctx.canvas.draw_ellipse(
        knob,
        Some(if clicked {
            theme::ON_SUCCESS_CONTAINER
        } else {
            theme::PRIMARY
        }),
        Some((theme::ON_PRIMARY, 1)),
    );
    ctx.register_hit(well, UiAction::BeginCapture(tx));

    // Compact LX / LY / L3 pills directly beneath the stick well
    let py = cy + well_r + 8;
    let pills = [
        (
            Rect::new(cx - 52, py, 32, 20),
            lx_lbl,
            axis_x.unsigned_abs() > 4000,
            tx,
        ),
        (
            Rect::new(cx - 16, py, 32, 20),
            ly_lbl,
            axis_y.unsigned_abs() > 4000,
            ty,
        ),
        (Rect::new(cx + 20, py, 32, 20), l3_lbl, clicked, t3),
    ];
    for (rect, label, active, target) in pills {
        let targeted = active_target == Some(target);
        let hovered = ctx.is_hovered(rect);
        let (fill, border, fg) = control_style(active, targeted, hovered, theme::PRIMARY);
        ctx.canvas.draw_round_rect(
            rect,
            6,
            Some(fill),
            Some((border, if targeted { 2 } else { 1 })),
        );
        ctx.canvas
            .draw_mono_text(rect, label, 10, true, fg, TextAlign::Center);
        ctx.register_hit(rect, UiAction::BeginCapture(target));
    }
}

fn draw_telemetry_bar(ctx: &mut UiCtx<'_, '_>, state: &AppState, bar: Rect) {
    ctx.low_card(bar);
    let pad = &state.mapped_state;
    let xbox_line = format!(
        "Xbox Out:  Btn=0x{:04X}   LT={:<3}   RT={:<3}   LX={:<6}   LY={:<6}   RX={:<6}   RY={:<6}",
        pad.w_buttons,
        pad.b_left_trigger,
        pad.b_right_trigger,
        pad.s_thumb_lx,
        pad.s_thumb_ly,
        pad.s_thumb_rx,
        pad.s_thumb_ry
    );
    ctx.canvas.draw_mono_text(
        Rect::new(bar.x + 12, bar.y + 4, bar.w - 24, 20),
        &xbox_line,
        11,
        false,
        theme::PRIMARY,
        TextAlign::Center,
    );

    let raw = &state.raw_state;
    let pressed: Vec<String> = raw
        .buttons
        .iter()
        .enumerate()
        .filter(|(_, p)| **p)
        .map(|(i, _)| format!("B{}", i + 1))
        .collect();
    let btn_str = if pressed.is_empty() {
        "none".to_string()
    } else {
        pressed.join(",")
    };
    let pov = if raw.povs[0] < 0 {
        "center".to_string()
    } else {
        format!("{}deg", raw.povs[0] / 100)
    };
    let raw_line = format!(
        "Raw DirectInput:  Btn=[{btn_str}]   POV={pov}   X={}  Y={}  Z={}  RZ={}",
        raw.axes[0], raw.axes[1], raw.axes[2], raw.axes[5]
    );
    ctx.canvas.draw_mono_text(
        Rect::new(bar.x + 12, bar.y + 24, bar.w - 24, 20),
        &raw_line,
        11,
        false,
        theme::ON_SURFACE_VARIANT,
        TextAlign::Center,
    );
}

fn control_style(
    pressed: bool,
    targeted: bool,
    hovered: bool,
    accent: Color,
) -> (Color, Color, Color) {
    if targeted {
        (
            theme::WARNING_CONTAINER,
            theme::WARNING,
            theme::ON_WARNING_CONTAINER,
        )
    } else if pressed {
        (accent, accent, theme::ON_PRIMARY)
    } else if hovered {
        (theme::SURFACE_HIGH_HOVER, theme::PRIMARY, theme::ON_SURFACE)
    } else {
        (
            theme::SURFACE_HIGH,
            theme::OUTLINE_VARIANT,
            theme::ON_SURFACE_VARIANT,
        )
    }
}
