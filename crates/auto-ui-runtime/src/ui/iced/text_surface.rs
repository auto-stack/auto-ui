//! ACS-20B (PLAN-297): 跨块选区与交互控件取字模式的纯数据与算法层。
//!
//! 本模块刻意不依赖 `iced` 运行时，以便在全平台毫秒级执行单元验证：
//! - `TextSurfaceNode` 描述单个可见文字表面的身份、修订号、层级、裁剪与安全标记；
//! - `filter_accessible_surfaces` 执行模态隔离、裁剪/隐藏排除、`protected` 绝对排除、
//!   重叠去重及容差阅读顺序排序（默认 `y_tolerance = 6.0px`）；
//! - `extract_cross_block_text` / `extract_visible_all_text` 执行正反向 UTF-8 边界校验、
//!   `content_rev` 失效拦截与表格 `\t` / 跨行 `\n` 序列化；
//! - `hit_surface_at` 在有效裁剪区域内做坐标命中。

/// 文本表面语义分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceKind {
    DisplayText,
    RichText,
    TableCell { row: usize, col: usize },
    InteractiveLabel,
    WindowChrome,
    PopoverText,
    CanvasText,
}

impl SurfaceKind {
    pub fn is_table_cell(self) -> bool {
        matches!(self, Self::TableCell { .. })
    }
}

/// 窗口逻辑坐标矩形（与 Iced `Rectangle` 解耦）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
    }

    pub fn right(self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    pub fn area(self) -> f32 {
        if !self.is_finite() || self.width <= 0.0 || self.height <= 0.0 {
            0.0
        } else {
            self.width * self.height
        }
    }

    pub fn contains_point(self, px: f32, py: f32) -> bool {
        if !self.is_finite() || !px.is_finite() || !py.is_finite() {
            return false;
        }
        self.width > 0.0
            && self.height > 0.0
            && px >= self.x
            && px <= self.right()
            && py >= self.y
            && py <= self.bottom()
    }

    pub fn intersect(self, other: Rect) -> Option<Rect> {
        if !self.is_finite() || !other.is_finite() {
            return None;
        }
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        let width = right - left;
        let height = bottom - top;
        if width > 0.0 && height > 0.0 {
            Some(Rect::new(left, top, width, height))
        } else {
            None
        }
    }

    /// 两个矩形的重叠率：`交集面积 / min(area_a, area_b)`。
    pub fn overlap_ratio(self, other: Rect) -> f32 {
        let min_area = self.area().min(other.area());
        if min_area <= 0.0 {
            return 0.0;
        }
        match self.intersect(other) {
            Some(inter) => inter.area() / min_area,
            None => 0.0,
        }
    }
}

/// 单个可提取文字表面快照。
#[derive(Debug, Clone, PartialEq)]
pub struct TextSurfaceNode {
    pub id: u64,
    pub content_rev: u64,
    pub kind: SurfaceKind,
    pub text: String,
    pub bounds: Rect,
    pub modal_layer: u16,
    pub interactive: bool,
    /// 安全保护（密码/受限内容）：优先级最高，任何模式（含取字模式）均排除。
    pub protected: bool,
    /// 开发者声明的有效可选性（显式 `selectable: false` 在普通跨块模式下排除）。
    pub selectable: bool,
    pub visible: bool,
    pub clip: Option<Rect>,
    pub order_hint: usize,
}

impl TextSurfaceNode {
    /// 计算叠加节点 `clip` 与可选 `viewport` 后的有效可见矩形。
    pub fn effective_visible_rect(&self, viewport: Option<Rect>) -> Option<Rect> {
        if !self.visible || self.bounds.area() <= 0.0 {
            return None;
        }
        let mut rect = self.bounds;
        if let Some(clip) = self.clip {
            rect = rect.intersect(clip)?;
        }
        if let Some(vp) = viewport {
            rect = rect.intersect(vp)?;
        }
        Some(rect)
    }
}

/// 过滤与阅读顺序排序参数。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilterOptions {
    pub active_modal_layer: u16,
    pub viewport: Option<Rect>,
    /// `false` = 普通跨块模式；`true` = 取字模式（仍无条件排除 `protected`）。
    pub include_interactive: bool,
    /// 同行基线容差（逻辑像素），默认 `6.0`。
    pub y_tolerance: f32,
}

impl Default for FilterOptions {
    fn default() -> Self {
        Self {
            active_modal_layer: 0,
            viewport: None,
            include_interactive: false,
            y_tolerance: 6.0,
        }
    }
}

