use crate::config::get_config_store;
use crate::constants::{
    BLANK_PAGE, ID_FIRST_PAGE_ID, ID_FIRST_PAGE_TITLE, ID_FIRST_PAGE_URL, ID_TOP_VIEW,
    MAX_TAB_COUNT, SETTING_PAGE_URL, WECHAT_READER_DOMAIN, WECHAT_READER_URL,
};
use crate::models::{SidePosition, Tab, TabAttrName};
use crate::state::AppGlobalState;
use crate::window_ops::{get_screen_size, modify_window_title, set_side_position};
use serde_json::json;
use std::collections::HashMap;
use std::str::FromStr;
use std::time::Duration;
use tauri::{Emitter, Manager, Webview, Window};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

pub fn get_tab_id(idx: u32) -> String {
    format!("tab-{}", idx)
}

pub fn alert_show(window: Window, title: &str, message: &str) {
    let new_title = if title.is_empty() { "提示" } else { title };
    window
        .dialog()
        .message(message)
        .title(new_title)
        .parent(&window)
        .kind(MessageDialogKind::Info)
        .show(|_| {});
}

/// 判断指定 URL 是否需要记录滚动条位置
pub fn should_record_scroll(url: &str) -> bool {
    let lower = url.trim().to_lowercase();
    !lower.is_empty()
        && lower != BLANK_PAGE
        && !lower.contains(WECHAT_READER_DOMAIN)
        && !lower.ends_with(SETTING_PAGE_URL)
}

/// 命令指定 Webview 立即上报当前滚动位置并更新到对应的 Tab 属性中
pub fn capture_webview_scroll(webview: &Webview) {
    if let Ok(url) = webview.url() {
        if !should_record_scroll(url.as_str()) {
            return;
        }
        let _ = webview.eval(
            "if (typeof window.__wendaReportScroll === 'function') { window.__wendaReportScroll(); }",
        );
    }
}

/// 通过给定的 URL，判断是否需要在新的标签页打开
pub fn is_open_new_tab(window: &Window, url: String) -> (i8, String) {
    let mut target_url = url.trim().to_lowercase();
    if target_url.ends_with('/') {
        target_url = target_url.strip_suffix('/').unwrap().to_string();
    }
    let state = window.app_handle().state::<AppGlobalState>();
    let tabs = state.get_open_tabs();
    for tab in tabs.values() {
        if tab.url.trim().to_lowercase() == target_url {
            return (2, tab.id.clone());
        }
    }
    if target_url.contains(WECHAT_READER_URL) {
        (1, "".to_string())
    } else {
        (0, "".to_string())
    }
}

/// 获取空闲的 webview
pub fn get_idle_webview(window: &Window, tab_id: String) -> (String, Option<Webview>) {
    let state = window.app_handle().state::<AppGlobalState>();
    let tabs = state.get_open_tabs();
    if !tab_id.is_empty() && !tabs.contains_key(&tab_id) {
        let webview = window.get_webview(&tab_id);
        if webview.is_none() {
            return (tab_id, None);
        }
        return (tab_id, webview);
    }
    for i in 1..=MAX_TAB_COUNT {
        let id = get_tab_id(i);
        if !tabs.contains_key(&id) {
            let webview = window.get_webview(&id);
            if webview.is_none() {
                return (id, None);
            }
            return (id, webview);
        }
    }
    alert_show(
        window.clone(),
        "提示",
        &format!("最大只能打开{}个标签", MAX_TAB_COUNT),
    );
    (String::from(""), None)
}

/// 添加标签页（is_init: true 表示启动初始化恢复，不触发写盘）
pub fn add_tab(window: &Window, mut tab: Tab, is_show: bool, is_init: bool) {
    let (tab_id, webview) = get_idle_webview(window, tab.id.clone());
    if !tab_id.is_empty() && webview.is_some() {
        tab.id = tab_id;
        if let Ok(parsed) = tab.url.parse() {
            let _ = webview.unwrap().navigate(parsed);
        }
        let _tab = tab.clone();
        let state = window.app_handle().state::<AppGlobalState>();
        state.set_open_tabs_add(&_tab.id, _tab.clone(), !is_init);

        let _tab_id = tab.id.clone();
        if is_show {
            switch_webview(window.clone(), String::new(), _tab_id, false);
        }
        let mut payload = json!(tab);
        payload["isShow"] = json!(is_show);
        send_action_to_top_view(window, "addTab", payload);
    }
}

