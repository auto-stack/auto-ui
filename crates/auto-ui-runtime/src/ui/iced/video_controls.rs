//! PLAN-115：`<video controls>` 的**原生控件条**。
//!
//! 浏览器里 `controls` 由 `<video>` 自带；Iced 侧此前没有对应物，视频停在首帧、无法
//! 播放。本控件条补上这层界面：播放/暂停、可点的进度条、时间显示、静音。
//!
//! # 形态
//!
//! * 不发应用消息：点击在 `update` 里按布局命中转成 [`VideoHostCommand`]，交给
//!   [`VideoHostBridge`]；引擎只住在线程局部的运行时里，GPU `prepare` 是唯一拿得到
//!   它的地方——那里消费命令并回写播放快照。
//! * 显示文本（时间、图标）在视图重建时读快照：滞后一帧，对控件条足够。
//! * 宿主的操作是**覆盖**：作者面的 `paused`/`position` 一旦变化，差量下行照常生效并
//!   接管（见 `MediaContract::host_control`）。

use crate::ui::mpv::{VideoHostBridge, VideoHostCommand, VideoSnapshot};
use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse;
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::event::Event;
use iced::{Element, Length, Rectangle};

/// `67s` → `01:07`；`3725s` → `1:02:05`；非有限值 → `00:00`。
pub(crate) fn clock(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "00:00".to_string();
    }
    let total = seconds.floor() as u64;
    let (hours, minutes, seconds) = (total / 3600, (total % 3600) / 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

pub struct VideoControlsBar<'a, Message> {
    content: Element<'a, Message>,
    host: VideoHostBridge,
    duration: f64,
}

impl<'a, Message> VideoControlsBar<'a, Message>
where
    Message: Clone + 'static,
{
    pub fn new(host: &VideoHostBridge) -> Self {
        let snapshot = host.snapshot();
        let play_icon = if snapshot.playing { "⏸" } else { "▶" };
        let mute_icon = if snapshot.muted { "🔇" } else { "🔊" };
        let time = format!(
            "{} / {}",
            clock(snapshot.time),
            if snapshot.duration > 0.0 {
                clock(snapshot.duration)
            } else {
                "--:--".to_string()
            }
        );
        let bar = iced::widget::row![
            iced::widget::text(play_icon).size(16),
            iced::widget::text(time).size(12),
            iced::widget::text(mute_icon).size(14),
        ]
        .spacing(10)
        .align_y(iced::alignment::Vertical::Center);
        let content: Element<'a, Message> = iced::widget::column![
            iced::widget::progress_bar(0.0..=1.0, Self::fraction(snapshot)).girth(6.0),
            bar,
        ]
        .spacing(4)
        // 顶部留白：受检包常在播放器左上角叠作者标签（如 019 的分类 chip），
        // 控件条放在视频区顶部时让出这一行，避免图标/时间被作者覆盖层压住。
        .padding(iced::Padding::new(6.0).top(44.0).horizontal(10.0))
        .into();
        Self {
            content,
            host: host.clone(),
            duration: snapshot.duration,
        }
    }

    fn fraction(snapshot: VideoSnapshot) -> f32 {
        if snapshot.duration > 0.0 {
            (snapshot.time / snapshot.duration).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }
}

impl<'a, Message> Widget<Message, iced::Theme, iced::Renderer> for VideoControlsBar<'a, Message>
where
    Message: Clone + 'static,
{
    fn tag(&self) -> widget::tree::Tag {
        // 无自有状态：覆盖状态住在线程局部的运行时/通道里，不在控件树。
        widget::tree::Tag::of::<()>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[self.content.as_widget()]);
    }

    fn size(&self) -> iced::Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> iced::Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        // 子控件（进度条、文本）没有交互；照常转发以保持树一致。
        let _ = self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event else {
            return;
        };
        if let Some(command) = self.hit(layout, cursor) {
            self.host.push(command);
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        // 控件条自有无 id；内层文本/进度条照常参与（无窗测试的查找依赖它）。
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if self.hit(layout, cursor).is_some() {
            return mouse::Interaction::Pointer;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }
}

impl<'a, Message> VideoControlsBar<'a, Message> {
    /// 布局序即命中区：列 = [进度条, 行]；行 = [播放/暂停, 时间, 静音]。
    fn hit(&self, layout: Layout<'_>, cursor: mouse::Cursor) -> Option<VideoHostCommand> {
        let position = cursor.position_over(layout.bounds())?;
        let mut sections = layout.children();
        let progress = sections.next()?;
        let row = sections.next()?;
        if progress.bounds().contains(position) {
            let fraction =
                ((position.x - progress.bounds().x) / progress.bounds().width.max(1.0)) as f64;
            return Some(VideoHostCommand::Seek(
                fraction.clamp(0.0, 1.0) * self.duration,
            ));
        }
        let mut cells = row.children();
        let play = cells.next()?.bounds();
        let _time = cells.next();
        let mute = cells.next()?.bounds();
        if play.contains(position) {
            Some(VideoHostCommand::TogglePause)
        } else if mute.contains(position) {
            Some(VideoHostCommand::ToggleMute)
        } else {
            None
        }
    }
}

impl<'a, Message> From<VideoControlsBar<'a, Message>> for Element<'a, Message>
where
    Message: Clone + 'static,
{
    fn from(bar: VideoControlsBar<'a, Message>) -> Self {
        Element::new(bar)
    }
}

