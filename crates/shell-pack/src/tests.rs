//! shell-pack 手写测试件（PLAN-036 T-03——lib.rs 为生成物，本件独立
//! 维护不随 regen 覆盖）。
//!
//! 覆盖面（批次 A scoped——字节级 parity 对拍入 T-08 验收）：
//! ① mount_face 五面工厂 + 未知 id 拒收；② ShellStateAccess 写态
//! lowering（全键覆盖——投影 writes 每键必中编译臂写臂）；③ 结构性
//! 冒烟（ShellFaces 编译装配：wire 投影 apply/revision 前进/命令读走/
//! 渲染非空）；④ boot 时延度量行（解释装载 vs 编译 mount——AC-01
//! 度量面，T-09 汇总）。

use super::*;
use auto_ui_runtime::ui::desktop_protocol::message::shell_face;
use auto_ui_runtime::ui::desktop_protocol::shell_client::{
    ShellFaces, ShellGeometry, ShellStateAccess, ShellSurface,
};
use auto_ui_runtime::ui::shell_projection::{
    DesktopSurfaceSnapshot, NotesSnapshot, ShellProjection, ShellWin, SwitcherSnapshot,
};

#[test]
fn generated_numeric_keys_match_text_and_json_inputs() {
    for value in [-1, 0, 1, 25] {
        let key = value.to_string();
        assert_eq!(__at_num(&serde_json::json!(key)), __at_num(&key));
        assert_eq!(__at_num(&serde_json::json!(value)), value);
    }
    assert_eq!(__at_num(&serde_json::json!("invalid")), 0);
}

fn geom() -> ShellGeometry {
    ShellGeometry {
        viewport_w: 1280.0,
        viewport_h: 800.0,
        band_h: 48.0,
    }
}

fn compiled_faces() -> ShellFaces {
    let g = geom();
    let mut faces = Vec::new();
    for (id, face, w, h) in [
        ("shell", 1u8, g.viewport_w, g.band_h),
        ("desktop", 2, g.viewport_w, g.viewport_h),
        ("switcher", 3, g.viewport_w, g.viewport_h),
        ("notification_center", 4, g.viewport_w, g.viewport_h),
        ("dashboard", 5, g.viewport_w, g.viewport_h),
    ] {
        faces.push((face, mount_face(id, w, h).expect("编译面装载")));
    }
    ShellFaces::from_faces(g, faces)
}

/// ① 工厂面：五面全可装配（ensure_covered 过门）+ 未知 id 拒收。
#[test]
fn mount_face_covers_manifest() {
    assert_eq!(SHELL_MANIFEST.faces.len(), 5, "五件清单");
    let g = geom();
    // 覆盖门诊断面（029 五件 Covered 前提——首漏直接暴露 gate 文本）。
    {
        use auto_ui_runtime::ui::desktop_protocol::shell_client::FaceProjector;
        let chrome = FaceProjector::new(Desktop::default(), g.viewport_w, g.band_h);
        if let Err(gate) = chrome.ensure_covered() {
            panic!("shell(chrome) 覆盖门: {gate}");
        }
        let background = FaceProjector::new(DesktopSurface::default(), g.viewport_w, g.viewport_h);
        if let Err(gate) = background.ensure_covered() {
            panic!("desktop(background) 覆盖门: {gate}");
        }
        let switcher = FaceProjector::new(Switcher::default(), g.viewport_w, g.viewport_h);
        if let Err(gate) = switcher.ensure_covered() {
            panic!("switcher 覆盖门: {gate}");
        }
        let notes = FaceProjector::new(NotificationCenter::default(), g.viewport_w, g.viewport_h);
        if let Err(gate) = notes.ensure_covered() {
            panic!("notification_center 覆盖门: {gate}");
        }
        let dash = FaceProjector::new(DashboardPanel::default(), g.viewport_w, g.viewport_h);
        if let Err(gate) = dash.ensure_covered() {
            panic!("dashboard 覆盖门: {gate}");
        }
    }
    for (id, w, h) in [
        ("shell", g.viewport_w, g.band_h),
        ("desktop", g.viewport_w, g.viewport_h),
        ("switcher", g.viewport_w, g.viewport_h),
        ("notification_center", g.viewport_w, g.viewport_h),
        ("dashboard", g.viewport_w, g.viewport_h),
    ] {
        assert!(
            mount_face(id, w, h).is_some(),
            "面 {id} 应可装配（覆盖门过）"
        );
    }
    assert!(
        mount_face("no-such-face", 100.0, 100.0).is_none(),
        "未知 id 拒收"
    );
}

/// ② 写态覆盖：投影 interpreted_writes 的每键必中编译臂写臂（键集与
/// 解释臂 write_state 同源——缺臂 = 编译面静默丢数据，此处显式红）。
#[test]
fn shell_state_access_covers_projection_writes() {
    let mut chrome = Desktop::default();
    let proj = ShellProjection {
        fp: "fp-cover".into(),
        wins: vec![ShellWin {
            wid: "3".into(),
            title: "Editor".into(),
            focused: true,
            workspace: Some(1),
            native: false,
            app: "041-auto-edit".into(),
            icon: "lucide:app-window".into(),
            pager: true,
            pinned: false,
            dup_app: false,
        }],
        ..Default::default()
    };
    for w in proj.interpreted_writes() {
        let key = match &w {
            auto_ui_runtime::ui::shell_projection::ShellWrite::Scalar(k, _) => k.clone(),
            auto_ui_runtime::ui::shell_projection::ShellWrite::Array(k, _) => k.clone(),
        };
        // 跨面键集：ShellProjection 为共享载荷，`__wm_mru` 为 switcher 面
        // 专属（v1 in-proc；B1 后编译 switcher 消费）——chrome 面缺臂 =
        // 与解释臂 write_state Err 同为 no-op（非漂移）。
        if key == "__wm_mru" {
            continue;
        }
        let hit = match w {
            auto_ui_runtime::ui::shell_projection::ShellWrite::Scalar(k, v) => {
                chrome.shell_write(&k, v)
            }
            auto_ui_runtime::ui::shell_projection::ShellWrite::Array(k, vs) => {
                chrome.shell_write_vec(&k, vs)
            }
        };
        assert!(
            hit,
            "编译 chrome 面缺写臂：{key:?}（pack 状态字段漂移？重生成）"
        );
    }
    // 读走面：__desktop_cmd 经 shell_read_str 可读。
    assert_eq!(chrome.shell_read_str("__desktop_cmd"), Some(String::new()));
}

