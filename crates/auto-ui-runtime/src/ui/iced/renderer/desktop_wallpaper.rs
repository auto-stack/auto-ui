//! Minimal shared-desktop picker. The Auto menus own the request. Like window
//! controls, this modal is composed and hit-tested by the AutoUI desktop host.
use super::*;
use iced::widget::{button, column, image, mouse_area, row, text, Space};

pub(super) struct WallpaperPicker {
    pub(super) was_exposed: bool,
    paths: Vec<String>,
    failed: bool,
}

impl DesktopHostState {
    pub(super) fn open_picker(&mut self) {
        self.picker_pending = false;
        if self.opts.native_windows || self.picker.is_some() {
            return;
        }
        // Settings can request this modal while Ctrl+Tab is previewing a
        // different window. Cancel that preview without raising it or
        // publishing a momentary return of keyboard focus. Late switcher
        // replies are ignored by finish_switcher once the snapshot is gone.
        self.ws.switcher = None;
        if self.has_panel() {
            // A Shell-owned popover can outlive its WallpaperPick command.
            // Wait for its closing frame, including for external requests.
            self.picker_pending = true;
            return;
        }
        self.cancel_capture();
        self.picker = Some(WallpaperPicker {
            was_exposed: self.ws.show_desktop,
            paths: candidates(&self.config, self.wallpaper.as_deref(), &self.manifest_root),
            failed: false,
        });
        self.ws.show_desktop = true;
    }

    pub(super) fn apply_wallpaper(&mut self, index: usize) {
        let Some(picker) = self.picker.as_mut() else {
            return;
        };
        let Some(path) = picker.paths.get(index) else {
            return;
        };
        if Path::new(path).is_file() {
            if let Ok(next) = crate::ui::desktop_config::save_wallpaper(&self.config, path) {
                self.wallpaper = resolve_wallpaper(&next, &self.manifest_root);
                self.config = next;
                // Let the next poll read any external edit racing with the write.
                self.config_mtime = None;
                self.dismiss_panel();
                self.grid.sync_context(
                    self.ws.current,
                    &self.config.wallpaper_path,
                    self.trace_ux,
                );
                self.push_desktop_surface();
                return;
            }
        }
        picker.failed = true;
    }
}

fn candidates(cfg: &DesktopConfig, current: Option<&str>, root: &Path) -> Vec<String> {
    let mut paths = Vec::new();
    let mut add = |path: &Path| {
        let Some(value) = path.to_str() else { return };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        if matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg")
            && path.is_file()
            && !paths.iter().any(|p| p == value)
        {
            paths.push(value.to_owned());
        }
    };
    if let Some(current) = current {
        add(Path::new(current));
    }
    add(&root.join("assets/aunix/basalt-tide-wallpaper-v1.png"));
    add(Path::new(&cfg.wallpaper_path_light));
    add(Path::new(&cfg.wallpaper_path_dark));
    if let Ok(files) = std::fs::read_dir(&cfg.wallpapers_dir) {
        let mut files: Vec<_> = files.flatten().map(|f| f.path()).collect();
        files.sort();
        for path in files {
            add(&path);
        }
    }
    paths
}

