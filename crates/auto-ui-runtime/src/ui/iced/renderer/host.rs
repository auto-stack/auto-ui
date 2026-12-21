//! PLAN-014 T-06：宿主装配责任（startup 窗口配置、run_dynamic_*、run_session/update 闭包/view_desktop_fn/subscription 扇出/exit 机）（自 iced/renderer.rs 原样收编）。
//! 消息序/active判据/last-owner exit/纹理与external pin寿命零改——纯移动。
use super::devtools::*;
use super::media::*;
use super::projection::*;
use super::shell_state::*;
use super::style_widgets::*;
use super::subscriptions::*;
use super::*;

/// Plan 411: startup window size (logical px). Sources, in priority order:
/// 1. pac.at `window: "WxH"` — injected by `auto run` as AUTO_VM_WINDOW
/// 2. 1280x800 desktop default
/// Invalid env values fall back to the default rather than failing the app.
pub fn startup_window_size() -> iced::Size {
    let mut resolved = iced::Size::new(1280.0, 800.0);
    if let Ok(spec) = std::env::var("AUTO_VM_WINDOW") {
        if let Some((w, h)) = spec.trim().split_once(['x', 'X']) {
            if let (Ok(w), Ok(h)) = (w.trim().parse::<f32>(), h.trim().parse::<f32>()) {
                if w >= 200.0 && h >= 200.0 && w <= 7680.0 && h <= 4320.0 {
                    resolved = iced::Size::new(w, h);
                }
            }
        } else if spec.trim().eq_ignore_ascii_case("fit") {
            // Plan 644 follow-up: fit mode defaults to compact card dimensions
            // before content measurement completes, avoiding large desktop window flash.
            resolved = iced::Size::new(480.0, 680.0);
        }
    }
    // PLAN-046-B (auto-musk T7): baseline height lands in session KV so .at
    // code (`platformViewportHeight`) reads a real value from frame one;
    // OS-actual corrections flow through both __window_resized funnels.
    auto_host_runtime::host_runtime::storage::storage_host_publish(
        "vm.window_inner_height",
        format!("{}", resolved.height),
    );
    resolved
}

/// Extract initial content size from root view's style when `window: "fit"` is declared.
pub fn extract_root_view_fit_size<M: Clone + std::fmt::Debug>(
    view: &AbstractView<M>,
) -> Option<iced::Size> {
    let style = match view {
        AbstractView::Column { style, .. }
        | AbstractView::Row { style, .. }
        | AbstractView::Container { style, .. } => style.as_ref(),
        _ => None,
    }?;
    let layout = crate::ui::style::BoxLayout::from_style(style);
    let w = match layout.width {
        Some(SizeValue::Pixels(px)) if px > 0.0 => Some(px),
        Some(SizeValue::Fixed(units)) if units > 0 => Some((units as f32) * 4.0),
        _ => None,
    }?;
    let h = match layout.height {
        Some(SizeValue::Pixels(px)) if px > 0.0 => px,
        Some(SizeValue::Fixed(units)) if units > 0 => (units as f32) * 4.0,
        _ => (w * 1.4).clamp(320.0, 720.0),
    };
    Some(iced::Size::new(w.max(200.0), h.max(200.0)))
}

/// Plan 504: startup window fit-to-content mode. Source:
/// pac.at `window: "fit"` — injected by `auto run` as AUTO_VM_WINDOW=fit.
/// When true, the first rendered frame is measured and the OS window is
/// resized to the content's natural size (see `__fit_measured` routing).
pub fn startup_window_fit() -> bool {
    std::env::var("AUTO_VM_WINDOW")
        .map(|v| v.trim().eq_ignore_ascii_case("fit"))
        .unwrap_or(false)
}

