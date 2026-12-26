// Plan 500 步骤 3 —— 覆盖度探测（G4 / 设计 §1.3"覆盖度探测"）。
//
// [`Coverage`] 能力表（§1.3.1 爬坡目标集 = 单一事实源，与投影器实现
// （步骤 7）共同演进）vs App 视图清单（[`scan_view`] 装载期静态扫描）
// → [`Verdict`]。`auto` 裁决链消费（步骤 6 接线）：Covered → queue；
// NotCovered → 降级 independent + 宿主观测 `Log` 一行（缺项清单即载荷）。
// 未覆盖项显式列出——**禁止静默错绘**（G4）。
//
// 归一化：tag 小写；文本承载标签族（h1–h6/p/span/label）归一 kind
// "text"（与投影器 `is_text_tag` 同集）。样式类按前缀规则判定（布局/
// 盒模/装饰/排版子集——`ui/style` 词汇；hover: 交互态前缀可解析，queue
// 臂 v1 静态渲染忽略交互态）。

use std::collections::{BTreeMap, BTreeSet};

use auto_ui_compiler::aura::{AuraEvent, AuraNode};

/// 归一化：折叠键（剥 `-`/`_` + 小写——aura.at 别名匹配策略同口径）；
/// 文本承载标签族（h1–h6/p/span/label）归一 kind "text"（与投影器
/// `is_text_tag` 同集）。
pub fn normalize_kind(tag: &str) -> String {
    let t: String = tag
        .chars()
        .filter(|c| *c != '-' && *c != '_')
        .collect::<String>()
        .to_ascii_lowercase();
    match t.as_str() {
        "text" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "span" | "label"
        // Plan 507 T6 —— typography 族（文本承载；投影器按 tag 缺省档
        // 分风格——归一仅覆盖判定用）。
        | "b" | "em" | "i" | "strong" | "small" | "code" | "pre" | "blockquote"
        | "quote" | "heading" | "codeblock" | "codepane" | "figcaption" => {
            "text".to_string()
        }
        // PLAN-668 R-14：avatar 子件（os-007 升格——image/fallback 臂在
        // avatar 投影器臂内消费）归一折叠到 avatar（覆盖判定用，同
        // typography 族先例）。
        | "avatarfallback" | "avatarimage" => "avatar".to_string(),
        _ => t,
    }
}

/// `AppProjector` 能力表：widget kind × prop × 事件 × 布局/构造 × 样式类
/// 前缀规则（§1.3.1 目标集；随投影器爬坡同步扩表）。
#[derive(Debug, Clone, Default)]
pub struct Coverage {
    /// 可投影 widget kind（归一名：text/button/input/image/a）。
    pub kinds: BTreeSet<String>,
    /// kind → 允许的非事件 prop 名（位置参数 sugar 落点 text/label 计入）。
    pub props: BTreeMap<String, BTreeSet<String>>,
    /// kind → 允许的事件名（零参 handler 才可投影，带参另列）。
    pub events: BTreeMap<String, BTreeSet<String>>,
    /// 布局容器/视图构造标签（center/col/row + if 条件块）。
    pub layouts: BTreeSet<String>,
    /// 支持的样式类前缀/裸类（tailwind 词汇子集；hover: 前缀整体放行）。
    pub style_prefixes: BTreeSet<String>,
}