/// 跨块选区端点（绑定节点 ID、内容修订号与 UTF-8 字节偏移）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrossBlockEndpoint {
    pub node_id: u64,
    pub content_rev: u64,
    pub byte_offset: usize,
}

impl CrossBlockEndpoint {
    pub const fn new(node_id: u64, content_rev: u64, byte_offset: usize) -> Self {
        Self {
            node_id,
            content_rev,
            byte_offset,
        }
    }
}

/// 跨块选区（`anchor` 为按下点，`head` 为当前拖动点，允许反向）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrossBlockSelection {
    pub anchor: CrossBlockEndpoint,
    pub head: CrossBlockEndpoint,
}

impl CrossBlockSelection {
    pub const fn new(anchor: CrossBlockEndpoint, head: CrossBlockEndpoint) -> Self {
        Self { anchor, head }
    }

    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.head
    }

    pub fn clear(&mut self) {
        self.head = self.anchor;
    }
}

/// 默认同行重叠去重阈值（80% 面积重合且文本一致视为重复表面）。
const DEDUP_OVERLAP_THRESHOLD: f32 = 0.80;

/// 过滤、去重并按容差阅读顺序排列当前可达文本表面。
///
/// 规则：
/// 1. 仅保留 `modal_layer == opts.active_modal_layer`（隔离模态外背景）；
/// 2. 排除 `!visible`、空文本、非有限几何以及被 `clip`/`viewport` 完全裁剪的节点；
/// 3. 无条件排除 `protected == true`，即使 `opts.include_interactive == true`；
/// 4. 普通跨块模式（`!opts.include_interactive`）排除 `interactive == true` 与 `!selectable`；
/// 5. 按 `id` 去重（保留更小 `order_hint`）；
/// 6. 按 `y_tolerance` 行带分桶，行内按 `(x, order_hint, id)` 升序；
/// 7. 对同文本且重叠率 ≥ 80% 的嵌套/重复表面去重（优先保留非交互节点）。
pub fn filter_accessible_surfaces<'a>(
    nodes: &'a [TextSurfaceNode],
    opts: &FilterOptions,
) -> Vec<&'a TextSurfaceNode> {
    let y_tol = if opts.y_tolerance.is_finite() && opts.y_tolerance >= 0.0 {
        opts.y_tolerance
    } else {
        6.0
    };

    // 1–4: 可达性与安全过滤
    let mut candidates: Vec<&'a TextSurfaceNode> = nodes
        .iter()
        .filter(|node| {
            if node.modal_layer != opts.active_modal_layer {
                return false;
            }
            if !node.visible || node.text.is_empty() {
                return false;
            }
            if node.protected {
                return false;
            }
            if !opts.include_interactive && (node.interactive || !node.selectable) {
                return false;
            }
            node.effective_visible_rect(opts.viewport).is_some()
        })
        .collect();

    // 5: 按 id 去重（保留 order_hint 更小者；相等时优先非交互）
    candidates.sort_by(|a, b| {
        a.id.cmp(&b.id)
            .then_with(|| a.order_hint.cmp(&b.order_hint))
            .then_with(|| a.interactive.cmp(&b.interactive))
    });
    candidates.dedup_by(|later, kept| later.id == kept.id);

    // 6: 按 y 排序后按行容差分组，组内按 (x, order_hint, id) 排阅读顺序
    candidates.sort_by(|a, b| {
        a.bounds
            .y
            .total_cmp(&b.bounds.y)
            .then_with(|| a.bounds.x.total_cmp(&b.bounds.x))
            .then_with(|| a.order_hint.cmp(&b.order_hint))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut ordered: Vec<&'a TextSurfaceNode> = Vec::with_capacity(candidates.len());
    let mut row_start = 0usize;
    while row_start < candidates.len() {
        let anchor_y = candidates[row_start].bounds.y;
        let mut row_end = row_start + 1;
        while row_end < candidates.len() && (candidates[row_end].bounds.y - anchor_y) <= y_tol {
            row_end += 1;
        }
        let slice = &mut candidates[row_start..row_end];
        slice.sort_by(|a, b| {
            a.bounds
                .x
                .total_cmp(&b.bounds.x)
                .then_with(|| a.interactive.cmp(&b.interactive))
                .then_with(|| a.order_hint.cmp(&b.order_hint))
                .then_with(|| a.id.cmp(&b.id))
        });
        ordered.extend_from_slice(slice);
        row_start = row_end;
    }

    // 7: 同文本且高度重叠的重复表面去重（优先保留先出现/非交互表面）
    let mut deduped: Vec<&'a TextSurfaceNode> = Vec::with_capacity(ordered.len());
    for node in ordered {
        let is_dup = deduped.iter().any(|existing| {
            existing.text == node.text
                && existing.bounds.overlap_ratio(node.bounds) >= DEDUP_OVERLAP_THRESHOLD
        });
        if !is_dup {
            deduped.push(node);
        }
    }

    deduped
}

fn separator_between(prev: &TextSurfaceNode, curr: &TextSurfaceNode, y_tolerance: f32) -> &'static str {
    let tol = if y_tolerance.is_finite() && y_tolerance >= 0.0 {
        y_tolerance
    } else {
        6.0
    };
    let same_table_row = match (prev.kind, curr.kind) {
        (
            SurfaceKind::TableCell { row: r1, col: c1 },
            SurfaceKind::TableCell { row: r2, col: c2 },
        ) => r1 == r2 && c1 != c2 && (prev.bounds.y - curr.bounds.y).abs() <= tol,
        _ => false,
    };
    if same_table_row {
        "\t"
    } else {
        "\n"
    }
}

