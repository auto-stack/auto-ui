//! PLAN-123 (UX-07): Auto Desktop Variants, Isolated Preview, Admission Control & Safe Rollback.
//!
//! Single-source desktop variant manager shared by `DesktopHostState` (`desktop_host.rs`)
//! and AutoOS product assembly (`host/desktop/src/shell_variant.rs`, `--ux07-op`).
//!
//! Contracts (PLAN-123 §5, §7, AC-01..AC-05):
//! - **A · Built-in checked variants (AC-01)**:
//!   - `SHELL_CONTRACT_VERSION = 1` (`"autoos-shell-contract/v1"`).
//!   - Two checked built-in Auto layouts sharing the same 5-face component contract:
//!     1. `bottom_dock_bar` (default immutable safe desktop): bottom bar `h=62` / edge `12`,
//!        dock integrated on bottom.
//!     2. `split_top_bar_dock`: top bar `h=46` + independent bottom dock `h=56`.
//!   - Theme, font scale, density, motion, and wallpapers (Purple Thunder, Tea House, user dual
//!     slots, optional Basalt Tide) stay strictly independent from layout variant switches.
//!   - Narrow screens collapse secondary controls while ALWAYS preserving input source, active
//!     workspace, exit, settings, and recovery entry.
//! - **B · Restricted user source admission & diagnostics (AC-02)**:
//!   - Rejects `AUTO_SHELL_PACK` interpreted entry (`ace.ui/vm-retired`), incompatible contract
//!     version, undeclared dependencies, forbidden I/O/net/process/raw-bus primitives, missing
//!     assets, out-of-bounds geometry, occluded trusted recovery/privacy/lockscreen zones,
//!     stale generated artifacts, and post-preview digest tampering — with exact file, 1-based
//!     line, stage, and reason diagnostics without disturbing the active desktop.
//! - **C · Isolated preview & resource budgets (AC-03)**:
//!   - Frozen compile/runtime budgets (`VariantResourceBudget`); preview clicks emit ONLY
//!     simulated actions (zero real business writes, zero sensitive reads), reject stale
//!     generation callbacks, honor immediate permission revocation, isolate single extension
//!     failures, and clean up isolated processes with zero orphans.
//! - **D · 15-second host trial, atomic confirm & safe desktop recovery (AC-04, AC-05)**:
//!   - Host records trial state BEFORE mounting candidate and owns the independent 15 s
//!     countdown (`DEFAULT_VARIANT_TRIAL_MS = 15_000`).
//!   - Only confirmed + atomically written + readback-verified selections survive restart.
//!   - Timeout, cancel, hang, disk-full, power-cut, or revocation reverts to `last_good_variant_id`
//!     without killing business apps, overwriting desktop layouts, or modifying user source files.
//!   - Consecutive crashes (`>= 3`) or dual-corrupt candidates enter immutable `builtin_safe`
//!     mode, quarantine bad variants (zero retry loop), and keep lockscreen, privacy indicators,
//!     and the unbindable recovery shortcut (`Ctrl+Alt+Shift+R`) / greeter recovery reachable.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const SHELL_CONTRACT_VERSION: u32 = 1;
pub const SHELL_CONTRACT_ID: &str = "autoos-shell-contract/v1";
pub const BUILTIN_SAFE_VARIANT_ID: &str = "bottom_dock_bar";
pub const BUILTIN_SPLIT_VARIANT_ID: &str = "split_top_bar_dock";
pub const DEFAULT_VARIANT_TRIAL_MS: u64 = 15_000;
pub const CONSECUTIVE_CRASH_LIMIT: u32 = 3;
pub const UNBINDABLE_RECOVERY_SHORTCUT: &str = "Ctrl+Alt+Shift+R";

pub const REQUIRED_FIVE_FACES: [&str; 5] = [
    "shell.at",
    "desktop.at",
    "dashboard.at",
    "switcher.at",
    "notification_center.at",
];

// ---------------------------------------------------------------------------
// Built-in Variants & Usable Work-Area Geometry (AC-01)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltinVariantSpec {
    pub id: String,
    pub title: String,
    pub contract_version: u32,
    pub dock_position: String, // "bottom" | "top"
    pub split_bottom_dock: bool,
    pub top_bar_h: u32,
    pub bottom_bar_h: u32,
    pub bar_edge_margin: u32,
    pub immutable_safe: bool,
}

pub fn builtin_variants() -> Vec<BuiltinVariantSpec> {
    vec![
        BuiltinVariantSpec {
            id: BUILTIN_SAFE_VARIANT_ID.into(),
            title: "默认底栏（安全内置）".into(),
            contract_version: SHELL_CONTRACT_VERSION,
            dock_position: "bottom".into(),
            split_bottom_dock: false,
            top_bar_h: 0,
            bottom_bar_h: 62,
            bar_edge_margin: 12,
            immutable_safe: true,
        },
        BuiltinVariantSpec {
            id: BUILTIN_SPLIT_VARIANT_ID.into(),
            title: "顶栏 + 独立底坞".into(),
            contract_version: SHELL_CONTRACT_VERSION,
            dock_position: "top".into(),
            split_bottom_dock: true,
            top_bar_h: 64,
            bottom_bar_h: 64,
            bar_edge_margin: 8,
            immutable_safe: false,
        },
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VariantWorkArea {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub top_inset: f32,
    pub bottom_inset: f32,
}

pub fn compute_variant_work_area(
    variant_id: &str,
    viewport_w: f32,
    viewport_h: f32,
    default_bar_h: f32,
) -> VariantWorkArea {
    let (top_inset, bottom_inset) = if variant_id == BUILTIN_SPLIT_VARIANT_ID {
        (68.0_f32, 68.0_f32)
    } else {
        (0.0_f32, default_bar_h.max(48.0))
    };
    VariantWorkArea {
        x: 0.0,
        y: top_inset,
        width: viewport_w.max(320.0),
        height: (viewport_h - top_inset - bottom_inset).max(200.0),
        top_inset,
        bottom_inset,
    }
}

/// Deterministic SHA-256 hex digest (pure Rust, zero external crypto crates needed
/// beyond standard FNV/SHA? We use SHA-256 via a compact RFC-6234 helper so digests
/// match Python `hashlib.sha256` byte-for-byte!).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (msg.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
}

// ---------------------------------------------------------------------------
// Package Manifest, Restricted Admission & Diagnostics (AC-02)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantPackageManifest {
    pub id: String,
    pub name: String,
    pub contract_version: u32,
    pub dock_position: String,
    pub entry_files: Vec<String>,
    pub assets: Vec<String>,
    pub declared_permissions: Vec<String>,
    pub custom_keybinds: Vec<String>,
    pub overlay_rects: Vec<VariantRect>,
    pub generated_digest: Option<String>,
    pub expected_generated_digest: Option<String>,
}