/// PLAN-097 解阻批次（auto-musk 演示 UX）:窗口 z-level 环境契约。canvas
/// 会话 spawn 的 AutoVM 原生窗是帧截图的渲染源(面板镜像 = 内嵌呈现面)，
/// 默认 Normal 会盖住宿主 Musk 窗——`AUTO_VM_WINDOW_LEVEL=bottom` 置
/// AlwaysOnBottom(永不遮宿主;iced::window::screenshot 走窗口自有
/// surface,遮挡不影响帧管线,仅最小化受制)。默认 Normal(独立运行形态
/// 不变)。
pub fn startup_window_level() -> iced::window::Level {
    if std::env::var("AUTO_OS_SURFACE").as_deref() == Ok("028-launcher") {
        return iced::window::Level::AlwaysOnTop;
    }
    match std::env::var("AUTO_VM_WINDOW_LEVEL").as_deref() {
        Ok("bottom") | Ok("Bottom") | Ok("BOTTOM") => iced::window::Level::AlwaysOnBottom,
        Ok("top") | Ok("Top") | Ok("TOP") => iced::window::Level::AlwaysOnTop,
        _ => iced::window::Level::Normal,
    }
}

pub fn startup_window_decorations() -> bool {
    if std::env::var("AUTO_OS_SURFACE").as_deref() == Ok("028-launcher") {
        return false;
    }
    !matches!(
        std::env::var("AUTO_VM_DECORATIONS").as_deref(),
        Ok("0") | Ok("false") | Ok("FALSE") | Ok("False")
    )
}

pub fn startup_window_transparent() -> bool {
    if std::env::var("AUTO_OS_SURFACE").as_deref() == Ok("028-launcher") {
        return true;
    }
    matches!(
        std::env::var("AUTO_VM_TRANSPARENT").as_deref(),
        Ok("1") | Ok("true") | Ok("TRUE") | Ok("True")
    )
}

/// PLAN-102（auto-musk canvas 内嵌）：boot 期窗口隐藏位。`AUTO_VM_HIDDEN=1`
/// = 应用窗不进 OS 桌面（Plan 500 像素臂 `Settings{visible:false}` 同语义
/// ——渲染/截图照常，MCP `autoui_screenshot` 即帧源），且不要求像素桥协议
/// 宿主（消费走既有 MCP 通道，零管线新增）。缺省零变化（独立运行形态
/// 不变）。运行期显隐切换（内嵌↔独立窗不重启）由宿主侧对目标窗
/// ShowWindow 承载（canvas-embed-probe P4 验证口径）。
pub fn startup_window_hidden() -> bool {
    std::env::var("AUTO_VM_HIDDEN")
        .map(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "True"))
        .unwrap_or(false)
}

/// PLAN-097 演示 UX:窗口初始位置环境契约。`AUTO_VM_POSITION=x,y`(逻辑
/// 像素)→ `Position::Specific`——canvas 会话按宿主窗右侧确定性停靠,
/// 不遮宿主(缺省 = OS 选择,独立运行形态不变)。
pub fn startup_window_position() -> Option<iced::window::Position> {
    let spec = std::env::var("AUTO_VM_POSITION").ok()?;
    let (x, y) = spec.trim().split_once(',')?;
    let x: f32 = x.trim().parse().ok()?;
    let y: f32 = y.trim().parse().ok()?;
    Some(iced::window::Position::Specific(iced::Point::new(x, y)))
}

/// VM window title. Sources, in priority order:
/// 1. pac.at `title: "..."` — injected by `auto run` as AUTO_VM_TITLE
/// 2. fallback — "Auto - {root widget name}"
/// Blank env values fall back rather than producing an empty title.
pub fn window_title(fallback: String) -> String {
    match std::env::var("AUTO_VM_TITLE") {
        Ok(t) if !t.trim().is_empty() => t,
        _ => fallback,
    }
}

/// Convert IcedFontSize to f32 pixel value
pub(super) fn font_size_to_f32(font_size: &crate::ui::style_iced_adapter::IcedFontSize) -> f32 {
    use crate::ui::style_iced_adapter::IcedFontSize;
    match font_size {
        IcedFontSize::Xs => 12.0,
        IcedFontSize::Sm => 14.0,
        IcedFontSize::Base => 16.0,
        IcedFontSize::Lg => 18.0,
        IcedFontSize::Xl => 20.0,
        IcedFontSize::Xxl => 24.0,
        IcedFontSize::X3xl => 30.0,
        IcedFontSize::X4xl => 36.0,
        IcedFontSize::X5xl => 48.0,
        IcedFontSize::X6xl => 60.0,
        IcedFontSize::X7xl => 72.0,
        IcedFontSize::X8xl => 96.0,
        IcedFontSize::X9xl => 128.0,
    }
}