fn validate_endpoint(
    ordered: &[&TextSurfaceNode],
    ep: &CrossBlockEndpoint,
) -> Option<(usize, usize)> {
    let idx = ordered.iter().position(|n| n.id == ep.node_id)?;
    let node = ordered[idx];
    if node.content_rev != ep.content_rev {
        return None;
    }
    if ep.byte_offset > node.text.len() || !node.text.is_char_boundary(ep.byte_offset) {
        return None;
    }
    Some((idx, ep.byte_offset))
}

/// 抽取跨块选区对应的规范化文本。
///
/// 任一端点缺失、`content_rev` 过期、越界或落在非法 UTF-8 字节边界时返回 `None`。
/// 折叠或仅含空切片时返回 `None`。支持正反向跨块及块内选区。
pub fn extract_cross_block_text(
    ordered: &[&TextSurfaceNode],
    selection: &CrossBlockSelection,
    y_tolerance: f32,
) -> Option<String> {
    let (a_idx, a_off) = validate_endpoint(ordered, &selection.anchor)?;
    let (h_idx, h_off) = validate_endpoint(ordered, &selection.head)?;

    let ((start_idx, start_off), (end_idx, end_off)) =
        if (a_idx, a_off) <= (h_idx, h_off) {
            ((a_idx, a_off), (h_idx, h_off))
        } else {
            ((h_idx, h_off), (a_idx, a_off))
        };

    if start_idx == end_idx {
        if start_off >= end_off {
            return None;
        }
        return ordered[start_idx].text.get(start_off..end_off).map(str::to_string);
    }

    let mut out = String::new();
    let mut prev_node: Option<&TextSurfaceNode> = None;
    for (idx, node) in ordered
        .iter()
        .copied()
        .enumerate()
        .take(end_idx + 1)
        .skip(start_idx)
    {
        let slice = if idx == start_idx {
            node.text.get(start_off..)?
        } else if idx == end_idx {
            node.text.get(..end_off)?
        } else {
            node.text.as_str()
        };
        if slice.is_empty() {
            continue;
        }
        if let Some(prev) = prev_node {
            out.push_str(separator_between(prev, node, y_tolerance));
        }
        out.push_str(slice);
        prev_node = Some(node);
    }

    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// 按阅读顺序抽取当前可达集合的全部可见文本（用于 `Ctrl/Cmd+Shift+A`）。
pub fn extract_visible_all_text(
    ordered: &[&TextSurfaceNode],
    y_tolerance: f32,
) -> Option<String> {
    let mut out = String::new();
    let mut prev_node: Option<&TextSurfaceNode> = None;
    for &node in ordered {
        if node.text.is_empty() {
            continue;
        }
        if let Some(prev) = prev_node {
            out.push_str(separator_between(prev, node, y_tolerance));
        }
        out.push_str(&node.text);
        prev_node = Some(node);
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// 在有效裁剪区域内做坐标命中；重叠时优先返回阅读顺序更靠后者（前景/更晚绘制）。
pub fn hit_surface_at<'a>(
    ordered: &[&'a TextSurfaceNode],
    x: f32,
    y: f32,
    viewport: Option<Rect>,
) -> Option<&'a TextSurfaceNode> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    ordered.iter().rev().copied().find(|node| {
        node.effective_visible_rect(viewport)
            .is_some_and(|r| r.contains_point(x, y))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(
        id: u64,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        kind: SurfaceKind,
    ) -> TextSurfaceNode {
        TextSurfaceNode {
            id,
            content_rev: 1,
            kind,
            text: text.to_string(),
            bounds: Rect::new(x, y, w, h),
            modal_layer: 0,
            interactive: false,
            protected: false,
            selectable: true,
            visible: true,
            clip: None,
            order_hint: id as usize,
        }
    }

    #[test]
    fn reading_order_sort_respects_y_tolerance() {
        let nodes = vec![
            node(1, "Second-Line", 10.0, 40.0, 100.0, 20.0, SurfaceKind::DisplayText),
            node(2, "Row1-Right", 180.0, 12.0, 80.0, 20.0, SurfaceKind::DisplayText),
            node(3, "Row1-Left", 10.0, 10.0, 80.0, 20.0, SurfaceKind::DisplayText),
            node(4, "Row1-Mid", 100.0, 15.0, 60.0, 20.0, SurfaceKind::DisplayText),
        ];
        let ordered = filter_accessible_surfaces(&nodes, &FilterOptions::default());
        let texts: Vec<&str> = ordered.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, vec!["Row1-Left", "Row1-Mid", "Row1-Right", "Second-Line"]);
    }

    #[test]
    fn forward_and_backward_utf8_cjk_emoji_extraction() {
        let nodes = vec![
            node(1, "你好 世界", 10.0, 10.0, 100.0, 20.0, SurfaceKind::DisplayText),
            node(2, "café 😀!", 10.0, 40.0, 100.0, 20.0, SurfaceKind::RichText),
        ];
        let ordered = filter_accessible_surfaces(&nodes, &FilterOptions::default());

        let start_byte = "你好 ".len();
        let end_byte = "café 😀".len();
        let fwd = CrossBlockSelection::new(
            CrossBlockEndpoint::new(1, 1, start_byte),
            CrossBlockEndpoint::new(2, 1, end_byte),
        );
        let bwd = CrossBlockSelection::new(
            CrossBlockEndpoint::new(2, 1, end_byte),
            CrossBlockEndpoint::new(1, 1, start_byte),
        );

        assert_eq!(
            extract_cross_block_text(&ordered, &fwd, 6.0).as_deref(),
            Some("世界\ncafé 😀")
        );
        assert_eq!(
            extract_cross_block_text(&ordered, &bwd, 6.0).as_deref(),
            Some("世界\ncafé 😀")
        );

        // 单块内反向选区
        let same_node_bwd = CrossBlockSelection::new(
            CrossBlockEndpoint::new(1, 1, "你好 ".len()),
            CrossBlockEndpoint::new(1, 1, 0),
        );
        assert_eq!(
            extract_cross_block_text(&ordered, &same_node_bwd, 6.0).as_deref(),
            Some("你好 ")
        );
    }

    #[test]
    fn table_cells_serialize_with_tabs_and_newlines() {
        let nodes = vec![
            node(1, "Name", 0.0, 0.0, 80.0, 24.0, SurfaceKind::TableCell { row: 0, col: 0 }),
            node(2, "Role", 90.0, 1.0, 80.0, 24.0, SurfaceKind::TableCell { row: 0, col: 1 }),
            node(3, "Alice", 0.0, 30.0, 80.0, 24.0, SurfaceKind::TableCell { row: 1, col: 0 }),
            node(4, "Admin", 90.0, 31.0, 80.0, 24.0, SurfaceKind::TableCell { row: 1, col: 1 }),
            node(5, "Footer note", 0.0, 70.0, 170.0, 20.0, SurfaceKind::DisplayText),
        ];
        let ordered = filter_accessible_surfaces(&nodes, &FilterOptions::default());
        assert_eq!(
            extract_visible_all_text(&ordered, 6.0).as_deref(),
            Some("Name\tRole\nAlice\tAdmin\nFooter note")
        );
    }

    #[test]
    fn modal_layer_isolation_and_protected_exclusion_in_pickup_mode() {
        let mut bg = node(1, "Background", 10.0, 10.0, 100.0, 20.0, SurfaceKind::DisplayText);
        bg.modal_layer = 0;

        let mut modal_title = node(2, "Confirm", 10.0, 10.0, 100.0, 20.0, SurfaceKind::DisplayText);
        modal_title.modal_layer = 1;

        let mut modal_btn = node(3, "Delete", 10.0, 40.0, 80.0, 24.0, SurfaceKind::InteractiveLabel);
        modal_btn.modal_layer = 1;
        modal_btn.interactive = true;

        let mut modal_secret = node(4, "s3cr3t-token", 10.0, 70.0, 120.0, 20.0, SurfaceKind::DisplayText);
        modal_secret.modal_layer = 1;
        modal_secret.protected = true;

        let mut modal_non_sel = node(5, "Decorative", 10.0, 100.0, 100.0, 20.0, SurfaceKind::DisplayText);
        modal_non_sel.modal_layer = 1;
        modal_non_sel.selectable = false;

        let nodes = vec![bg, modal_title, modal_btn, modal_secret, modal_non_sel];

        // 普通模式：仅保留 modal_layer=1 的非交互、非保护、可选文本
        let normal = filter_accessible_surfaces(
            &nodes,
            &FilterOptions {
                active_modal_layer: 1,
                viewport: None,
                include_interactive: false,
                y_tolerance: 6.0,
            },
        );
        assert_eq!(extract_visible_all_text(&normal, 6.0).as_deref(), Some("Confirm"));

        // 取字模式：允许交互标签，但仍绝对排除 protected 与模态外背景
        let pickup = filter_accessible_surfaces(
            &nodes,
            &FilterOptions {
                active_modal_layer: 1,
                viewport: None,
                include_interactive: true,
                y_tolerance: 6.0,
            },
        );
        let pickup_texts: Vec<&str> = pickup.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(pickup_texts, vec!["Confirm", "Delete", "Decorative"]);
        assert!(hit_surface_at(&pickup, 20.0, 75.0, None).is_none());
    }

    #[test]
    fn offscreen_clipped_hidden_and_nan_surfaces_are_excluded() {
        let mut hidden = node(1, "Hidden", 10.0, 10.0, 80.0, 20.0, SurfaceKind::DisplayText);
        hidden.visible = false;

        let mut clipped_out = node(2, "Clipped", 10.0, 10.0, 80.0, 20.0, SurfaceKind::DisplayText);
        clipped_out.clip = Some(Rect::new(200.0, 200.0, 50.0, 50.0));

        let offscreen = node(3, "Offscreen", 500.0, 500.0, 80.0, 20.0, SurfaceKind::DisplayText);
        let nan_node = node(4, "NaN", f32::NAN, 10.0, 80.0, 20.0, SurfaceKind::DisplayText);
        let visible = node(5, "Visible", 10.0, 10.0, 80.0, 20.0, SurfaceKind::DisplayText);

        let nodes = vec![hidden, clipped_out, offscreen, nan_node, visible];
        let opts = FilterOptions {
            active_modal_layer: 0,
            viewport: Some(Rect::new(0.0, 0.0, 300.0, 200.0)),
            include_interactive: false,
            y_tolerance: 6.0,
        };
        let ordered = filter_accessible_surfaces(&nodes, &opts);
        let texts: Vec<&str> = ordered.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, vec!["Visible"]);
    }

    #[test]
    fn dedup_removes_same_id_and_overlapping_duplicate_surfaces() {
        let mut a = node(10, "Save", 20.0, 20.0, 60.0, 24.0, SurfaceKind::DisplayText);
        a.order_hint = 1;
        let mut a_dup_id = node(10, "Save-Dup", 20.0, 20.0, 60.0, 24.0, SurfaceKind::DisplayText);
        a_dup_id.order_hint = 5;

        let mut overlay_dup = node(11, "Save", 22.0, 21.0, 58.0, 22.0, SurfaceKind::InteractiveLabel);
        overlay_dup.interactive = true;
        overlay_dup.order_hint = 2;

        let distinct = node(12, "Cancel", 100.0, 20.0, 60.0, 24.0, SurfaceKind::DisplayText);

        let nodes = vec![a_dup_id, overlay_dup, a, distinct];
        let ordered = filter_accessible_surfaces(
            &nodes,
            &FilterOptions {
                include_interactive: true,
                ..FilterOptions::default()
            },
        );
        let texts: Vec<&str> = ordered.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, vec!["Save", "Cancel"]);
        assert_eq!(ordered[0].id, 10);
    }

    #[test]
    fn stale_content_rev_and_invalid_utf8_boundary_return_none() {
        let mut n1 = node(1, "你好", 0.0, 0.0, 80.0, 20.0, SurfaceKind::DisplayText);
        n1.content_rev = 2;
        let n2 = node(2, "world", 0.0, 30.0, 80.0, 20.0, SurfaceKind::DisplayText);
        let nodes = vec![n1, n2];
        let ordered = filter_accessible_surfaces(&nodes, &FilterOptions::default());

        // 过期修订号
        let stale_rev = CrossBlockSelection::new(
            CrossBlockEndpoint::new(1, 1, 0),
            CrossBlockEndpoint::new(2, 1, 5),
        );
        assert_eq!(extract_cross_block_text(&ordered, &stale_rev, 6.0), None);

        // 非法 UTF-8 字节边界（'你' 占 3 字节，偏移 1 非边界）
        let bad_utf8 = CrossBlockSelection::new(
            CrossBlockEndpoint::new(1, 2, 1),
            CrossBlockEndpoint::new(2, 1, 5),
        );
        assert_eq!(extract_cross_block_text(&ordered, &bad_utf8, 6.0), None);

        // 越界偏移
        let oob = CrossBlockSelection::new(
            CrossBlockEndpoint::new(1, 2, 0),
            CrossBlockEndpoint::new(2, 1, 99),
        );
        assert_eq!(extract_cross_block_text(&ordered, &oob, 6.0), None);

        // 折叠选区返回 None
        let collapsed = CrossBlockSelection::new(
            CrossBlockEndpoint::new(1, 2, 3),
            CrossBlockEndpoint::new(1, 2, 3),
        );
        assert_eq!(extract_cross_block_text(&ordered, &collapsed, 6.0), None);
    }

    #[test]
    fn boundary_empty_slices_do_not_emit_dangling_separators() {
        let nodes = vec![
            node(1, "Alpha", 0.0, 0.0, 60.0, 20.0, SurfaceKind::DisplayText),
            node(2, "Beta", 0.0, 30.0, 60.0, 20.0, SurfaceKind::DisplayText),
        ];
        let ordered = filter_accessible_surfaces(&nodes, &FilterOptions::default());
        let sel = CrossBlockSelection::new(
            CrossBlockEndpoint::new(1, 1, 5), // end of "Alpha" -> empty slice
            CrossBlockEndpoint::new(2, 1, 4), // full "Beta"
        );
        assert_eq!(extract_cross_block_text(&ordered, &sel, 6.0).as_deref(), Some("Beta"));
    }

    #[test]
    fn hit_surface_respects_clip_and_viewport() {
        let mut clipped = node(1, "Partial", 10.0, 10.0, 100.0, 40.0, SurfaceKind::DisplayText);
        clipped.clip = Some(Rect::new(10.0, 10.0, 40.0, 40.0));
        let nodes = vec![clipped];
        let ordered = filter_accessible_surfaces(&nodes, &FilterOptions::default());
        let vp = Some(Rect::new(0.0, 0.0, 200.0, 200.0));

        assert_eq!(hit_surface_at(&ordered, 30.0, 20.0, vp).map(|n| n.id), Some(1));
        assert_eq!(hit_surface_at(&ordered, 60.0, 20.0, vp), None);
        assert_eq!(hit_surface_at(&ordered, f32::NAN, 20.0, vp), None);
    }

    #[test]
    fn stacked_tables_and_same_cell_vertical_lines_use_newlines() {
        // Two stacked tables both starting at row: 0, plus two stacked lines inside (0, 0).
        let nodes = vec![
            node(1, "T1-A", 0.0, 0.0, 80.0, 20.0, SurfaceKind::TableCell { row: 0, col: 0 }),
            node(2, "T1-A2", 0.0, 24.0, 80.0, 20.0, SurfaceKind::TableCell { row: 0, col: 0 }),
            node(3, "T1-B", 90.0, 0.0, 80.0, 20.0, SurfaceKind::TableCell { row: 0, col: 1 }),
            node(4, "T2-A", 0.0, 80.0, 80.0, 20.0, SurfaceKind::TableCell { row: 0, col: 0 }),
            node(5, "T2-B", 90.0, 80.0, 80.0, 20.0, SurfaceKind::TableCell { row: 0, col: 1 }),
        ];
        let ordered = filter_accessible_surfaces(&nodes, &FilterOptions::default());
        assert_eq!(
            extract_visible_all_text(&ordered, 6.0).as_deref(),
            Some("T1-A\tT1-B\nT1-A2\nT2-A\tT2-B")
        );
    }
}
