//! Keep the transparent area around a selection review click-through while it animates.
#[cfg(not(target_os = "windows"))]
use std::{sync::Mutex, time::Duration};
#[cfg(not(target_os = "windows"))]
use tauri::Manager;
use tauri::WebviewWindow;

#[cfg(not(target_os = "windows"))]
#[derive(Default)]
pub struct CopyPillHitTest(Mutex<HitTest>);

#[cfg(not(target_os = "windows"))]
#[derive(Default)]
struct HitTest {
    rect: Option<[f64; 4]>,
    tracking: bool,
}

#[cfg(not(target_os = "windows"))]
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
    #[cfg(target_os = "windows")]
    restrict_window_region(window, rect);
    #[cfg(not(target_os = "windows"))]
    track_cursor(window, rect);
}

// On Windows, toggling ignore-cursor-events also toggles WS_EX_LAYERED. That can make
// WebView2's transparent composition window blank when the pointer leaves the panel.
#[cfg(target_os = "windows")]
fn restrict_window_region(window: WebviewWindow, rect: Option<[f64; 4]>) {
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn};

    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Ok(hwnd) = target.hwnd() else { return };
        let Some([x, y, width, height]) = rect else {
            unsafe { SetWindowRgn(hwnd.0, null_mut(), 1) };
            return;
        };
        let Ok(scale) = target.scale_factor() else {
            return;
        };
        // Keep a small allowance for rounding at the glass border while following the CSS shell.
        let left = ((x - 2.0) * scale).floor() as i32;
        let top = ((y - 2.0) * scale).floor() as i32;
        let right = ((x + width + 2.0) * scale).ceil() as i32;
        let bottom = ((y + height + 2.0) * scale).ceil() as i32;
        let corner = (32.0 * scale).round() as i32;
        unsafe {
            let region = CreateRoundRectRgn(left, top, right, bottom, corner, corner);
            // SetWindowRgn takes ownership only on success.
            if !region.is_null() && SetWindowRgn(hwnd.0, region, 1) == 0 {
                DeleteObject(region);
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn track_cursor(window: WebviewWindow, rect: Option<[f64; 4]>) {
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
