use tauri::LogicalSize;

pub const HIDE_REMAIN: f64 = 1.0; // 隐藏时留下的边缘高度
pub const TOP_VIEW_HEIGHT: f64 = 70.0; // 顶部视图高度
pub const CONFIG_FILE_NAME: &str = "settings.json"; // 配置文件名
pub const WECHAT_READER_DOMAIN: &str = "://qq.com"; // 用于判断是否为微信读书域名
pub const SCROLL_TITLE_PREFIX: &str = "__WENDA_SCROLL__:"; // 内部传递滚动坐标的临时标记

pub const MAX_TAB_COUNT: u32 = 9; // 最大标签页数

pub const ID_FIRST_PAGE_ID: &str = "tab-main"; // 需要同时修改前端
pub const ID_FIRST_PAGE_TITLE: &str = "书架";
pub const ID_FIRST_PAGE_URL: &str = "https://weread.qq.com/";
pub const WECHAT_READER_URL: &str = "https://weread.qq.com";

pub const SIDE_WINDOW_SIZE: LogicalSize<f64> = LogicalSize::new(300.0, 300.0);

pub const BLANK_PAGE: &str = "about:blank";
pub const ID_TOP_VIEW: &str = "top-view";
pub const WINDOW_TITLE: &str = "偷偷读";
pub const SETTING_PAGE_URL: &str = "/setting";
