use super::pointer::message_for;
use super::{NodeDesktopMsg, Renderer, WidgetView};
use crate::ui::ace_state_bridge::AceStateValue;
use crate::ui::ace_widget_props::{expression, literal, self_field};
use crate::ui::view::{MediaEventHandler, MediaEventPayload, PointerMoveHandler};
use crate::ui::{Style, View};
use ace_core::source::age_component::{ComponentViewElement, ComponentViewItem};
use ace_core::source::ast::{Expr, ExprKind, TypeWord};

/// Whether the view tree contains controlled `<video>` or seekable `<progress onseek>`.
pub(in crate::ui::ace_node_desktop) fn contains_media(items: &[ComponentViewItem]) -> bool {
    items.iter().any(|item| match item {
        ComponentViewItem::Element(el) => {
            el.tag == "video"
                || (el.tag == "progress" && expression(el, "onseek").is_some())
                || contains_media(&el.items)
        }
        ComponentViewItem::Cond(cond) => {
            contains_media(&cond.then_items) || contains_media(&cond.else_items)
        }
        ComponentViewItem::For(each) => contains_media(&each.items),
        _ => false,
    })
}

/// PLAN-115：媒体源 origin 映射（验收宿主的资源映射，opt-in）。
///
/// `AUTO_MEDIA_ORIGIN_MAP="from=to;from2=to2"`：`src` 以 `from` 开头时替换成 `to`
/// 加余下路径。原项目的外部媒体地址在无外网环境据此指向本地真实媒体；未配置时
/// 逐字不变（生产行为零变化）。
pub(in crate::ui::ace_node_desktop) fn map_media_origin(src: String) -> String {
    map_media_origin_with(src, std::env::var("AUTO_MEDIA_ORIGIN_MAP").ok().as_deref())
}

/// [`map_media_origin`] 的纯函数形（`spec` 为未配置时的 `None`）。
fn map_media_origin_with(src: String, spec: Option<&str>) -> String {
    let Some(spec) = spec else {
        return src;
    };
    for pair in spec.split(';') {
        let Some((from, to)) = pair.split_once('=') else {
            continue;
        };
        let (from, to) = (from.trim(), to.trim());
        if !from.is_empty() && src.starts_with(from) {
            return format!("{to}{}", &src[from.len()..]);
        }
    }
    src
}

fn eval_number_expr(expr: &Expr, values: &[(String, AceStateValue)]) -> Option<f32> {
    match &expr.kind {
        ExprKind::IntLit(v) => Some(*v as f32),
        ExprKind::TypedLit { ty, bits } => match ty {
            TypeWord::Float => Some(f32::from_bits(*bits as u32)),
            TypeWord::Double | TypeWord::F64 => Some(f64::from_bits(*bits) as f32),
            TypeWord::Int | TypeWord::I32 => Some((*bits as i32) as f32),
            _ => None,
        },
        _ => self_field(expr).and_then(|field| {
            values.iter().find(|(n, _)| n == field).and_then(|(_, v)| match v {
                AceStateValue::Int(i) => Some(*i as f32),
                AceStateValue::F32(f) => Some(*f),
                _ => None,
            })
        }),
    }
    .filter(|v| v.is_finite())
}

fn eval_bool_expr(
    el: &ComponentViewElement,
    key: &str,
    values: &[(String, AceStateValue)],
    default: bool,
) -> bool {
    let Some(expr) = expression(el, key) else {
        return default;
    };
    super::super::eval_view_cond(expr, values).unwrap_or(default)
}

