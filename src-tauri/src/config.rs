use crate::constants::{BLANK_PAGE, SETTING_PAGE_URL};
use crate::models::{SidePosition, Tab};
use crate::state::AppGlobalState;
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, LogicalSize, Manager, Window, Wry};
use tauri_plugin_store::{Store, StoreExt};
use tauri_plugin_autostart::ManagerExt;

#[derive(Default)]
pub struct TaskRegistry(pub Mutex<Vec<JoinHandle<()>>>);

impl TaskRegistry {
    pub fn add(&self, handle: JoinHandle<()>) {
        if let Ok(mut list) = self.0.lock() {
            list.push(handle);
        }
    }

    pub fn abort_all(&self) {
        if let Ok(mut list) = self.0.lock() {
            for handle in list.drain(..) {
                handle.abort();
            }
            log::info!("所有后台异步任务已全部终止");
        }
    }
}

pub fn get_config_store(app_handle: &AppHandle) -> Arc<Store<Wry>> {
    let file_path = app_handle
        .state::<AppGlobalState>()
        .get_config_file_path();
    app_handle.store(file_path).unwrap()
}

pub fn read_window_size(app_handle: &AppHandle) -> Option<LogicalSize<f64>> {
    let store = get_config_store(app_handle);

    if let Some(val) = store.get("windowSize") {
        if let Ok(size) = serde_json::from_value(val) {
            return serde_json::from_value(size).ok();
        }
        return None;
    }
    None
}

pub fn get_side_position(window: Window) -> SidePosition {
    let store = get_config_store(window.app_handle());
    let state = window.app_handle().state::<AppGlobalState>();
    if let Some(val) = store.get("sidePosition") {
        if let Ok(pos) = serde_json::from_value(val) {
            state.set_side_position(pos, false);
        }
    }
    state.get_side_position()
}

/// 立即将内存中的变更原子快照并同步写入配置文件
pub fn flush_config_to_disk(app_handle: &AppHandle) {
    let app_store = app_handle.state::<AppGlobalState>();

    let snapshot = {
        let mut inner = app_store.inner.lock().unwrap();
        if !inner.is_update {
            return;
        }
        inner.is_update = false;

        let valid_tabs: HashMap<String, Tab> = inner
            .open_tabs
            .iter()
            .filter(|(_, t)| t.url != BLANK_PAGE && !t.url.ends_with(SETTING_PAGE_URL))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        (
            inner.config_file_path.clone(),
            valid_tabs,
            inner.window_size,
            inner.side_position.clone(),
            inner.auto_start,
        )
    };

    let (file_path, tabs, new_size, side_position, auto_start) = snapshot;
    if let Ok(store) = app_handle.store(file_path) {
        store.set("historyTabs", json!(tabs));
        store.set("windowSize", json!(new_size));
        store.set("sidePosition", json!(side_position));
        store.set("autoStart", json!(auto_start));
        if let Err(e) = store.save() {
            log::error!("保存配置文件失败: {:?}", e);
            app_store.set_is_update(true);
        } else {
            log::info!("配置文件已成功保存到磁盘");
        }
    }
}

/// 启动后台按需防抖写盘任务（1.5秒防抖 + 5秒最大等待上限）
pub fn spawn_config_writer_task(app_handle: AppHandle) -> JoinHandle<()> {
    let save_notify = app_handle.state::<AppGlobalState>().save_notify.clone();

    tauri::async_runtime::spawn(async move {
        loop {
            save_notify.notified().await;
            let first_trigger = tokio::time::Instant::now();
            let max_deadline = first_trigger + Duration::from_secs(5);

            loop {
                let debounce_sleep = tokio::time::sleep(Duration::from_millis(1500));
                let max_wait_sleep = tokio::time::sleep_until(max_deadline);

                tokio::select! {
                    _ = save_notify.notified() => {
                        continue;
                    }
                    _ = debounce_sleep => {
                        break;
                    }
                    _ = max_wait_sleep => {
                        break;
                    }
                }
            }

            if app_handle.state::<AppGlobalState>().is_quitting() {
                break;
            }
            flush_config_to_disk(&app_handle);
        }
    })
}

/// 启动时读取配置文件中的 autoStart 状态并同步到系统开机启动项（防止移动 exe 路径后失效）
pub fn sync_auto_start_on_boot(app_handle: &AppHandle) {
    let store = get_config_store(app_handle);
    let app_store = app_handle.state::<AppGlobalState>();

    if let Some(cfg_enable) = store.get("autoStart").and_then(|v| v.as_bool()) {
        app_store.set_auto_start(cfg_enable, false);
        let autolaunch = app_handle.autolaunch();
        if cfg_enable {
            // 无论当前是否已启用，重新调用 enable() 以刷新最新 exe 路径
            if let Err(e) = autolaunch.enable() {
                log::warn!("启动同步开机自启路径失败: {:?}", e);
            }
        } else if autolaunch.is_enabled().unwrap_or(false) {
            let _ = autolaunch.disable();
        }
    } else {
        // 配置文件尚无该字段时，以当前系统状态初始化内存并写入配置
        let sys_enable = app_handle.autolaunch().is_enabled().unwrap_or(false);
        app_store.set_auto_start(sys_enable, true);
    }
}

