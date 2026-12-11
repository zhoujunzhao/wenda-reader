use crate::config::{flush_config_to_disk, TaskRegistry};
use crate::constants::{HIDE_REMAIN, MAX_TAB_COUNT, SIDE_WINDOW_SIZE, WINDOW_TITLE};
use crate::models::SidePosition;
use crate::state::AppGlobalState;
use crate::tab_ops::{capture_webview_scroll, get_tab_id};
use chrono::Utc;
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, LogicalPosition, Manager, Window};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetClassNameW, GetCursorPos, GetWindow, GetWindowThreadProcessId,
    WindowFromPoint, GA_ROOT, GW_OWNER,
};

/// 获取屏幕宽高，返回逻辑像素
pub fn get_screen_size(app: AppHandle) -> (f64, f64) {
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let size = monitor.size();
        let scale_factor = monitor.scale_factor();

        let logical_w = size.width as f64 / scale_factor;
        let logical_h = size.height as f64 / scale_factor;
        (logical_w, logical_h)
    } else {
        (1920.0, 1080.0)
    }
}

pub fn set_side_position(
    side_window: &Window,
    side_position: SidePosition,
    screen_width: f64,
    screen_height: f64,
) {
    let mut x = screen_width / 2.0 - SIDE_WINDOW_SIZE.width / 2.0;
    let mut y = HIDE_REMAIN - SIDE_WINDOW_SIZE.height;

    match side_position {
        SidePosition::TopLeft => {
            x = screen_width / 4.0 - SIDE_WINDOW_SIZE.width / 2.0;
        }
        SidePosition::TopRight => {
            x = (screen_width / 4.0) * 3.0 + SIDE_WINDOW_SIZE.width / 2.0;
        }
        SidePosition::Left => {
            x = HIDE_REMAIN - SIDE_WINDOW_SIZE.width;
            y = screen_height / 2.0 - SIDE_WINDOW_SIZE.height / 2.0;
        }
        SidePosition::Right => {
            x = screen_width - HIDE_REMAIN;
            y = screen_height / 2.0 - SIDE_WINDOW_SIZE.height / 2.0;
        }
        SidePosition::TopCenter => {}
    }

    side_window
        .set_position(LogicalPosition::new(x, y))
        .expect("初始化设置边窗位置失败");
}

pub fn modify_window_title(window: Window, tab_id: &str, _title: &str) {
    let app_store = window.app_handle().state::<AppGlobalState>();
    let selected_tab_id = app_store.get_selected_tab_id();
    if selected_tab_id != tab_id {
        return;
    }
    let mut new_title: String = WINDOW_TITLE.to_string();
    if _title.is_empty() {
        if let Some(tab) = app_store.get_open_tabs_tab(&selected_tab_id) {
            new_title = format!("{} - {}", WINDOW_TITLE, tab.title);
        }
    } else {
        new_title = format!("{} - {}", WINDOW_TITLE, _title);
    }
    let _ = window.set_title(&new_title);
}