/// PLAN-115：视频面 + 控件条的宿主布局。
///
/// 控件条放在视频面**之前**（顶部）：受检包里的播放器容器常是定高
/// `overflow-hidden`，把控件条追加在视频面下方会让它落在容器的绘制裁剪之外
/// （R-11：真实窗口里控件条被布局、`update` 被调用，但 `draw` 从不发生）。
/// 放在行首则控件条必然落在容器可见区域；视频面占剩余高度。
pub(crate) fn player_with_controls<'a, Message: 'a>(
    surface: Element<'a, Message>,
    bar: Element<'a, Message>,
) -> iced::widget::Column<'a, Message> {
    iced::widget::column![bar, surface].spacing(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Point;

    fn bar(duration: f64) -> (VideoControlsBar<'static, ()>, VideoHostBridge) {
        let bridge = VideoHostBridge::default();
        bridge.publish(VideoSnapshot {
            time: 0.0,
            duration,
            playing: false,
            muted: false,
        });
        (VideoControlsBar::new(&bridge), bridge)
    }

    fn click(ui: &mut iced_test::Simulator<'_, (), iced::Theme, iced::Renderer>, x: f32, y: f32) {
        ui.point_at(Point::new(x, y));
        ui.simulate([
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
    }

    #[test]
    fn plan115_clock_formats_minutes_and_hours() {
        assert_eq!(clock(0.0), "00:00");
        assert_eq!(clock(67.9), "01:07");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(clock(f64::NAN), "00:00");
        assert_eq!(clock(-3.0), "00:00");
    }

    /// 控件条的点击按布局转成宿主命令：播放/暂停图标 → `TogglePause`，静音图标 →
    /// `ToggleMute`，进度条上的横坐标 → 按时长折算的 `Seek`；空白处不产生命令。
    #[test]
    fn plan115_control_bar_clicks_become_host_commands() {
        let (bar, bridge) = bar(100.0);
        let mut ui = iced_test::simulator(Element::from(bar));

        let play = ui.find("▶").expect("play icon").bounds();
        let mute = ui.find("🔊").expect("mute icon").bounds();
        let time = ui.find("00:00 / 01:40").expect("time label").bounds();
        assert!(
            bridge.take_pending().is_empty(),
            "no command before a click"
        );

        // 标题文字所在行不是控件：点了不发命令。
        click(&mut ui, time.center().x, time.center().y);
        assert!(
            bridge.take_pending().is_empty(),
            "the time label is not a control"
        );

        click(&mut ui, play.center().x, play.center().y);
        assert_eq!(bridge.take_pending(), vec![VideoHostCommand::TogglePause]);

        click(&mut ui, mute.center().x, mute.center().y);
        assert_eq!(bridge.take_pending(), vec![VideoHostCommand::ToggleMute]);

        // 进度条在图标行的上方（列的首个子项）：点在其 25% 处 → 25s。
        let progress_y = play.y - 6.0;
        click(&mut ui, play.x + 250.0, progress_y);
        let commands = bridge.take_pending();
        assert_eq!(commands.len(), 1, "{commands:?}");
        match commands[0] {
            VideoHostCommand::Seek(seconds) => {
                assert!((seconds - 25.0).abs() < 6.0, "seek target {seconds}");
            }
            other => panic!("expected a seek, got {other:?}"),
        }

        // 控件条之外（窗口下方空白）不产生命令。
        click(&mut ui, play.x, play.y + 400.0);
        assert!(bridge.take_pending().is_empty(), "outside the bar");
    }

    /// 时长未知时进度条点击定位到 0（不产生 NaN/负数）。
    #[test]
    fn plan115_control_bar_seek_without_duration_is_zero() {
        let (bar, bridge) = bar(0.0);
        let mut ui = iced_test::simulator(Element::from(bar));
        assert!(
            ui.find("00:00 / --:--").is_ok(),
            "unknown duration shows a placeholder"
        );
        let play = ui.find("▶").expect("play icon").bounds();
        click(&mut ui, play.x + 300.0, play.y - 6.0);
        assert_eq!(bridge.take_pending(), vec![VideoHostCommand::Seek(0.0)]);
    }

    /// R-11 回归：定高播放器容器里的控件条必须落在可见区域内。视频面在控件条
    /// **之后**（Fill 剩余高度），因此控件条不能被视频面推到容器底部之外。
    #[test]
    fn plan115_control_bar_fits_above_a_short_video_surface() {
        let (bar, _bridge) = bar(100.0);
        let surface: Element<'static, ()> = iced::widget::space::horizontal()
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        // 真实窗口里播放器列高 384（视频 317.2 + 条 66.8），但可绘制视口只有 290
        // （实测 `VideoUplink` draw viewport）。用 384 高的容器模拟 player、按 290
        // 断言可见性：控件条若在视频面之后就会落在 317..384，断言失败。
        let player = player_with_controls(surface, bar.into())
            .width(400.0)
            .height(384.0);
        let mut ui = iced_test::simulator(
            iced::widget::container(player).width(400.0).height(384.0),
        );
        let play = ui.find("▶").expect("play icon").bounds();
        let time = ui.find("00:00 / 01:40").expect("time label").bounds();
        assert!(
            play.y + play.height <= 290.0,
            "control bar must stay inside the player container, got {play:?}"
        );
        assert!(
            time.y + time.height <= 290.0,
            "time label must stay inside the player container, got {time:?}"
        );
    }
}