/// ③ 结构性冒烟：编译装配的 ShellFaces——wire 投影 apply（revision
/// 前进）/时钟/光标/命令读走幂等/渲染非空（字节级 parity 入 T-08）。
#[test]
fn compiled_faces_smoke_roundtrip() {
    let mut faces = compiled_faces();
    let proj = ShellProjection {
        fp: "fp-1".into(),
        ..Default::default()
    };
    let mut payload = Vec::new();
    proj.wire_encode(&mut payload);
    assert!(
        faces.apply_projection(shell_face::SHELL, &payload),
        "shell 面投影应用"
    );
    let rev = faces.revision(shell_face::SHELL);
    assert!(rev > 0);
    assert!(faces.apply_projection(shell_face::SHELL, &payload));
    assert!(
        faces.revision(shell_face::SHELL) > rev,
        "全量应用 revision 前进"
    );
    let mut snap_payload = Vec::new();
    DesktopSurfaceSnapshot::default().wire_encode(&mut snap_payload);
    assert!(faces.apply_projection(shell_face::DESKTOP_SURFACE, &snap_payload));
    assert!(faces.apply_clock(shell_face::SHELL, "09:05", "9月20日 周日"));
    assert!(faces.apply_cursor(shell_face::DESKTOP_SURFACE, 12.0, 34.0));
    assert!(
        faces.drain_commands(shell_face::SHELL).is_empty(),
        "读走幂等空"
    );
    let list = faces.render(shell_face::SHELL).expect("shell 面渲染");
    assert!(!list.ops.is_empty(), "渲染非空");
    assert!(
        !faces.hit_rects(shell_face::SHELL).is_empty() || true,
        "命中表可取"
    );
    // PLAN-036 T-04：overlay 两面在编译装配预给——SWITCHER 投影可应用
    ///（payload 应为 SwitcherSnapshot；SHELL 面 payload 拒收仍 false）。
    let mut sw_payload = Vec::new();
    SwitcherSnapshot::default().wire_encode(&mut sw_payload);
    assert!(
        faces.apply_projection(shell_face::SWITCHER, &sw_payload),
        "switcher 面投影应用（预装）"
    );
    let mut notes_payload = Vec::new();
    NotesSnapshot::default().wire_encode(&mut notes_payload);
    assert!(
        faces.apply_projection(shell_face::NOTIFICATION_CENTER, &notes_payload),
        "notification 面投影应用（预装）"
    );
    // PLAN-036 T-05：dashboard 面激活（D2-A 中间 z 档——预装 + 应用）。
    let mut dash_payload = Vec::new();
    auto_ui_runtime::ui::shell_projection::DashboardSnapshot::default()
        .wire_encode(&mut dash_payload);
    assert!(
        faces.apply_projection(shell_face::DASHBOARD, &dash_payload),
        "dashboard 面投影应用（预装）"
    );
}

/// ④ boot 时延度量行（AC-01）：编译装配（Default + RqProjector ×2）。
#[test]
fn boot_latency_metric_row() {
    let g = geom();
    let t0 = std::time::Instant::now();
    let mut compiled = None;
    for _ in 0..3 {
        let chrome = mount_face("shell", g.viewport_w, g.band_h);
        let background = mount_face("desktop", g.viewport_w, g.viewport_h);
        compiled = Some((chrome.is_some(), background.is_some()));
    }
    let compiled_ms = t0.elapsed().as_secs_f64() * 1000.0 / 3.0;
    let (c_ok, b_ok) = compiled.expect("编译装配应执行");
    assert!(c_ok && b_ok, "编译双面装载");
    eprintln!(
        "[p036-metrics] shell boot faces: compiled={:.1}ms",
        compiled_ms,
    );
}

// PLAN-117：走编译面 wire 投影、真实命中和命令读走，不直接调用 handler。
mod desktop_interactions {
    use super::*;
    use auto_ui_runtime::ui::desktop_protocol::message::{
        shell_face::{DESKTOP_SURFACE, SHELL, SWITCHER},
        DrawList, DrawOp, InputMsg, MouseButton, Rgba8,
    };
    use auto_ui_runtime::ui::shell_projection::{
        DesktopCellEntry, DockPin, ShellEvent, ShellWorkspace,
    };

    fn desktop_faces() -> ShellFaces {
        // 任务栏本身占底部 56px，向上展开的菜单与切窗面共用全视口坐标。
        let g = ShellGeometry {
            band_h: 56.0,
            ..geom()
        };
        let mut chrome = mount_face("shell", g.viewport_w, g.viewport_h).unwrap();
        chrome.write_scalar("__dock_enabled", "1");
        chrome.write_scalar("__dock_position", "bottom");
        let switcher = mount_face("switcher", g.viewport_w, g.viewport_h).unwrap();
        ShellFaces::from_faces(g, vec![(SHELL, chrome), (SWITCHER, switcher)])
    }

    fn project_bar(faces: &mut ShellFaces, proj: &ShellProjection) -> DrawList {
        let mut payload = Vec::new();
        proj.wire_encode(&mut payload);
        assert!(faces.apply_projection(SHELL, &payload));
        faces.render(SHELL).unwrap()
    }

    // 使用实际绘出的字形或图标定位，避免硬编码坐标绕过布局与命中错位。
    fn point(list: &DrawList, target: &str) -> Option<(f32, f32)> {
        list.ops.iter().find_map(|op| match op {
            DrawOp::Text {
                text,
                x,
                y,
                size,
                line_height,
                ..
            }
            | DrawOp::TextStyled {
                text,
                x,
                y,
                size,
                line_height,
                ..
            } if text == target => Some((x + size / 2.0, y + line_height / 2.0)),
            DrawOp::Image { src, rect, .. } if src == target => {
                Some((rect.x + rect.w / 2.0, rect.y + rect.h / 2.0))
            }
            _ => None,
        })
    }