/// 初始化系统托盘与异步安全退出逻辑
pub fn setup_tray(app: &mut App) -> tauri::Result<()> {
    let open_cfg_i =
        MenuItem::with_id(app, "tray-open-config", "打开配置目录", true, None::<&str>)?;
    let quit_i = MenuItem::with_id(app, "tray-quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_id_and_items(app, "tray-menu", &[&open_cfg_i, &quit_i])?;

    let _tray = TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .show_menu_on_left_click(false)
        .menu(&menu)
        .tooltip(WINDOW_TITLE)
        .on_menu_event(|app_handle, event| match event.id.as_ref() {
            "tray-open-config" => {
                let config_path = app_handle
                    .state::<AppGlobalState>()
                    .get_config_file_path();
                let path = std::path::Path::new(&config_path);

                if path.exists() {
                    let _ = std::process::Command::new("explorer")
                        .arg(format!("/select,{}", config_path))
                        .spawn();
                } else if let Some(parent_dir) = path.parent() {
                    let _ = std::fs::create_dir_all(parent_dir);
                    let _ = std::process::Command::new("explorer")
                        .arg(parent_dir)
                        .spawn();
                }
            }
            "tray-quit" => {
                if !app_handle.state::<AppGlobalState>().try_begin_quit() {
                    return;
                }

                if let Some(window) = app_handle.get_window("main") {
                    let _ = window.hide();
                }
                if let Some(window) = app_handle.get_window("side_window") {
                    let _ = window.hide();
                }

                for i in 1..=MAX_TAB_COUNT {
                    if let Some(webview) = app_handle.get_webview(&get_tab_id(i)) {
                        capture_webview_scroll(&webview);
                    }
                }

                let handle = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(200)).await;

                    if let Some(registry) = handle.try_state::<TaskRegistry>() {
                        registry.abort_all();
                    }

                    flush_config_to_disk(&handle);

                    if handle.tray_by_id("tray-menu").is_some() {
                        let _ = handle.remove_tray_by_id("tray-menu");
                    }

                    for (_name, window) in handle.webview_windows() {
                        let _ = window.close();
                    }
                    if let Some(window) = handle.get_window("side_window") {
                        let _ = window.close();
                    }
                    if let Some(window) = handle.get_window("main") {
                        let _ = window.close();
                    }

                    handle.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = event
            {
                if let Some(window) = tray.app_handle().get_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        })
        .build(app)?;

    Ok(())
}

/// 启动鼠标位置监控任务（控制主窗口与侧边条显隐）
pub fn spawn_window_position_task(main_window: Window, side_window: Window) -> JoinHandle<()> {
    let mut last_valid_status = false;
    let mut trigger_show_time = Utc::now().timestamp_millis() - 1000;

    #[cfg(target_os = "windows")]
    let hwnd_main_raw = main_window.hwnd().unwrap().0 as isize;
    #[cfg(target_os = "windows")]
    let hwnd_side_raw = side_window.hwnd().unwrap().0 as isize;

    tauri::async_runtime::spawn(async move {
        loop {
            match main_window.is_always_on_top() {
                Ok(false) => {
                    let _ = main_window.set_always_on_top(true);
                }
                Err(_) => break,
                _ => {}
            }
            match side_window.is_always_on_top() {
                Ok(false) => {
                    let _ = side_window.set_always_on_top(true);
                }
                Err(_) => break,
                _ => {}
            }

            let is_top = is_window_under_mouse(hwnd_main_raw, hwnd_side_raw);
            let now = Utc::now().timestamp_millis();

            if is_top != last_valid_status && (now - trigger_show_time) > 800 {
                if is_top {
                    trigger_show_time = now;
                    main_window.show().expect("设置主窗体显示时失败！");
                    side_window.hide().expect("边条窗体设置显隐藏失败！");
                } else {
                    let selected_id = main_window
                        .app_handle()
                        .state::<AppGlobalState>()
                        .get_selected_tab_id();
                    if let Some(webview) = main_window.get_webview(&selected_id) {
                        capture_webview_scroll(&webview);
                    }
                    side_window.show().expect("边条窗体设置显示失败！");
                    main_window.hide().expect("主窗体设置隐藏失败！");
                }
                last_valid_status = is_top;
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
    })
}

/// 判断鼠标是否在指定窗口的矩形范围内
#[cfg(target_os = "windows")]
pub fn is_window_under_mouse(hwnd_main: isize, hwnd_side: isize) -> bool {
    unsafe {
        let mut point = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut point) != 0 {
            let hwnd_under_mouse = WindowFromPoint(point);
            let hwnd_root = GetAncestor(hwnd_under_mouse, GA_ROOT) as isize;
            if hwnd_root == hwnd_main || hwnd_root == hwnd_side {
                return true;
            }

            let mut class_name = [0u16; 256];
            let mut is_menu = false;
            let len = GetClassNameW(
                hwnd_under_mouse,
                class_name.as_mut_ptr(),
                class_name.len() as i32,
            );
            if len > 0 && String::from_utf16_lossy(&class_name[..len as usize]) == "#32768" {
                is_menu = true;
            } else {
                let mut current_depth = 0;
                let max_safe_depth = 10;

                let mut hwnd_target = hwnd_under_mouse;
                let mut owner_hwnd = GetWindow(hwnd_target, GW_OWNER);
                while !owner_hwnd.is_null() && current_depth < max_safe_depth {
                    hwnd_target = owner_hwnd;
                    current_depth += 1;
                    owner_hwnd = GetWindow(hwnd_target, GW_OWNER);
                }

                let root_hwnd = hwnd_target as isize;
                if root_hwnd == hwnd_main || root_hwnd == hwnd_side {
                    return true;
                }
            }

            let mut our_process_id = 0u32;
            GetWindowThreadProcessId(hwnd_main as HWND, &mut our_process_id);

            let mut target_process_id = 0u32;
            GetWindowThreadProcessId(hwnd_under_mouse, &mut target_process_id);
            return target_process_id == our_process_id && !is_menu;
        }
    }
    false
}