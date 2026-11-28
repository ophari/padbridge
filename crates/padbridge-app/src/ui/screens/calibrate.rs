use padbridge_ffi::{Rect, TextAlign};

use crate::ui::components::{BadgeStyle, ButtonVariant, UiCtx};
use crate::ui::gamepad;
use crate::ui::state::{AppState, MappingTarget, UiAction};
use crate::ui::theme;

pub fn draw(ctx: &mut UiCtx<'_, '_>, state: &AppState) {
    let w = ctx.canvas.width();
    let h = ctx.canvas.height();
    let x = theme::PAD_X;
    let cw = w - theme::PAD_X * 2;
    let y = theme::CONTENT_TOP;

    ctx.page_header(
        x,
        y,
        cw - 350,
        "Interactive Controller Calibrate & Live Test",
        "Click any button or stick on the visual gamepad to bind it, or launch Guided Calibrate.",
    );

    // Active device badge next to subtitle / top controls
    let dev_name = state.active_device_name();
    let pill_w = (dev_name.len() as i32 * 7 + 34).clamp(110, 220);
    let dev_style = if state.devices.is_empty() {
        BadgeStyle::Neutral
    } else {
        BadgeStyle::Success
    };
    ctx.badge_pill(
        Rect::new(x + cw - 344 - pill_w - 12, y + 12, pill_w, 26),
        dev_name,
        dev_style,
        true,
    );

    ctx.button(
        Rect::new(x + cw - 344, y + 8, 148, 36),
        "Zero Stick Center",
        ButtonVariant::Secondary,
        UiAction::ZeroStickCenter,
    );

    if state.wizard.is_some() {
        ctx.button(
            Rect::new(x + cw - 186, y + 8, 186, 36),
            "Finish Guided Calibrate",
            ButtonVariant::Warning,
            UiAction::WizardFinish,
        );
    } else {
        ctx.button(
            Rect::new(x + cw - 186, y + 8, 186, 36),
            "Start Guided Calibrate",
            ButtonVariant::Primary,
            UiAction::StartWizard,
        );
    }

    let mut canvas_y = y + 66;
    if let Some(wiz) = &state.wizard {
        let banner = Rect::new(x, canvas_y, cw, 44);
        let msg = if wiz.capture.waiting_for_release {
            format!(
                "Step {}/{}: Release all buttons/sticks first, then press {}...",
                wiz.step + 1,
                MappingTarget::WIZARD_ORDER.len(),
                wiz.capture.target.label()
            )
        } else {
            format!(
                "Step {}/{}: Press or move {} on your physical controller now!",
                wiz.step + 1,
                MappingTarget::WIZARD_ORDER.len(),
                wiz.capture.target.label()
            )
        };
        ctx.alert_bar(banner, &msg, BadgeStyle::Warning, None);
        ctx.button(
            Rect::new(banner.x + banner.w - 188, banner.y + 7, 86, 30),
            "Skip Step",
            ButtonVariant::Secondary,
            UiAction::WizardSkip,
        );
        ctx.button(
            Rect::new(banner.x + banner.w - 94, banner.y + 7, 84, 30),
            "Finish",
            ButtonVariant::Primary,
            UiAction::WizardFinish,
        );
        canvas_y += 54;
    } else if let Some(cap) = &state.capture {
        let banner = Rect::new(x, canvas_y, cw, 42);
        let msg = format!(
            "Capturing {} — press the button or move the axis on your physical gamepad...",
            cap.target.label()
        );
        ctx.alert_bar(
            banner,
            &msg,
            BadgeStyle::Warning,
            Some(UiAction::CancelCapture),
        );
        canvas_y += 52;
    }

    let canvas_h = (h - theme::FOOTER_H - 18 - canvas_y).max(360);
    gamepad::draw_interactive_gamepad(ctx, state, Rect::new(x, canvas_y, cw, canvas_h));

    // Tiny subtle footer hint right above status bar only if needed (kept clean)
    let _ = TextAlign::Left;
}