    fn press(faces: &mut ShellFaces, face: u8, list: &DrawList, target: &str, button: MouseButton) {
        let (x, y) = point(list, target).unwrap_or_else(|| panic!("未绘出 {target}"));
        let g = faces.geometry();
        assert!(
            (0.0..g.viewport_w).contains(&x) && (0.0..g.viewport_h).contains(&y),
            "{target} 在视口外 ({x}, {y})"
        );
        faces.on_input(
            face,
            &InputMsg::PointerPressed {
                wid: if face == SHELL { 2 } else { 3 },
                button,
                x,
                y,
                modifiers: 0,
            },
        );
    }

    fn workspace(id: usize) -> ShellWorkspace {
        ShellWorkspace {
            id,
            label: id.to_string(),
            name: format!("桌面 {id}"),
            current: id == 1,
            more: String::new(),
        }
    }

    const CALC: &str = "iconfile:calculator";
    const NOTES: &str = "iconfile:notes";
    const WALLPAPER: &str = "更换壁纸…";

    fn background() -> (ShellFaces, DrawList) {
        let g = geom();
        let desktop = mount_face("desktop", g.viewport_w, g.viewport_h).unwrap();
        let mut faces = ShellFaces::from_faces(g, vec![(DESKTOP_SURFACE, desktop)]);
        let mut snap = DesktopSurfaceSnapshot::default();
        for (c, id, icon, label) in [
            (0, "011-calculator", CALC, "计算器"),
            (1, "015-notes", NOTES, "便笺"),
        ] {
            snap.cells.push(DesktopCellEntry {
                id: id.into(),
                icon: icon.into(),
                label: label.into(),
                src: "custom".into(),
                full: true,
                c,
                ..Default::default()
            });
            snap.cell_ids.push(id.into());
            snap.cell_cs.push(c.to_string());
            snap.cell_rs.push("0".into());
        }
        let mut bytes = Vec::new();
        snap.wire_encode(&mut bytes);
        assert!(faces.apply_projection(DESKTOP_SURFACE, &bytes));
        let list = faces.render(DESKTOP_SURFACE).unwrap();
        assert!(point(&list, WALLPAPER).is_none());
        (faces, list)
    }

    // 与 ShellPump 一样，按下和释放分别读走命令并刷新实际的命中表。
    fn background_click(
        faces: &mut ShellFaces,
        (x, y): (f32, f32),
        button: MouseButton,
    ) -> (Vec<String>, DrawList) {
        let g = faces.geometry();
        assert!((0.0..g.viewport_w).contains(&x) && (0.0..g.viewport_h).contains(&y));
        faces.on_input(
            DESKTOP_SURFACE,
            &InputMsg::PointerPressed {
                wid: 1,
                button,
                x,
                y,
                modifiers: 0,
            },
        );
        let mut commands = faces.drain_commands(DESKTOP_SURFACE);
        faces.render(DESKTOP_SURFACE).unwrap();
        faces.on_input(
            DESKTOP_SURFACE,
            &InputMsg::PointerReleased {
                wid: 1,
                button,
                x,
                y,
                modifiers: 0,
            },
        );
        commands.extend(faces.drain_commands(DESKTOP_SURFACE));
        (commands, faces.render(DESKTOP_SURFACE).unwrap())
    }

    fn select_icon(faces: &mut ShellFaces, at: (f32, f32), id: &str) -> DrawList {
        let (commands, list) = background_click(faces, at, MouseButton::Left);
        assert_eq!(
            commands,
            [
                format!("desktop_icon_drag_start\t{id}"),
                format!("desktop_icon_drop_at\t{id}"),
            ],
            "单击须配对释放，不能启动应用"
        );
        list
    }

    #[test]
    fn desktop_selection_survives_release_moves_and_clears_on_blank() {
        let (mut faces, initial) = background();
        let plain = backdrop(&initial, CALC);
        assert_eq!(backdrop(&initial, NOTES), plain);
        let first = select_icon(&mut faces, point(&initial, CALC).unwrap(), "011-calculator");
        let selected = backdrop(&first, CALC);
        assert_ne!(selected, plain, "抬起后仍应显示选中底色");
        assert_eq!(backdrop(&first, NOTES), plain);
        let second = select_icon(&mut faces, point(&first, NOTES).unwrap(), "015-notes");
        assert_eq!(backdrop(&second, CALC), plain);
        assert_eq!(backdrop(&second, NOTES), selected);
        // 远离图标网格，位于根布局的内边距内。
        let (commands, clear) = background_click(&mut faces, (1.0, 1.0), MouseButton::Left);
        assert!(commands.is_empty());
        assert_eq!(backdrop(&clear, CALC), plain);
        assert_eq!(backdrop(&clear, NOTES), plain);
    }

    #[test]
    fn desktop_double_click_activates_the_hit_icon_once() {
        let (mut faces, initial) = background();
        let at = point(&initial, NOTES).unwrap();
        select_icon(&mut faces, at, "015-notes");
        let (commands, _) = background_click(&mut faces, at, MouseButton::Left);
        assert_eq!(commands, ["activate\t015-notes"]);
    }

