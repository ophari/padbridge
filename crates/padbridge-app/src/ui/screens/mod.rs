pub mod calibrate;
pub mod devices;
pub mod diagnostics;
pub mod games;
pub mod mapping;

use crate::ui::components::UiCtx;
use crate::ui::state::{AppState, ScreenTab};

pub fn draw_active_screen(ctx: &mut UiCtx<'_, '_>, state: &AppState) {
    match state.tab {
        ScreenTab::Devices => devices::draw(ctx, state),
        ScreenTab::Calibrate => calibrate::draw(ctx, state),
        ScreenTab::Mapping => mapping::draw(ctx, state),
        ScreenTab::Games => games::draw(ctx, state),
        ScreenTab::Diagnostics => diagnostics::draw(ctx, state),
    }
}