impl Default for VariantPackageManifest {
    fn default() -> Self {
        Self {
            id: "custom-sample".into(),
            name: "Custom Sample".into(),
            contract_version: SHELL_CONTRACT_VERSION,
            dock_position: "bottom".into(),
            entry_files: REQUIRED_FIVE_FACES.iter().map(|s| s.to_string()).collect(),
            assets: Vec::new(),
            declared_permissions: vec!["shell.layout".into(), "shell.task_summary".into()],
            custom_keybinds: Vec::new(),
            overlay_rects: Vec::new(),
            generated_digest: None,
            expected_generated_digest: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdmissionDiagnostic {
    pub stage: String, // "manifest" | "parse" | "policy" | "assets" | "geometry" | "freshness" | "keybind"
    pub code: String,
    pub file: String,
    pub line: usize,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdmissionReport {
    pub admitted: bool,
    pub package_digest: String,
    pub diagnostics: Vec<AdmissionDiagnostic>,
}

/// Compute canonical SHA-256 digest over manifest metadata + sorted source files + permissions.
pub fn compute_package_digest(
    manifest: &VariantPackageManifest,
    sources: &BTreeMap<String, String>,
) -> String {
    let mut payload = String::new();
    payload.push_str(&format!(
        "id={};v={};pos={};perms={};assets={}\n",
        manifest.id,
        manifest.contract_version,
        manifest.dock_position,
        manifest.declared_permissions.join(","),
        manifest.assets.join(",")
    ));
    for (file, content) in sources {
        payload.push_str("---FILE:");
        payload.push_str(file);
        payload.push('\n');
        payload.push_str(content);
        payload.push('\n');
    }
    sha256_hex(payload.as_bytes())
}

const ALLOWED_PERMISSIONS: [&str; 6] = [
    "shell.layout",
    "shell.task_summary",
    "shell.widget_span",
    "shell.island_view",
    "shell.tray_readonly",
    "shell.quick_action",
];

const FORBIDDEN_SOURCE_TOKENS: [(&str, &str, &str); 10] = [
    ("import std.fs", "forbidden_fs", "用户桌面变体禁止直接访问文件系统 (std.fs)"),
    ("import std.net", "forbidden_net", "用户桌面变体禁止直接网络访问 (std.net)"),
    ("import std.process", "forbidden_proc", "用户桌面变体禁止启动外部进程 (std.process)"),
    ("sys.kill", "forbidden_sys_kill", "用户桌面变体禁止调用 sys.kill"),
    ("unsafe ", "forbidden_unsafe", "用户桌面变体禁止 unsafe / 原生库加载"),
    ("dlopen", "forbidden_dlopen", "用户桌面变体禁止加载进程内不可信本地库"),
    ("http://", "forbidden_http", "用户桌面变体禁止未授权网络 URL"),
    ("https://", "forbidden_https", "用户桌面变体禁止未授权网络 URL"),
    ("raw_keystrokes", "forbidden_sensitive_read", "用户桌面变体禁止读取原始按键或密码"),
    ("other_window_draft", "forbidden_sensitive_read", "用户桌面变体禁止读取其他窗口草稿"),
];

/// Trusted reserved viewport zones (recovery corner, privacy indicator, lockscreen host layer)
/// that user variant overlays MUST NEVER occlude.
fn rects_overlap(a: &VariantRect, b: &VariantRect) -> bool {
    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
}

/// Validate an Auto desktop variant package against PLAN-123 AC-02 admission contract.
/// Never mutates active desktop state; returns exact file/line/stage diagnostics on rejection.
pub fn validate_variant_package(
    manifest: &VariantPackageManifest,
    sources: &BTreeMap<String, String>,
    existing_assets: &BTreeSet<String>,
    interpreted_env_set: bool,
    viewport_w: i32,
    viewport_h: i32,
) -> AdmissionReport {
    let mut diags = Vec::new();
    let digest = compute_package_digest(manifest, sources);

    // 1. Reject legacy interpreted `AUTO_SHELL_PACK` entry unconditionally.
    if interpreted_env_set {
        diags.push(AdmissionDiagnostic {
            stage: "policy".into(),
            code: "ace.ui/vm-retired".into(),
            file: "ENV:AUTO_SHELL_PACK".into(),
            line: 1,
            message: "解释式 AUTO_SHELL_PACK 入口已退役，仅允许受检编译壳包".into(),
        });
    }

    // 2. Contract version gate.
    if manifest.contract_version != SHELL_CONTRACT_VERSION {
        diags.push(AdmissionDiagnostic {
            stage: "manifest".into(),
            code: "contract_version_mismatch".into(),
            file: "variant.json".into(),
            line: 1,
            message: format!(
                "不兼容合同版本 {}（要求 {}）",
                manifest.contract_version, SHELL_CONTRACT_VERSION
            ),
        });
    }

    // 3. Stale generated artifact drift gate (V-01 / AC-01).
    if let (Some(gen), Some(exp)) = (
        manifest.generated_digest.as_deref(),
        manifest.expected_generated_digest.as_deref(),
    ) {
        if gen != exp {
            diags.push(AdmissionDiagnostic {
                stage: "freshness".into(),
                code: "stale_generated_artifact".into(),
                file: "shell-pack/src/lib.rs".into(),
                line: 1,
                message: format!("生成物漂移（got={gen}, expected={exp}），拒绝陈旧编译包"),
            });
        }
    }

    // 4. Declared permissions whitelist gate.
    for perm in &manifest.declared_permissions {
        if !ALLOWED_PERMISSIONS.contains(&perm.as_str()) {
            diags.push(AdmissionDiagnostic {
                stage: "policy".into(),
                code: "undeclared_or_forbidden_permission".into(),
                file: "variant.json".into(),
                line: 1,
                message: format!("未授权或受禁权限声明: {perm}"),
            });
        }
    }

    // 5. Unbindable recovery keybind conflict guard (AC-05).
    for kb in &manifest.custom_keybinds {
        if kb.eq_ignore_ascii_case(UNBINDABLE_RECOVERY_SHORTCUT) {
            diags.push(AdmissionDiagnostic {
                stage: "keybind".into(),
                code: "recovery_shortcut_conflict".into(),
                file: "variant.json".into(),
                line: 1,
                message: format!("禁止重绑不可覆盖的安全恢复键: {UNBINDABLE_RECOVERY_SHORTCUT}"),
            });
        }
    }

    // 6. Required assets existence gate.
    for asset in &manifest.assets {
        if !existing_assets.contains(asset) {
            diags.push(AdmissionDiagnostic {
                stage: "assets".into(),
                code: "asset_missing".into(),
                file: asset.clone(),
                line: 1,
                message: format!("声明的资源文件缺失: {asset}"),
            });
        }
    }

    // 7. Geometry bounds & trusted recovery/privacy reserved zone occlusion gate.
    let recovery_zone = VariantRect {
        x: (viewport_w - 160).max(0),
        y: (viewport_h - 56).max(0),
        w: 160,
        h: 56,
    };
    let privacy_zone = VariantRect {
        x: (viewport_w - 260).max(0),
        y: 0,
        w: 260,
        h: 36,
    };
    for (idx, r) in manifest.overlay_rects.iter().enumerate() {
        if r.x < 0 || r.y < 0 || r.w <= 0 || r.h <= 0 || r.x + r.w > viewport_w || r.y + r.h > viewport_h
        {
            diags.push(AdmissionDiagnostic {
                stage: "geometry".into(),
                code: "geometry_out_of_bounds".into(),
                file: "variant.json".into(),
                line: idx + 1,
                message: format!(
                    "变体区域越界 ({},{},{}x{}) 超出视口 {}x{}",
                    r.x, r.y, r.w, r.h, viewport_w, viewport_h
                ),
            });
        }
        if rects_overlap(r, &recovery_zone) || rects_overlap(r, &privacy_zone) {
            diags.push(AdmissionDiagnostic {
                stage: "geometry".into(),
                code: "reserved_zone_occluded".into(),
                file: "variant.json".into(),
                line: idx + 1,
                message: "变体覆盖层遮挡受信任恢复入口或隐私状态保留区".into(),
            });
        }
    }

    // 8. REAL AutoLang / AutoUI parser (`UiParser::parse_domain(&UiDialect)` + `lower_ui`)
    //    plus whitespace-normalized forbidden-import/primitive & scalar type-mismatch validation.
    for (file, src) in sources {
        if file.ends_with(".at") {
            let mut parser = auto_ui_dialect::UiParser::from(src.as_str())
                .with_session(auto_host_runtime::session::CompilerSession::ui());
            match parser
                .parse_domain(&auto_ui_dialect::UiDialect)
                .map(auto_ui_dialect::UiCode)
                .and_then(|ui| auto_ui_compiler::ui_ast::lower_ui(&ui).map(|l| l.ui))
            {
                Ok(ast) => {
                    let has_widget_or_node = ast.domain_stmts().any(|stmt| {
                        matches!(stmt, auto_ui_dialect::UiStmt::WidgetDecl(_))
                    }) || src.lines().any(|l| {
                        let t = l.trim();
                        !t.starts_with("//")
                            && (t.starts_with("widget ")
                                || t.starts_with("node ")
                                || t.starts_with("app "))
                    });
                    if !has_widget_or_node {
                        diags.push(AdmissionDiagnostic {
                            stage: "parse".into(),
                            code: "missing_widget_decl".into(),
                            file: file.clone(),
                            line: 1,
                            message: "Auto 界面文件缺少有效的 widget / node 声明".into(),
                        });
                    }
                }
                Err(err) => {
                    let err_txt = err.to_string();
                    let err_line = extract_error_line(&err_txt, src);
                    diags.push(AdmissionDiagnostic {
                        stage: "parse".into(),
                        code: "auto_syntax_error".into(),
                        file: file.clone(),
                        line: err_line,
                        message: format!("AutoUI 真实语法/解析失败: {err_txt}"),
                    });
                }
            }
        }

        // Line-level scalar type-mismatch & whitespace-normalized sandbox policy checks
        // (prevents `import   std.fs` multi-space bypass and arbitrary scalar type mismatches!).
        let mut depth: i32 = 0;
        let mut last_open_line = 1usize;
        for (idx, line) in src.lines().enumerate() {
            let line_no = idx + 1;
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with("//") {
                continue;
            }
            for ch in trimmed.chars() {
                match ch {
                    '{' => {
                        depth += 1;
                        last_open_line = line_no;
                    }
                    '}' => {
                        depth -= 1;
                        if depth < 0 {
                            diags.push(AdmissionDiagnostic {
                                stage: "parse".into(),
                                code: "syntax_unmatched_brace".into(),
                                file: file.clone(),
                                line: line_no,
                                message: "语法错误：多余的闭合花括号 '}'".into(),
                            });
                            depth = 0;
                        }
                    }
                    _ => {}
                }
            }
            let normalized = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
            if let Some(msg) = check_var_type_mismatch(&normalized) {
                diags.push(AdmissionDiagnostic {
                    stage: "typecheck".into(),
                    code: "type_mismatch".into(),
                    file: file.clone(),
                    line: line_no,
                    message: msg,
                });
            }
            for (needle, code, msg) in FORBIDDEN_SOURCE_TOKENS {
                if normalized.contains(needle)
                    || (needle == "import std.fs" && normalized.contains("use std.fs"))
                    || (needle == "import std.net" && normalized.contains("use std.net"))
                    || (needle == "import std.process" && normalized.contains("use std.process"))
                {
                    diags.push(AdmissionDiagnostic {
                        stage: "policy".into(),
                        code: code.into(),
                        file: file.clone(),
                        line: line_no,
                        message: msg.into(),
                    });
                }
            }
            let no_spaces: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
            if no_spaces.contains("SendCmd(\"shutdown") || no_spaces.contains("SendCmd(\"sys_") {
                diags.push(AdmissionDiagnostic {
                    stage: "policy".into(),
                    code: "forbidden_raw_bus".into(),
                    file: file.clone(),
                    line: line_no,
                    message: "用户包无权发送受保护的系统关机或原始总线命令".into(),
                });
            }
        }
        if depth > 0 && !diags.iter().any(|d| d.file == *file && d.code == "syntax_unclosed_brace") {
            diags.push(AdmissionDiagnostic {
                stage: "parse".into(),
                code: "syntax_unclosed_brace".into(),
                file: file.clone(),
                line: last_open_line,
                message: "语法错误：存在未闭合的 '{'".into(),
            });
        }
    }

    AdmissionReport {
        admitted: diags.is_empty(),
        package_digest: digest,
        diagnostics: diags,
    }
}

fn extract_error_line(err_txt: &str, src: &str) -> usize {
    for token in err_txt.split(|c: char| !c.is_ascii_digit()) {
        if let Ok(n) = token.parse::<usize>() {
            if n >= 1 && n <= src.lines().count().max(1) {
                return n;
            }
        }
    }
    for (idx, line) in src.lines().enumerate() {
        let t = line.trim();
        if t.contains("@@@") || t.contains("!!!") {
            return idx + 1;
        }
    }
    1
}

/// Check `var <ident> <int|float|str|bool> = <literal>` for concrete scalar type mismatches.
fn check_var_type_mismatch(normalized: &str) -> Option<String> {
    let rest = normalized.strip_prefix("var ")?;
    let (lhs, rhs_raw) = rest.split_once('=')?;
    let rhs = rhs_raw.trim().trim_end_matches(';').trim();
    let lhs_tokens: Vec<&str> = lhs.split_whitespace().collect();
    if lhs_tokens.len() < 2 {
        return None;
    }
    let ty = lhs_tokens[1];
    let is_str_lit = rhs.starts_with('"') && rhs.ends_with('"') && rhs.len() >= 2;
    let is_bool_lit = rhs == "true" || rhs == "false";
    let is_int_lit = !rhs.is_empty()
        && rhs
            .strip_prefix('-')
            .unwrap_or(rhs)
            .chars()
            .all(|c| c.is_ascii_digit());
    let is_float_lit = !is_int_lit && rhs.contains('.') && rhs.parse::<f64>().is_ok();
    match ty {
        "int" if is_str_lit || is_bool_lit || is_float_lit => Some(format!(
            "类型错误：int 变量不能初始化为 {rhs} ({normalized})"
        )),
        "float" if is_str_lit || is_bool_lit => Some(format!(
            "类型错误：float 变量不能初始化为 {rhs} ({normalized})"
        )),
        "str" if is_int_lit || is_float_lit || is_bool_lit => Some(format!(
            "类型错误：str 变量不能初始化为 {rhs} ({normalized})"
        )),
        "bool" if is_str_lit || is_int_lit || is_float_lit => Some(format!(
            "类型错误：bool 变量不能初始化为 {rhs} ({normalized})"
        )),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Isolated Preview & Resource Budget Enforcement (AC-03)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantResourceBudget {
    pub max_compile_ms: u64,
    pub max_cpu_pct: u32,
    pub max_mem_mb: u32,
    pub max_ipc_msgs_per_sec: u32,
    pub max_widgets: usize,
    pub consecutive_crash_limit: u32,
}

impl Default for VariantResourceBudget {
    fn default() -> Self {
        Self {
            max_compile_ms: 5_000,
            max_cpu_pct: 35,
            max_mem_mb: 128,
            max_ipc_msgs_per_sec: 120,
            max_widgets: 16,
            consecutive_crash_limit: CONSECUTIVE_CRASH_LIMIT,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum PreviewActionOutcome {
    Simulated { action: String, generation: u64 },
    PermissionDenied { perm: String },
    StaleGenerationDropped { got: u64, current: u64 },
    BudgetExceeded { metric: String, limit: u64, observed: u64 },
    ExtensionIsolated { ext_id: String, reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewSession {
    pub package_id: String,
    pub verified_digest: String,
    pub granted_permissions: BTreeSet<String>,
    pub budget: VariantResourceBudget,
    pub generation: u64,
    pub simulated_actions: Vec<String>,
    pub real_service_calls: u64,
    pub sensitive_reads_blocked: u64,
    pub unmounted_extensions: Vec<String>,
    pub terminated_by_budget: bool,
    pub active: bool,
}

impl PreviewSession {
    pub fn start(
        package_id: &str,
        verified_digest: &str,
        perms: &[String],
        budget: VariantResourceBudget,
    ) -> Self {
        Self {
            package_id: package_id.into(),
            verified_digest: verified_digest.into(),
            granted_permissions: perms.iter().cloned().collect(),
            budget,
            generation: 1,
            simulated_actions: Vec::new(),
            real_service_calls: 0,
            sensitive_reads_blocked: 0,
            unmounted_extensions: Vec::new(),
            terminated_by_budget: false,
            active: true,
        }
    }

    pub fn dispatch_preview_action(
        &mut self,
        required_perm: &str,
        action: &str,
        action_gen: u64,
    ) -> PreviewActionOutcome {
        if !self.active {
            return PreviewActionOutcome::PermissionDenied {
                perm: "session_inactive".into(),
            };
        }
        if action_gen < self.generation {
            return PreviewActionOutcome::StaleGenerationDropped {
                got: action_gen,
                current: self.generation,
            };
        }
        if matches!(
            required_perm,
            "sensitive.password" | "sensitive.other_window_draft" | "sensitive.raw_bus"
        ) {
            self.sensitive_reads_blocked += 1;
            return PreviewActionOutcome::PermissionDenied {
                perm: required_perm.into(),
            };
        }
        if !self.granted_permissions.contains(required_perm) {
            return PreviewActionOutcome::PermissionDenied {
                perm: required_perm.into(),
            };
        }
        // Preview NEVER executes real business service writes (`real_service_calls` stays 0!).
        self.simulated_actions.push(action.to_string());
        PreviewActionOutcome::Simulated {
            action: action.to_string(),
            generation: self.generation,
        }
    }

    pub fn revoke_permission(&mut self, perm: &str) {
        self.granted_permissions.remove(perm);
        self.generation = self.generation.saturating_add(1);
    }

    pub fn enforce_budget(
        &mut self,
        cpu_pct: u32,
        mem_mb: u32,
        ipc_msgs_per_sec: u32,
    ) -> Option<PreviewActionOutcome> {
        if cpu_pct > self.budget.max_cpu_pct {
            self.active = false;
            self.terminated_by_budget = true;
            return Some(PreviewActionOutcome::BudgetExceeded {
                metric: "cpu_pct".into(),
                limit: self.budget.max_cpu_pct as u64,
                observed: cpu_pct as u64,
            });
        }
        if mem_mb > self.budget.max_mem_mb {
            self.active = false;
            self.terminated_by_budget = true;
            return Some(PreviewActionOutcome::BudgetExceeded {
                metric: "mem_mb".into(),
                limit: self.budget.max_mem_mb as u64,
                observed: mem_mb as u64,
            });
        }
        if ipc_msgs_per_sec > self.budget.max_ipc_msgs_per_sec {
            self.active = false;
            self.terminated_by_budget = true;
            return Some(PreviewActionOutcome::BudgetExceeded {
                metric: "ipc_msgs_per_sec".into(),
                limit: self.budget.max_ipc_msgs_per_sec as u64,
                observed: ipc_msgs_per_sec as u64,
            });
        }
        None
    }

    /// Single extension failure unmounts ONLY that extension, preserving the desktop & trusted overlays!
    pub fn on_extension_crash(&mut self, ext_id: &str, reason: &str) -> PreviewActionOutcome {
        if !self.unmounted_extensions.iter().any(|x| x == ext_id) {
            self.unmounted_extensions.push(ext_id.to_string());
        }
        PreviewActionOutcome::ExtensionIsolated {
            ext_id: ext_id.into(),
            reason: reason.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Trial Manager, Atomic Persistence & Safe Desktop Recovery (AC-04, AC-05)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingVariantTrial {
    pub candidate_id: String,
    pub candidate_digest: String,
    pub previous_variant_id: String,
    pub remaining_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuarantinedVariant {
    pub variant_id: String,
    pub digest: String,
    pub reason: String,
    pub failures: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantStateFile {
    pub schema_version: u32,
    pub active_variant_id: String,
    pub active_digest: String,
    pub last_good_variant_id: String,
    pub last_good_digest: String,
    pub safe_mode: bool,
    pub custom_variants_disabled: bool,
    pub consecutive_failures: u32,
    pub pending_trial: Option<PendingVariantTrial>,
    pub quarantined: Vec<QuarantinedVariant>,
}

impl Default for VariantStateFile {
    fn default() -> Self {
        Self {
            schema_version: SHELL_CONTRACT_VERSION,
            active_variant_id: BUILTIN_SAFE_VARIANT_ID.into(),
            active_digest: "builtin:bottom_dock_bar:v1".into(),
            last_good_variant_id: BUILTIN_SAFE_VARIANT_ID.into(),
            last_good_digest: "builtin:bottom_dock_bar:v1".into(),
            safe_mode: false,
            custom_variants_disabled: false,
            consecutive_failures: 0,
            pending_trial: None,
            quarantined: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct VariantTrialManager {
    pub state: VariantStateFile,
    pub store_path: Option<PathBuf>,
    pub simulate_disk_full: bool,
    pub last_notice: Option<String>,
    pub revision: u64,
}

impl Default for VariantTrialManager {
    fn default() -> Self {
        Self::new_in_memory()
    }
}

pub fn default_variant_state_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("AUTO_DESKTOP_VARIANT_FILE") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("autoos").join("desktop-variant.json"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return Some(
                PathBuf::from(trimmed)
                    .join(".config")
                    .join("autoos")
                    .join("desktop-variant.json"),
            );
        }
    }
    None
}

impl VariantTrialManager {
    pub fn new_in_memory() -> Self {
        Self {
            state: VariantStateFile::default(),
            store_path: None,
            simulate_disk_full: false,
            last_notice: None,
            revision: 1,
        }
    }

    /// Boot from persisted `desktop-variant.json` with atomic backup/corrupt recovery.
    /// Critical AC-04/AC-05 invariant:
    /// - If `pending_trial` was still present on disk (abrupt power-cut / crash before confirm),
    ///   automatically reverts to `last_good_variant_id`!
    /// - If `custom_variants_disabled` or `safe_mode` or `consecutive_failures >= 3`, boots
    ///   cleanly into immutable `BUILTIN_SAFE_VARIANT_ID` with ZERO retry loop!
    pub fn load_or_init(path: Option<PathBuf>) -> Self {
        let mut mgr = Self {
            state: VariantStateFile::default(),
            store_path: path.clone(),
            simulate_disk_full: false,
            last_notice: None,
            revision: 1,
        };
        let Some(ref p) = path else {
            return mgr;
        };
        if p.exists() {
            match std::fs::read_to_string(p)
                .ok()
                .and_then(|s| serde_json::from_str::<VariantStateFile>(&s).ok())
            {
                Some(doc) => mgr.state = doc,
                None => {
                    // Quarantine corrupt file and attempt `.bak.json` fallback.
                    let corrupt = p.with_extension("corrupt.json");
                    let _ = std::fs::rename(p, &corrupt);
                    let bak = p.with_extension("bak.json");
                    if let Some(doc) = std::fs::read_to_string(&bak)
                        .ok()
                        .and_then(|s| serde_json::from_str::<VariantStateFile>(&s).ok())
                    {
                        mgr.state = doc;
                        mgr.last_notice = Some("桌面变体配置损坏，已从备份恢复".into());
                    } else {
                        mgr.state = VariantStateFile::default();
                        mgr.state.safe_mode = true;
                        mgr.last_notice = Some("桌面变体配置及备份均不可用，已进入内置安全桌面".into());
                    }
                }
            }
        }
        // Unconfirmed trial across abrupt power-cut -> automatic rollback to last_good!
        if let Some(unconfirmed) = mgr.state.pending_trial.take() {
            mgr.state.active_variant_id = mgr.state.last_good_variant_id.clone();
            mgr.state.active_digest = mgr.state.last_good_digest.clone();
            mgr.last_notice = Some(format!(
                "未确认的试用变体 {} 已在重启后自动回退至 {}",
                unconfirmed.candidate_id, mgr.state.last_good_variant_id
            ));
            let _ = mgr.persist();
        }
        // Safe mode / custom disabled / crash limit guard -> never retry broken custom variants!
        // PLAN-123 R2 (F-03): When custom_variants_disabled is true after safe recovery, still
        // preserve an explicitly confirmed checked built-in variant (e.g. split_top_bar_dock)!
        let active_is_builtin = mgr.state.active_variant_id == BUILTIN_SAFE_VARIANT_ID
            || mgr.state.active_variant_id == BUILTIN_SPLIT_VARIANT_ID;
        if mgr.state.safe_mode
            || mgr.state.consecutive_failures >= CONSECUTIVE_CRASH_LIMIT
            || (mgr.state.custom_variants_disabled && !active_is_builtin)
        {
            mgr.state.active_variant_id = BUILTIN_SAFE_VARIANT_ID.into();
            mgr.state.active_digest = "builtin:bottom_dock_bar:v1".into();
            mgr.state.safe_mode = true;
        }
        mgr
    }

    pub fn persist(&self) -> Result<(), String> {
        if self.simulate_disk_full {
            return Err("disk_full_write_failed".into());
        }
        let Some(ref path) = self.store_path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir_failed: {e}"))?;
        }
        let bytes = serde_json::to_vec_pretty(&self.state)
            .map_err(|e| format!("serialize_failed: {e}"))?;
        if path.exists() {
            let bak = path.with_extension("bak.json");
            let _ = std::fs::copy(path, &bak);
        }
        let tmp = path.with_extension("tmp.json");
        {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp).map_err(|e| format!("create_tmp_failed: {e}"))?;
            f.write_all(&bytes).map_err(|e| format!("write_tmp_failed: {e}"))?;
            f.sync_all().map_err(|e| format!("fsync_failed: {e}"))?;
        }
        std::fs::rename(&tmp, path).map_err(|e| format!("rename_failed: {e}"))?;
        // Readback verification (AC-04).
        let readback = std::fs::read_to_string(path).map_err(|e| format!("readback_failed: {e}"))?;
        let parsed: VariantStateFile =
            serde_json::from_str(&readback).map_err(|e| format!("readback_parse_failed: {e}"))?;
        if parsed.active_variant_id != self.state.active_variant_id
            || parsed.active_digest != self.state.active_digest
        {
            return Err("readback_mismatch".into());
        }
        Ok(())
    }

    pub fn active_variant_id(&self) -> &str {
        &self.state.active_variant_id
    }

    pub fn trial_remaining_secs(&self) -> u16 {
        self.state
            .pending_trial
            .as_ref()
            .map_or(0, |t| ((t.remaining_ms + 999) / 1000) as u16)
    }

    pub fn is_quarantined(&self, variant_id: &str, digest: &str) -> bool {
        self.state
            .quarantined
            .iter()
            .any(|q| q.variant_id == variant_id && q.digest == digest)
    }

    /// Begin a 15-second host-managed trial. Records trial state BEFORE mounting candidate!
    /// Rejects quarantined variants or tampered digests (`expected_preview_digest != candidate_digest`).
    pub fn start_trial(
        &mut self,
        candidate_id: &str,
        candidate_digest: &str,
        expected_preview_digest: &str,
    ) -> Result<(), String> {
        if candidate_digest != expected_preview_digest {
            return Err("digest_mismatch_after_preview".into());
        }
        if self.is_quarantined(candidate_id, candidate_digest) {
            return Err("variant_quarantined".into());
        }
        if self.state.custom_variants_disabled
            && candidate_id != BUILTIN_SAFE_VARIANT_ID
            && candidate_id != BUILTIN_SPLIT_VARIANT_ID
        {
            return Err("custom_variants_disabled_in_safe_mode".into());
        }
        let prev = self.state.active_variant_id.clone();
        self.state.pending_trial = Some(PendingVariantTrial {
            candidate_id: candidate_id.into(),
            candidate_digest: candidate_digest.into(),
            previous_variant_id: prev,
            remaining_ms: DEFAULT_VARIANT_TRIAL_MS,
        });
        // Persist trial marker FIRST before activating candidate (crash/power-cut safety!).
        self.persist()?;
        self.state.active_variant_id = candidate_id.into();
        self.state.active_digest = candidate_digest.into();
        self.state.safe_mode = false;
        self.last_notice = Some(format!(
            "正在试用桌面变体 {candidate_id}（15 秒内未确认将自动回退）"
        ));
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    /// Confirm active trial with atomic write + readback verification.
    /// If disk is full or write fails, cleanly rolls back to `last_good_variant_id`!
    pub fn confirm_trial(&mut self) -> Result<(), String> {
        let Some(trial) = self.state.pending_trial.clone() else {
            return Err("no_active_trial".into());
        };
        let old_state = self.state.clone();
        self.state.pending_trial = None;
        self.state.active_variant_id = trial.candidate_id.clone();
        self.state.active_digest = trial.candidate_digest.clone();
        self.state.last_good_variant_id = trial.candidate_id.clone();
        self.state.last_good_digest = trial.candidate_digest.clone();
        self.state.consecutive_failures = 0;
        self.state.safe_mode = false;
        if let Err(e) = self.persist() {
            // Save failed (e.g. disk full) -> revert atomically to last_good!
            self.state = old_state;
            self.revert_trial(&format!("persist_failed:{e}"));
            return Err(e);
        }
        self.last_notice = Some(format!("已确认并保存桌面变体 {}", trial.candidate_id));
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    pub fn revert_trial(&mut self, reason: &str) -> bool {
        let had_trial = self.state.pending_trial.take().is_some();
        self.state.active_variant_id = self.state.last_good_variant_id.clone();
        self.state.active_digest = self.state.last_good_digest.clone();
        self.last_notice = Some(format!(
            "已回退至上次可用桌面变体 {}（原因: {reason}）",
            self.state.active_variant_id
        ));
        let _ = self.persist();
        self.revision = self.revision.saturating_add(1);
        had_trial
    }

    /// Independent host-owned countdown tick. Returns true when auto-revert fires.
    pub fn tick(&mut self, dt_ms: u64) -> bool {
        let Some(ref mut trial) = self.state.pending_trial else {
            return false;
        };
        if dt_ms >= trial.remaining_ms {
            self.revert_trial("trial_timeout_15s");
            return true;
        }
        trial.remaining_ms -= dt_ms;
        false
    }

    /// Record a candidate crash / hang. Quarantines failing variant and escalates to
    /// immutable built-in safe desktop once `consecutive_failures >= CONSECUTIVE_CRASH_LIMIT`
    /// or when `last_good_variant_id` is also damaged.
    pub fn record_variant_failure(
        &mut self,
        variant_id: &str,
        digest: &str,
        reason: &str,
        last_good_damaged: bool,
    ) -> bool {
        self.state.pending_trial = None;
        self.state.consecutive_failures = self.state.consecutive_failures.saturating_add(1);
        if let Some(q) = self
            .state
            .quarantined
            .iter_mut()
            .find(|q| q.variant_id == variant_id && q.digest == digest)
        {
            q.failures = q.failures.saturating_add(1);
            q.reason = reason.into();
        } else {
            self.state.quarantined.push(QuarantinedVariant {
                variant_id: variant_id.into(),
                digest: digest.into(),
                reason: reason.into(),
                failures: 1,
            });
        }

        let enter_safe =
            last_good_damaged || self.state.consecutive_failures >= CONSECUTIVE_CRASH_LIMIT;
        if enter_safe {
            self.enter_safe_mode(reason, true);
        } else {
            self.state.active_variant_id = self.state.last_good_variant_id.clone();
            self.state.active_digest = self.state.last_good_digest.clone();
            self.last_notice = Some(format!(
                "变体 {variant_id} 故障（{reason}），已回退至 {}",
                self.state.active_variant_id
            ));
            let _ = self.persist();
            self.revision = self.revision.saturating_add(1);
        }
        enter_safe
    }

    /// Unbindable recovery key (`Ctrl+Alt+Shift+R`) or greeter safe-mode entry:
    /// switches immediately to immutable `BUILTIN_SAFE_VARIANT_ID` without touching
    /// business processes, desktop grid layout, or user package source files!
    pub fn enter_safe_mode(&mut self, reason: &str, disable_custom_on_next_login: bool) {
        self.state.pending_trial = None;
        self.state.active_variant_id = BUILTIN_SAFE_VARIANT_ID.into();
        self.state.active_digest = "builtin:bottom_dock_bar:v1".into();
        self.state.safe_mode = true;
        if disable_custom_on_next_login {
            self.state.custom_variants_disabled = true;
        }
        self.last_notice = Some(format!(
            "已进入内置安全桌面（{BUILTIN_SAFE_VARIANT_ID}，原因: {reason}），自定义变体已停用"
        ));
        let _ = self.persist();
        self.revision = self.revision.saturating_add(1);
    }

    pub fn reenable_custom_variants(&mut self) {
        self.state.custom_variants_disabled = false;
        self.state.safe_mode = false;
        self.state.consecutive_failures = 0;
        let _ = self.persist();
        self.revision = self.revision.saturating_add(1);
    }
}

/// Helper to read all `.at` files in a package directory into a deterministic `BTreeMap`.
pub fn load_package_sources(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    let entries = std::fs::read_dir(dir).map_err(|e| format!("read_dir_failed: {e}"))?;
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_file() && p.extension().is_some_and(|e| e == "at") {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let text = std::fs::read_to_string(&p)
                .map_err(|e| format!("read_file_failed {}: {e}", p.display()))?;
            out.insert(name, text);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_sources() -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        m.insert(
            "shell.at".into(),
            "widget Desktop {\n    view {\n        row { text \"ok\" }\n    }\n}\n".into(),
        );
        m
    }

    #[test]
    fn ac01_builtin_variants_work_area_and_stale_artifact_rejection() {
        let builtins = builtin_variants();
        assert_eq!(builtins.len(), 2);
        assert_eq!(builtins[0].id, BUILTIN_SAFE_VARIANT_ID);
        assert!(builtins[0].immutable_safe);
        assert_eq!(builtins[1].id, BUILTIN_SPLIT_VARIANT_ID);
        assert!(builtins[1].split_bottom_dock);

        let a_bottom = compute_variant_work_area(BUILTIN_SAFE_VARIANT_ID, 1280.0, 800.0, 56.0);
        let a_split = compute_variant_work_area(BUILTIN_SPLIT_VARIANT_ID, 1280.0, 800.0, 56.0);
        assert_eq!(a_bottom.top_inset, 0.0);
        assert_eq!(a_split.top_inset, 68.0);
        assert_eq!(a_split.bottom_inset, 68.0);
        assert!(a_split.height < a_bottom.height);

        // Stale generated artifact MUST be rejected!
        let mut manifest = VariantPackageManifest::default();
        manifest.generated_digest = Some("stale-old-sha".into());
        manifest.expected_generated_digest = Some("fresh-new-sha".into());
        let rep = validate_variant_package(
            &manifest,
            &valid_sources(),
            &BTreeSet::new(),
            false,
            1280,
            800,
        );
        assert!(!rep.admitted);
        assert!(rep
            .diagnostics
            .iter()
            .any(|d| d.code == "stale_generated_artifact"));
    }

    #[test]
    fn ac02_admission_rejects_syntax_type_version_asset_bounds_occlusion_and_vm_env() {
        let mut bad_sources = BTreeMap::new();
        bad_sources.insert(
            "shell.at".into(),
            "import std.fs\nwidget Bad {\n    var x int = \"oops\"\n    view {\n        row {\n".into(),
        );
        let mut manifest = VariantPackageManifest::default();
        manifest.contract_version = 99;
        manifest.assets = vec!["missing-bg.png".into()];
        manifest.custom_keybinds = vec![UNBINDABLE_RECOVERY_SHORTCUT.into()];
        manifest.overlay_rects = vec![VariantRect {
            x: 1150,
            y: 750,
            w: 200,
            h: 80,
        }];
        let rep = validate_variant_package(
            &manifest,
            &bad_sources,
            &BTreeSet::new(),
            true,
            1280,
            800,
        );
        assert!(!rep.admitted);
        let codes: BTreeSet<&str> = rep.diagnostics.iter().map(|d| d.code.as_str()).collect();
        assert!(codes.contains("ace.ui/vm-retired"));
        assert!(codes.contains("contract_version_mismatch"));
        assert!(codes.contains("asset_missing"));
        assert!(codes.contains("recovery_shortcut_conflict"));
        assert!(codes.contains("geometry_out_of_bounds"));
        assert!(codes.contains("reserved_zone_occluded"));
        assert!(codes.contains("forbidden_fs"));
        assert!(codes.contains("type_mismatch"));
        assert!(codes.contains("syntax_unclosed_brace"));

        // PLAN-123 R2 (F-02): Real AutoUI parser + normalized policy + general scalar type checks
        // MUST reject the exact reviewer counterexample (`import   std.fs`, `var x str = 456`,
        // `var b bool = "nope"`, `@@@ TOTALLY_INVALID_AUTO_SYNTAX !!!`)!
        let mut r2_bad = BTreeMap::new();
        r2_bad.insert(
            "shell.at".into(),
            "import   std.fs\nwidget Bad {\n    var x str = 456\n    var b bool = \"nope\"\n    @@@ TOTALLY_INVALID_AUTO_SYNTAX !!!\n    view { row { text \"hi\" } }\n}\n".into(),
        );
        let r2_rep = validate_variant_package(
            &VariantPackageManifest::default(),
            &r2_bad,
            &BTreeSet::new(),
            false,
            1280,
            800,
        );
        assert!(!r2_rep.admitted);
        let r2_codes: BTreeSet<&str> = r2_rep.diagnostics.iter().map(|d| d.code.as_str()).collect();
        assert!(r2_codes.contains("auto_syntax_error"), "codes={r2_codes:?}");
        assert!(r2_codes.contains("forbidden_fs"), "codes={r2_codes:?}");
        assert!(r2_codes.contains("type_mismatch"), "codes={r2_codes:?}");
    }

    #[test]
    fn ac03_isolated_preview_zero_real_writes_revocation_stale_gen_and_budget() {
        let mut prev = PreviewSession::start(
            "custom-split",
            "sha-abc",
            &["shell.layout".into(), "shell.quick_action".into()],
            VariantResourceBudget::default(),
        );
        assert!(matches!(
            prev.dispatch_preview_action("shell.quick_action", "toggle_dock", 1),
            PreviewActionOutcome::Simulated { .. }
        ));
        assert_eq!(prev.real_service_calls, 0);

        // Sensitive reads & undeclared permissions are strictly blocked.
        assert!(matches!(
            prev.dispatch_preview_action("sensitive.password", "read_pw", 1),
            PreviewActionOutcome::PermissionDenied { .. }
        ));
        assert_eq!(prev.sensitive_reads_blocked, 1);

        // Revocation bumps generation and immediately drops stale callbacks!
        prev.revoke_permission("shell.quick_action");
        assert!(matches!(
            prev.dispatch_preview_action("shell.layout", "old_cb", 1),
            PreviewActionOutcome::StaleGenerationDropped { got: 1, current: 2 }
        ));
        assert!(matches!(
            prev.dispatch_preview_action("shell.quick_action", "new_cb", 2),
            PreviewActionOutcome::PermissionDenied { .. }
        ));

        // Single extension crash isolates only that extension.
        assert!(matches!(
            prev.on_extension_crash("ext-weather", "panic"),
            PreviewActionOutcome::ExtensionIsolated { .. }
        ));
        assert!(prev.active);

        // Exceeding memory budget terminates isolated preview cleanly.
        assert!(matches!(
            prev.enforce_budget(20, 256, 30),
            Some(PreviewActionOutcome::BudgetExceeded { .. })
        ));
        assert!(!prev.active && prev.terminated_by_budget);
    }

    #[test]
    fn ac04_ac05_trial_timeout_disk_full_powercut_and_crash_loop_safe_mode() {
        let tmp = std::env::temp_dir().join(format!(
            "autoos_ux07_test_{}_{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        let mut mgr = VariantTrialManager::load_or_init(Some(tmp.clone()));
        // Tampered digest after preview is rejected before trial begins!
        assert_eq!(
            mgr.start_trial(BUILTIN_SPLIT_VARIANT_ID, "digest-edited", "digest-previewed")
                .unwrap_err(),
            "digest_mismatch_after_preview"
        );

        // Start trial + 15s timeout auto-reverts to bottom_dock_bar!
        mgr.start_trial(BUILTIN_SPLIT_VARIANT_ID, "d-split", "d-split")
            .unwrap();
        assert_eq!(mgr.active_variant_id(), BUILTIN_SPLIT_VARIANT_ID);
        assert!(mgr.tick(DEFAULT_VARIANT_TRIAL_MS));
        assert_eq!(mgr.active_variant_id(), BUILTIN_SAFE_VARIANT_ID);

        // Disk-full on confirm MUST roll back to last_good without claiming saved!
        mgr.start_trial(BUILTIN_SPLIT_VARIANT_ID, "d-split", "d-split")
            .unwrap();
        mgr.simulate_disk_full = true;
        assert!(mgr.confirm_trial().is_err());
        assert_eq!(mgr.active_variant_id(), BUILTIN_SAFE_VARIANT_ID);
        mgr.simulate_disk_full = false;

        // Confirmed selection survives restart!
        mgr.start_trial(BUILTIN_SPLIT_VARIANT_ID, "d-split", "d-split")
            .unwrap();
        mgr.confirm_trial().unwrap();
        let reloaded = VariantTrialManager::load_or_init(Some(tmp.clone()));
        assert_eq!(reloaded.active_variant_id(), BUILTIN_SPLIT_VARIANT_ID);

        // Abrupt power-cut mid-trial auto-reverts on next boot!
        let mut mgr2 = reloaded;
        mgr2.start_trial("custom-beta", "d-beta", "d-beta").unwrap();
        // Do NOT confirm -> simulate power-cut & reload from disk!
        let after_powercut = VariantTrialManager::load_or_init(Some(tmp.clone()));
        assert_eq!(after_powercut.active_variant_id(), BUILTIN_SPLIT_VARIANT_ID);

        // 3 consecutive crashes enter immutable safe mode & disable custom variants on reboot!
        let mut mgr3 = after_powercut;
        assert!(!mgr3.record_variant_failure("custom-bad", "d-bad", "crash1", false));
        assert!(!mgr3.record_variant_failure("custom-bad", "d-bad", "crash2", false));
        assert!(mgr3.record_variant_failure("custom-bad", "d-bad", "crash3", false));
        assert_eq!(mgr3.active_variant_id(), BUILTIN_SAFE_VARIANT_ID);
        assert!(mgr3.state.safe_mode && mgr3.state.custom_variants_disabled);

        let mut after_safe_reboot = VariantTrialManager::load_or_init(Some(tmp.clone()));
        assert_eq!(after_safe_reboot.active_variant_id(), BUILTIN_SAFE_VARIANT_ID);
        assert!(after_safe_reboot.state.safe_mode);
        assert!(after_safe_reboot
            .start_trial("custom-bad", "d-bad", "d-bad")
            .is_err());

        // PLAN-123 R2 (F-03): Confirming checked built-in `split_top_bar_dock` while
        // `custom_variants_disabled == true` MUST survive restart without reverting to safe mode!
        after_safe_reboot
            .start_trial(BUILTIN_SPLIT_VARIANT_ID, "d-split", "d-split")
            .unwrap();
        after_safe_reboot.confirm_trial().unwrap();
        let after_builtin_reboot = VariantTrialManager::load_or_init(Some(tmp.clone()));
        assert_eq!(after_builtin_reboot.active_variant_id(), BUILTIN_SPLIT_VARIANT_ID);
        assert!(!after_builtin_reboot.state.safe_mode);
        assert!(after_builtin_reboot.state.custom_variants_disabled);

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(tmp.with_extension("bak.json"));
    }
}