/// 判断标签页数量是否达到了最大值
pub fn send_is_tab_add(window: &Window, mut tabs_size: i32) {
    if tabs_size < 0 {
        tabs_size = window
            .app_handle()
            .state::<AppGlobalState>()
            .get_open_tabs_count();
    }
    let payload = json!({
        "isAdd": tabs_size < MAX_TAB_COUNT as i32,
    });
    send_action_to_top_view(window, "isAddTab", payload);
}

/// 切换 webview
pub fn switch_webview(
    window: Window,
    mut close_tab_id: String,
    mut show_tab_id: String,
    is_close_clear: bool,
) {
    let selected_tab_id = window
        .app_handle()
        .state::<AppGlobalState>()
        .get_selected_tab_id();
    if close_tab_id.is_empty() {
        close_tab_id = selected_tab_id.clone();
    }

    if let Some(close_webview) = window.get_webview(&close_tab_id) {
        if !is_close_clear {
            capture_webview_scroll(&close_webview);
        }
        if is_close_clear {
            let _ = close_webview.navigate(BLANK_PAGE.parse().unwrap());
        }
        let _ = close_webview.hide();
        if show_tab_id != selected_tab_id {
            if let Some(open_webview) = window.get_webview(&show_tab_id) {
                if let Ok(url) = open_webview.url() {
                    if url.as_str().contains(WECHAT_READER_URL) {
                        if let Some(tab) = open_webview
                            .app_handle()
                            .state::<AppGlobalState>()
                            .get_open_tabs_tab(&show_tab_id)
                        {
                            let mode = if tab.reader_mode.is_empty() {
                                "default".to_string()
                            } else {
                                tab.reader_mode
                            };
                            let js_code = format!("update_wenda_style('{}');", mode);
                            let _ = open_webview.eval(&js_code);

                            let payload = json!({
                                "tabId": show_tab_id,
                                "mode": mode,
                            });
                            send_action_to_top_view(&window, "doWidthValue", payload);
                        }
                    }
                }
                let _ = open_webview.show();
            } else {
                show_tab_id = ID_FIRST_PAGE_ID.to_string();
                if let Some(open_webview) = window.get_webview(ID_FIRST_PAGE_ID) {
                    let _ = open_webview.show();
                }
            }
            let _id = show_tab_id.clone();
            let app_store = window.app_handle().state::<AppGlobalState>();
            app_store.set_selected_tab_id(&show_tab_id);
            modify_window_title(window, &_id, "");
        }
    }
}
// region TopView前端动作处理

pub fn send_action_to_top_view(window: &Window, event_name: &str, data: serde_json::Value) {
    let payload = json!({
        "action": event_name,
        "data": data
    });
    if window.get_webview(ID_TOP_VIEW).is_none() {
        return;
    }

    let _ = window
        .app_handle()
        .emit_to(ID_TOP_VIEW, "top-view-action", payload);
}

#[tauri::command(async)]
pub fn receive_front_top_action(window: Window, action: String, data: serde_json::Value) {
    match action.as_str() {
        "beReady" => do_ready_notify(window),
        "tabSelected" => {
            if let Some(tab_id) = data.get("tabId").and_then(|v| v.as_str()) {
                switch_webview(window, String::new(), tab_id.to_string(), false);
            }
        }
        "tabClosed" => {
            let close_tab_id = data
                .get("closeTabId")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let active_tab_id = data
                .get("activeTabId")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            do_tab_closed(window, close_tab_id, active_tab_id);
        }
        "alertShow" => {
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let message = data.get("message").and_then(|v| v.as_str()).unwrap_or("");
            alert_show(window, title, message);
        }
        "addVoidTab" => do_add_void_tab(window),
        "openNewUrl" => {
            let tab_id = data
                .get("tabId")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let url = data
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            do_open_new_url(window, tab_id, url);
        }
        "changeWidthMode" => {
            let tab_id = data.get("tabId").and_then(|v| v.as_str()).unwrap_or("");
            let mode = data.get("mode").and_then(|v| v.as_str()).unwrap_or("default");
            do_change_width_mode(window, tab_id, mode);
        }
        "openSetting" => do_open_setting(window),
        "goHome" => {
            if let Some(web_view) = window.get_webview(ID_FIRST_PAGE_ID) {
                let _ = web_view.navigate(ID_FIRST_PAGE_URL.parse().unwrap());
            }
        }
        _ => {}
    }
}

