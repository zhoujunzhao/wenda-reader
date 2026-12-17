use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::str::FromStr;
use tauri::LogicalSize;

/// 边条窗体位置
#[derive(Debug, Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub enum SidePosition {
    TopLeft,
    #[default]
    TopCenter,
    TopRight,
    Left,
    Right,
}

impl FromStr for SidePosition {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "topleft" => Ok(SidePosition::TopLeft),
            "topcenter" => Ok(SidePosition::TopCenter),
            "topright" => Ok(SidePosition::TopRight),
            "left" => Ok(SidePosition::Left),
            "right" => Ok(SidePosition::Right),
            _ => Err(format!("未知的隐藏边条位置: {}", s)),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum TabAttrName {
    Title,
    Url,
    Closable,
    ReaderMode,
    ScrollPos,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Tab {
    pub id: String,
    pub title: String,
    pub url: String,
    pub closable: bool,
    pub reader_mode: String,
    #[serde(default)]
    pub scroll_top: f64,
    #[serde(default)]
    pub scroll_selector: String,
    #[serde(default)]
    pub order: u64,
}

impl Tab {
    pub fn new(_id: &str, _title: &str, _url: &str, _closable: bool, _reader_mode: &str) -> Tab {
        Self {
            id: _id.to_string(),
            title: _title.to_string(),
            url: _url.to_string(),
            closable: _closable,
            reader_mode: if _reader_mode.is_empty() {
                "default".to_string()
            } else {
                _reader_mode.to_string()
            },
            scroll_top: 0.0,
            scroll_selector: String::new(),
            order: 0,
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct AppData {
    pub config_file_path: String,
    pub window_size: LogicalSize<f64>,
    pub selected_tab_id: String,
    pub open_tabs: HashMap<String, Tab>,
    pub side_position: SidePosition,
    #[serde(default)]
    pub auto_start: bool,
    pub is_update: bool,
    #[serde(skip)]
    pub next_tab_order: u64,
}