impl Renderer<'_> {
    /// Count text leaves in an inactive conditional branch to keep the AV cursor aligned.
    pub(super) fn skip_text_leaves(&mut self, items: &[ComponentViewItem]) {
        for item in items {
            match item {
                ComponentViewItem::Text(_) => {
                    let _ = self.texts.next();
                }
                ComponentViewItem::Element(el) => {
                    if el.tag == "text" {
                        if el.label.is_some() {
                            let _ = self.texts.next();
                        }
                    } else if el.tag != "input" {
                        // 按钮现在把子节点渲染成内容，跳过时同样下探（PLAN-131）。
                        self.skip_text_leaves(&el.items);
                    }
                }
                ComponentViewItem::Cond(cond) => {
                    self.skip_text_leaves(&cond.then_items);
                    self.skip_text_leaves(&cond.else_items);
                }
                ComponentViewItem::For(each) => self.skip_text_leaves(&each.items),
                ComponentViewItem::Entry(_) => {}
            }
        }
    }

    /// Build `on_seek` pointer handler for `<progress onseek: .Message>`.
    pub(super) fn progress_seek(
        &self,
        el: &ComponentViewElement,
    ) -> Result<Option<PointerMoveHandler<NodeDesktopMsg>>, String> {
        let Some(msg) = message_for(el, "onseek")? else {
            return Ok(None);
        };
        let (session, instance, message) = (self.session, self.instance, msg.to_owned());
        Ok(Some(PointerMoveHandler::new(move |fraction: f32, _y: f32| {
            NodeDesktopMsg::MediaEvent {
                session,
                instance,
                message: message.clone(),
                arg: Some(AceStateValue::F32(fraction)),
            }
        })))
    }

    /// Project a controlled `<video>` node to [`View::Video`].
    pub(super) fn video(&self, el: &ComponentViewElement, parsed: Style) -> WidgetView {
        let src = expression(el, "src")
            .and_then(|expr| self.display(expr))
            .unwrap_or_default();
        let paused = eval_bool_expr(el, "paused", self.values, true);
        let position = expression(el, "position")
            .and_then(|expr| eval_number_expr(expr, self.values))
            .map(f64::from);
        let volume = expression(el, "volume")
            .and_then(|expr| eval_number_expr(expr, self.values))
            .unwrap_or(100.0)
            .round()
            .clamp(0.0, 100.0) as i32;
        let muted = eval_bool_expr(el, "muted", self.values, false);
        // PLAN-115：`controls`（浏览器 `<video controls>` 的原生对应物）。
        let controls = eval_bool_expr(el, "controls", self.values, false);
        let rate = expression(el, "rate")
            .and_then(|expr| eval_number_expr(expr, self.values))
            .filter(|r| *r > 0.0)
            .unwrap_or(1.0) as f64;
        let media_key = expression(el, "key")
            .and_then(|expr| self.display(expr))
            .filter(|s| !s.is_empty());
        let label = literal(el, "title")
            .or_else(|| literal(el, "label"))
            .or_else(|| literal(el, "alt"))
            .map(str::to_owned)
            .or_else(|| {
                expression(el, "title")
                    .or_else(|| expression(el, "label"))
                    .and_then(|expr| self.display(expr))
            })
            .unwrap_or_else(|| src.rsplit(['/', '\\']).next().unwrap_or("").to_owned());

        let (session, instance) = (self.session, self.instance);
        let media_up = |key: &str| -> Result<Option<MediaEventHandler<NodeDesktopMsg>>, String> {
            let Some(msg) = message_for(el, key)? else {
                return Ok(None);
            };
            let message = msg.to_owned();
            Ok(Some(MediaEventHandler::new(move |payload: MediaEventPayload| {
                let arg = match payload {
                    MediaEventPayload::Time(s) | MediaEventPayload::Duration(s) => {
                        AceStateValue::F32(s as f32)
                    }
                    MediaEventPayload::Playing(b) => AceStateValue::Bool(b),
                    MediaEventPayload::Error(s) | MediaEventPayload::Observation(s) => AceStateValue::Str(s),
                };
                NodeDesktopMsg::MediaEvent {
                    session,
                    instance,
                    message: message.clone(),
                    arg: Some(arg),
                }
            })))
        };

        let on_time_update = match media_up("ontimeupdate") {
            Ok(h) => h,
            Err(err) => return View::text(err),
        };
        let on_loaded_metadata = match media_up("onloadedmetadata") {
            Ok(h) => h,
            Err(err) => return View::text(err),
        };
        let on_play_state = match media_up("onplaystatechange") {
            Ok(h) => h,
            Err(err) => return View::text(err),
        };
        let on_media_error = match media_up("onmediaerror") {
            Ok(h) => h,
            Err(err) => return View::text(err),
        };
        let on_ended = match message_for(el, "onended") {
            Ok(Some(msg)) => Some(NodeDesktopMsg::MediaEvent {
                session,
                instance,
                message: msg.to_owned(),
                arg: None,
            }),
            Ok(None) => None,
            Err(err) => return View::text(err),
        };

        View::Video {
            src,
            paused,
            position,
            seek_revision: None,
            tracking: None,
            volume,
            muted,
            rate,
            label,
            on_time_update,
            on_loaded_metadata,
            on_play_state,
            on_ended,
            on_media_error,
            media_key,
            style: Some(parsed),
            controls,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::map_media_origin_with;

    /// PLAN-115（G7）：019 的外部样例 origin 映射到本地验收 origin；未命中与未配置
    /// 逐字不变（生产行为零变化）。
    #[test]
    fn plan115_media_origin_map_rewrites_only_matching_prefixes() {
        let spec = Some("https://commondatastorage.googleapis.com/gtv-videos-bucket/sample=http://127.0.0.1:4319/gtv-videos-bucket/sample");
        let mapped = map_media_origin_with(
            "https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/BigBuckBunny.mp4".to_string(),
            spec,
        );
        assert_eq!(
            mapped,
            "http://127.0.0.1:4319/gtv-videos-bucket/sample/BigBuckBunny.mp4"
        );
        let local = "/api/__auto/media/1.mp4".to_string();
        assert_eq!(map_media_origin_with(local.clone(), spec), local);
        let external = "https://example.test/a.mp4".to_string();
        assert_eq!(map_media_origin_with(external.clone(), spec), external);
        assert_eq!(map_media_origin_with(external.clone(), None), external);
        assert_eq!(map_media_origin_with(local.clone(), Some("malformed;=x")), local);
    }
}