fn do_open_setting(window: Window) {
    let app_store = window.app_handle().state::<AppGlobalState>();
    let tabs_size = app_store.get_open_tabs_count();
    if tabs_size >= MAX_TAB_COUNT as i32 {
        alert_show(window, "提示", "标签页数量达到最大值，无法打开设置页面");
        return;
    }
    let tabs = app_store.get_open_tabs();
    if let Some(tab) = tabs.values().find(|tab| tab.url.ends_with(SETTING_PAGE_URL)) {
        send_action_to_top_view(&window, "selectTab", json!({ "id": tab.id }));
        return;
    }
    let url = get_all_route_url(&window, SETTING_PAGE_URL);
    if url.is_empty() {
        log::info!("获取设置页面 Url 失败，不能为空");
        return;
    }
    add_tab(&window, Tab::new("", "设置", &url, true, ""), true, false);
}

fn get_all_route_url(window: &Window, sub_url: &str) -> String {
    if let Some(webview) = window.get_webview(ID_TOP_VIEW) {
        if let Ok(mut current_url) = webview.url() {
            current_url.set_fragment(Some(sub_url));
            return current_url.to_string();
        }
    }
    String::new()
}

fn do_add_void_tab(window: Window) {
    let tabs_size = window
        .app_handle()
        .state::<AppGlobalState>()
        .get_open_tabs_count();
    if tabs_size >= MAX_TAB_COUNT as i32 {
        send_is_tab_add(&window, tabs_size);
        alert_show(window, "提示", "标签页数量达到最大值，无法添加新标签页");
        return;
    }
    let (tab_id, webview) = get_idle_webview(&window, String::new());
    if tab_id.is_empty() || webview.is_none() {
        alert_show(window, "提示", "无法添加新标签页,请重试。");
        return;
    }
    add_tab(
        &window,
        Tab::new(&tab_id, "新页", BLANK_PAGE, true, ""),
        true,
        false,
    );
    send_is_tab_add(&window, -1);
}

fn do_open_new_url(window: Window, tab_id: String, url: String) {
    if url.is_empty() {
        return;
    }
    if let Some(webview) = window.get_webview(&tab_id) {
        if let Ok(parsed_url) = url.parse() {
            let state = window.app_handle().state::<AppGlobalState>();
            state.set_open_tabs_modify_val(
                webview.label(),
                TabAttrName::Url,
                serde_json::Value::String(url),
            );
            let _ = webview.navigate(parsed_url);
        }
    }
}

fn do_ready_notify(window: Window) {
    let payload = json!({
        "id": ID_FIRST_PAGE_ID,
        "title": ID_FIRST_PAGE_TITLE,
        "url": ID_FIRST_PAGE_URL,
        "closable": false,
        "isShow": true
    });
    send_action_to_top_view(&window, "addTab", payload);
    let state = window.app_handle().state::<AppGlobalState>();
    state.set_open_tabs_clear();

    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let store = get_config_store(window.app_handle());

        if let Some(val) = store.get("historyTabs") {
            let tabs_map: HashMap<String, Tab> =
                serde_json::from_value(val).unwrap_or_default();
            let mut sorted_tabs: Vec<Tab> = tabs_map.into_values().collect();
            sorted_tabs.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));

            log::info!("历史标签数量：{}", sorted_tabs.len());
            let mut list: Vec<String> = vec![];
            let mut i = 1;
            for val in sorted_tabs {
                tokio::time::sleep(Duration::from_millis(500)).await;
                if i >= MAX_TAB_COUNT {
                    break;
                }
                if list.contains(&val.url) {
                    continue;
                }
                let url = val.url.clone();
                add_tab(&window, val, false, true);
                send_is_tab_add(&window, -1);
                list.push(url);
                i += 1;
            }
            send_is_tab_add(&window, -1);
        }
    });
}