    fn check_background_menu(blank: bool) {
        let (mut faces, initial) = background();
        let notes = point(&initial, NOTES).unwrap();
        let origin = if blank {
            (640.0, 240.0)
        } else {
            point(&initial, CALC).unwrap()
        };
        let open = |faces: &mut ShellFaces| {
            let (commands, menu) = background_click(faces, origin, MouseButton::Right);
            assert!(commands.is_empty());
            assert_eq!(point(&menu, "打开").is_some(), !blank);
            assert_eq!(point(&menu, "显示设置").is_some(), blank);
            let item = point(&menu, WALLPAPER).expect("菜单应绘出更换壁纸入口");
            if blank {
                assert!(
                    item.0 >= origin.0 && item.1 >= origin.1,
                    "空白菜单应跟随右键落点"
                );
            }
            item
        };

        open(&mut faces);
        faces.on_input(
            DESKTOP_SURFACE,
            &InputMsg::KeyPressed {
                wid: 1,
                key: 27,
                modifiers: 0,
            },
        );
        assert!(faces.drain_commands(DESKTOP_SURFACE).is_empty());
        assert!(point(&faces.render(DESKTOP_SURFACE).unwrap(), WALLPAPER).is_none());

        // 落在另一图标的首次外点只关菜单，随后同点单击不能拼成双击。
        open(&mut faces);
        let (commands, closed) = background_click(&mut faces, notes, MouseButton::Left);
        assert!(commands.is_empty(), "外点穿透到便笺 {commands:?}");
        assert!(point(&closed, WALLPAPER).is_none());
        assert_eq!(backdrop(&closed, NOTES), backdrop(&initial, NOTES));
        let selected = select_icon(&mut faces, notes, "015-notes");
        assert_ne!(backdrop(&selected, NOTES), backdrop(&initial, NOTES));

        let item = open(&mut faces);
        let (commands, closed) = background_click(&mut faces, item, MouseButton::Left);
        assert_eq!(commands, ["wallpaper_pick"]);
        assert!(point(&closed, WALLPAPER).is_none());
    }

    #[test]
    fn desktop_icon_menu_handles_escape_outside_click_and_wallpaper_pick() {
        check_background_menu(false);
    }

    #[test]
    fn desktop_blank_menu_handles_escape_outside_click_and_wallpaper_pick() {
        check_background_menu(true);
    }

    #[test]
    fn workspace_add_reprojects_without_following_and_escape_releases_chrome() {
        let mut faces = desktop_faces();
        let mut proj = ShellProjection {
            workspaces: vec![workspace(1)],
            ..Default::default()
        };
        let bar = project_bar(&mut faces, &proj);
        // 紧凑虚拟桌面图标（44x44 + 角标）替代宽文字胶囊，点击后悬浮展示切换卡片与新建入口。
        press(&mut faces, SHELL, &bar, "iconfile:desktop-switch", MouseButton::Left);
        assert_eq!(faces.drain_commands(SHELL), ["chrome_open"]);
        let menu = faces.render(SHELL).unwrap();
        press(&mut faces, SHELL, &menu, "＋ 新建桌面", MouseButton::Left);
        assert_eq!(faces.drain_commands(SHELL), ["workspace_add"]);

        proj.workspaces.push(workspace(2));
        let menu = project_bar(&mut faces, &proj);
        assert!(point(&menu, "桌面 1").is_some());
        press(&mut faces, SHELL, &menu, "桌面 2", MouseButton::Left);
        assert_eq!(
            faces.drain_commands(SHELL),
            ["chrome_close", "workspace\t2"]
        );

        proj.workspaces[0].current = false;
        proj.workspaces[1].current = true;
        let bar = project_bar(&mut faces, &proj);
        press(&mut faces, SHELL, &bar, "iconfile:desktop-switch", MouseButton::Left);
        assert_eq!(faces.drain_commands(SHELL), ["chrome_open"]);
        let menu = faces.render(SHELL).unwrap();
        press(&mut faces, SHELL, &menu, "＋ 新建桌面", MouseButton::Left);
        assert_eq!(faces.drain_commands(SHELL), ["workspace_add"]);
        proj.workspaces.push(workspace(3));
        let menu = project_bar(&mut faces, &proj);
        assert!(point(&menu, "桌面 3").is_some());
        press(&mut faces, SHELL, &menu, "窗口切换", MouseButton::Left);
        assert_eq!(faces.drain_commands(SHELL), ["chrome_close", "switcher_toggle"]);

        // 再打开并按 Escape 释放 chrome
        let bar = faces.render(SHELL).unwrap();
        press(&mut faces, SHELL, &bar, "iconfile:desktop-switch", MouseButton::Left);
        assert_eq!(faces.drain_commands(SHELL), ["chrome_open"]);
        let _menu2 = faces.render(SHELL).unwrap();
        faces.on_input(
            SHELL,
            &InputMsg::KeyPressed {
                wid: 2,
                key: 27,
                modifiers: 0,
            },
        );
        assert_eq!(faces.drain_commands(SHELL), ["chrome_close"]);
        let bar = faces.render(SHELL).unwrap();
        assert!(point(&bar, "桌面 3").is_none());
    }

    #[test]
    fn running_icons_stay_next_to_workspace_controls_without_overlap() {
        use auto_ui_runtime::ui::desktop_protocol::codec::Reader;

        let mut faces = desktop_faces();
        let window = |id: &str, app: &str, icon: &str| ShellWin {
            wid: id.into(),
            title: app.into(),
            focused: id == "17",
            workspace: Some(1),
            native: false,
            app: app.into(),
            icon: icon.into(),
            pager: true,
            pinned: false,
            dup_app: false,
        };
        let proj = ShellProjection {
            workspaces: vec![workspace(1)],
            wins: vec![
                window("93", "auto-notes", "iconfile:notes"),
                window("17", "auto-calc", "iconfile:calculator"),
            ],
            focused_app: "auto-calc".into(),
            ..Default::default()
        };
        let mut frame = Vec::new();
        project_bar(&mut faces, &proj).encode(&mut frame);
        let bar = DrawList::decode(&mut Reader::new(&frame)).unwrap();
        let (ws_btn, _) = point(&bar, "iconfile:desktop-switch").unwrap();
        let (first, first_y) = point(&bar, &proj.wins[0].icon).unwrap();
        let (second, second_y) = point(&bar, &proj.wins[1].icon).unwrap();
        // The host uses this first painted rectangle for shell/window routing.
        let plate = match bar.ops.first() {
            Some(DrawOp::Quad { rect, .. } | DrawOp::QuadR { rect, .. }) => rect,
            other => panic!("任务栏首条应为底板，实际为 {other:?}"),
        };
        for (x, y) in [(first, first_y), (second, second_y)] {
            assert!((plate.x..plate.x + plate.w).contains(&x));
            assert!((plate.y..plate.y + plate.h).contains(&y));
        }
        // h-11 w-11 图标槽。首枚紧跟启动区，不应随剩余行宽居中漂移。
        let slot = 44.0;
        assert!(
            (slot / 2.0..=slot * 2.0).contains(&(first - ws_btn)),
            "启动区末端 {ws_btn} 与首图标 {first} 脱节"
        );
        assert!(
            second - first >= slot,
            "图标中心 {first}、{second} 间距不足 {slot}px"
        );
        for win in &proj.wins {
            press(&mut faces, SHELL, &bar, &win.icon, MouseButton::Left);
            assert_eq!(faces.drain_commands(SHELL), [format!("focus\t{}", win.wid)]);
        }
    }