impl Coverage {
    /// §1.3.1 爬坡目标集（001–005 实测清单）+ Plan 507 T3 display 族扩展
    /// ——当前投影器能力基线。
    pub fn target_set() -> Self {
        let kinds: BTreeSet<String> = [
            // 500 基线。
            "text",
            "button",
            "input",
            "image",
            "a",
            // Plan 507 T3 —— Tier1 display 族（归一折叠键）。
            "img",
            "icon",
            "badge",
            "avatar",
            "progress",
            "divider",
            "separator",
            "spacer",
            // Plan 507 T4 —— Tier1 form 族。
            "checkbox",
            "switch",
            "radio",
            "textarea",
            // PLAN-668 R-14：PLAN-661 T-03/T-04 slider 统一（VM/aura 臂
            // 直构 View::Slider + vue 原生 range）落地的漏同步。
            "slider",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let props: BTreeMap<String, BTreeSet<String>> = [
            (
                "text",
                vec!["text", "label", "style", "selectable", "class"],
            ),
            ("button", vec!["text", "label", "style", "disabled"]),
            (
                "input",
                vec!["value", "placeholder", "type", "style", "disabled"],
            ),
            ("image", vec!["src", "style", "alt"]),
            ("a", vec!["text", "label", "style"]),
            // Plan 507 T3 —— display 族（props = schema 声明面 + style/class）。
            ("img", vec!["src", "style", "alt"]),
            ("icon", vec!["name", "size", "style", "class"]),
            ("badge", vec!["text", "variant", "style", "class"]),
            ("avatar", vec!["src", "alt", "fallback", "style", "class"]),
            ("progress", vec!["value", "max", "style", "class"]),
            ("divider", vec!["direction", "style", "class"]),
            ("separator", vec!["orientation", "label", "style", "class"]),
            ("spacer", vec!["size", "style", "class"]),
            // Plan 507 T4 —— form 族。
            ("checkbox", vec!["checked", "disabled", "style", "class"]),
            ("switch", vec!["checked", "disabled", "style", "class"]),
            ("radio", vec!["checked", "disabled", "style", "class"]),
            (
                "textarea",
                vec!["value", "placeholder", "disabled", "rows", "style", "class"],
            ),
            // PLAN-668 R-14：slider props 面（661 T-04 vue 原生 range 属性集）。
            (
                "slider",
                vec!["value", "min", "max", "step", "style", "class"],
            ),
        ]
        .into_iter()
        .map(|(k, ps)| (k.to_string(), ps.into_iter().map(String::from).collect()))
        .collect();
        let events: BTreeMap<String, BTreeSet<String>> = [
            ("button", vec!["onclick"]),
            ("input", vec!["oninput"]),
            // Plan 507 T4 —— Toggle 派发（register_toggle 认 onclick/onchange
            // 双键；013/024 真源 = onclick，schema 声明 = onchange）。
            ("checkbox", vec!["onclick", "onchange"]),
            ("switch", vec!["onclick", "onchange"]),
            ("radio", vec!["onclick", "onchange"]),
            ("textarea", vec!["oninput"]),
        ]
        .into_iter()
        .map(|(k, es)| (k.to_string(), es.into_iter().map(String::from).collect()))
        .collect();
        let layouts: BTreeSet<String> = [
            // 500 基线。
            "center",
            "col",
            "row",
            "if",
            // Plan 507 T3 —— Tier1 布局容器（catch-all 容器臂本就渲染，
            // 此处登记 = auto 探测放行）。
            "container",
            "scroll",
            // Plan 507 T5 —— grid（cols 等宽网格臂）+ card 族（表面缺省
            // 档容器；kebab/underscore 折叠键同归）。
            "grid",
            "griditem",
            "card",
            "cardaction",
            "cardcontent",
            "carddescription",
            "cardfooter",
            "cardheader",
            "cardtitle",
            // Plan 507 T6 —— 语义容器（块流纵排；列表标记不载——保真
            // 边界随注）。
            "article",
            "aside",
            "footer",
            "header",
            "main",
            "nav",
            "section",
            "figure",
            "details",
            "summary",
            "ul",
            "ol",
            "li",
            "dl",
            "dt",
            "dd",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        // 样式前缀规则：盒模（p/m 含负值与轴缩写）/间距 gap/尺寸 w/h/max-w/
        // min-/flex-1/对齐 items-/justify-/文本对齐 text-center 等（text- 前
        // 缀同时覆盖尺寸/颜色/对齐三族）/排版 font- leading- underline/装饰
        // bg- border rounded shadow from- to-（渐变端点）/溢出 overflow-/
        // mx-auto/hover: 交互态。
        let style_prefixes: BTreeSet<String> = [
            "p-",
            "px-",
            "py-",
            "pt-",
            "pb-",
            "pl-",
            "pr-",
            "m-",
            "mx-",
            "my-",
            "mt-",
            "mb-",
            "ml-",
            "mr-",
            "-m",
            "gap-",
            "w-",
            "h-",
            "max-w-",
            "min-w-",
            "min-h-",
            "flex-1",
            "items-",
            "justify-",
            "overflow-",
            "mx-auto",
            "text-",
            "font-",
            "leading-",
            "underline",
            "bg-",
            "border",
            "rounded",
            "shadow",
            "from-",
            "to-",
            // Plan 518 G8：backdrop-* 毛玻璃词汇声明冻结——共享 parser 已
            // 识别（StyleClass::BackdropBlur/Saturate）,queue 臂不触发
            // "未知类 → 整 widget not-yet"误判（BoxLayout 提取天然跳过
            // 装饰字段）。渲染端 no-op 挂 RenderQueue（planned-debt）。
            "backdrop-",
            "hover:",
            // PLAN-077 T-02：list-none 精确放行（与 native_queue_set 同册
            // ——native List 无 marker 渲染 = list-none 语义成立；解释态
            // target_set 为参考表，防两表 drift）。
            "list-none",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        Self {
            kinds,
            props,
            events,
            layouts,
            style_prefixes,
        }
    }

    /// 样式类是否在支持子集（前缀或裸类匹配）。
    pub fn style_token_supported(&self, token: &str) -> bool {
        if token.is_empty() {
            return true;
        }
        self.style_prefixes
            .iter()
            .any(|p| token.starts_with(p.as_str()))
    }

    /// Plan 020 T-04 —— native queue 臂覆盖集（§5.4 实现设计钉）。
    /// PLAN-025 T-02 扩容：form 族 input/textarea/checkbox/radio 入册
    /// （渲染/命中/聚焦/键入回写臂同落 native_projector）。**switch 无
    /// native 对象**——View 枚举无 Switch 变体（解释态 aura 标签专属，
    /// T-01 §5.1 调查证据），native 轨无可产该 kind 的构造（I4 分表，
    /// 非缺口）。slider/select 随 T-03/T-04 扩容。PLAN-026 T-03 扩容：
    /// display 族 image/progress 入册；PLAN-028 真图升级（image 占位
    /// 保真臂 → `DrawOp::Image` 真渲，未解析降级转兜底——随注见下）；
    /// icon/badge/avatar/
    /// divider/separator/spacer/a/img 经 a2r codegen 降级归一（D1/D1'
    /// 定案）。kind = text/button + form 族 + display 族 + 线性堆叠
    /// 布局族（col/row/container/list）+ 布局样式子集（padding/gap/
    /// margin/尺寸/圆角/底色/前景色/对齐/字号字重）。payload 族残余
    /// （table/tabs 等）与 imagesurface 显式 **not-yet**——native 显式
    /// queue 遇未覆盖 = 拒绝退出留痕（AC-04，非静默错绘）。与解释态
    /// [`Coverage::target_set`] 分表：native 投影器渲染面按投影器臂
    /// 爬坡同步扩表（单一事实源纪律同 500 §1.3.1）。
    pub fn native_queue_set() -> Self {
        let kinds: BTreeSet<String> = [
            "text",
            "button",
            // PLAN-025 T-02 —— native form 族（switch 无 View 变体不列）。
            "input",
            "textarea",
            "checkbox",
            "radio",
            // PLAN-025 T-03 —— payload 族 slider。
            "slider",
            // PLAN-025 T-04 —— payload 族 select。
            "select",
            // PLAN-026 T-03 —— display 族臂（View::Image /
            // View::ProgressBar 变体在场）。icon/badge/avatar/divider/
            // separator/spacer/a/img 经 a2r codegen 降级归一到 image/
            // text/row/container/empty（§5.1 D1/D1' 定案——分表非缺口，
            // 025"switch 无 View 变体"口径）；imagesurface 整 kind
            // not-yet（D5：交互回调无采集面，登记即静默放行——I3）。
            // PLAN-028 真图升级：image 臂占位保真注释核销——src 在场即发
            // `DrawOp::Image`（tag 6 真渲；未解析降级占位转宿主侧兜底
            // 语义）；icon 降级形态（lucide:）随臂入线、宿主字形解析
            // not-yet（P026-D1 后半维持）→ 未解析降级同兜底。
            "image",
            "progress",
            // PLAN-029 T-04/T-05/T-06 —— shell queue 面四 kind（B 前置
            // 序列第二件）：popover（覆盖序渲染 + on_dismiss 命中，open =
            // View 态）/ mousearea（透传 + click/contextmenu 命中）/
            // windowthumbnail·workspacepreview（thumbnail:// ·
            // workspace:// 虚拟引用桥接，宿主侧解析）。
            "popover",
            "mousearea",
            "windowthumbnail",
            "workspacepreview",
            // PLAN-032 T-03（D2）：payload 族 tabs——View::Tabs 投影臂（托盘
            // /选中态/内容区/on_select 命中全链，native_projector 臂同册）。
            // a2r 断裂映射同批修复（ui_gen/rust.rs 专属臂）；M7-c②（jade-
            // garden tab×27 / auto-musk tab×16）依赖解锁。
            "tabs",
            // PLAN-034 T-05（D4 裁定）：canvas=位图快照过线——View::Canvas
            // 投影臂（场景栅格化 → bitmap:// 引用 + on_hit 节点命中；pen
            // 坐标回传/labels = M7-c 撞面批随注）。像素原生族首个经位图
            // 通道过线的 kind（043 样板验证）。
            "canvas",
            // PLAN-674 T-01（§10-1 裁定 A：结构 DrawOps）：codeeditor 过线
            // ——View::CodeEditor 投影臂（CODE_EDITORS 注册表 get-or-create，
            // inproc iced widget 同源）→ core::render 视口虚拟化
            // EditorDrawList → lower_editor_frame（Plan 386 降层，gutter/
            // 当前行/选区/搜索/caret/preedit/滚动条全 op 面）；键入/IME/箭标
            // 走 core handle_input 全键面（editor_frame.rs EditorFrameSource
            // 映射先例）。041 案册翻案（"两真 not-yet 家族"清偿件）。
            "codeeditor",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let layouts: BTreeSet<String> = [
            "col",
            "row",
            "container",
            "list",
            // 透传壳（View::Empty / AnchorSlot 块锚定槽——渲染透明）。
            "empty",
            "anchorslot",
            // PLAN-025 T-05 —— scrollable（Scissor 裁剪 + on_scroll 滚轮）。
            "scroll",
            // PLAN-026 T-04 —— grid（View::Grid walker 两遍网格）。
            // "center" 不入册：View::center 归一 Container（scan 无
            // "center" kind 产出点——登记即违反防漏钉钉②）。
            "grid",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        // 布局样式子集：盒模/间距/尺寸/对齐/排版子集/装饰（bg/border/
        // rounded/渐变端点）。shadow/underline/动画/滤镜/opacity 等渲染
        // 未实现面不入——token 映射见 [`native_style_token`]。
        let style_prefixes: BTreeSet<String> = [
            "p-",
            "px-",
            "py-",
            "pt-",
            "pb-",
            "pl-",
            "pr-",
            "m-",
            "mx-",
            "my-",
            "mt-",
            "mb-",
            "ml-",
            "mr-",
            "-m",
            "gap-",
            "w-",
            "h-",
            "max-w-",
            "items-",
            "justify-",
            "mx-auto",
            "text-",
            "font-",
            "bg-",
            "border",
            "rounded",
            "from-",
            "to-",
            // PLAN-025 T-06（T-01 §5.1 定案 2）：flex-1/shadow 降级放行
            // ——解释态 target_set 同款保真边界（shadow 渲染 no-op、
            // flex 族自然宽——native_projector::node_style_of 随注），
            // 非静默扩权：003-converter 真源 gate 通过所需。
            "flex-1",
            "shadow",
            // PLAN-026 T-06（§5.1 D3）降级放行批——解释态 target_set
            // 同款保真边界，非静默扩权：
            // ① overflow-：queue 臂裁剪渲染面 not-yet（块流静态帧无
            //   溢出面；004 真源 gate 所需）。
            // ② min-w-/min-h-：native 最小尺寸约束渲染 not-yet（解释态
            //   target_set 同在册）。
            // ③ leading-：行高倍率渲染 not-yet（Text op 固定 LINE_H
            //   档；PLAN-527 后 typed parse 可达，需显式放行）。
            // ④ flex/block 裸 display 类：块流语义 no-op（方向类布局
            //   即 col/row 构造面）。
            // ⑤ underline/no-underline/line-through：文本装饰渲染
            //   not-yet（Text op 无装饰通道；解释态 target_set 同册
            //   underline）。
            "overflow-",
            "min-w-",
            "min-h-",
            // plan084（5cfc5a6b）把官方 FileDialog 包接进 041-auto-edit 后，
            // 其 roots 列 `max-h-64`（3219e7bc）进入运行视图——max-h- 同
            // min-h- 的降级放行边界：native 队列投影的高度钳制渲染 not-yet
            // （iced 真渲染臂已映射 MaxHeight），非静默扩权。
            "max-h-",
            "leading-",
            "flex",
            "block",
            "underline",
            "no-underline",
            "line-through",
            // ⑥ 静态帧 no-op 提示类（cursor/outline/transition/抗锯齿/
            // shrink/whitespace——queue 命令帧无对应通道，零视觉差）。
            "cursor-",
            "outline-",
            "transition",
            "antialiased",
            "shrink-",
            "whitespace-",
            "relative",
            "tracking-",
            "backdrop-",
            // PLAN-034 T-05：ring 族（focus 光圈装饰渲染 not-yet——
            // 043 样板携带 ring-2/ring-primary/ring-offset-2；token
            // 映射在 native_style_token，声明放行同 ⑥）。
            "ring-",
            // PLAN-029 T-08 降级放行：⑦ opacity- 子树透明渲染 not-yet
            //（DrawOp 无 alpha 通道——色彩 alpha 逐子树改写另立；壳
            // pack 拖拽幽灵/通知卡半透明面经此放行，视觉全不透明降级
            //——flex-1/shadow 同册先例）。
            "opacity-",
            // PLAN-032 T-02（D3/D5）放行批：
            // ⑧ hidden（display:none）——投影器 NodeStyle.hidden 单一
            //   choke 跳过子树**真渲**（display 族在场 = 响应式覆盖可
            //   见——018 侧栏/移动头、041 条件行）。
            // ⑨ self-（交叉轴自对齐）——center_children 通道真渲（012
            //   步进值/单位标签映射缺口清偿）。
            "hidden",
            "self-",
            // PLAN-032 T-04（D4）放行：⑩ style-grid（display:grid/
            // grid-cols-N/grid-rows-N 布局语义）——投影器 layout_view_
            // block 入口分岔复用 Grid walker 真渲（024 图表工坊）。
            "style-grid",
            // PLAN-032 T-05（D1 分层）放行：⑪ 定位族——absolute + offset
            // 真渲（脱离流覆盖序锚定父内容盒 + z 同层相对层级）；fixed/
            // sticky **降级放行**（in-flow no-op 渲染——视口锚定真渲债
            /// §10-④ 另立，opacity/overflow 先例；018 fixed×2/021
            /// sticky×2 判定翻绿，保真边界显式随注）；top-/left-/right-/
            // bottom-/z- 偏移与层级 token。
            "absolute",
            "fixed",
            "sticky",
            "top-",
            "left-",
            "right-",
            "bottom-",
            "z-",
            // PLAN-032 T-07（D5 族）：inset- 四向偏移（真渲——NodeStyle
            // 四槽填充）/ line-clamp- 行数截断（降级放行 no-op 随注）。
            "inset-",
            "line-clamp-",
            // PLAN-036 T-02（⑫）：truncate 真渲放行——native 投影器 Text
            // 发射臂 measure 收缩 + `…` 尾接（018 真渲债清偿；编译轨
            // shell-pack desktop 面 gate 所需）。break-words 同批降级
            // 放行（queue 臂无折行通道 = 单行渲染 no-op，语义同 ⑥ 族）。
            "truncate",
            "break-words",
            // PLAN-077 T-02（⑬）：list-none 精确放行——native List 渲染
            // 无 marker（列表项直排，无圆点/编号），list-none 语义=移除
            // marker=真实渲染面成立（style_parity.rs:308 断言在册）；仅
            // 精确 token 放行，list-disc 等 marker 渲染未接仍拒绝（防
            // 通配 "list-" 误放未实现 marker 族）。
            "list-none",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        Self {
            kinds,
            props: BTreeMap::new(),
            events: BTreeMap::new(),
            layouts,
            style_prefixes,
        }
    }
}

/// 装载期静态扫描结果：App 视图清单（标签/prop/事件/样式类 + 带参
/// handler 现场）。标签**不预分类**（widget 还是布局容器由能力表 judge）。
#[derive(Debug, Clone, Default)]
pub struct ViewScan {
    /// 元素标签全集（归一：文本族 → "text"）+ 视图构造名（"if"/"for"/
    /// "component:<name>"/"outlet"/"link"）。
    pub tags: BTreeSet<String>,
    /// "tag.prop" 全集。
    pub tag_props: BTreeSet<String>,
    /// "tag.event" 全集。
    pub tag_events: BTreeSet<String>,
    /// 样式类全集（去重；仅收集 `style:` prop 的串）。
    pub style_tokens: BTreeSet<String>,
    /// 带参 handler 的 "tag.event(pattern)"（不可投影——显式缺项）。
    pub param_handlers: Vec<String>,
}

/// 可行性判定：缺项清单为空 = Covered。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Covered,
    /// 缺项清单（tag:\<name\> / tag.prop / tag.event! / style:token /
    /// 带参 handler 条目）——auto 降级时的观测 Log 载荷。
    NotCovered(Vec<String>),
}

impl Verdict {
    pub fn is_covered(&self) -> bool {
        matches!(self, Self::Covered)
    }
}

/// 扫描视图模板（`DynamicComponent::view_template()` 的 AuraNode 树）。
pub fn scan_view(template: &AuraNode) -> ViewScan {
    let mut scan = ViewScan::default();
    scan_node(template, &mut scan);
    scan
}

fn scan_node(node: &AuraNode, scan: &mut ViewScan) {
    match node {
        AuraNode::Element {
            tag,
            props,
            events,
            children,
            ..
        } => {
            let kind = normalize_kind(tag);
            scan.tags.insert(kind.clone());
            for (key, value) in props {
                scan.tag_props.insert(format!("{kind}.{key}"));
                // 样式类仅来自 `style:` prop 的字符串字面量。
                if key == "style" {
                    if let auto_ui_compiler::aura::AuraPropValue::Expr(expr) = value {
                        collect_style_tokens(expr, scan);
                    }
                }
            }
            for (key, event) in events {
                scan.tag_events.insert(format!("{kind}.{key}"));
                if is_param_handler(event) {
                    scan.param_handlers
                        .push(format!("{kind}.{key}({})", event.handler));
                }
            }
            for child in children {
                scan_node(child, scan);
            }
        }
        AuraNode::Text(_) => {
            scan.tags.insert("text".into());
        }
        AuraNode::Conditional {
            then_body,
            else_body,
            ..
        } => {
            scan.tags.insert("if".into());
            for child in then_body {
                scan_node(child, scan);
            }
            if let Some(else_body) = else_body {
                for child in else_body {
                    scan_node(child, scan);
                }
            }
        }
        // 未入目标集的构造：以构造名入清单（for/Component/Outlet/Link）。
        AuraNode::ForLoop { .. } => {
            scan.tags.insert("for".into());
        }
        AuraNode::Component { name, .. } => {
            scan.tags.insert(format!("component:{name}"));
        }
        AuraNode::Outlet { .. } => {
            scan.tags.insert("outlet".into());
        }
        AuraNode::MemoBlock { body, .. } => {
            scan.tags.insert("memo".into());
            for c in body {
                scan_node(c, scan);
            }
        }
        AuraNode::Link { .. } => {
            scan.tags.insert("link".into());
        }
    }
}

/// 带参 handler（事件参数显式声明或 handler 模式带 `(`——与投影器
/// `handler_token` 的取舍规则同口径）。
fn is_param_handler(event: &AuraEvent) -> bool {
    !event.params.is_empty() || event.handler.contains('(')
}

/// 从 prop 表达式收集 style 串的样式类（`style: "p-8 gap-4"` 之类）。
fn collect_style_tokens(expr: &auto_ui_dialect::ir::Expr, scan: &mut ViewScan) {
    if let auto_ui_dialect::ir::Expr::Str(s) = expr {
        for token in s.split_whitespace() {
            scan.style_tokens.insert(token.to_string());
        }
    }
}

/// 能力表 vs 扫描清单 → 判定（缺项按字典序稳定输出）。标签分类在此：
/// 命中 `kinds` = widget（逐项查 prop/事件）；命中 `layouts` = 布局/
/// 构造；两者皆未命中 = 整体缺项 `tag:<name>`（widget/布局不做猜测——
/// 缺项文本保持中性）。
pub fn judge(scan: &ViewScan, coverage: &Coverage) -> Verdict {
    let mut missing: Vec<String> = Vec::new();

    for tag in &scan.tags {
        let as_widget = coverage.kinds.contains(tag);
        let as_layout = coverage.layouts.contains(tag);
        if !as_widget && !as_layout {
            missing.push(format!("tag:{tag}"));
            continue; // 整体未覆盖：其 prop/事件不再逐项列。
        }
        if as_widget {
            for kp in &scan.tag_props {
                if let Some((k, prop)) = kp.split_once('.') {
                    if k == tag
                        && !coverage
                            .props
                            .get(tag)
                            .is_some_and(|set| set.contains(prop))
                    {
                        missing.push(kp.clone());
                    }
                }
            }
            for ke in &scan.tag_events {
                if let Some((k, event)) = ke.split_once('.') {
                    if k == tag
                        && !coverage
                            .events
                            .get(tag)
                            .is_some_and(|set| set.contains(event))
                    {
                        missing.push(format!("{ke}!"));
                    }
                }
            }
        }
    }

    for token in &scan.style_tokens {
        if !coverage.style_token_supported(token) {
            missing.push(format!("style:{token}"));
        }
    }

    for ph in &scan.param_handlers {
        missing.push(format!("param-handler:{ph}"));
    }

    if missing.is_empty() {
        Verdict::Covered
    } else {
        missing.sort();
        missing.dedup();
        Verdict::NotCovered(missing)
    }
}

// ---------------------------------------------------------------------------
// native 视图清单扫描（Plan 020 T-04：View<M> 树 → ViewScan，judge 复用）
// ---------------------------------------------------------------------------

/// View 变体 → 归一 kind（对齐解释态 [`normalize_kind`] 的词表口径）。
/// 未入 native 覆盖集的变体原样产出 kind 名（slider/select/input/…）——
/// judge 缺项清单即载荷。
pub fn native_kind_of<M: Clone + std::fmt::Debug>(view: &crate::ui::view::View<M>) -> &'static str {
    use crate::ui::view::View;
    match view {
        View::Empty => "empty",
        View::AnchorSlot { .. } => "anchorslot",
        View::ScrollAnchorMark { child, .. } | View::FocusTarget { child, .. } | View::VirtualMark { child, .. } | View::SelectionScope { child, .. } => native_kind_of(child),
        // PLAN-126 T-03: 屏外占位 = 零内容间隔（native 覆盖集内无对应控件位）。
        View::SpacePx { .. } => "empty",
        View::Text { .. } => "text",
        View::Rich { .. } => "text",
        View::Button { .. } => "button",
        View::Row { .. } => "row",
        View::Column { .. } => "col",
        View::Container { .. } => "container",
        View::List { .. } => "list",
        View::Input { .. } => "input",
        View::Textarea { .. } => "textarea",
        View::CodeEditor { .. } => "codeeditor",
        View::Terminal { .. } => "terminal",
        View::ManagedScrollContent { .. } => "managed_content",
        View::AutodownEditor { .. } => "autodowneditor",
        View::Checkbox { .. } => "checkbox",
        View::Custom { .. } => "custom",
        View::Scrollable { .. } => "scroll",
        View::Radio { .. } => "radio",
        View::Select { .. } => "select",
        View::Table { .. } => "table",
        View::Slider { .. } => "slider",
        View::ProgressBar { .. } => "progress",
        View::Accordion { .. } => "accordion",
        View::Sidebar { .. } => "sidebar",
        View::Tabs { .. } => "tabs",
        View::NavigationRail { .. } => "navigationrail",
        View::Image { .. } => "image",
        View::ImageSurface { .. } => "imagesurface",
        View::Video { .. } => "video",
        View::WindowThumbnail { .. } => "windowthumbnail",
        View::WorkspacePreview { .. } => "workspacepreview",
        View::RemoteFrame { .. } => "remoteframe",
        View::Grid { .. } => "grid",
        View::Overlay { .. } => "overlay",
        View::Popover { .. } => "popover",
        View::MouseArea { .. } => "mousearea",
        View::Canvas { .. } => "canvas",
    }
}

/// 扫描 native View 树（解释态 [`scan_view`] 的 View 泛型同型）：标签 +
/// 样式类（typed `Style` → 代表性 token 串）入 [`ViewScan`]。native
/// handler 已是物化 `M` 值（零参 by construction）——`param_handlers`
/// 恒空；带参族（Slider `fn(f32)->M` 等）由 kind not-yet 承担。
pub fn scan_native_view<M: Clone + std::fmt::Debug>(view: &crate::ui::view::View<M>) -> ViewScan {
    let mut scan = ViewScan::default();
    scan_native_node(view, &mut scan);
    scan
}

fn scan_native_node<M: Clone + std::fmt::Debug>(
    view: &crate::ui::view::View<M>,
    scan: &mut ViewScan,
) {
    use crate::ui::view::View;
    let kind = native_kind_of(view);
    scan.tags.insert(kind.to_string());
    // 变体自带 style 的统一收集（typed StyleClass → 代表 token）。
    let styles: Vec<Option<&crate::ui::style::Style>> = match view {
        View::Empty | View::AnchorSlot { .. } | View::ScrollAnchorMark { .. } | View::FocusTarget { .. } => vec![],
        // PLAN-126 T-03: 占位/标记无自有样式。
        View::SpacePx { .. } | View::VirtualMark { .. } | View::SelectionScope { .. } => vec![],
        View::ManagedScrollContent { .. } => vec![],
        View::Popover { .. } | View::Overlay { .. } => vec![],
        View::Text { style, .. }
        | View::Rich { style, .. }
        | View::Button { style, .. }
        | View::Input { style, .. }
        | View::Textarea { style, .. }
        | View::CodeEditor { style, .. }
        | View::Terminal { style, .. }
        | View::AutodownEditor { style, .. }
        | View::Checkbox { style, .. }
        | View::Custom { style, .. }
        | View::Radio { style, .. }
        | View::Select { style, .. }
        | View::Slider { style, .. }
        | View::ProgressBar { style, .. }
        | View::Accordion { style, .. }
        | View::Sidebar { style, .. }
        | View::Tabs { style, .. }
        | View::NavigationRail { style, .. }
        | View::Image { style, .. }
        | View::ImageSurface { style, .. }
        | View::Video { style, .. }
        | View::WindowThumbnail { style, .. }
        | View::WorkspacePreview { style, .. }
        | View::RemoteFrame { style, .. }
        | View::Grid { style, .. }
        | View::MouseArea { style, .. }
        | View::Canvas { style, .. }
        | View::Table { style, .. } => vec![style.as_ref()],
        View::Row { style, .. } | View::Column { style, .. } | View::List { style, .. } => {
            vec![style.as_ref()]
        }
        View::Container { style, .. } | View::Scrollable { style, .. } => vec![style.as_ref()],
    };
    for style in styles.into_iter().flatten() {
        for class in &style.classes {
            scan.style_tokens.insert(native_style_token(class));
        }
    }
    // 子级递归（变体形状各异——逐一列出）。
    match view {
        View::AnchorSlot { child, .. }
        | View::FocusTarget { child, .. }
        | View::Container { child, .. }
        | View::Scrollable { child, .. }
        | View::Sidebar { content: child, .. } => scan_native_node(child, scan),
        View::Row { children, .. }
        | View::Column { children, .. }
        | View::List {
            items: children, ..
        } => {
            for child in children {
                scan_native_node(child, scan);
            }
        }
        View::Button {
            content: Some(child),
            ..
        } => scan_native_node(child, scan),
        View::Grid { cells, .. } => {
            for cell in cells {
                scan_native_node(cell, scan);
            }
        }
        View::Overlay { base, content, .. } => {
            scan_native_node(base, scan);
            scan_native_node(content, scan);
        }
        View::MouseArea { content, .. } => scan_native_node(content, scan),
        // PLAN-029 T-04：Popover 双子树递归（anchor + content——:562 缺口
        // 清偿；open 闭态 content 子树同扫——覆盖判定与开合态无关）。
        View::Popover {
            anchor, content, ..
        } => {
            if let crate::ui::view::PopoverAnchor::Widget(child) = anchor {
                scan_native_node(child, scan);
            }
            scan_native_node(content, scan);
        }
        // PLAN-032 T-03（D2）：Tabs contents 子树递归（防漏钉②纪律——
        // 内容子树的未覆盖 kind/类必须入缺项清单；labels 纯数据无子树）。
        View::Tabs { contents, .. } => {
            for child in contents {
                scan_native_node(child, scan);
            }
        }
        _ => {}
    }
}

/// StyleClass → 代表性样式 token（覆盖判定用——judge 只做前缀匹配，
/// 数值档不重要；映射集与 native 投影器适配器的消费面同册演进）。
/// 未支持渲染的类产出**不含任何支持前缀**的稳定名（shadow/opacity-…）
/// → not-yet 缺项。
pub fn native_style_token(class: &crate::ui::style::StyleClass) -> String {
    use crate::ui::style::StyleClass as SC;
    match class {
        SC::Padding(_) => "p-1".into(),
        SC::PaddingX(_) => "px-1".into(),
        SC::PaddingY(_) => "py-1".into(),
        SC::PaddingTop(_) => "pt-1".into(),
        SC::PaddingBottom(_) => "pb-1".into(),
        SC::PaddingLeft(_) => "pl-1".into(),
        SC::PaddingRight(_) => "pr-1".into(),
        SC::Margin(_) => "m-1".into(),
        SC::MarginX(_) => "mx-1".into(),
        SC::MarginY(_) => "my-1".into(),
        SC::MarginTop(_) => "mt-1".into(),
        SC::MarginBottom(_) => "mb-1".into(),
        SC::MarginLeft(_) => "ml-1".into(),
        SC::MarginRight(_) => "mr-1".into(),
        SC::MarginLeftAuto => "ml-auto".into(),
        SC::MarginRightAuto => "mr-auto".into(),
        SC::MarginXAuto => "mx-auto".into(),
        SC::NegativeMargin(_) => "-m-1".into(),
        SC::NegativeMarginX(_) => "-mx-1".into(),
        SC::NegativeMarginY(_) => "-my-1".into(),
        SC::NegativeMarginTop(_) => "-mt-1".into(),
        SC::NegativeMarginBottom(_) => "-mb-1".into(),
        SC::NegativeMarginLeft(_) => "-ml-1".into(),
        SC::NegativeMarginRight(_) => "-mr-1".into(),
        SC::Gap(_) => "gap-1".into(),
        SC::BackgroundColor(_) => "bg-slate-500".into(),
        SC::BgGradient(_) => "bg-gradient-to-r".into(),
        SC::BgClipText => "bg-clip-text".into(),
        SC::GradientFrom(_) => "from-slate-500".into(),
        SC::GradientTo(_) => "to-slate-500".into(),
        SC::TextColor(_) => "text-slate-500".into(),
        SC::Width(_) => "w-1".into(),
        SC::Height(_) => "h-1".into(),
        SC::MaxWidth(_) => "max-w-1".into(),
        SC::MaxHeight(_) => "max-h-1".into(),
        SC::ItemsCenter => "items-center".into(),
        SC::ItemsStart => "items-start".into(),
        SC::ItemsEnd => "items-end".into(),
        SC::JustifyCenter => "justify-center".into(),
        SC::JustifyBetween => "justify-between".into(),
        SC::JustifyStart => "justify-start".into(),
        SC::JustifyEnd => "justify-end".into(),
        SC::TextXs => "text-xs".into(),
        SC::TextSm => "text-sm".into(),
        SC::TextBase => "text-base".into(),
        SC::TextLg => "text-lg".into(),
        SC::TextXl => "text-xl".into(),
        SC::Text2Xl => "text-2xl".into(),
        SC::Text3Xl => "text-3xl".into(),
        SC::Text4Xl => "text-4xl".into(),
        SC::Text5Xl => "text-5xl".into(),
        SC::Text6Xl => "text-6xl".into(),
        SC::Text7Xl => "text-7xl".into(),
        SC::Text8Xl => "text-8xl".into(),
        SC::Text9Xl => "text-9xl".into(),
        SC::FontBold | SC::FontMedium | SC::FontNormal => "font-bold".into(),
        SC::FontSerif | SC::FontSans | SC::FontMono | SC::FontFamily(_) => "font-sans".into(),
        SC::TextCenter => "text-center".into(),
        SC::TextLeft => "text-left".into(),
        SC::TextRight => "text-right".into(),
        SC::Border | SC::BorderBottom | SC::BorderTop | SC::BorderLeft | SC::BorderRight => {
            "border".into()
        }
        SC::BorderColor(_) => "border-slate-500".into(),
        // Border0 = 显式无边框；单侧宽度档 = PLAN-054 左条（native v1 渲染
        // 为整圈 1px 或忽略——保真边界，判定放行同解释态 border 前缀）。
        SC::Border0 => "border-0".into(),
        SC::BorderWidth(_) => "border-1".into(),
        SC::BorderLeftWidth(_) => "border-l-1".into(),
        SC::Rounded
        | SC::RoundedSm
        | SC::RoundedMd
        | SC::RoundedLg
        | SC::RoundedXl
        | SC::Rounded2Xl
        | SC::Rounded3Xl
        | SC::RoundedFull
        | SC::RoundedNone
        | SC::RoundedT(_)
        | SC::RoundedB(_)
        | SC::RoundedL(_)
        | SC::RoundedR(_)
        | SC::RoundedTL(_)
        | SC::RoundedTR(_)
        | SC::RoundedBL(_)
        | SC::RoundedBR(_) => "rounded".into(),
        // —— 渲染未实现面：稳定名不含支持前缀 → not-yet（显式缺项）。
        SC::Flex1 => "flex-1".into(),
        // PLAN-029 T-08：FlexColReverse 降级放行（列序渲染 not-yet——
        // flex-col 同 token，025 flex-1/shadow-sm 降级先例同口径）。
        SC::Flex | SC::FlexRow | SC::FlexCol | SC::FlexColReverse => "flex".into(),
        SC::Block | SC::Inline | SC::InlineBlock | SC::InlineFlex => "block".into(),
        SC::MinWidth(_) => "min-w-1".into(),
        SC::MinHeight(_) => "min-h-1".into(),
        SC::LineThrough => "line-through".into(),
        SC::Underline => "underline".into(),
        SC::NoUnderline => "no-underline".into(),
        SC::Shadow
        | SC::ShadowSm
        | SC::ShadowMd
        | SC::ShadowLg
        | SC::ShadowXl
        | SC::Shadow2Xl
        | SC::ShadowNone => "shadow".into(),
        SC::Opacity(_) => "opacity-50".into(),
        // PLAN-026 T-06：overflow 家族 → 降级放行 token（渲染 no-op）。
        SC::OverflowAuto
        | SC::OverflowHidden
        | SC::OverflowVisible
        | SC::OverflowScroll
        | SC::OverflowXAuto
        | SC::OverflowYAuto
        | SC::OverflowXHidden
        | SC::OverflowYHidden
        | SC::OverflowXScroll
        | SC::OverflowYScroll => "overflow-hidden".into(),
        // 行高倍率：native Text op 行高 = 字号×LINE_H_FACTOR 固定档——
        // leading-* 渲染未实现，判定降级放行（解释态 target_set 同册）。
        SC::LineHeight(_) | SC::LineHeightNone => "leading-1".into(),
        // PLAN-026 T-06 字重族补全（FontBold 同族——TextStyled weight
        // 700 档近似/正常档随注；判定放行 = font- 前缀）。
        SC::FontSemiBold
        | SC::FontLight
        | SC::FontExtraLight
        | SC::FontExtraBold
        | SC::FontThin => "font-bold".into(),
        // backdrop-*（518 G8 冻结词汇——共享 parser 识别，queue 臂渲染
        // no-op；解释态 target_set 同册放行）。
        SC::BackdropBlur(_) | SC::BackdropSaturate(_) => "backdrop-blur".into(),
        // 字距（tracking-*）：Text op 无字距通道——渲染 no-op 放行。
        SC::Tracking(_) => "tracking-1".into(),
        // 交互态/渲染提示类：静态帧 no-op（queue 命令帧无 cursor/outline/
        // transition/抗锯齿通道）——判定放行。
        SC::CursorPointer => "cursor-pointer".into(),
        SC::OutlineNone => "outline-none".into(),
        SC::Antialiased => "antialiased".into(),
        SC::TransitionColors | SC::TransitionDuration(_) => "transition".into(),
        SC::Shrink0 => "shrink-0".into(),
        SC::WhitespaceNowrap => "whitespace-nowrap".into(),
        // position:relative（无 offset 配对）/ items-stretch（块流缺省
        // 交叉轴）= 布局 no-op——判定放行（absolute+offset 族仍 not-yet）。
        SC::Relative => "relative".into(),
        SC::ItemsStretch => "items-stretch".into(),
        // PLAN-032 T-02（D5）：self-center（交叉轴自对齐）——投影器
        // NodeStyle.center_children 通道真渲（012 映射缺口清偿；非降级）。
        SC::SelfCenter => "self-center".into(),
        // PLAN-032 T-07（D5 族运行时面补臂）：inset-N（四向偏移归一——
        // iced :1209 同语义）——NodeStyle 四槽填充真渲（与 absolute 组合
        // = 全覆盖锚定；024 chart 模态纱 inset-0）；line-clamp-N（行数
        // 截断——iced :1263 有实现，DrawOp 无裁剪通道）——判定降级
        // 放行（渲染 no-op 随注，underline 先例；真渲债随 KNOWN-DEBT）。
        SC::Inset(_) => "inset-1".into(),
        SC::LineClamp(_) | SC::LineClampNone => "line-clamp-1".into(),
        // flex-wrap（行折行）——native Row 单行无折行通道：token 归
        /// "flex-wrap"（既有 "flex" 前缀命中），渲染 no-op 单行随注。
        SC::FlexWrap => "flex-wrap".into(),
        SC::TextArbitrary(_) => "text-1".into(),
        SC::ShadowArbitrary(_) => "shadow".into(),
        // —— 语义承载未实现面：显式 not-yet（语义名缺项载荷——缺项清单
        // 自描述；026 数据行缺项面）。定位族（absolute/fixed/sticky/
        // offset/z-index）、rotate（视觉变换）、truncate/break-words
        //（文本裁剪）、list-none（列表标记）、accent（表单强调色）、
        // stroke（lucide 描边——native 位图/字形通道 not-yet 同册）。
        // hidden/样式版 grid 原 in-not-yet——PLAN-032 T-02/T-04（D3/D4）
        // 转真渲放行（NodeStyle.hidden 布局 choke + display 族响应式
        // 覆盖规则；grid_cols/rows 分岔复用 Grid walker；prefixes ⑧⑩）。
        // 定位族原 not-yet——PLAN-032 T-05（D1 分层）：absolute+offset
        // 真渲（覆盖序锚定）+ fixed/sticky 降级放行随注（in-flow 渲染，
        // 真渲债另立；prefixes ⑪）；z 完整栈序仍 not-yet（absolute 同层
        // 相对层级已渲）。
        SC::Grid | SC::GridCols(_) | SC::GridRows(_) => "style-grid".into(),
        SC::Hidden => "hidden".into(),
        SC::Absolute => "absolute".into(),
        SC::Fixed => "fixed".into(),
        SC::Sticky => "sticky".into(),
        SC::TopOffset(_) => "top-1".into(),
        SC::LeftOffset(_) => "left-1".into(),
        SC::RightOffset(_) => "right-1".into(),
        SC::BottomOffset(_) => "bottom-1".into(),
        SC::ZIndex(_) => "z-1".into(),
        SC::Rotate(_) => "rotate-1".into(),
        SC::Truncate => "truncate".into(),
        // PLAN-029 T-08：opacity 降级放行 token（渲染 not-yet，prefixes ⑦）。
        SC::Opacity(_) => "opacity-50".into(),
        // PLAN-034 T-05：ring 族降级放行 token（focus 光圈装饰渲染
        // not-yet——043 样板携带 ring-2/ring-primary/ring-offset-2，
        // 声明放行同 opacity 先例）。
        SC::RingWidth(_) => "ring-2".into(),
        SC::RingColor(_) => "ring-primary".into(),
        SC::RingInset => "ring-inset".into(),
        SC::BreakWords => "break-words".into(),
        SC::ListNone => "list-none".into(),
        SC::ListDisc => "list-disc".into(),
        SC::AccentColor(_) => "accent-1".into(),
        SC::StrokeWidth(_) => "stroke-1".into(),
        _ => "native-unstyled".into(),
    }
}

/// 三态渲染开关（Plan 500 步骤 6：裁决链 spawn 参数 > pac.at > auto 探测）
/// ---------------------------------------------------------------------------

/// per-App 渲染声明（pac.at `desktop_render:` / spawn `--render=`；
/// PLAN-683 前二态 + remote 三态——SD-02）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderMode {
    /// 装载期覆盖度探测：Covered → queue；NotCovered → 降级 independent
    /// （宿主观测 Log 一行留痕）。
    #[default]
    Auto,
    /// 命令帧（DrawList → 宿主栅格化）。
    Queue,
    /// 像素帧（child 自带 iced 自渲染 → shm RGBA）。
    Independent,
    /// PLAN-683（方案 2）：远程 Renderer——headless iced 宿主（组件照常
    /// 渲染，tiny_skia 记录层截获）→ DisplayList v2 帧过线；组件覆盖 =
    /// iced 全集（coverage 门禁对本模式失效——结构保证）。
    Remote,
}

impl RenderMode {
    /// 声明串解析（pac.at 字段 / spawn 参数共用）；未知值 = None（调用方
    /// 按来源报错或回退 Auto）。
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "queue" => Some(Self::Queue),
            "independent" => Some(Self::Independent),
            "remote" => Some(Self::Remote),
            _ => None,
        }
    }

    /// 裁决链第一二环：spawn 参数 > manifest 声明 > Auto 缺省。
    /// （`adjudicate()` 的入口三步裁决是**进程形态**维度——Client/Broker/
    /// Standalone；本链是同形态内的**帧载荷**维度，挂 cmd_autodesk 消费。）
    pub fn resolve(spawn_arg: Option<&str>, manifest: Option<&str>) -> Self {
        if let Some(arg) = spawn_arg.and_then(Self::parse) {
            return arg;
        }
        if let Some(m) = manifest.and_then(Self::parse) {
            return m;
        }
        Self::Auto
    }
}

// ---------------------------------------------------------------------------
// T2 单测：能力表 vs 视图清单判定（覆盖/不覆盖/降级载荷）
// ---------------------------------------------------------------------------

#[cfg(test)]
mod p034_ring_probe {
    /// PLAN-034：ring 族声明放行实测（043 样板样式）。
    #[test]
    fn p034_ring_tokens_admitted() {
        let parser = crate::ui::style::StyleParser::default();
        let parsed = parser
            .parse(" ring-2 ring-primary ring-offset-2 ")
            .unwrap_or_default();
        let cov = super::Coverage::native_queue_set();
        for sc in &parsed {
            let tok = super::native_style_token(sc);
            assert!(
                cov.style_token_supported(&tok),
                "token {tok}（{sc:?}）未放行"
            );
        }
    }
}