fn do_change_width_mode(window: Window, tab_id: &str, mode: &str) {
    if let Some(webview) = window.get_webview(tab_id) {
        if let Ok(url) = webview.url() {
            if url.as_str().contains(WECHAT_READER_URL) {
                let js_code = format!("update_wenda_style('{}');", mode);
                let _ = webview.eval(&js_code);
                window
                    .app_handle()
                    .state::<AppGlobalState>()
                    .set_open_tabs_modify_val(
                        webview.label(),
                        TabAttrName::ReaderMode,
                        serde_json::Value::String(mode.to_string()),
                    );
            }
        }
    }
}

fn do_tab_closed(window: Window, close_tab_id: String, active_tab_id: String) {
    switch_webview(window.clone(), close_tab_id.clone(), active_tab_id, true);

    let app_store = window.app_handle().state::<AppGlobalState>();
    app_store.set_open_tabs_remove(&close_tab_id);
    send_is_tab_add(&window, -1);
}

// endregion TopView前端动作处理

// region Setting前端动作处理

fn send_action_to_setting_view(window: &Window, event_name: &str, data: serde_json::Value) {
    let payload = json!({
        "action": event_name,
        "data": data
    });

    let app_store = window.app_handle().state::<AppGlobalState>();
    let tabs = app_store.get_open_tabs();
    if let Some(tab) = tabs.values().find(|tab| tab.url.ends_with(SETTING_PAGE_URL)) {
        let _ = window
            .app_handle()
            .emit_to(&tab.id, "setting-view-action", payload);
    }
}

#[tauri::command(async)]
pub fn receive_front_setting_action(window: Window, action: String, data: serde_json::Value) {
    match action.as_str() {
        "beSettingReady" => {
            do_setting_ready_notify(window);
        }
        "setSidePosition" => {
            let side_position = data
                .get("sidePosition")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            do_set_new_side_position(window, side_position);
        }
        "setAutoStart" => {
            let enable = data.get("enable").and_then(|v| v.as_bool()).unwrap_or(false);
            do_set_auto_start(window, enable);
        }
        _ => {}
    }
}

/**
 * 设置页面就绪通知
 */
fn do_setting_ready_notify(setting_window: Window) {
    let mut payload = json!({});
    let app_handle = setting_window.app_handle();
    let store = get_config_store(app_handle);

    if let Some(val) = store.get("sidePosition") {
        payload["sidePosition"] = val.clone();
    }

    let auto_start_enabled = app_handle
        .autolaunch()
        .is_enabled()
        .unwrap_or_else(|_| app_handle.state::<AppGlobalState>().get_auto_start());

    let app_store = app_handle.state::<AppGlobalState>();
    let need_sync = app_store.get_auto_start() != auto_start_enabled;
    app_store.set_auto_start(auto_start_enabled, need_sync);

    payload["autoStart"] = json!(auto_start_enabled);
    send_action_to_setting_view(&setting_window, "onSettingLoad", payload);
}

fn do_set_new_side_position(window: Window, side_position: &str) {
    if side_position.is_empty() {
        return;
    }
    if let Ok(_side_position) = SidePosition::from_str(side_position) {
        let app_store = window.app_handle().state::<AppGlobalState>();
        app_store.set_side_position(_side_position.clone(), true);
        if let Some(side_window) = window.app_handle().get_window("side_window") {
            let (screen_width, screen_height) = get_screen_size(window.app_handle().clone());
            set_side_position(&side_window, _side_position, screen_width, screen_height);
        }
    } else {
        log::warn!("设置窗体隐藏位置失败，无效的位置：{}", side_position);
    }
}

/**
 * 设置开机自启动
 */
fn do_set_auto_start(window: Window, enable: bool) {
    let app_handle = window.app_handle();
    let autolaunch = app_handle.autolaunch();
    let res = if enable {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };

    if let Err(e) = res {
        log::error!("设置开机启动失败: {:?}", e);
        alert_show(window, "提示", &format!("设置开机启动失败: {}", e));
    } else {
        app_handle
            .state::<AppGlobalState>()
            .set_auto_start(enable, true);
        log::info!("开机启动状态已更新并写入配置: {}", enable);
    }
}
// endregion Setting前端动作处理
