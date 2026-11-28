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
        "Perbaiki Stik",
        "Ikuti panduan tombol di bawah, atau klik tombol di gambar stik untuk ubah satu per satu.",
    );

    ctx.button(
        Rect::new(x + cw - 388, y + 8, 96, 36),
        "Kembali",
        ButtonVariant::Secondary,
        UiAction::SelectTab(ScreenTab::Devices),
    );

    ctx.button(
        Rect::new(x + cw - 282, y + 8, 134, 36),
        "Ubah Mapping",
        ButtonVariant::Secondary,
        UiAction::SelectTab(ScreenTab::Mapping),
    );

    if state.wizard.is_some() {
        ctx.button(
            Rect::new(x + cw - 138, y + 8, 138, 36),
            "Selesai",
            ButtonVariant::Warning,
            UiAction::WizardFinish,
        );
    } else {
        ctx.button(
            Rect::new(x + cw - 138, y + 8, 138, 36),
            "Mulai Panduan",
            ButtonVariant::Primary,
            UiAction::StartWizard,
        );
    }

    let mut canvas_y = y + 66;
    if let Some(wiz) = &state.wizard {
        let banner = Rect::new(x, canvas_y, cw, 44);
        let msg = if wiz.capture.waiting_for_release {
            format!(
                "Langkah {}/{}: Lepas stik & tombol dulu, lalu {}...",
                wiz.step + 1,
                MappingTarget::WIZARD_ORDER.len(),
                wiz.capture.target.prompt_hint()
            )
        } else {
            format!(
                "Langkah {}/{}: Tekan / gerakkan {} di stik lo sekarang!",
                wiz.step + 1,
                MappingTarget::WIZARD_ORDER.len(),
                wiz.capture.target.prompt_hint()
            )
        };
        ctx.alert_bar(banner, &msg, BadgeStyle::Warning, None);
        ctx.button(
            Rect::new(banner.x + banner.w - 188, banner.y + 7, 86, 30),
            "Lewati",
            ButtonVariant::Secondary,
            UiAction::WizardSkip,
        );
        ctx.button(
            Rect::new(banner.x + banner.w - 94, banner.y + 7, 84, 30),
            "Selesai",
            ButtonVariant::Primary,
            UiAction::WizardFinish,
        );
        canvas_y += 54;
    } else if let Some(cap) = &state.capture {
        let banner = Rect::new(x, canvas_y, cw, 42);
        let msg = format!(
            "Mengatur {} — tekan / gerakkan {} di stik lo...",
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
