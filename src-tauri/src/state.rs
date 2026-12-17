use crate::models::{AppData, SidePosition, Tab, TabAttrName};
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use tauri::LogicalSize;
use tokio::sync::Notify;

pub struct AppGlobalState {
    pub inner: Mutex<AppData>,
    pub save_notify: Arc<Notify>,
    pub is_quitting: AtomicBool,
}

impl AppGlobalState {
    /// 初始化
    pub fn new(initial_data: AppData) -> Self {
        Self {
            inner: Mutex::new(initial_data),
            save_notify: Arc::new(Notify::new()),
            is_quitting: AtomicBool::new(false),
        }
    }

    /// 触发异步防抖保存信号
    pub fn notify_save(&self) {
        self.save_notify.notify_one();
    }

    #[allow(dead_code)]
    pub fn get(&self) -> AppData {
        self.inner.lock().unwrap().clone()
    }

    pub fn get_config_file_path(&self) -> String {
        self.inner.lock().unwrap().config_file_path.clone()
    }

    pub fn set_config_file_path(&self, path: &str) {
        self.inner.lock().unwrap().config_file_path = path.to_string();
    }

    pub fn get_window_size(&self) -> LogicalSize<f64> {
        self.inner.lock().unwrap().window_size
    }

    pub fn set_window_size(&self, size: LogicalSize<f64>) {
        let changed = {
            let mut inner = self.inner.lock().unwrap();
            if (inner.window_size.width - size.width).abs() > 0.5
                || (inner.window_size.height - size.height).abs() > 0.5
            {
                inner.window_size = size;
                inner.is_update = true;
                true
            } else {
                false
            }
        };
        if changed {
            self.notify_save();
        }
    }

    pub fn get_selected_tab_id(&self) -> String {
        self.inner.lock().unwrap().selected_tab_id.clone()
    }

    pub fn set_selected_tab_id(&self, tab_id: &str) {
        let changed = {
            let mut inner = self.inner.lock().unwrap();
            if inner.selected_tab_id != tab_id {
                inner.selected_tab_id = tab_id.to_string();
                inner.is_update = true;
                true
            } else {
                false
            }
        };
        if changed {
            self.notify_save();
        }
    }

    pub fn get_open_tabs(&self) -> HashMap<String, Tab> {
        self.inner.lock().unwrap().open_tabs.clone()
    }

    pub fn get_open_tabs_tab(&self, tab_id: &str) -> Option<Tab> {
        self.inner.lock().unwrap().open_tabs.get(tab_id).cloned()
    }

    pub fn get_open_tabs_count(&self) -> i32 {
        self.inner.lock().unwrap().open_tabs.len() as i32
    }

    pub fn set_open_tabs_add(&self, tab_id: &str, mut tab: Tab, _is_update: bool) {
        {
            let mut inner = self.inner.lock().unwrap();
            if tab.order == 0 {
                inner.next_tab_order += 1;
                tab.order = inner.next_tab_order;
            } else if tab.order > inner.next_tab_order {
                inner.next_tab_order = tab.order;
            }

            let tabs = &mut inner.open_tabs;
            tabs.entry(tab_id.to_string())
                .and_modify(|e| *e = tab.clone())
                .or_insert(tab);
            if _is_update {
                inner.is_update = true;
            }
        }
        if _is_update {
            self.notify_save();
        }
    }

    pub fn set_open_tabs_modify_val(
        &self,
        tab_id: &str,
        attr_name: TabAttrName,
        val: serde_json::Value,
    ) {
        if let Some(mut tab) = self.get_open_tabs_tab(tab_id) {
            let mut changed = false;
            match attr_name {
                TabAttrName::Title => {
                    if let Ok(new_title) = serde_json::from_value::<String>(val) {
                        if tab.title != new_title {
                            tab.title = new_title;
                            changed = true;
                        }
                    }
                }
                TabAttrName::Url => {
                    if let Ok(new_url) = serde_json::from_value::<String>(val) {
                        if tab.url != new_url {
                            tab.url = new_url;
                            changed = true;
                        }
                    }
                }
                TabAttrName::Closable => {
                    if let Ok(new_closable) = serde_json::from_value::<bool>(val) {
                        if tab.closable != new_closable {
                            tab.closable = new_closable;
                            changed = true;
                        }
                    }
                }
                TabAttrName::ReaderMode => {
                    if let Ok(new_mode) = serde_json::from_value::<String>(val) {
                        if tab.reader_mode != new_mode {
                            tab.reader_mode = new_mode;
                            changed = true;
                        }
                    }
                }
                TabAttrName::ScrollPos => {
                    if let (Some(top), Some(selector)) = (
                        val.get("top").and_then(|v| v.as_f64()),
                        val.get("selector").and_then(|v| v.as_str()),
                    ) {
                        if (tab.scroll_top - top).abs() > 1.0 || tab.scroll_selector != selector {
                            tab.scroll_top = top;
                            tab.scroll_selector = selector.to_string();
                            changed = true;
                        }
                    }
                }
            }
            if changed {
                self.set_open_tabs_add(tab_id, tab, true);
            }
        }

    }

    pub fn set_open_tabs_remove(&self, tab_id: &str) -> Option<Tab> {
        let removed_tab = {
            let mut inner = self.inner.lock().unwrap();
            if inner.open_tabs.contains_key(tab_id) {
                let removed = inner.open_tabs.remove(tab_id);
                inner.is_update = true;
                removed
            } else {
                None
            }
        };
        if removed_tab.is_some() {
            self.notify_save();
        }
        removed_tab
    }

    pub fn set_open_tabs_clear(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.open_tabs.clear();
        inner.next_tab_order = 0;
    }

    pub fn get_side_position(&self) -> SidePosition {
        self.inner.lock().unwrap().side_position.clone()
    }

    pub fn set_side_position(&self, side_position: SidePosition, is_update: bool) {
        let changed = {
            let mut inner = self.inner.lock().unwrap();
            if inner.side_position != side_position {
                inner.side_position = side_position;
                if is_update {
                    inner.is_update = true;
                }
                is_update
            } else {
                false
            }
        };
        if changed {
            self.notify_save();
        }
    }

    #[allow(dead_code)]
    pub fn get_is_update(&self) -> bool {
        self.inner.lock().unwrap().is_update
    }

    pub fn set_is_update(&self, is_update: bool) {
        self.inner.lock().unwrap().is_update = is_update;
    }

    /// 原子检查并标记正在退出，返回 true 表示首次触发，false 表示已在退出中
    pub fn try_begin_quit(&self) -> bool {
        self.is_quitting
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    pub fn get_auto_start(&self) -> bool {
        self.inner.lock().unwrap().auto_start
    }

    pub fn set_auto_start(&self, enable: bool, is_update: bool) {
        let changed = {
            let mut inner = self.inner.lock().unwrap();
            if inner.auto_start != enable {
                inner.auto_start = enable;
                if is_update {
                    inner.is_update = true;
                }
                is_update
            } else {
                false
            }
        };
        if changed {
            self.notify_save();
        }
    }

    pub fn is_quitting(&self) -> bool {
        self.is_quitting.load(Ordering::SeqCst)
    }
}
