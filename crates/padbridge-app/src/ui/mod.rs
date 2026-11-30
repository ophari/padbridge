mod actions;
mod capture;
mod chrome;
mod components;
mod gamepad;
mod games_actions;
mod screens;
mod state;
mod theme;

use std::path::PathBuf;

use padbridge_ffi::{
    AppEvent, Canvas, Rect, TrayMenuItem, WindowConfig, WindowHandle, WindowHandler, run_window,
};

use crate::logger;
use crate::ui::actions::RuntimeHandle;
use crate::ui::components::UiCtx;
use crate::ui::state::{AppState, UiAction};

const TRAY_CMD_OPEN: u32 = 1001;
const TRAY_CMD_TOGGLE_MAPPER: u32 = 1002;
const TRAY_CMD_QUIT: u32 = 1003;

fn resolve_profiles_dir() -> PathBuf {
    if let Ok(cwd) = std::env::current_dir()
        && cwd.join("profiles").is_dir()
        && cwd.join("Cargo.toml").is_file()
    {
        return cwd.join("profiles");
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        return dir.join("profiles");
    }
    PathBuf::from("profiles")
}

pub fn run_gui() -> Result<(), String> {
    let state = AppState::new(resolve_profiles_dir(), logger::default_log_path());
    let app = PadBridgeApp {
        state,
        rt: RuntimeHandle::new(),
        hit_regions: Vec::new(),
        hover: None,
    };

    run_window(
        WindowConfig {
            title: "PadBridge — Controller Bridge".to_string(),
            width: theme::WINDOW_W,
            height: theme::WINDOW_H,
            tray_tooltip: "PadBridge".to_string(),
            timer_ms: 40,
        },
        app,
    )
}

struct PadBridgeApp {
    state: AppState,
    rt: RuntimeHandle,
    hit_regions: Vec<(Rect, UiAction)>,
    hover: Option<(i32, i32)>,
}

impl PadBridgeApp {
    fn hit_test(&self, x: i32, y: i32) -> Option<UiAction> {
        self.hit_regions
            .iter()
            .rev()
            .find(|(rect, _)| rect.contains(x, y))
            .map(|(_, action)| action.clone())
    }

    fn shutdown(&mut self) {
        self.rt.stop_mapper();
        games_actions::cleanup_all_installed_games(&mut self.state, &self.rt);
    }
}

impl Drop for PadBridgeApp {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl WindowHandler for PadBridgeApp {
    fn paint(&mut self, canvas: &mut Canvas<'_>) {
        let w = canvas.width();
        let h = canvas.height();
        canvas.fill_rect(Rect::new(0, 0, w, h), theme::BG);

        self.hit_regions.clear();
        let mut ctx = UiCtx {
            canvas,
            hit_regions: &mut self.hit_regions,
            hover: self.hover,
        };
        chrome::draw_header(&mut ctx, &self.state);
        screens::draw_active_screen(&mut ctx, &self.state);
        chrome::draw_footer(&mut ctx, &self.state);
    }

    fn on_event(&mut self, event: AppEvent, window: &WindowHandle) {
        match event {
            AppEvent::Created => {
                actions::init_runtime(&mut self.state, &mut self.rt, window);
                window.invalidate();
            }
            AppEvent::MouseMove { x, y } => {
                let prev_hit = self.hover.and_then(|(px, py)| self.hit_test(px, py));
                self.hover = Some((x, y));
                let next_hit = self.hit_test(x, y);
                if prev_hit != next_hit {
                    window.invalidate();
                }
            }
            AppEvent::MouseDown { x, y } => {
                if let Some(action) = self.hit_test(x, y) {
                    actions::handle_action(&mut self.state, &mut self.rt, action, window);
                }
            }
            AppEvent::Timer => {
                if actions::tick_runtime(&mut self.state, &mut self.rt, window) {
                    window.invalidate();
                }
            }
            AppEvent::TrayLeftClick => {
                window.show();
                window.invalidate();
            }
            AppEvent::TrayRightClick => {}
            AppEvent::TrayMenuCommand(cmd) => match cmd {
                TRAY_CMD_OPEN => {
                    window.show();
                    window.invalidate();
                }
                TRAY_CMD_TOGGLE_MAPPER => {
                    actions::toggle_mapper(&mut self.state, &mut self.rt, window);
                    window.invalidate();
                }
                TRAY_CMD_QUIT => {
                    self.shutdown();
                    window.quit();
                }
                _ => {}
            },
            AppEvent::CloseRequested => {
                self.shutdown();
                window.quit();
            }
        }
    }

    fn tray_menu_items(&self) -> Vec<TrayMenuItem> {
        let mapper_lbl = if self.state.mapper_running {
            "Stop Mapper"
        } else {
            "Start Mapper"
        };
        vec![
            TrayMenuItem::Action {
                id: TRAY_CMD_OPEN,
                label: "Open PadBridge".to_string(),
            },
            TrayMenuItem::Action {
                id: TRAY_CMD_TOGGLE_MAPPER,
                label: mapper_lbl.to_string(),
            },
            TrayMenuItem::Separator,
            TrayMenuItem::Action {
                id: TRAY_CMD_QUIT,
                label: "Quit".to_string(),
            },
        ]
    }
}
