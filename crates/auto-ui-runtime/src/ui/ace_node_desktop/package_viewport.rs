//! PLAN-1135（T-03 S2）：`"widget:viewport"` 接缝在受检 Iced 车道的宿主侧。
//!
//! 声明了 `"widget:viewport"` 的受检子件指定一个 handler 接收宿主算出的可见
//! 条目区间。受检车道量不到普通格子的矩形，所以由子件在自己的滚动容器上
//! 用三个作者属性声明几何：`row-height`（每行占的高，像素，必填）、
//! `viewport-cols`（每行条目数；不写则宿主按窗口宽推导）、`list-top`（滚动内容顶到第一行的
//! 距离，缺省 0）。
//!
//! 每帧投影器为每个带绑定的已挂载子件找到那个滚动容器（按子件位置走到它的
//! 宿主元素，再取其下第一个可滚动元素），用子件位置给它命名并登记到这里。
//! 渲染器随后用现成的 `ScrollStateReader` 读回滚动几何；区间变化时经桥派给
//! 该子件的 handler，载荷是一个 str：
//! `{"start":s,"end":e,"offset":o,"viewportH":h,"contentH":c}`（页内半开区间）。

use super::{with_bridge, PackageFrame};
use crate::ui::mcp_types::ScrollStateMap;
use crate::ui::view::{ScrollControllerBinding, View};
use ace_av::age_package::{WidgetElement, WidgetViewItem};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

const CONTROLLER_PREFIX: &str = "p1135v-";
const ROW_HEIGHT: &str = "row-height";
const VIEWPORT_COLS: &str = "viewport-cols";
const LIST_TOP: &str = "list-top";
const ITEM_COUNT: &str = "item-count";

/// One mounted child that waits for its visible range.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewportTarget {
    /// The child instance's position in the composed frame.
    pub position: Vec<usize>,
    pub node: usize,
    pub handler: String,
    /// Scroll controller name, so the iced id is `scroll_ctl_<controller>`.
    pub controller: String,
    /// Pixels per row of items.
    pub pitch: f32,
    /// Items per row; 0 means the host derives it from the window width.
    pub cols: usize,
    /// Pixels between the scroll content top and the first row.
    pub list_top: f32,
    /// Items in the logical page; 0 when the widget does not say.
    pub count: usize,
}

static PUBLISHED: Mutex<Option<HashMap<(i32, usize), Vec<ViewportTarget>>>> = Mutex::new(None);
/// Per target: the payload last delivered and the frame revision it produced.
static SENT: Mutex<Option<HashMap<String, (String, u64)>>> = Mutex::new(None);
static REQUESTED: AtomicBool = AtomicBool::new(false);

fn prop<'a>(element: &'a WidgetElement, key: &str) -> Option<&'a str> {
    element
        .properties
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

fn is_scrollable(element: &WidgetElement) -> bool {
    prop(element, "style").is_some_and(|style| {
        style
            .split_whitespace()
            .any(|class| matches!(class, "overflow-auto" | "overflow-y-auto"))
    })
}

/// Path of the first scrollable element under `items`, document order.
fn first_scrollable(items: &[WidgetViewItem], path: &mut Vec<usize>) -> Option<Vec<usize>> {
    for (index, item) in items.iter().enumerate() {
        let WidgetViewItem::Element(element) = item else {
            continue;
        };
        path.push(index);
        if is_scrollable(element) {
            return Some(path.clone());
        }
        if let Some(found) = first_scrollable(&element.children, path) {
            return Some(found);
        }
        path.pop();
    }
    None
}

/// The element a frame path points at.
fn at<'a>(frame: &'a PackageFrame, path: &[usize]) -> Option<&'a WidgetElement> {
    let mut items = &frame.view;
    for index in &path[..path.len().saturating_sub(1)] {
        match &items[*index] {
            WidgetViewItem::Element(element) => items = &element.children,
            _ => return None,
        }
    }
    match &items[*path.last()?] {
        WidgetViewItem::Element(element) => Some(element),
        _ => None,
    }
}

