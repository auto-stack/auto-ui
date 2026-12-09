//! # Plan 504 S7：os-config 应用配置读取（宿主侧只读）
//!
//! 路径约定（musk 先例同形态，config-plugin-architecture §3 单源一致）：
//! `~/.config/autoos/apps/<app>/config.at`——os-config 配置中心（通用编辑器
//! + `modules.d/<id>.at` drop-in 注册）与本读取侧操作同一份文件。
//!
//! 本模块只做**只读**：`auto run` 臂（main.rs theme/accent 优先级链
//! CLI > os-config > pac.at > 缺省）与 desktop `launch_app`（对已声明
//! state var 播种 theme/accent/mode）两个消费点。文件缺席 / 键缺席 /
//! 坏值一律回退缺省，不报错不 panic。
//!
//! 配置形态（外层块行无冒号，平铺行读自然跳过）：
//! ```text
//! calculator {
//!     theme : "dark"
//!     accent : "indigo"
//!     mode : "basic"
//! }
//! ```

use std::collections::HashMap;
use std::path::PathBuf;

/// 配置文件路径：`~/.config/autoos/apps/<app>/config.at`。
/// home 目录缺席（异常环境）→ None。
pub fn app_config_path(app: &str) -> Option<PathBuf> {
    Some(
        dirs::home_dir()?
            .join(".config")
            .join("autoos")
            .join("apps")
            .join(app)
            .join("config.at"),
    )
}

/// 读应用配置为平铺键值表（复用 pac.at 行式解析：块外壳行无冒号自然
/// 跳过，引号剥除，行内 `#` 注释）。文件缺席/不可读 → 空表。
pub fn read_app_config(app: &str) -> HashMap<String, String> {
    let Some(path) = app_config_path(app) else {
        return HashMap::new();
    };
    let Ok(src) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    crate::ui::app_registry::parse_pac_fields(&src)
}

/// theme/accent 二元组（`auto run` 臂优先级链用；键缺席 → None）。
pub fn read_app_theme_accent(app: &str) -> (Option<String>, Option<String>) {
    let fields = read_app_config(app);
    (fields.get("theme").cloned(), fields.get("accent").cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 块形态配置经平铺行读：外壳行跳过、键值命中、引号剥除。
    #[test]
    fn block_form_parses_via_flat_reader() {
        let src = "calculator {\n    theme : \"light\"\n    accent : 'coral' # 行尾注释\n    mode : \"scientific\"\n}\n";
        let f = crate::ui::app_registry::parse_pac_fields(src);
        assert_eq!(f.get("theme").unwrap(), "light");
        assert_eq!(f.get("accent").unwrap(), "coral");
        assert_eq!(f.get("mode").unwrap(), "scientific");
        assert!(!f.contains_key("calculator"), "外壳行无冒号不进表");
    }

    /// 不存在的应用 → 空表（不 panic）。
    #[test]
    fn missing_app_config_is_empty() {
        assert!(read_app_config("__plan504_no_such_app__").is_empty());
        let (t, a) = read_app_theme_accent("__plan504_no_such_app__");
        assert!(t.is_none() && a.is_none());
    }
}