/// Get effective font size in pixels, preferring arbitrary pixel value over named size.
pub(super) fn effective_font_size(iced_style: &IcedStyle) -> Option<f32> {
    iced_style
        .font_size_arbitrary
        .or_else(|| iced_style.font_size.as_ref().map(font_size_to_f32))
}

pub(super) fn process_screenshot(
    screenshot: &iced::window::Screenshot,
    name: &str,
    baseline: bool,
    diff: bool,
    threshold: f64,
) -> Result<String, String> {
    let width = screenshot.size.width;
    let height = screenshot.size.height;
    let img = image::RgbaImage::from_raw(width, height, screenshot.rgba.as_ref().to_vec())
        .ok_or_else(|| "Failed to create RGBA image from screenshot bytes".to_string())?;

    if baseline {
        let dir = std::path::Path::new("tests/screenshots");
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Failed to create tests/screenshots: {}", e))?;
        let path = dir.join(format!("{}.png", name));
        img.save(&path)
            .map_err(|e| format!("Failed to save baseline PNG: {}", e))?;
        return Ok(format!("Baseline saved: {}", path.display()));
    }

    if diff {
        let baseline_path =
            std::path::Path::new("tests/screenshots").join(format!("{}.png", name));
        let baseline_img = image::open(&baseline_path)
            .map_err(|e| {
                format!(
                    "Failed to load baseline '{}': {}",
                    baseline_path.display(),
                    e
                )
            })?
            .to_rgba8();
        return compare_pngs(&baseline_img, &img, name, threshold);
    }

    let tmp_dir = std::path::Path::new("tmp");
    std::fs::create_dir_all(tmp_dir)
        .map_err(|e| format!("Failed to create tmp/ directory: {}", e))?;
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let path = tmp_dir.join(format!("autoui-screenshot-{}.png", timestamp));
    img.save(&path)
        .map_err(|e| format!("Failed to save PNG: {}", e))?;
    let abs_path = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    Ok(format!(
        "Screenshot saved to: {}",
        abs_path.to_string_lossy()
    ))
}

fn compare_pngs(
    baseline: &image::RgbaImage,
    current: &image::RgbaImage,
    name: &str,
    threshold: f64,
) -> Result<String, String> {
    let (bw, bh) = baseline.dimensions();
    let (cw, ch) = current.dimensions();
    if (bw, bh) != (cw, ch) {
        let pct = 100.0;
        return Ok(format!(
            "Screenshot DIFFERS from baseline '{}': size mismatch ({}x{} vs {}x{}, {:.1}%) — threshold {:.1}%",
            name, bw, bh, cw, ch, pct, threshold * 100.0
        ));
    }
    let total = (bw as usize) * (bh as usize);
    let mut differing: usize = 0;
    let mut diff_img = image::RgbaImage::new(bw, bh);
    for y in 0..bh {
        for x in 0..bw {
            let b = baseline.get_pixel(x, y);
            let c = current.get_pixel(x, y);
            if b.0 != c.0 {
                differing += 1;
                diff_img.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            } else {
                diff_img.put_pixel(x, y, *b);
            }
        }
    }
    let diff_frac = if total == 0 {
        0.0
    } else {
        differing as f64 / total as f64
    };
    let diff_pct = diff_frac * 100.0;
    if diff_frac > threshold {
        let tmp_dir = std::path::Path::new("tmp");
        std::fs::create_dir_all(tmp_dir)
            .map_err(|e| format!("Failed to create tmp/ directory: {}", e))?;
        let diff_path = tmp_dir.join(format!("{}-diff.png", name));
        diff_img
            .save(&diff_path)
            .map_err(|e| format!("Failed to save diff PNG: {}", e))?;
        Ok(format!(
            "Screenshot DIFFERS from baseline '{}': {:.2}% pixels changed (threshold {:.2}%) | diff: {}",
            name, diff_pct, threshold * 100.0, diff_path.display()
        ))
    } else {
        Ok(format!(
            "Screenshot matches baseline '{}' ({:.2}% pixels changed, threshold {:.2}%)",
            name,
            diff_pct,
            threshold * 100.0
        ))
    }
}