/// Every viewport child of the frame with the scroll container it declared.
pub(super) fn resolve(frame: &PackageFrame) -> Vec<(Vec<usize>, ViewportTarget)> {
    let mut resolved = Vec::new();
    for viewport in &frame.viewports {
        // The position ends at the child's host element; its view hangs below it.
        let Some(mut path) = at(frame, &viewport.position)
            .and_then(|host| first_scrollable(&host.children, &mut viewport.position.clone()))
        else {
            continue;
        };
        let Some(scroll) = at(frame, &path) else {
            continue;
        };
        let pitch = prop(scroll, ROW_HEIGHT)
            .and_then(|value| value.trim().parse::<f32>().ok())
            .filter(|pitch| pitch.is_finite() && *pitch > 0.0);
        let Some(pitch) = pitch else { continue };
        let cols = prop(scroll, VIEWPORT_COLS)
            .and_then(|value| value.trim().parse::<usize>().ok())
            .filter(|cols| *cols > 0)
            .unwrap_or(0);
        let list_top = prop(scroll, LIST_TOP)
            .and_then(|value| value.trim().parse::<f32>().ok())
            .filter(|top| top.is_finite() && *top >= 0.0)
            .unwrap_or(0.0);
        let count = prop(scroll, ITEM_COUNT)
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(0);
        resolved.push((
            std::mem::take(&mut path),
            ViewportTarget {
                controller: format!(
                    "{CONTROLLER_PREFIX}{}",
                    viewport
                        .position
                        .iter()
                        .map(usize::to_string)
                        .collect::<Vec<_>>()
                        .join("-")
                ),
                position: viewport.position.clone(),
                node: viewport.node,
                handler: viewport.handler.clone(),
                pitch,
                cols,
                list_top,
                count,
            },
        ));
    }
    resolved
}

/// Name the first scrollable under a rendered element after a viewport target.
pub(super) fn name_scrollable<M: Clone + std::fmt::Debug>(
    view: &mut View<M>,
    controller: &str,
) -> bool {
    match view {
        View::Scrollable {
            controller: slot,
            child,
            ..
        } => {
            if slot.is_some() {
                return name_scrollable(child, controller);
            }
            *slot = Some(ScrollControllerBinding::new(controller));
            true
        }
        View::Column { children, .. }
        | View::Row { children, .. }
        | View::Grid {
            cells: children, ..
        } => children
            .iter_mut()
            .any(|child| name_scrollable(child, controller)),
        View::Container { child, .. }
        | View::MouseArea { content: child, .. }
        | View::FocusTarget { child, .. }
        | View::VirtualMark { child, .. }
        | View::SelectionScope { child, .. } => name_scrollable(child, controller),
        _ => false,
    }
}

/// `AUTO_UI_P1135_DIAG=1`: one line per stage of the seam, for walkthroughs.
pub fn diag() -> bool {
    std::env::var("AUTO_UI_P1135_DIAG").as_deref() == Ok("1")
}

/// Replace what a root instance published for this frame; an empty list forgets it.
pub(super) fn publish(session: i32, instance: usize, targets: Vec<(Vec<usize>, ViewportTarget)>) {
    let published: Vec<ViewportTarget> = targets.into_iter().map(|(_, target)| target).collect();
    if !published.is_empty() {
        REQUESTED.store(true, Ordering::Relaxed);
    }
    if diag() {
        eprintln!(
            "[P1135] publish session={session} instance={instance} targets={}",
            published
                .iter()
                .map(|target| format!("{}@{:?}", target.controller, target.position))
                .collect::<Vec<_>>()
                .join(",")
        );
    }
    let mut table = PUBLISHED.lock().unwrap_or_else(|error| error.into_inner());
    let table = table.get_or_insert_with(HashMap::new);
    if published.is_empty() {
        table.remove(&(session, instance));
    } else {
        table.insert((session, instance), published);
    }
}