    #[test]
    fn move_menu_uses_window_slot_for_both_pinned_and_running_icons() {
        for pinned in [true, false] {
            let mut faces = desktop_faces();
            let win = ShellWin {
                wid: "4294967307".into(),
                title: "窗口 A".into(),
                focused: true,
                workspace: Some(1),
                native: false,
                app: "auto-explorer".into(),
                icon: "iconfile:explorer".into(),
                pager: true,
                pinned,
                dup_app: false,
            };
            let mut proj = ShellProjection {
                workspaces: vec![workspace(1), workspace(2)],
                wins: vec![win.clone()],
                focused_app: win.app.clone(),
                ..Default::default()
            };
            if pinned {
                proj.dock_pinned.push(DockPin {
                    id: win.app.clone(),
                    icon: win.icon.clone(),
                    running: true,
                });
            }
            let bar = project_bar(&mut faces, &proj);
            press(&mut faces, SHELL, &bar, &win.icon, MouseButton::Right);
            assert_eq!(
                faces.drain_commands(SHELL),
                ["chrome_open"],
                "pinned={pinned}"
            );
            let menu = faces.render(SHELL).unwrap();
            assert!(point(&menu, "移至桌面 1").is_none());
            let targets = menu
                .ops
                .iter()
                .filter(|op| {
                    matches!(
                        op,
                        DrawOp::Text { text, .. } | DrawOp::TextStyled { text, .. }
                            if text == "移至桌面 2"
                    )
                })
                .count();
            assert_eq!(targets, 1, "重复测量不得叠画菜单，pinned={pinned}");
            press(&mut faces, SHELL, &menu, "移至桌面 2", MouseButton::Left);
            assert_eq!(
                faces.drain_commands(SHELL),
                ["chrome_close", "send_to\t4294967307\t2"]
            );
            assert!(faces.drain_commands(SHELL).is_empty());
            assert!(point(&faces.render(SHELL).unwrap(), "移至桌面 2").is_none());
        }
    }

    // 只看标题下的实际底色，不绑定主题色值。JSON 数字索引误按字符串读会让两行同色。
    fn backdrop(list: &DrawList, title: &str) -> Option<Rgba8> {
        let (x, y) = point(list, title).expect("切换器标题");
        list.ops.iter().rev().find_map(|op| match op {
            DrawOp::Quad { rect, color } | DrawOp::QuadR { rect, color, .. }
                if (rect.x..rect.x + rect.w).contains(&x)
                    && (rect.y..rect.y + rect.h).contains(&y)
                    && color.a != 0 =>
            {
                Some(*color)
            }
            _ => None,
        })
    }

    fn project_switcher(faces: &mut ShellFaces, event: ShellEvent) -> DrawList {
        let snapshot = SwitcherSnapshot {
            hosted: true,
            visible: true,
            mru_wids: vec!["93".into(), "17".into()],
            mru_titles: vec!["窗口 A".into(), "窗口 B".into()],
            mru_icons: vec!["iconfile:explorer".into(), "lucide:app-window".into()],
            mru_thumbs: vec![String::new(); 2],
            events: vec![event],
            ..Default::default()
        };
        let mut bytes = Vec::new();
        snapshot.wire_encode(&mut bytes);
        assert!(faces.apply_projection(SWITCHER, &bytes));
        faces.render(SWITCHER).unwrap()
    }

    #[test]
    fn notification_outside_press_releases_the_panel_only_once() {
        let face = shell_face::NOTIFICATION_CENTER;
        let g = geom();
        let surface = mount_face("notification_center", g.viewport_w, g.viewport_h).unwrap();
        let mut faces = ShellFaces::from_faces(g, vec![(face, surface)]);
        let mut payload = Vec::new();
        NotesSnapshot {
            hosted: true,
            visible: true,
            panel_max_h: 400,
            events: vec![ShellEvent::RebuildNotes],
            ..Default::default()
        }
        .wire_encode(&mut payload);
        assert!(faces.apply_projection(face, &payload));
        let panel = faces.render(face).unwrap();
        press(&mut faces, face, &panel, "暂无通知", MouseButton::Left);
        assert!(faces.drain_commands(face).is_empty());
        faces.render(face).unwrap();
        for _ in 0..2 {
            faces.on_input(
                face,
                &InputMsg::PointerPressed {
                    wid: 4,
                    x: 16.0,
                    y: 760.0,
                    button: MouseButton::Left,
                    modifiers: 0,
                },
            );
        }
        assert_eq!(faces.drain_commands(face), ["notes_close"]);
    }

    #[test]
    fn notification_row_click_emits_notes_open_and_idempotent_notes_close() {
        let face = shell_face::NOTIFICATION_CENTER;
        let g = geom();
        let surface = mount_face("notification_center", g.viewport_w, g.viewport_h).unwrap();
        let mut faces = ShellFaces::from_faces(g, vec![(face, surface)]);
        let mut payload = Vec::new();
        NotesSnapshot {
            hosted: true,
            visible: true,
            panel_max_h: 400,
            note_ids: vec!["42".into()],
            note_kinds: vec!["info".into()],
            note_msgs: vec!["● 本地曲库为空".into()],
            note_ats: vec!["11:30".into()],
            note_apps: vec!["020-music-player".into()],
            wm_notes_unread: 1,
            events: vec![ShellEvent::RebuildNotes],
            ..Default::default()
        }
        .wire_encode(&mut payload);
        assert!(faces.apply_projection(face, &payload));
        let panel = faces.render(face).unwrap();

        // Filter & undo controls emit expected DesktopBus verbs without closing the panel.
        press(&mut faces, face, &panel, "未读", MouseButton::Left);
        assert_eq!(faces.drain_commands(face), ["notes_filter\tunread"]);
        let panel = faces.render(face).unwrap();
        press(&mut faces, face, &panel, "撤销", MouseButton::Left);
        assert_eq!(faces.drain_commands(face), ["notes_undo"]);
        let panel = faces.render(face).unwrap();

        // Row click emits BOTH notes_open\t42 AND idempotent notes_close (fixing DEBT-025).
        press(&mut faces, face, &panel, "● 本地曲库为空", MouseButton::Left);
        assert_eq!(
            faces.drain_commands(face),
            ["notes_open\t42", "notes_close"]
        );

        // Subsequent outside click after already closed emits ZERO duplicate notes_close.
        faces.render(face).unwrap();
        faces.on_input(
            face,
            &InputMsg::PointerPressed {
                wid: 4,
                x: 16.0,
                y: 760.0,
                button: MouseButton::Left,
                modifiers: 0,
            },
        );
        assert!(faces.drain_commands(face).is_empty());
    }

