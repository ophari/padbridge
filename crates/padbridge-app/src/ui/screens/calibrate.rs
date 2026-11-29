use padbridge_ffi::Rect;

use crate::ui::components::{BadgeStyle, ButtonVariant, UiCtx};
use crate::ui::gamepad;
use crate::ui::state::{AppState, MappingTarget, ScreenTab, UiAction};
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
        cw - 400,
        "Fix Controller",
        "Follow the button guide below, or click any button on the controller to remap it.",
    );

    ctx.button(
        Rect::new(x + cw - 388, y + 8, 96, 36),
        "Back",
        ButtonVariant::Secondary,
        UiAction::SelectTab(ScreenTab::Devices),
    );

    ctx.button(
        Rect::new(x + cw - 282, y + 8, 134, 36),
        "Edit Mapping",
        ButtonVariant::Secondary,
        UiAction::SelectTab(ScreenTab::Mapping),
    );

    if state.wizard.is_some() {
        ctx.button(
            Rect::new(x + cw - 138, y + 8, 138, 36),
            "Done",
            ButtonVariant::Warning,
            UiAction::WizardFinish,
        );
    } else {
        ctx.button(
            Rect::new(x + cw - 138, y + 8, 138, 36),
            "Start Guide",
            ButtonVariant::Primary,
            UiAction::StartWizard,
        );
    }

    let mut canvas_y = y + 66;
    if let Some(wiz) = &state.wizard {
        let banner = Rect::new(x, canvas_y, cw, 44);
        let msg = if wiz.capture.waiting_for_release {
            format!(
                "Step {}/{}: Release sticks & buttons first, then {}...",
                wiz.step + 1,
                MappingTarget::WIZARD_ORDER.len(),
                wiz.capture.target.prompt_hint()
            )
        } else {
            format!(
                "Step {}/{}: Press or move {} on your controller now!",
                wiz.step + 1,
                MappingTarget::WIZARD_ORDER.len(),
                wiz.capture.target.prompt_hint()
            )
        };
        ctx.alert_bar(banner, &msg, BadgeStyle::Warning, None);
        ctx.button(
            Rect::new(banner.x + banner.w - 188, banner.y + 7, 86, 30),
            "Skip",
            ButtonVariant::Secondary,
            UiAction::WizardSkip,
        );
        ctx.button(
            Rect::new(banner.x + banner.w - 94, banner.y + 7, 84, 30),
            "Done",
            ButtonVariant::Primary,
            UiAction::WizardFinish,
        );
        canvas_y += 54;
    } else if let Some(cap) = &state.capture {
        let banner = Rect::new(x, canvas_y, cw, 42);
        let msg = format!(
            "Mapping {} — press or move {} on your controller...",
            cap.target.label(),
            cap.target.prompt_hint()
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
}