/// Whether a frame asked for the scroll geometry to be read back.
pub fn take_measure_request() -> bool {
    let requested = REQUESTED.swap(false, Ordering::Relaxed);
    if requested && diag() {
        eprintln!("[P1135] renderer takes the measure request");
    }
    requested
}

/// The item range a scroll position shows: every row that touches the viewport.
pub fn visible_range(
    offset: f32,
    viewport_h: f32,
    content_h: f32,
    pitch: f32,
    cols: usize,
    list_top: f32,
) -> Option<(usize, usize)> {
    if !(pitch.is_finite()
        && pitch > 0.0
        && offset.is_finite()
        && content_h.is_finite()
        && viewport_h.is_finite()
        && viewport_h > 0.0
        && cols > 0)
    {
        return None;
    }
    let rows = |span: f32| (span / pitch).floor().max(0.0) as usize;
    let first = rows(offset - list_top);
    let last = ((offset + viewport_h - list_top) / pitch).ceil().max(0.0) as usize;
    let content_rows = ((content_h - list_top) / pitch).ceil().max(0.0) as usize;
    let last = last.max(first).min(content_rows);
    let first = first.min(last);
    Some((first * cols, last * cols))
}

/// Items per row. A widget that names none follows the responsive grid classes,
/// which switch on the window width (Tailwind `sm` and `lg`).
fn columns(declared: usize) -> usize {
    if declared > 0 {
        return declared;
    }
    let width = crate::ui::style::theme::window_width();
    if width >= 1024.0 {
        3
    } else if width >= 640.0 {
        2
    } else {
        1
    }
}