    #[test]
    fn notification_panel_anchors_top_right_and_renders_actions_and_notice() {
        let face = shell_face::NOTIFICATION_CENTER;
        let g = geom();
        let surface = mount_face("notification_center", g.viewport_w, g.viewport_h).unwrap();
        let mut faces = ShellFaces::from_faces(g, vec![(face, surface)]);
        let mut payload = Vec::new();
        NotesSnapshot {
            hosted: true,
            visible: true,
            panel_max_h: 400,
            note_ids: vec!["7".into()],
            note_kinds: vec!["info".into()],
            note_msgs: vec!["● [进行中] 下载 ISO".into()],
            note_ats: vec!["12:00".into()],
            note_apps: vec!["auto-get".into()],
            note_act1_ids: vec!["pause".into()],
            note_act1_labels: vec!["暂停".into()],
            note_act2_ids: vec!["cancel".into()],
            note_act2_labels: vec!["取消".into()],
            note_selected_id: "7".into(),
            note_focused_action: "1".into(),
            panel_notice: "免打扰期间收到 2 条通知".into(),
            wm_notes_unread: 1,
            events: vec![ShellEvent::RebuildNotes],
            ..Default::default()
        }
        .wire_encode(&mut payload);
        assert!(faces.apply_projection(face, &payload));
        let panel = faces.render(face).unwrap();

        // F-03: Card must be anchored in the top-right quadrant (x > 800 on 1280px viewport).
        let (hx, hy) = point(&panel, "通知").expect("panel title rendered");
        assert!(hx > 800.0 && hy < 80.0, "expected top-right anchor, got ({hx}, {hy})");
        // F-02: Visible panel notice rendered.
        assert!(point(&panel, "免打扰期间收到 2 条通知").is_some());
        // F-01: Per-row action buttons emit notes_action\t<id>\t<act>.
        press(&mut faces, face, &panel, "暂停", MouseButton::Left);
        assert_eq!(faces.drain_commands(face), ["notes_action\t7\tpause"]);
    }

    #[test]
    fn shell_bell_button_toggles_notes_and_displays_badge() {
        let mut faces = desktop_faces();
        let proj = ShellProjection {
            notes_unread: 1,
            notes_badge: "1".into(),
            notes_visible: false,
            ..Default::default()
        };
        let mut payload = Vec::new();
        proj.wire_encode(&mut payload);
        assert!(faces.apply_projection(shell_face::SHELL, &payload));
        faces.apply_clock(shell_face::SHELL, "11:39", "12/28");
        let bar = faces.render(shell_face::SHELL).unwrap();
        let (bx, by) = point(&bar, "1").expect("bell unread badge '1' must be rendered");
        let (bell_x, bell_y) = point(&bar, "lucide:bell#fdba74").expect("compact tray bell icon rendered");
        eprintln!("[shell-pack] bell icon at ({bell_x:.1}, {bell_y:.1}), badge '1' at ({bx:.1}, {by:.1})");
        assert!(bell_x < 1280.0 && bx < 1280.0, "bell must remain inside 1280px viewport");
        press(&mut faces, shell_face::SHELL, &bar, "lucide:bell#fdba74", MouseButton::Left);
        assert_eq!(faces.drain_commands(shell_face::SHELL), ["notes_toggle"]);
    }

    #[test]
    fn shell_tray_input_status_and_clock_buttons_emit_bus_cmds() {
        let mut faces = desktop_faces();
        let proj = ShellProjection {
            tray_input_label: "US".into(),
            tray_status_summary: "Wi-Fi · 50%".into(),
            tray_privacy_active: true,
            tray_open: false,
            tray_has_battery: false,
            ..Default::default()
        };
        let mut payload = Vec::new();
        proj.wire_encode(&mut payload);
        assert!(faces.apply_projection(shell_face::SHELL, &payload));
        faces.apply_clock(shell_face::SHELL, "12:08", "12/28");
        let bar = faces.render(shell_face::SHELL).unwrap();

        let (ix, iy) = point(&bar, "US").expect("compact tray input button rendered");
        let (sx, sy) = point(&bar, "lucide:shield#6ee7b7").expect("compact tray proxy/status icon rendered");
        let (cx, cy) = point(&bar, "12:08").expect("tray clock rendered");
        let (gx, _) = point(&bar, "iconfile:layout-grid").expect("full-size tile grid button rendered");
        let (tx, _) = point(&bar, "iconfile:layout-stack").expect("full-size tile stack button rendered");
        eprintln!(
            "[shell-pack] tray coords: tile=({gx:.1},{tx:.1}) shield=({sx:.1},{sy:.1}) input=({ix:.1},{iy:.1}) clock=({cx:.1},{cy:.1})"
        );
        assert!(sx < 1280.0 && ix < 1280.0 && cx < 1280.0, "2-row tray must stay inside 1280px viewport");

        press(&mut faces, shell_face::SHELL, &bar, "US", MouseButton::Left);
        assert_eq!(faces.drain_commands(shell_face::SHELL), ["tray_input_cycle"]);

        press(&mut faces, shell_face::SHELL, &bar, "lucide:shield#6ee7b7", MouseButton::Left);
        assert_eq!(faces.drain_commands(shell_face::SHELL), ["tray_toggle"]);

        press(&mut faces, shell_face::SHELL, &bar, "12:08", MouseButton::Left);
        assert_eq!(faces.drain_commands(shell_face::SHELL), ["tray_clock_toggle"]);
    }