/// Desktop host launch configuration (VM-free options shared with `os-desktop`).
#[derive(Clone, Default)]
pub struct DesktopOptions {
    pub fullscreen: bool,
    pub apps_dir: Option<std::path::PathBuf>,
    pub shell_pack: Option<std::path::PathBuf>,
    pub extra_app_roots: Option<Vec<std::path::PathBuf>>,
    pub hole_mode: bool,
    pub pixels: bool,
    pub rqhost_endpoint: Option<String>,
    /// Explicit compatibility mode for native application windows.
    pub native_windows: bool,
    pub ace_launcher: Option<crate::ui::session::AceLauncher>,
    pub boot_launch: Vec<String>,
}

impl std::fmt::Debug for DesktopOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DesktopOptions")
            .field("fullscreen", &self.fullscreen)
            .field("apps_dir", &self.apps_dir)
            .field("shell_pack", &self.shell_pack)
            .field("extra_app_roots", &self.extra_app_roots)
            .field("hole_mode", &self.hole_mode)
            .field("pixels", &self.pixels)
            .field("rqhost_endpoint", &self.rqhost_endpoint)
            .field("native_windows", &self.native_windows)
            .field("ace_launcher", &self.ace_launcher.is_some())
            .field("boot_launch", &self.boot_launch)
            .finish()
    }
}

/// Zero-AutoVM desktop runner entry replacing legacy `run_dynamic_desktop_with_options`
/// using the compiled outproc `shell-pack` shell and ACE child dispatch (`desktop_host`).
pub fn run_desktop_with_options(opts: DesktopOptions) -> AppResult<String> {
    if let Some(dir) = opts.shell_pack.clone() {
        crate::ui::shell::set_shell_pack_override(dir);
    }
    super::desktop_host::run_desktop(opts)
}

/// Fullscreen variant of [`run_desktop_with_options`].
pub fn run_desktop_fullscreen(mut opts: DesktopOptions) -> AppResult<String> {
    opts.fullscreen = true;
    run_desktop_with_options(opts)
}

#[cfg(test)]
mod startup_window_tests {
    use super::*;

    #[test]
    fn startup_window_launcher_surface_is_frameless_transparent_topmost() {
        let prev_surface = std::env::var_os("AUTO_OS_SURFACE");
        let prev_level = std::env::var_os("AUTO_VM_WINDOW_LEVEL");
        let prev_dec = std::env::var_os("AUTO_VM_DECORATIONS");
        let prev_trans = std::env::var_os("AUTO_VM_TRANSPARENT");

        std::env::set_var("AUTO_OS_SURFACE", "028-launcher");
        std::env::remove_var("AUTO_VM_WINDOW_LEVEL");
        std::env::remove_var("AUTO_VM_DECORATIONS");
        std::env::remove_var("AUTO_VM_TRANSPARENT");
        assert_eq!(startup_window_level(), iced::window::Level::AlwaysOnTop);
        assert!(!startup_window_decorations());
        assert!(startup_window_transparent());

        std::env::remove_var("AUTO_OS_SURFACE");
        assert_eq!(startup_window_level(), iced::window::Level::Normal);
        assert!(startup_window_decorations());
        assert!(!startup_window_transparent());

        match prev_surface {
            Some(v) => std::env::set_var("AUTO_OS_SURFACE", v),
            None => std::env::remove_var("AUTO_OS_SURFACE"),
        }
        match prev_level {
            Some(v) => std::env::set_var("AUTO_VM_WINDOW_LEVEL", v),
            None => std::env::remove_var("AUTO_VM_WINDOW_LEVEL"),
        }
        match prev_dec {
            Some(v) => std::env::set_var("AUTO_VM_DECORATIONS", v),
            None => std::env::remove_var("AUTO_VM_DECORATIONS"),
        }
        match prev_trans {
            Some(v) => std::env::set_var("AUTO_VM_TRANSPARENT", v),
            None => std::env::remove_var("AUTO_VM_TRANSPARENT"),
        }
    }
}