/// One read-back from the renderer: deliver every changed range.
pub fn measured(json: &str) {
    let Ok(map) = serde_json::from_str::<ScrollStateMap>(json) else {
        return;
    };
    if diag() {
        let keys: Vec<&String> = map
            .keys()
            .filter(|key| key.starts_with("scroll_ctl_p1135v-"))
            .collect();
        eprintln!("[P1135] measured scrollables={} named={keys:?}", map.len());
    }
    let targets: Vec<(i32, usize, ViewportTarget)> = {
        let table = PUBLISHED.lock().unwrap_or_else(|error| error.into_inner());
        table
            .as_ref()
            .into_iter()
            .flatten()
            .flat_map(|((session, instance), targets)| {
                targets
                    .iter()
                    .map(move |target| (*session, *instance, target.clone()))
            })
            .collect()
    };
    let mut retired = Vec::new();
    for (session, instance, target) in targets {
        let Some(entry) = map.get(&format!("scroll_ctl_{}", target.controller)) else {
            continue;
        };
        let Some((start, end)) = visible_range(
            entry.offset[1],
            entry.viewport[3],
            entry.content[1],
            target.pitch,
            columns(target.cols),
            target.list_top,
        ) else {
            continue;
        };
        // The scroll height of a partly loaded page says nothing about where the
        // page ends; the widget's declared length does.
        let end = if target.count > 0 {
            end.min(target.count)
        } else {
            end
        };
        let start = start.min(end);
        if diag() {
            eprintln!("[P1135] range {target:?} entry={entry:?} -> {start}..{end}");
        }
        let payload = serde_json::json!({
            "start": start,
            "end": end,
            "offset": entry.offset[1],
            "viewportH": entry.viewport[3],
            "contentH": entry.content[1],
        })
        .to_string();
        let key = format!("{session}:{instance}:{}", target.controller);
        // Deliver when the range moved, or when the child's frame changed since
        // the last delivery: a widget cannot send from a watch, so it relies on
        // hearing the range again once the window it asked for has arrived.
        let revision = with_bridge(|bridge| bridge.package_revision(instance)).flatten();
        let known = {
            let sent = SENT.lock().unwrap_or_else(|error| error.into_inner());
            sent.as_ref().and_then(|sent| sent.get(&key).cloned())
        };
        let repeat = match (known, revision) {
            (Some((last, after)), Some(current)) => last == payload && current == after,
            (None, Some(_)) => false,
            (_, None) => true,
        };
        if repeat {
            continue;
        }
        let delivered = match with_bridge(|bridge| {
            bridge.dispatch_child_viewport(
                instance,
                target.node,
                &target.position,
                &target.handler,
                &payload,
            )
        }) {
            // Remember the frame the delivery produced, so it does not feed itself.
            Some(Ok(after)) => {
                let mut sent = SENT.lock().unwrap_or_else(|error| error.into_inner());
                sent.get_or_insert_with(HashMap::new)
                    .insert(key.clone(), (payload.clone(), after));
                true
            }
            Some(Err(error)) => {
                if diag() {
                    eprintln!("[P1135] delivery refused: {error}");
                }
                // Refused for a reason of its own (lane, release, handler): keep asking.
                true
            }
            None => false,
        };
        if diag() {
            eprintln!("[P1135] delivered={delivered} payload={payload}");
        }
        if !delivered {
            // The session is gone or left the package lane: stop reporting it.
            retired.push((session, instance, target.controller));
            SENT.lock()
                .unwrap_or_else(|error| error.into_inner())
                .as_mut()
                .map(|sent| {
                    sent.remove(&key);
                });
        }
    }
    if !retired.is_empty() {
        let mut table = PUBLISHED.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(table) = table.as_mut() {
            for (session, instance, controller) in retired {
                if let Some(targets) = table.get_mut(&(session, instance)) {
                    targets.retain(|target| target.controller != controller);
                    if targets.is_empty() {
                        table.remove(&(session, instance));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::visible_range;

    #[test]
    fn plan1135_visible_range_covers_every_touched_row() {
        // Three columns, 100 px rows, nothing above the first row.
        assert_eq!(
            visible_range(0.0, 300.0, 10_000.0, 100.0, 3, 0.0),
            Some((0, 9))
        );
        // Scrolled 250 px: rows 2..=5 touch a 300 px viewport.
        assert_eq!(
            visible_range(250.0, 300.0, 10_000.0, 100.0, 3, 0.0),
            Some((6, 18))
        );
        // A 40 px band above the first row: three whole or partial rows fit.
        assert_eq!(
            visible_range(0.0, 300.0, 10_000.0, 100.0, 1, 40.0),
            Some((0, 3))
        );
        // The range never passes the content.
        assert_eq!(
            visible_range(0.0, 300.0, 250.0, 100.0, 2, 0.0),
            Some((0, 6))
        );
        assert_eq!(
            visible_range(900.0, 300.0, 1_000.0, 100.0, 1, 0.0),
            Some((9, 10))
        );
    }

    /// A widget that names no column count follows the grid's breakpoints.
    #[test]
    fn plan1135_columns_follow_the_window_width_unless_declared() {
        use super::columns;
        use crate::ui::style::theme;
        let restore = theme::window_width();
        struct Restore(f32);
        impl Drop for Restore {
            fn drop(&mut self) {
                theme::set_window_width(self.0);
            }
        }
        let _restore = Restore(restore);
        for (width, expected) in [
            (500.0, 1),
            (640.0, 2),
            (1023.0, 2),
            (1024.0, 3),
            (1920.0, 3),
        ] {
            theme::set_window_width(width);
            assert_eq!(columns(0), expected, "window width {width}");
        }
        assert_eq!(columns(4), 4, "a declared count wins");
    }

    #[test]
    fn plan1135_visible_range_refuses_unusable_geometry() {
        assert_eq!(visible_range(0.0, 0.0, 100.0, 100.0, 1, 0.0), None);
        assert_eq!(visible_range(0.0, 100.0, 100.0, 0.0, 1, 0.0), None);
        assert_eq!(visible_range(f32::NAN, 100.0, 100.0, 100.0, 1, 0.0), None);
    }
}