impl WallpaperPicker {
    pub(super) fn view(&self, current: Option<&str>, width: f32) -> Element<'_, DesktopHostMsg> {
        let mut choices = row![].spacing(8);
        let thumb = ((width.min(720.) - 100.) / 5.).clamp(24., 120.);
        for (index, path) in self.paths.iter().enumerate() {
            let item = image(image::Handle::from_path(path))
                .width(thumb)
                .height(thumb * 0.5625)
                .content_fit(iced::ContentFit::Cover);
            choices = choices.push(
                button(item)
                    .padding(3)
                    .style(if Some(path.as_str()) == current {
                        button::primary
                    } else {
                        button::secondary
                    })
                    .on_press(DesktopHostMsg::PickWallpaper(index)),
            );
        }
        let title = if self.failed {
            "未能保存，请检查配置文件和图片"
        } else if self.paths.is_empty() {
            "没有可用壁纸"
        } else {
            "更换壁纸"
        };
        let heading = row![
            text(title).size(16),
            Space::new().width(Length::Fill),
            button(text("关闭").size(14))
                .style(button::secondary)
                .on_press(DesktopHostMsg::DismissPicker)
        ]
        .align_y(Alignment::Center);
        let strip = iced::widget::scrollable(choices)
            .direction(iced::widget::scrollable::Direction::Horizontal(
                Default::default(),
            ))
            .height(thumb * 0.5625 + 20.);
        let card = container(column![heading, strip].spacing(12))
            .padding(16)
            .width(Length::Fill)
            .max_width(720)
            .style(container::rounded_box);
        // The menu that opened this picker acts on press. Its release may
        // arrive after the new layer is mounted. A button requires its own
        // down and up, unlike an on_release catcher.
        let body = mouse_area(card).on_press(DesktopHostMsg::PickerInterior);
        button(
            container(body)
                .padding(iced::Padding::new(8.).bottom(SHELL_BAND_H + 8.))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(iced::alignment::Vertical::Bottom),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(0)
        .style(|_, _| button::Style::default())
        .on_press(DesktopHostMsg::DismissPicker)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_picker_retires_switcher_before_routing_enter_or_late_selection() {
        let mut host = DesktopHostState::test_host();
        use iced::keyboard::{
            key::Code, key::Named, key::Physical, Event, Key, Location, Modifiers,
        };
        host.test_app(1, "015-notes");
        host.test_app(2, "011-calculator");
        let before = host.window_mru();
        assert_eq!(host.focus_slot(), Some(2));
        host.ws.switcher = Some(crate::ui::shell_projection::SwitcherSnapshot {
            visible: true,
            hosted: true,
            mru_wids: vec!["2".into(), "1".into()],
            ..Default::default()
        });
        host.open_picker();
        assert!(host.picker.is_some() && host.ws.show_desktop);
        assert!(host.ws.switcher.is_none());
        assert_eq!(host.focus_slot(), None);
        host.keyboard(&Event::KeyPressed {
            key: Key::Named(Named::Enter),
            modified_key: Key::Named(Named::Enter),
            physical_key: Physical::Code(Code::Enter),
            location: Location::Standard,
            modifiers: Modifiers::default(),
            text: None,
            repeat: false,
        });
        host.finish_switcher(Some(1));
        assert!(host.picker.is_some() && host.ws.show_desktop);
        host.dismiss_panel();
        assert!(!host.has_panel() && !host.ws.show_desktop);
        assert_eq!(host.focus_slot(), Some(2));
        assert_eq!(host.window_mru(), before);
    }

    #[test]
    fn settings_picker_waits_for_shell_menu_and_keeps_exposed_origin() {
        let mut host = DesktopHostState::test_host();
        host.ws.show_desktop = true;
        host.context_pending = true;
        host.open_picker();
        assert!(host.picker_pending && host.picker.is_none());
        host.context_pending = false;
        host.popover_start = Some(1);
        host.open_picker();
        assert!(host.picker_pending && host.picker.is_none());
        host.popover_start = None;
        host.open_picker();
        assert!(!host.picker_pending && host.picker.is_some());
        host.open_picker();
        host.dismiss_panel();
        assert!(host.ws.show_desktop && !host.has_panel());
    }

    #[test]
    fn picker_ignores_opening_release_and_requires_a_fresh_outside_click() {
        use iced_test::simulator::{click, simulator};
        let picker = WallpaperPicker {
            was_exposed: false,
            paths: Vec::new(),
            failed: false,
        };
        let mut ui = simulator(picker.view(None, 1024.));
        ui.point_at(iced::Point::new(77., 202.));
        ui.simulate(click().skip(1));
        ui.point_at(iced::Point::new(380., 575.));
        ui.simulate(click());
        ui.point_at(iced::Point::new(77., 202.));
        ui.simulate(click());
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(
                messages.as_slice(),
                [
                    DesktopHostMsg::PickerInterior,
                    DesktopHostMsg::DismissPicker,
                ]
            ),
            "{messages:?}"
        );
    }

    #[test]
    fn picker_filters_unavailable_files_and_preserves_configured_order() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("assets/aunix")).unwrap();
        let current = root
            .join("assets/icons_dark.png")
            .to_str()
            .unwrap()
            .to_owned();
        let default = root.join("assets/aunix/basalt-tide-wallpaper-v1.png");
        std::fs::write(&current, []).unwrap();
        std::fs::write(&default, []).unwrap();
        let mut cfg = DesktopConfig::default();
        cfg.wallpaper_path_dark = current.clone();
        cfg.wallpaper_path_light = "#001122".into();
        assert_eq!(
            candidates(&cfg, Some(&current), root),
            vec![current, default.to_str().unwrap().to_owned()]
        );
    }
}
