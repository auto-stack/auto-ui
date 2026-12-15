# AGE 2D 第五阶段（Phase 5 · P2）：星露谷级商业玩法闭环（W2D-23）与《风栖桃源》7 场景全流程验证（W2D-24）

> **2026-12-16 · target-state r1（承接 Phase 5 P0 `PLAN-244..245` + P1 `PLAN-246..247` 全部交付；以旗舰单包游戏《风栖桃源》`games/windrest-haven/` 验证 AGE 2D 全栈能力）**

---

## 1. Phase 5 P2 目标与全栈闭环验证思路

Phase 5 P0/P1 已交付自适应游戏 UI（`UiTree2d`）、AutoLang Scripting 2.0、统一 2D 合批（`CanvasBatcher2d`）、多分辨率拉伸（`StretchMode2d` / `StretchAspect2d`）、分块流式（`ChunkStreamer2d`）、分层 BGM（`LayeredBgmMixer`）以及 Studio 4.0 IDE。

Phase 5 P2 分两波将引擎通用星露谷玩法积木与旗舰游戏《风栖桃源》全面打通：

1. **Wave `W2D-23`（`PLAN-248` @ `auto-ui`）：可复用星露谷级 2D 玩法系统扩展**
   - **`agp::gameplay2d::livestock`**：通用牧场畜牧系统（`AnimalSpecies`、`AnimalDef`、`AnimalInstance`、`PetResult`、`LivestockBook`），支持喂食、每日抚摸好感/心情、户外放牧加成、隔日品质判定（`Normal` / `Silver` / `Gold` / `Iridium` 与高好感豪华产出升级）、动物漫步与一键收取进 `Container`。
   - **`agp::gameplay2d::cooking_buffs`**：通用厨房料理、限时增益 Buff 与多工坊加工站（`BuffKind2d`、`ActiveBuff2d`、`CookingRecipe`、`CookingBook`、`BuffTracker2d`、`ArtisanStation`、`ArtisanWorkshop`），支持配方消耗与回体回血、计时 Buff 倍率（移速/采矿/钓鱼/耕作）、跨区工坊投料与品质保留成品收取。
   - **`agp::gameplay2d::festival`**：通用四季庆典日历与丰收展台九宫格评比系统（`FestivalDef`、`FairCategory`、`FairDisplaySlot`、`FairRank`、`FairJudgment`、`FestivalBook`），按品类多样性与品质价值打分颁奖。
   - **`ui_menu::MenuScreenKind` 扩展**：新增 `Cooking`、`FestivalFair`、`WorldMap`、`PastureBoard` 四个商业弹窗状态。

2. **Wave `W2D-24`（`PLAN-110` @ `age-examples`）：《风栖桃源》7 场景扩容、P1 底座全量接入与单包验收**
   - **7 大互联场景**：在既有 `farm`、`cottage`、`qingxi_town`、`shop_interior`、`spirit_cave` 基础上，新增 **场景 6 `bamboo_pasture`（翠竹牧场与工坊：`30×22`）** 与 **场景 7 `moon_festival`（月华灯会广场：`28×20`）**，并在 `cottage` 新增农舍灶台 `kitchen_hearth`。
   - **高精像素新图集 + AutoLang 5 模块**：新增 `assets/pasture_festival.png` + `assets/pasture_festival.json` 与第 5 个 AutoLang 模块 `src/ranch.at`（`vm_livestock_quality` / `vm_artisan_bonus_price` / `vm_fair_rank_code`），经 `ace-core` → `ace-lowering` → `ace-av-core` 实时编译为字节码驱动牧场与评比规则。
   - **Phase 5 P1 底座实机接入**：
     - `SceneRenderer` 接入 `CanvasBatcher2d` 统计实时 Draw Call 合批节省率；
     - `StretchMode2d::CanvasItems` + `StretchAspect2d::Keep`（含 `1600×720` 宽屏左右黑边居中等比演示）与 `Camera2d::snapped_subpixel_origin()`；
     - `World` 接入 `ChunkStreamer2d` 分块流式计数与 4 轨 `LayeredBgmMixer`（`explore` / `dusk` / `combat` / `festival` 自动交叉淡变）。
   - **4 套新 `UiTree2d` 自适应面板 & 单包 Grand Gate**：实现 `PastureBoard`、`Cooking`、`FestivalFair` 与 7 场景 `WorldMap` 快速传送面板，由 `examples/2d/verify_w2d_23.py` 打包独立 `WindRestHaven.pck` 并完成 `1280×720` / `1600×720` 实机截图验收及 `verify_w2d_22.py` / `verify_w2d_18.py` 回归串联。