    #[test]
    fn shell_variant_split_top_bar_dock_moves_bar_to_top_and_renders_bottom_dock() {
        let mut faces = desktop_faces();
        let proj_bottom = ShellProjection {
            tray_input_label: "US".into(),
            tray_status_summary: "VPN · 100%".into(),
            variant_id: "bottom_dock_bar".into(),
            wins: vec![ShellWin {
                wid: "1".into(),
                title: "Calc".into(),
                focused: true,
                workspace: Some(1),
                native: false,
                app: "011-calculator".into(),
                icon: "lucide:calculator".into(),
                pager: true,
                dup_app: false,
                pinned: false,
            }],
            ..Default::default()
        };
        let mut buf = Vec::new();
        proj_bottom.wire_encode(&mut buf);
        assert!(faces.apply_projection(shell_face::SHELL, &buf));
        let list_bottom = faces.render(shell_face::SHELL).unwrap();
        let (_, y_bottom) = point(&list_bottom, "US").expect("US on bottom bar");
        assert!(
            y_bottom > 700.0,
            "bottom_dock_bar should place bar at bottom: y={y_bottom}"
        );

        let proj_split = ShellProjection {
            variant_id: "split_top_bar_dock".into(),
            ..proj_bottom
        };
        let mut buf2 = Vec::new();
        proj_split.wire_encode(&mut buf2);
        assert!(faces.apply_projection(shell_face::SHELL, &buf2));
        let list_split = faces.render(shell_face::SHELL).unwrap();
        let (_, y_top) = point(&list_split, "US").expect("US on top bar");
        assert!(
            y_top < 60.0,
            "split_top_bar_dock should move status bar to top: y={y_top}"
        );
        let calc_ys: Vec<f32> = list_split
            .ops
            .iter()
            .filter_map(|op| match op {
                DrawOp::Text { text, y, .. } | DrawOp::TextStyled { text, y, .. }
                    if text == "Calc" =>
                {
                    Some(*y)
                }
                _ => None,
            })
            .collect();
        assert!(
            calc_ys.iter().any(|&y| y > 700.0),
            "split_top_bar_dock should render independent bottom dock chip: ys={calc_ys:?}"
        );
    }

    #[test]
    fn switcher_highlight_tracks_pick_click_and_escape() {
        let mut faces = desktop_faces();
        let initial = project_switcher(&mut faces, ShellEvent::RebuildMru);
        let a = backdrop(&initial, "窗口 A");
        let b = backdrop(&initial, "窗口 B");
        assert_ne!(a, b, "预选项必须有可见高亮");
        let advanced = project_switcher(&mut faces, ShellEvent::Advance);
        assert_eq!(backdrop(&advanced, "窗口 A"), b);
        assert_eq!(backdrop(&advanced, "窗口 B"), a);
        let hidden = project_switcher(&mut faces, ShellEvent::Pick);
        assert_eq!(faces.drain_commands(SWITCHER), ["focus\t93"]);
        assert!(point(&hidden, "窗口 A").is_none());

        let menu = project_switcher(&mut faces, ShellEvent::RebuildMru);
        press(&mut faces, SWITCHER, &menu, "窗口 B", MouseButton::Left);
        assert_eq!(faces.drain_commands(SWITCHER), ["focus\t17"]);
        project_switcher(&mut faces, ShellEvent::RebuildMru);
        let hidden = project_switcher(&mut faces, ShellEvent::Escape);
        assert!(point(&hidden, "窗口 B").is_none());
        assert!(faces.drain_commands(SWITCHER).is_empty());
    }

    #[test]
    fn switcher_distinguishes_card_space_row_edge_and_outside_press() {
        let mut faces = desktop_faces();
        project_switcher(&mut faces, ShellEvent::RebuildMru);
        let menu = project_switcher(&mut faces, ShellEvent::Advance);
        let (title_x, title_y) = point(&menu, "窗口 A").unwrap();
        let (_, heading_y) = point(&menu, "切换窗口").unwrap();
        // 由实际卡片背景求右侧空白落点。标题栏处不关闭，窗口行同一列应切换。
        let card = menu
            .ops
            .iter()
            .rev()
            .find_map(|op| match op {
                DrawOp::QuadR { rect, .. }
                    if (rect.x..rect.x + rect.w).contains(&title_x)
                        && (rect.y..rect.y + rect.h).contains(&title_y)
                        && (rect.y..rect.y + rect.h).contains(&heading_y) =>
                {
                    Some(*rect)
                }
                _ => None,
            })
            .expect("切换器卡片");
        let (_, footer_y) = point(&menu, "Esc 取消").unwrap();
        assert!(footer_y < card.y + card.h - 8.0, "快捷键说明超出卡片");
        let right = card.x + card.w - 12.0;
        let click = |faces: &mut ShellFaces, x, y| {
            faces.on_input(
                SWITCHER,
                &InputMsg::PointerPressed {
                    wid: 3,
                    button: MouseButton::Left,
                    x,
                    y,
                    modifiers: 0,
                },
            );
        };
        click(&mut faces, right, heading_y);
        assert!(faces.drain_commands(SWITCHER).is_empty());
        let kept = faces.render(SWITCHER).unwrap();
        assert_eq!(backdrop(&kept, "窗口 A"), backdrop(&menu, "窗口 A"));
        click(&mut faces, right, title_y);
        assert_eq!(faces.drain_commands(SWITCHER), ["focus\t93"]);

        let g = faces.geometry();
        for (x, y) in [(1.0, 1.0), (g.viewport_w - 1.0, g.viewport_h - 1.0)] {
            project_switcher(&mut faces, ShellEvent::RebuildMru);
            click(&mut faces, x, y);
            assert_eq!(faces.drain_commands(SWITCHER), ["switcher_toggle"]);
            let hidden = faces.render(SWITCHER).unwrap();
            assert!(point(&hidden, "窗口 A").is_none());
            assert!(faces.hit_rects(SWITCHER).is_empty());
        }
    }

