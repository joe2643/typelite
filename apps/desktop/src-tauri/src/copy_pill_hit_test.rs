//! Keep the transparent area around a selection review click-through while it animates.
use std::{sync::Mutex, time::Duration};
use tauri::{Manager, WebviewWindow};

#[derive(Default)]
pub struct CopyPillHitTest(Mutex<HitTest>);

#[derive(Default)]
struct HitTest {
    rect: Option<[f64; 4]>,
    tracking: bool,
}

fn cursor_inside(window: &WebviewWindow, [x, y, width, height]: [f64; 4]) -> Option<bool> {
    let origin = window.outer_position().ok()?;
    let cursor = window.cursor_position().ok()?;
    let scale = window.scale_factor().ok()?;
    let local_x = (cursor.x - f64::from(origin.x)) / scale;
    let local_y = (cursor.y - f64::from(origin.y)) / scale;
    Some(local_x >= x && local_x < x + width && local_y >= y && local_y < y + height)
}

#[tauri::command]
pub fn set_copy_pill_hit_rect(window: WebviewWindow, rect: Option<[f64; 4]>) {
    if window.label() != "capsule"
        || rect.is_some_and(|rect| rect.iter().any(|value| !value.is_finite()))
    {
        return;
    }
    let shared = window.state::<CopyPillHitTest>();
    {
        let mut state = shared.0.lock().unwrap_or_else(|error| error.into_inner());
        state.rect = rect;
        if rect.is_none() || state.tracking {
            return;
        }
        state.tracking = true;
    }

    std::thread::spawn(move || {
        let shared = window.state::<CopyPillHitTest>();
        let mut passing = false;
        loop {
            let rect = {
                let mut state = shared.0.lock().unwrap_or_else(|error| error.into_inner());
                let Some(rect) = state.rect else {
                    if passing {
                        let _ = window.set_ignore_cursor_events(false);
                    }
                    state.tracking = false;
                    break;
                };
                rect
            };
            if let Some(inside) = cursor_inside(&window, rect) {
                if inside == passing && window.set_ignore_cursor_events(!inside).is_ok() {
                    if !inside {
                        crate::overlay_window::clear_web_hover(&window);
                    }
                    passing = !inside;
                }
            }
            std::thread::sleep(Duration::from_millis(16));
        }
    });
}
