mod config;
mod constants;
mod models;
mod state;
mod tab_ops;
mod window_ops;

use std::collections::HashMap;

use serde_json::json;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{LogicalPosition, LogicalSize, Manager, RunEvent, WebviewUrl, Window};

use config::{
    get_side_position, read_window_size, spawn_config_writer_task, sync_auto_start_on_boot,
    TaskRegistry,
};
use constants::{
    BLANK_PAGE, CONFIG_FILE_NAME, ID_FIRST_PAGE_ID, ID_FIRST_PAGE_URL, ID_TOP_VIEW, MAX_TAB_COUNT,
    SCROLL_TITLE_PREFIX, SETTING_PAGE_URL, SIDE_WINDOW_SIZE, TOP_VIEW_HEIGHT, WECHAT_READER_URL,
    WINDOW_TITLE,
};
use models::{AppData, SidePosition, Tab, TabAttrName};
use state::AppGlobalState;
use tab_ops::{
    add_tab, get_tab_id, is_open_new_tab, receive_front_setting_action, receive_front_top_action,
    send_action_to_top_view, send_is_tab_add, should_record_scroll,
};
use window_ops::{
    get_screen_size, modify_window_title, set_side_position, setup_tray,
    spawn_window_position_task,
};

use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

fn build_sub_webviews(
    app_handle: &tauri::AppHandle,
    main_window: &Window,
    main_window_size: LogicalSize<f64>,
) -> tauri::Result<()> {
    for i in 1..=MAX_TAB_COUNT {
        let win_nav = main_window.clone();
        let webview_label = get_tab_id(i);
        let label_for_nav = webview_label.clone();
        let app_for_nav = app_handle.clone();

        let sub_webview = main_window.add_child(
            tauri::webview::WebviewBuilder::new(
                webview_label,
                WebviewUrl::External(BLANK_PAGE.parse().unwrap()),
            )
                .devtools(true)
                .initialization_script(include_str!("../scripts/wenda_reader.js"))
                .on_document_title_changed(|webview, title| {
                    if let Some(payload_str) = title.strip_prefix(SCROLL_TITLE_PREFIX) {
                        if let Ok(scroll_val) = serde_json::from_str::<serde_json::Value>(payload_str)
                        {
                            let state = webview.app_handle().state::<AppGlobalState>();
                            state.set_open_tabs_modify_val(
                                webview.label(),
                                TabAttrName::ScrollPos,
                                scroll_val,
                            );
                        }
                        return;
                    }

                    if title.is_empty() || title == BLANK_PAGE {
                        return;
                    }
                    if let Ok(current_url) = webview.url() {
                        if current_url.as_str().ends_with(SETTING_PAGE_URL) {
                            return;
                        }
                    }

                    let label = webview.label().to_string();
                    let app = webview.app_handle().clone();
                    let state = app.state::<AppGlobalState>();
                    state.set_open_tabs_modify_val(
                        &label,
                        TabAttrName::Title,
                        serde_json::Value::String(title.clone()),
                    );

                    if let Some(window) = app.get_window("main") {
                        let payload = json!({ "tabId": label, "title": title });
                        send_action_to_top_view(&window, "modifyTabTitle", payload);
                        modify_window_title(window, &label, &title);
                    }
                })
                .on_navigation(move |url: &tauri::Url| {
                    let url_str = url.as_str();
                    let state = app_for_nav.state::<AppGlobalState>();
                    if let Some(tab) = state.get_open_tabs_tab(&label_for_nav) {
                        if tab.url.to_lowercase() != url_str.to_lowercase() {
                            state.set_open_tabs_modify_val(
                                &label_for_nav,
                                TabAttrName::Url,
                                serde_json::Value::String(url_str.to_string()),
                            );
                            state.set_open_tabs_modify_val(
                                &label_for_nav,
                                TabAttrName::ScrollPos,
                                json!({ "top": 0.0, "selector": "" }),
                            );
                            let payload = json!({ "tabId": label_for_nav, "url": url_str });
                            send_action_to_top_view(&win_nav, "modifyTabUrl", payload);
                        }
                    }
                    true
                })
                .on_page_load(|webview, payload| {
                    if let PageLoadEvent::Finished = payload.event() {
                        if let Ok(current_url) = webview.url() {
                            let url_str = current_url.as_str();
                            let state = webview.app_handle().state::<AppGlobalState>();
                            if let Some(tab) = state.get_open_tabs_tab(webview.label()) {
                                if url_str.contains(WECHAT_READER_URL) {
                                    let js_code = format!("update_wenda_style('{}');", tab.reader_mode);
                                    let _ = webview.eval(&js_code);
                                } else if should_record_scroll(url_str) && tab.scroll_top > 0.0 {
                                    let selector_json = serde_json::to_string(&tab.scroll_selector)
                                        .unwrap_or_else(|_| "\"\"".to_string());
                                    let js_code = format!(
                                        "if (typeof wenda_restore_scroll === 'function') {{ wenda_restore_scroll({}, {}); }}",
                                        tab.scroll_top, selector_json
                                    );
                                    let _ = webview.eval(&js_code);
                                }
                            }
                        }
                    }
                })
                .auto_resize(),
            LogicalPosition::new(0.0, TOP_VIEW_HEIGHT),
            LogicalSize::new(1, 1),
        )?;

        let _ = sub_webview.hide();
        let _ = sub_webview.set_size(LogicalSize::new(
            main_window_size.width,
            main_window_size.height - TOP_VIEW_HEIGHT,
        ));
    }
    Ok(())
}
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(tauri_plugin_log::log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .manage(AppGlobalState::new(AppData {
            config_file_path: CONFIG_FILE_NAME.to_string(),
            window_size: LogicalSize::new(1200.0, 1000.0),
            selected_tab_id: ID_FIRST_PAGE_ID.to_string(),
            open_tabs: HashMap::new(),
            side_position: SidePosition::TopCenter,
            auto_start: false,
            is_update: false,
            next_tab_order: 0,
        }))
        .setup(move |app| {
            let app_handle = app.handle().clone();
            let app_store = app_handle.state::<AppGlobalState>();

            if let Ok(local_data_dir) = app_handle.path().app_local_data_dir() {
                if let Some(path_str) = local_data_dir.join("config").join(CONFIG_FILE_NAME).to_str()
                {
                    app_store.set_config_file_path(path_str);
                }
            }

            // 启动时同步开机自启配置与系统注册表路径
            sync_auto_start_on_boot(&app_handle);

            let (screen_width, screen_height) = get_screen_size(app_handle.clone());
            let main_window_size = if let Some(his_size) = read_window_size(&app_handle) {
                his_size
            } else {
                let default_size = LogicalSize::new(1200.0, screen_height - 100.0);
                app_store.set_window_size(default_size);
                default_size
            };

            let side_window = tauri::window::WindowBuilder::new(app, "side_window")
                .always_on_top(true)
                .inner_size(SIDE_WINDOW_SIZE.width, SIDE_WINDOW_SIZE.height)
                .maximizable(false)
                .minimizable(false)
                .decorations(false)
                .shadow(false)
                .closable(false)
                .resizable(false)
                .skip_taskbar(true)
                .visible(false)
                .build()?;

            setup_tray(app)?;

            let main_window = tauri::WindowBuilder::new(app, "main")
                .title(WINDOW_TITLE)
                .inner_size(main_window_size.width, main_window_size.height)
                .always_on_top(true)
                .center()
                .maximizable(false)
                .minimizable(false)
                .decorations(true)
                .closable(false)
                .skip_taskbar(true)
                .build()?;

            let win_resize = main_window.clone();
            main_window.on_window_event(move |event| {
                if let tauri::WindowEvent::Resized(new_size) = event {
                    if new_size.width == 0 || new_size.height == 0 {
                        return;
                    }
                    let scale = win_resize.scale_factor().unwrap_or(1.0);
                    let logical_size = new_size.to_logical::<f64>(scale);
                    let content_height = (logical_size.height - TOP_VIEW_HEIGHT).max(1.0);

                    for webview in win_resize.webviews() {
                        if webview.label() == ID_TOP_VIEW {
                            let _ = webview
                                .set_size(LogicalSize::new(logical_size.width, TOP_VIEW_HEIGHT));
                        } else {
                            let _ = webview
                                .set_size(LogicalSize::new(logical_size.width, content_height));
                        }
                    }
                    win_resize
                        .app_handle()
                        .state::<AppGlobalState>()
                        .set_window_size(logical_size);
                }
            });

            let side_pos = get_side_position(main_window.clone());
            set_side_position(&side_window, side_pos, screen_width, screen_height);

            // 顶部导航栏 Webview
            main_window.add_child(
                tauri::webview::WebviewBuilder::new(
                    ID_TOP_VIEW,
                    WebviewUrl::App(Default::default()),
                )
                    .devtools(true)
                    .auto_resize(),
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(main_window_size.width, TOP_VIEW_HEIGHT),
            )?;

            // 默认固定首页 Webview
            let win_nav = main_window.clone();
            let win_new = main_window.clone();
            main_window.add_child(
                tauri::webview::WebviewBuilder::new(
                    ID_FIRST_PAGE_ID,
                    WebviewUrl::External(ID_FIRST_PAGE_URL.parse().unwrap()),
                )
                    .devtools(true)
                    .auto_resize()
                    .on_navigation(move |url: &tauri::Url| {
                        let url_str = url.as_str();
                        if url_str.trim_end_matches('/') == ID_FIRST_PAGE_URL.trim_end_matches('/') {
                            return true;
                        }
                        let (state, tab_id) = is_open_new_tab(&win_nav, url.to_string());
                        match state {
                            1 => {
                                let tab = Tab::new("", "加载中", url.as_str(), true, "default");
                                add_tab(&win_nav, tab, false, false);
                                send_is_tab_add(&win_nav, -1);
                                false
                            }
                            2 => {
                                send_action_to_top_view(
                                    &win_nav,
                                    "selectTab",
                                    json!({ "id": tab_id }),
                                );
                                false
                            }
                            _ => true,
                        }
                    })
                    .on_new_window(move |new_url, _features| {
                        if let Some(web_view) = win_new.get_webview(ID_FIRST_PAGE_ID) {
                            let _ = web_view.navigate(new_url.clone());
                            send_action_to_top_view(
                                &win_new,
                                "modifyTabUrl",
                                json!({ "tabId": ID_FIRST_PAGE_ID, "url": new_url.as_str() }),
                            );
                        }
                        NewWindowResponse::Deny
                    }),
                LogicalPosition::new(0.0, TOP_VIEW_HEIGHT),
                LogicalSize::new(
                    main_window_size.width,
                    main_window_size.height - TOP_VIEW_HEIGHT,
                ),
            )?;

            // 初始化可复用标签槽位 Webview
            build_sub_webviews(&app_handle, &main_window, main_window_size)?;

            let registry = TaskRegistry::default();
            registry.add(spawn_config_writer_task(app_handle.clone()));
            registry.add(spawn_window_position_task(main_window, side_window));
            app.manage(registry);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            receive_front_top_action,
            receive_front_setting_action
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app_handle, event| {
            if let RunEvent::ExitRequested { .. } = event {
                if let Some(registry) = app_handle.try_state::<TaskRegistry>() {
                    registry.abort_all();
                }
            }
        });
}