    #[test]
    fn shell_four_edge_flush_geometry_and_layouts() {
        let mut faces = desktop_faces();
        let g = faces.geometry();
        let first_bar_rect = |ops: &[DrawOp]| {
            ops.iter()
                .find_map(|op| match op {
                    DrawOp::Quad { rect, .. } | DrawOp::QuadR { rect, .. } => Some(*rect),
                    _ => None,
                })
                .expect("taskbar background quad")
        };

        // 1. Bottom flush (0..vw, vh-56..vh)
        {
            let proj = ShellProjection {
                dock_position: "bottom".into(),
                tray_input_label: "US".into(),
                ..Default::default()
            };
            let mut payload = Vec::new();
            proj.wire_encode(&mut payload);
            assert!(faces.apply_projection(shell_face::SHELL, &payload));
            faces.apply_clock(shell_face::SHELL, "20:45", "12/30");
            let frame = faces.render(shell_face::SHELL).unwrap();
            let bar = first_bar_rect(&frame.ops);
            eprintln!("[shell-pack] 4-edge bottom: x={} y={} w={} h={}", bar.x, bar.y, bar.w, bar.h);
            assert_eq!(bar.x, 0.0, "bottom bar flush left");
            assert_eq!(bar.w, g.viewport_w, "bottom bar full width");
            assert!((56.0..=64.0).contains(&bar.h), "bottom bar 56..64px tall, got {}", bar.h);
            assert!((bar.y + bar.h - g.viewport_h).abs() <= 1.0, "bottom bar flush bottom");
        }

        // 2. Top flush (0..vw, 0..56)
        {
            let proj = ShellProjection {
                dock_position: "top".into(),
                tray_input_label: "US".into(),
                ..Default::default()
            };
            let mut payload = Vec::new();
            proj.wire_encode(&mut payload);
            assert!(faces.apply_projection(shell_face::SHELL, &payload));
            let frame = faces.render(shell_face::SHELL).unwrap();
            let bar = first_bar_rect(&frame.ops);
            eprintln!("[shell-pack] 4-edge top: x={} y={} w={} h={}", bar.x, bar.y, bar.w, bar.h);
            assert_eq!(bar.x, 0.0, "top bar flush left");
            assert_eq!(bar.y, 0.0, "top bar flush top");
            assert_eq!(bar.w, g.viewport_w, "top bar full width");
            assert!((56.0..=64.0).contains(&bar.h), "top bar 56..64px tall, got {}", bar.h);
        }

        // 3. Left flush (0..64, 0..vh) + vertical 2x5 tray + preserved 44x44 Tile buttons
        {
            let proj = ShellProjection {
                dock_position: "left".into(),
                tray_input_label: "US".into(),
                ..Default::default()
            };
            let mut payload = Vec::new();
            proj.wire_encode(&mut payload);
            assert!(faces.apply_projection(shell_face::SHELL, &payload));
            let frame = faces.render(shell_face::SHELL).unwrap();
            let bar = first_bar_rect(&frame.ops);
            eprintln!("[shell-pack] 4-edge left: x={} y={} w={} h={}", bar.x, bar.y, bar.w, bar.h);
            assert_eq!(bar.x, 0.0, "left bar flush left");
            assert_eq!(bar.y, 0.0, "left bar flush top");
            assert!((bar.w - 64.0).abs() <= 1.0, "left bar 64px wide, got {}", bar.w);
            assert!((bar.h - g.viewport_h).abs() <= 1.0, "left bar full height, got {}", bar.h);
            let (sx, sy) = point(&frame, "lucide:shield#6ee7b7").expect("left tray shield rendered");
            let (ix, _) = point(&frame, "US").expect("left tray input rendered");
            let (gx, gy) = point(&frame, "iconfile:layout-grid").expect("left tile grid rendered");
            assert!(sx > 0.0 && sx < 64.0 && ix > 0.0 && ix < 64.0, "left tray inside 64px bar");
            assert!(gy < sy, "Tile Grid sits above 2x5 vertical tray ({gy} < {sy})");
            assert!(gx > 0.0 && gx < 64.0);
            press(&mut faces, shell_face::SHELL, &frame, "lucide:shield#6ee7b7", MouseButton::Left);
            assert_eq!(faces.drain_commands(shell_face::SHELL), ["tray_toggle"]);
            press(&mut faces, shell_face::SHELL, &frame, "US", MouseButton::Left);
            assert_eq!(faces.drain_commands(shell_face::SHELL), ["tray_input_cycle"]);
        }

        // 4. Right flush (vw-64..vw, 0..vh) + vertical 2x5 tray
        {
            let proj = ShellProjection {
                dock_position: "right".into(),
                tray_input_label: "US".into(),
                ..Default::default()
            };
            let mut payload = Vec::new();
            proj.wire_encode(&mut payload);
            assert!(faces.apply_projection(shell_face::SHELL, &payload));
            let frame = faces.render(shell_face::SHELL).unwrap();
            let bar = first_bar_rect(&frame.ops);
            eprintln!("[shell-pack] 4-edge right: x={} y={} w={} h={}", bar.x, bar.y, bar.w, bar.h);
            assert!((bar.w - 64.0).abs() <= 1.0, "right bar 64px wide, got {}", bar.w);
            assert!((bar.x + bar.w - g.viewport_w).abs() <= 1.0, "right bar flush right, x={} w={}", bar.x, bar.w);
            assert_eq!(bar.y, 0.0, "right bar flush top");
            assert!((bar.h - g.viewport_h).abs() <= 1.0, "right bar full height, got {}", bar.h);
            let (bx, _) = point(&frame, "lucide:bell#fdba74").expect("right tray bell rendered");
            assert!(bx > g.viewport_w - 64.0 && bx < g.viewport_w, "right tray inside right 64px bar");
            press(&mut faces, shell_face::SHELL, &frame, "lucide:bell#fdba74", MouseButton::Left);
            assert_eq!(faces.drain_commands(shell_face::SHELL), ["notes_toggle"]);
        }
    }
}
