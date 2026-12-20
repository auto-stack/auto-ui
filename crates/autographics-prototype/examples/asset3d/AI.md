# 给生成 AGE 资产的 AI

在源码仓库改进资产管线时，先从 `docs/design/README.md` 阅读本主题的设计与交接约定。每完成一个可验收的小步骤，同步更新相应条目和验证证据。数字人进度见 `docs/design/autographics/age-human-2-roadmap.md`。Human 2.0 中拟议的字段尚不可用于现行配方，实际写法以对应版本的 Schema、CLI 和以下示例为准。

**近期角色生图只做中国人形象。** 概念图、面部特写、多视角、灰模参考与角色预设统一沿用这一范围。先做中国成年男女，兼顾现代、古风和自然的个体差异。选角先交单视角候选，用户选定后再出同人多视角。历史研究面扫仅作技术对照，不能直接充当选角依据。

[数字人 M1 验证流程](../../../../docs/research/age-human-m1-results.md)使用离线量体、静态 Atom 世界及带皮肤权重和形变目标的 GLB。复测时区分拟合残差、留出偏差和人工观感。四个灰模只供审阅，不作为默认角色预设。禁止把依赖目录、原始模型库或尚未确认的人像写进游戏包。

[八人复评](../../../../docs/research/age-human-m1-revision.md)将美术调整独立保存在 [revision.at](../../tools/human_m1/revision.at)。姿态修改后复核量体指标，张口和闭口需要同机位纯侧面与 45° 对照。AI 参考与 AGE 帧分开标注。儿童和老年审阅样本使用长袖运动衣与长裤。

[鼻部专项](../../../../docs/research/age-human-m1-nose.md)仅验证 F1、M1 两个成年 HM08 样本。[nose.at](../../tools/human_m1/nose.at) 属于离线造型工具，不能把该字段直接写进运行时实体。调节孔口、鼻翼、鼻小柱后检查双侧支撑环、UV 拆点同位、张口、表情及非鼻区变化。正面、两档仰视和纯侧面分项比较，左右斜视保留目视结果。不要用鼻孔暗区面积替代实际网格深度。

[鼻部 V2](../../../../docs/research/age-human-m1-nose-v2.md)以 V1 入选 GLB、原图与对应机位为输入。运行[离线拟合](../../tools/human_m1/nose_soft_fit.py)前核对扫描来源和许可。[参数文件](../../tools/human_m1/nose_soft.at)记录 21 个形变系数的起点，运行时仍使用 Atom 世界和 GLB。保留扫描署名及变更说明。对同一组系数额外关闭 `scan` 回读，报告三项比例、轮廓距离、转角和阈值敏感度，避免把联合拟合的全部收益归给扫描。对新身份或年龄段需重新标定和目视审批。

[鼻部 V3](../../../../docs/research/age-human-m1-nose-v3.md)把真实供体、AI 造型图和重建模型分开登记。用[多供体统计工具](../../tools/human_m1/nose_basis.py)按角色编译基底，匹配原 GLB 和局部网格散列后再运行[实机拟合](../../tools/human_m1/nose_v3_fit.py)。离线 26 项系数依赖同一基底，不能跨人套用。保留同参数关闭统计项、仅换材质和三向照明对照。对新鼻型，先冻结稠密重建目标，再拟合参数，以未参与求解的点复测，单列两版实机相对 AI 原图的误差。分割失败保留原图和缺测原因。真值不明时禁止把重建模型之间的距离标成人脸测量精度。打包保留署名、修改记录和许可，排除原始扫描、拟合缓存及试渲模型。

[鼻部 V4](#v4-近景皮肤材质)沿用两名成人和 A、B、C 三组鼻型参考。复测时两版精细模型都对照同一原图，使用同一查看器重新拍摄。独立查看器中 `studies/detail` 对应精细 V3，`studies/param` 对应精细 V4。

[面部 V15.11](../../../../docs/research/age-human-m1-face-v15-11.md)用[局部约束](../../tools/human_m1/face_v1511_balance.at)、[牙列](../../tools/human_m1/face_v1511_dental.at)和[外观](../../tools/human_m1/face_v1511_groom.at)分别描述动作、内部结构与材质。重建角色时使用固定基底和配方，不把受试者数据写入默认游戏资产。标注身份拆分、可用三维控制和相机留出，交叉验证同动作供体，明确区分静态视靶与连续动作。变更表情后从最终 GLB 回读关键帧和中点，分别核对三维位移、二阶差、投影口型、单冠刚性和闭眼遮挡。用[实机验收](../../tools/human_m1/face_v1511_accept.py)关联渲染、模型与报告，保留同灯、旧材质、无发和只改牙列的对照，按段记录退步。研究序列及标定产物仅供非商业实验。

[面部 V15.10](../../../../docs/research/age-human-m1-face-v15-10.md)使用[同步来源](../../tools/human_m1/face_v1510_source.at)和[可见口眼时序求解](../../tools/human_m1/face_v1510_solve.py)。生成角色与加载真人动作分开。按[Atom 配置](../../tools/human_m1/face_v1510_solve.at)隔离相机和照片时刻。眼睑闭合时停用虹膜观测，舌体与外眼角用[几何条件](../../tools/human_m1/face_v1510_tissue_repair.py)触发补偿，避免按片段名硬编码。检查关键帧、中点和闭合最强时刻的三角度光学可见性。保留 V15.9 的同输入基线、匹配材质同灯、无发与高机位对照。图像指标与三维指标分别报告，本轮未达到替换默认动作的质量条件。Multiface 研究资产和片段专用 GLB 不进入产品。

[面部 V15.9](../../../../docs/research/age-human-m1-face-v15-9.md)把[演员配方](../../tools/human_m1/face_v159.py)、[连续重建](../../tools/human_m1/face_v159_sequence.py)和[跨拓扑驱动](../../tools/human_m1/face_v159_transfer.py)分开。生成角色时保留基底摘要及 Atom 参数。使用[局部基底](../../tools/human_m1/face_v159_basis.at)时，先预算笑容挤眼与主动闭眼的共同行程，再求解有符号曲线。牙弓和眼球执行[刚性约束](../../tools/human_m1/face_v159_rigid.py)，不能随软组织自由拉伸。用[独立发型网格](../../tools/human_m1/face_v159_playback.py)打包共享骨骼，核对每个形变通道和关键帧。检查首尾不同、相邻中点、实拍正斜面、同灯同材质、无发及重放。三人 Multiface 素材、曲线、研究动画和衍生图限于本地非商业验证，不复制到游戏包。当前默认角色不变。

[面部 V15.8](../../../../docs/research/age-human-m1-face-v15-8.md)使用[联合形变](../../tools/human_m1/face_v158_joint.py)、[唇齿与眼睑](../../tools/human_m1/face_v158_oral.at)、[头发](../../tools/human_m1/face_v158_hair.at)和[肤质](../../tools/human_m1/face_v158_skin.at)。用[离线工具](../../tools/human_m1/face_v158.py)从对应 identity.at 重放。分别保留个人拟合与轮廓保护、原灯与冻结灯光、同材质与无发对照。Multiface 照片、跟踪网格、驱动参数及其局部补偿只用于隔离的非商业研究，勿写入身份资产或发行包。评估须分别列出同人同拓扑和跨角色留出误差，五个独立姿态不构成连续动作验收。

[面部 V15.7](../../../../docs/research/age-human-m1-face-v15-7.md)使用[下颌控制](../../tools/human_m1/face_v157.at)、[稠密微笑](../../tools/human_m1/face_v157_smile_dense.at)和[眼神](../../tools/human_m1/face_v157_eye.at)。用[导出器](../../tools/human_m1/face_v157_delivery.py)读取本地 dense.at 或 guard.at。前者面向个人拟合，有跨人回归超限。后者保护原轮廓，输出原材质无发头。两者依赖 V15.6 固定资产，均未获默认发布验收。嘴角同时检查射线深度与三维动作向量。使用独立机位验证照明，原灯组保持同相机、曝光和材质对照。研究数据与拟合结果保留在本地。

[面部 V15.6](../../../../docs/research/age-human-m1-face-v15-6.md)在 V15.5 的固定绑定头上离线试验 [XYZ 迁移](../../tools/human_m1/face_v156_rig.at)、[眼睑](../../tools/human_m1/face_v156_lid.at)、[发束](../../tools/human_m1/face_v156_hair.at)和[线性肤色](../../tools/human_m1/face_v156_color.at)。用 [配方重放器](../../tools/human_m1/face_v156_export.py) 读取本地 color.at 或 identity.at。两者均为 Atom 的 JSON 子集，需要对应身份、动作库和绑定底座。新系数必须复查 13 个动作端点、59 个接触姿态、闭眼斜视角、微移及扫描限值。单独报告同人和跨人数据，保留旧材质、无发及同灯复拍。局部研究资产不进入默认角色或发行包。

[面部 V15.5](../../../../docs/research/age-human-m1-face-v15-5.md)的 [Atom 配置](../../tools/human_m1/face_v155.at)分别定义 F1 和 M1 的统计拟合、局部迁移及未通过验收的完整范围对照。以 `face-v15-4-lab/actors/<角色>/bare` 为绑定输入。用[重建入口](../../tools/human_m1/face_v155_export.py)从 `face-v15-5-lab/actors/<角色>/identity.at` 生成 base、bare 或 styled。保留共享数据、原绑定模型及其摘要。系数可独立编辑，默认重放使用已求出的 16 个系数。设为 null 后才按 identity 控制量重新拟合。配方只适用于当前登记的两套模型。共用数据和派生模型限本地研究，不放入发行包。新配方需重新检查几何、眼睑、扫描与实机画面。不得继承旧验收结果。

[面部 V15.4](../../../../docs/research/age-human-m1-face-v15-4.md)的 F1、M1 候选以 V15.3 的 `final` 目录为输入。[Atom 配置](../../tools/human_m1/face_v154.at)保存两张中国成年角色参考板的提示词与摘要。依次使用[主流程](../../tools/human_m1/face_v154.py)、[扫描检查](../../tools/human_m1/face_v154_gate.py)和报告内列出的各项复测。复评生成时再次检查最终无发 GLB 的扫描回归和实机记录。使用 `actors/<角色>/styled` 检查动态候选，`bare` 检查无发，`matched` 检查原材质，`finish` 检查深色发丝试验。补充灯组和注视片段在独立的 `portrait` 目录。AI 参考只用于外观，勿把目标角度、肤色或生成高光当作经标定的实测数据。沿用游戏默认预设，研究结果须另行复评。

[面部 V15.3](../../../../docs/research/age-human-m1-face-v15-3.md)使用[轮廓](../../tools/human_m1/face_v153_shape.at)、[眼睑](../../tools/human_m1/face_v153_lid.at)和[发型](../../tools/human_m1/face_v153_hair.at)三个离线 Atom 配方。以 V15.2 的 `final` 无发和 `hair152` 有发为输入。保持同一底座、材质、灯光和相机。按[构建入口](../../tools/human_m1/face_v153.py)生成六组，完成接触检查后用[睫毛随动集成](../../tools/human_m1/face_v153_finish.py)生成本轮复评候选。新目录的 `final/<角色>/styled` 为有发修正版，`actors/<角色>/styled` 保留初次验证结果。

对照至少分出旧脸旧发、新脸旧发、新脸新发与对应无发模型。参考图无头发，不能用它评价发型。固定头高比较轮廓，并保留两侧 45° 实拍。闭眼同时检查角膜响应差、睑缘纵深、交叉和睫毛根部距离。发型微移误差要与细节一起看，保留方向性退步。不得仅凭拟合图决定替换默认角色。

[面部 V15.2](../../../../docs/research/age-human-m1-face-v15-2.md)使用[肤质](../../tools/human_m1/face_v152.at)和[眼球](../../tools/human_m1/face_v152_eye.at)两份 Atom 配方。先读[专用材质契约](../../../../docs/specs/auto-graphics/age-asset-cornea-v2.md)。用 `face_v152.bake(blob, k)` 从 V14 底座生成候选。近景角膜通道不可复用于普通 PBR 网格，也不要在贴图中画死高光。已有照片校色的头部另测 `preserve_orbit=True`，保留关闭时的对照。

保持原底座、眼球 UV 与 13 个表情位置目标。棚灯、左光、右光与掠射光对照采用同机位。换光、肤色、法线、眼球和表面膜分列，报告分区退步、细节和遮挡。使用同人回归数据调试后，记录为开发对照，不能作为新身份验证。

[面部 V15.1](../../../../docs/research/age-human-m1-face-v15-1.md)只复核两位已登记对象的中性首帧。按[重建配置](../../tools/human_m1/face_v15.at)锁定共享底座，先执行 [五折测量](../../tools/human_m1/face_v15_measure.py)，再执行 [AGE 复拍](../../tools/human_m1/face_v15_capture.py)及[本机复评页](../../tools/human_m1/face_v15_review.py)。复现使用共享 V14 无发 GLB 和本机的 `identity.at`、`look.at`。不要把静态代理用于动画。原照、扫描、身份参数和人物截图留在本机研究目录。

训练相机与评分相机分开。V10 同人模型只比较原第 2 折。固定毫米坐标和相对鼻尖同时报告，病例分列。形体误差、实拍点位、明暗结构和换光外观分别验收，保留回退项。不能用校色增益推断真实反照率，不能用静态虹膜 UV 推断真实注视距离。

[面部 V14](../../../../docs/research/age-human-m1-face-v14.md)仅用于已登记成年 F1、M1。用[分区配方](../../tools/human_m1/face_v14_shape.at)控制鼻尖、鼻梁、眼眶、颧颊、下颌、颏、口周及面宽。由[构建入口](../../tools/human_m1/face_v14.py)统一生成同材质和造型对照。眼球和睑缘分区须检查刚性区间，形变不能压扁眼球。先测单个控制对鼻尖及眼球的串扰，再回读全部 13 个目标及口眼接触。用固定正面窗口检查眼下横带，微移相机检查发际线、分缝和耳际，连同局部对比度一起报告。

V14 的 HUTUBS 16 人已完成一次独立验证，两组 AST 为已看过的回归样本。跨来源保持单位、身份、姿态和测量方法分列。不得利用已看过的验证结果再声称同一批为未见组。单眼屏幕轨迹转译须注明来源、时段、映射和程序化补段。眼球目标误差、真实眼动测量精度及真人外观相似度分别陈述。原始研究数据与验证视频留在评测目录。

[面部 V13](../../../../docs/research/age-human-m1-face-v13.md)沿用成年 F1、M1 和 V12 AGE 程序。使用[形变配方](../../tools/human_m1/face_v13_shape.at)、[八组构建入口](../../tools/human_m1/face_v13.py)和[冻结机位测量](../../tools/human_m1/face_v13_measure.py)。十个主成分只对应当前训练身份、极坐标网格与固定符号。新系数需先验证范围。鼻尖相对形变和上下脸深度配准要分别开关，复核双侧斜面、正面、侧面、眼周、面颊与颏部。保持 13 通道和原时间轴，另测扫视、眨眼和睑缘纵深。

先固定独立评估代码及身份，再封存候选 GLB，再读新样本。开发组、独立组、同人标定机位分开记录。AST-Face 现有 98 人均已使用。后续复跑可用于回归，不能重复称为独立盲测。V13 的局部法线平滑、M1 等深度实机版只作为开发对照。禁止将研究用真人面扫、照片、统计基底和评测材料随运行包分发，除非已另行核实授权。

[面部 V12](../../../../docs/research/age-human-m1-face-v12.md)限已登记的成年 F1、M1。用[固定输入](../../tools/human_m1/face_v12.at)和[构建入口](../../tools/human_m1/face_v12.py)生成七组同机对照。只在 V12 专用眼球 UV 区启用新光学，其他资产沿用原路径。变更眼、发型或脸型后，复核 13 路形变、59 个采样时刻、三向换光、各档位和实机视频。保留无发版和同头换发版。

[几何测量](../../tools/human_m1/face_v12_measure.py)直接读取三角形与相机。先冻结参考裁窗、机位及归一化坐标，再比较相关版本。独立报告轮廓、深度可见性、遮罩一致性和旧检测器结果。原 45° 已用于约束，16 名留出者已经评测过。下一轮应另封新样本，避免反复调参后继续称盲测。真实参考和审阅资料留在本机，游戏包只收核准的角色与场景。

[面部 V11](../../../../docs/research/age-human-m1-face-v11.md)只用于已登记的成年 F1、M1。以[基线清单](../../tools/human_m1/face_v11.at)固定旧裸头、带发版、镜头和参考图。按[编译入口](../../tools/human_m1/face_v11.py)依序处理唇颏、眼睑、皮肤、发型。前九路动作及时序保持兼容，后四路分别控制角色左右嘴角和上下唇。眼部与发型有专用 UV 岛。新皮肤在已开启 `age_skin_closeup_v1` 的电介质材质上显式启用 `age_dermis_v1`。调整[眼部](../../tools/human_m1/face_v11_eye.at)、[皮肤](../../tools/human_m1/face_v11_skin.at)、[发型](../../tools/human_m1/face_v11_hair.at)时分开记录参数、种子与原始帧。

每次面部改动至少对照旧无发、同一材质换几何、新无发、两版带发。比较前核验材质、顶点色、UV、贴图和机位散列。分开报告无发轮廓、受发型影响的图像特征和按角度复查的结果。控制点、眨眼和唇部按实际轨道与中点复核。V11 中档保留完整口眼拓扑，仅精简发束。验证压缩补丁时以完整档位 GLB 作像素基准。不可把光谱统计解释为某个身份的绝对肤色或真人相似度。

[面部 V10](../../../../docs/research/age-human-m1-face-v10.md)的[角色管线](../../tools/human_m1/face_v10.py)沿用 V9 已登记成人拓扑。用 [Atom 发型参数](../../tools/human_m1/face_v10_hair.at)和[表演配方](../../tools/human_m1/face_v10_perform.at)区分造型与动作。保留原开口、微笑、横向注视和闭眼顺序，新增上下视与 O、I、M。13 点驱动先去刚体，再按 [DRIVERS](../../tools/human_m1/face_v10_blind.py) 输入位移。新身份划分和门槛须在读验证数据前冻结。报告区分匿名拓扑重建、角色轨道、合成图和同人彩色实拍。按导出轨道回读关键帧和中点，分别报告口腔、睑缘、皮肤及附件。未获人工复评不得把近景设为已验收。

AGE 原生支持 `.af9` 和显式模板差量。用 [运行示例](../../tools/human_m1/face_v10_runtime.py)生成 Atom 的 `asset.lod`，保留骨架、材质、纹理、目标顺序与动画，按相机距离和滞回选择。核验各档与明选 GLB 的实机画面，分列磁盘、展开量与显存。两档网格常驻。启用 `age_eye_optics_v1` 必须同时启用 `age_skin_closeup_v1`，仅供 V10 专用眼球 UV 编码。标准 GLB 查看器不会自动获得 AGE 光学效果。复验数据与角色派生文件保存在本机研究目录。

[面部 V9](../../../../docs/research/age-human-m1-face-v9.md)使用[统一复核入口](../../tools/human_m1/face_v9.py)和[公共 Atom 配置](../../tools/human_m1/face_v9.at)。注册真人先固定采集、表情和相机划分，身份控制绑定精确基网。使用 `face_v9_look.py --native` 保留已拟合唇形，合成角色可独立选择通用唇形。真实照片测点、留出深度和 AI 图像比例分别记录，已观察机位的重复验证注明探索性质。口腔和眼睑要回读接触，附件交叠单列。用 `face_v9_size.py unpack` 离线还原标准 GLB，明确选择高清或中档，分别记录压缩量、展开量和显存。真人采集及派生物只保存在本地研究目录。合成复评归档使用固定文件清单。

[面部 V8](../../../../docs/research/age-human-m1-face-v8.md)以注册 V7 头模和 [Atom 参数](../../tools/human_m1/face_v8.at)为输入。[离线编译器](../../tools/human_m1/face_v8_bake.py)生成加密网格与第四路 blink。A 沿用 F1 的整脸参考，B、C 沿用 M1，各鼻型使用自己的局部参考。保留旧控制与场景，先回读表面边界和形变，再查 11 个口腔姿态、21 个眼周时刻和固定几何的换光对照。用 `whole.html` 查看整脸及眨眼，保留 V7 局部容差和全部退步项。对照目录 `before` 和 `studies/detail` 是 V7，`after` 和 `studies/param` 是 V8。真人照片和扫描按采集编号、表情及相机校验。单列全量与合格机位，跨人距离不得解释成同人还原度。复评包只携带真人测量值。运行时用烘焙后的 GLB，发布体积按成品实测。

[面部 V7](../../../../docs/research/age-human-m1-face-v7.md)以注册 V6 成品为输入。[离线编译器](../../tools/human_m1/face_v7_bake.py)的 `--cache` 保存按来源散列绑定的角色稀疏位移，首次需要训练场和授权使用的面扫。变体只改 `--override` 指定的静态参数，输出到新目录，不覆盖基准。先回读牙列、舌头、唇缘、眼睑和头颈，再按[分区容差](../../tools/human_m1/face_v7.at)复拍和复评。不可用单一均分掩盖某一视角退步，原可测视角丢失时拒绝候选。区分制作供体、保留扫描和合成参考。训练场、个人扫描与本地编译缓存留在研究目录。复评包中 `before` 和 `studies/detail` 是 V6，`after` 和 `studies/param` 是 V7。使用 `lights.html` 查看光照、`motion.html` 查看动作、`validation.html` 复核数值。运行时只需 AGE 场景和已编译 GLB。

[面部 V6](../../../../docs/research/age-human-m1-face-v6.md)用[离线编译器](../../tools/human_m1/face_v6_bake.py)将注册 V5 网格与静态 Atom 配方编译成 GLB，继续走 AGE 的蒙皮和形变目标通道。修改 `parameters` 的子集可以通过 `--override` 传入严格 JSON 对象，保持基准来源、训练组增益、验证结果和散列不变，输出到新目录。数值在范围内仍可能引起唇面相交，导出后必须复查动作。V6 复评包中 `before` 与 `studies/detail` 为 V5，`after` 与 `studies/param` 为 V6。使用 `motion.html` 看表情，使用 `validation.html` 分开核对鼻部、鼻唇和独立扫描结果。不得将未授权的研究网格、个人系数或训练场带入游戏包。

[鼻部 V5](../../../../docs/research/age-human-m1-nose-v5.md)沿用 V4 的五份入选 GLB、贴图与机位。[离线参数](../../tools/human_m1/nose_v5.at)与实际入选的控制记录分开存放。每组 20 个语义值、84 个 `residual` 系数和 4 个 `lining` 控制依赖原头部顶点编号、V4 散列和各自的基底。不得把系数当通用 GLB 形变目标。执行[局部重建](../../tools/human_m1/nose_v5_mesh.py)后核对闭合、动作、拆点属性和三角相交。V5 包内 `studies/detail` 为 V4，`studies/param` 为 V5。`sections.html` 审核孔缘，`validation.html` 审核独立验证结果。AST-Face 的验证网格、个体拟合控制和点级记录不随产品分发。保持验证组与训练组分离。

[多视角拟合](../../../../docs/research/age-human-m1-multiview.md)只对登记的八人模板和标准图集做离线求解。用 [multiview.at](../../tools/human_m1/multiview.at) 描述行列与视角，保留原图散列。只用正侧面求解，冻结参数后再读斜脸和背面。按相同的有效项目和相机比较，补拍单列。禁止从遮挡处推算真实围度，缺测不补零。保留变差项和不同年龄间的辨识度检查。运行时用导出的 GLB 与 Atom 世界，`controls/*.at` 属于工具输入，不可作为游戏实体直接加载。

生成参数化成年角色时，先阅读 [角色身份与外衣](IDENTITY.md)、[原生表演示例](human_identity.age3d.at) 与 [P4 管线](P4.md)。省略 `base_mesh` 可继续使用原来的程序化人形。保留现有 GLB 或 glTF 项目的角色绑定与动画。每个实体可独立选择来源。

1. 先生成 `base_mesh: {kind: "hm08"}`，设置独立的体型参数。检查合成后的身高、肩宽和面部范围。用 `base-mesh` 导出控制网格并核对四边面、UV、骨序、顶点权重及着地。拓扑检查只覆盖控制网格，另用动作截图检查衣领、靴口和手指。
2. 给不同身份指定独立的 `identity.seed`。身体和脸部控制分别用 `shapes` 和 `features`，可用 `resolve-human` 展开后微调。服装用 `garment`，换装应保持同一角色的种子、控制面和骨架定位点不变。检查 `pack` 的 `garment_fits` 与实机抬臂、深蹲。
3. 按镜头启用 `skin_detail`、`complexion`、`groom`、`anatomy`。HM08 身份用 `native_face: true` 搭配 `action`，旧配方可继续用 `portrait` 搭配 `action`，二者互斥。检查 [AU 和对白](ACTION.md)。在相同机位采样静音、张嘴、圆唇和复位。检查导出 GLB 的通道数与排序。
4. 披风用 `cloth`，发片动力学用 `groom` 和 `dynamics`。验证静止、同姿势有风与无风、倒带、远近 LOD 往返及多实体独立状态。实时动力学保存在 AGE 配方和实例中。对照 GLB 时关闭动态解算。
5. 自有静态模型使用 [retopo](RETOPO.md)。复核新 UV 图岛和关节推断结果。手工修正低可信的点位后再绑定。数值验收与目视验收都要做。分别报告源码、打包参数、共享引擎数据、导出的完整模型和运行时预算。

新工程优先用 [Auto 静态 Atom](ATOM.md)。在 `main.at` 编写游戏行为，用 `entities.age3d.at` 描述实体，用 `*.age3d.at` 保存程序化资产。已有项目遵循项目当前格式。不要在同一目录放两份同名的世界入口。可以在同一份清单内引用 Atom、JSON、JSON5、GLB 和 glTF。新建项目先运行 `age-asset init sample.age3d.at` 查看实际语法。

世界用 `world { version: 1 ... }`，实体用 `entity(id) { asset: "..." }`，配方用 `recipe { version: 1 ... }`。每个字段选择子节点或对象属性的一种写法。资产文件只写数据。需要条件分支、事件、随时间计算的行为时放进游戏脚本，静态文件里的裸标识符代表字符串。需要结构检查时先运行 `age-asset convert entities.age3d.at inspect.json`，再用世界 Schema 检查输出对象。最后仍要直接针对源文件执行 validate 与 check。

迁移项目用 `age-asset atomize entities.age3d.json new-project`。把输出放进新目录，核对依赖和镜头基线后再决定是否替换原工程。迁移只处理可达资产与模型依赖。游戏逻辑、规则文件和源注释需另行保留。

先确定交付对象和目标镜头，再选数据格式。AGE 在本地生成网格、烘焙贴图、采样动画和渲染检查图。写配方的 AI 需要能读写文件、运行 CLI 和检查图片。工具自身不调用云端生成模型。

## 选择工作方式

新建风格化成年人物先查 [Human v1](HUMAN.md) 与 [六人动作场景](human_lab.age3d.at)。使用 `kind: human`、`template: human`、`skin: auto`。在稳定的模板上改体型和脸型。关节调整写入单个实体的 `joint_rotations`，选用 `skeleton` 实际列出的骨名。脚部高度按骨架局部米制坐标输入。行走时宿主应按周期前进距离驱动位移。预览张手与握拳、深蹲、着地和面部特写，核对配方和导出 GLB 的一致性。传统 `humanoid` 仍是 22 节点模板。

制作 [P2 人物](P2.md) 时从 [Atom 小样](human_p2.age3d.at) 派生。按需添加 `wardrobe`、`skin_detail`、`expressions`、`lod`。复用同一皮肤种子和参数，独立调整肤色与服装。脸部图集保留原始 UV。先做 512 预览，按特写占屏比例选 2K 或 4K。报告源文件、导出文件、贴图显存估算和 LOD 常驻开销。提交同机位睁眼、闭眼、微笑和动作图，以及近、中、远、返回四个镜头的实际三角形数。抽查袖口、拉链、肩肘、脚底和眼睑。

近景角色使用 [P3 配方](human_p3.age3d.at) 与 [P3 指南](P3.md)。按镜头需要启用 `anatomy`、`portrait`、`performance`、`complexion`、`groom`。保持 `template: human` 和 `skin: auto`。张口与独立眼睑使用 `portrait`，绑定后检查三通道基础表情、九个扩展面部通道和四个关节修正的权重顺序。用同一套姿势进行校正开关对照，并用移动光源检查眼球高光。检查闭眼穿透、静止露齿、张口时的齿舌与颈部遮挡、细发断裂、发际线和转头时的侧面。将 GLB 重新导入后再对图。报告光照、肌肉和毛发的近似方法，屏幕差异和模型质量分开评估。

静态外部角色先用 `topology` 在副本清理，检查 `dropped_binding_hints` 并重建失效分区。分别试 `rig humanoid … --skin geodesic` 和 `--skin voxel_geodesic`。体型不匹配时提供关节校正点。已有蒙皮或形变目标的模型保留原绑定。AGE 导出的原版 `human` 模板用 `rig human` 保留专用权重和表情。减面前后比较实际结果，无法达到目标比例时记录约束和实际三角形数。

导入多动作 Blender 角色时先跑 `motion-budget`。如果单段可用而总量超限，优先用 [motion-library](MOTION_LIBRARY.md) 保留全部片段。多个实体引用同一 `.agemotion` 并指定各自动作，交付时同时带上同名 GLB 和作者要求的署名。若只交付一段动作才用 `optimize-motion --clip`。始终对打包后重载的场景执行 `check`，不要只看压缩字节数。

在 AGE 3D 光照项目中先检查 `main.at` 是否已有运动、碰撞或拾取代理。将清单放到入口同目录，按实体 ID 对接。替换已有代理时保留逻辑节点，清单只写局部对齐变换。需要沿用原标识、面屏或发光图时，在覆盖材质的实体上添加 `"keep_color_maps":true`。在近景里分别检查底色和法线是否生效。可参考 [Relay Dock](../relay/README.md)。

| 已有输入或目标 | 执行方式 | 需要交付的文件 |
|---|---|---|
| 可重复的建筑、设备、地面、刚性部件或模板角色 | 运行 `age-asset schema`，按[配方格式](../../src/asset3d/recipe.schema.json)生成 `.age3d.json`。复用库遵循 `$defs.library` | 配方、同级库和 `pack` 输出的单文件 |
| 现成几何、独特 UV、手绘贴图、蒙皮或表情 | 先对 `.glb` 或 `.gltf` 单独运行 `validate` 与 `view`，核对材质名、关节、动作和比例。已有动画的模型直接引用 | 模型及其实际依赖，外置 BIN 和图片保持相对位置 |
| 同一场景组合两种资产，或需要实体级挂接、动作传递、材质替换 | 运行 `age-asset schema world`，参照 [WORLD.md](WORLD.md) 编写 `entities.age3d.json` | 工程源文件和 `bundle` 生成的可重载目录 |

两份 Schema 均为 Draft 2020-12，可独立离线读取。配方根字段为 `root`，世界清单根字段为 `entities`。世界清单内只放引用、实体状态、共用材质、镜头和环境，几何和骨架定义放进被引用的配方。检查 JSON 结构之后还要运行 `validate`，它会解析文件、名称、关节、依赖图和展开预算。

## Blender 资产接入

针对角色先看 [角色制作与验证](CHARACTER.md) 和 [六人 Atom 样例](character_lab.age3d.at)。已有蒙皮的内嵌 GLB 先运行 `mesh-audit` 与 `motion-budget`，读取 `warnings`、`issues` 和每段 `fits_after_reduction`。诊断命令返回 0 只表示生成了报告。超限时保留源文件，用 `optimize-motion` 在新文件中减帧，必要时用 `--clip` 明确选择动作。再用 `validate` 与 `check` 检查输出，记录保留的动作、时长、姿势偏差和未保留的内容。每个单动作文件都含模型，发布时计入重复成本。

有硬质配件的工装使用 `kind: technician` 和 `skin: auto`，由模型的语义分区确定刚性和可弯曲部分。外来静态 GLB 可在 Atom 中提供显式分区。确认顶点范围与当前源网格相符，网格重排后重新核对。配件要检查边长变化、滑动和穿插。固定 UV 图集仅用于已定义的工装模板，禁止把零重复三角形当作所有 UV 无重叠的证明。

使用 Blender 导出的标准 GLB 或 glTF 2.0。先确认单位、正面方向、动画片段、材质槽与骨名，检查导出后是否留下未解析的外部文件。保留已完成蒙皮的模型。为静态 GLB 自动建骨时，先检查它满足单根网格、单位变换和标准站姿等输入条件。程序化部件只需写清所需挂点和局部偏移。采用相同姿态重定向前，核对两个角色的绑定姿势和关节轴。默认使用目标骨架的骨长，无法由动作映射补全缺失关节或修复权重。

### V4 近景皮肤材质

在 AGE `asset3d` 的 GLB 或 glTF 材质上显式启用近景皮肤。把下面的对象放在模型的 `materials[]` 中，保留材质原有的基色等字段，并将贴图索引换成模型中的实际编号。Atom 世界继续通过 `asset` 引用模型。实体和程序化配方均不直接接收这里的 `extras`。

```json
{
  "extras": { "age_skin_closeup_v1": true, "age_skin_scatter": true },
  "pbrMetallicRoughness": {
    "metallicFactor": 0,
    "roughnessFactor": 0.78,
    "metallicRoughnessTexture": { "index": 0 }
  },
  "occlusionTexture": { "index": 0 },
  "normalTexture": { "index": 1, "scale": 0.52 }
}
```

[导入器](../../src/asset3d/import.rs)逐图元读取材质。`age_skin_closeup_v1` 仅接受布尔值。启用时必须显式设 `metallicFactor: 0` 并提供 `metallicRoughnessTexture`，同一材质不得同时启用 `age_complexion_v1` 或 `age_groom_v1`。违规会拒绝导入。使用统一 UV 集和变换，参见[材质绑定](../../src/asset3d/import/material.rs)。[V4 烘焙器](../../tools/human_m1/nose_portrait.py)限定在本组 HM08 鼻部图岛，其他模型应按自己的 UV 重做遮罩。运行时按贴图识别作用范围。

| 线性数据贴图 | 写入及检查 |
|---|---|
| ORM 红、绿 | 红通道表示环境遮蔽，需由 `occlusionTexture` 引用才采样。绿通道乘以材质粗糙度。可共用一张 RGBA8 PNG。 |
| ORM 蓝、透明通道 | 蓝通道越亮，局部薄组织的透光贡献越强。透明通道控制近景皮肤作用强度，设为零可屏蔽微法线、扩散、透光与近场阴影修正，仍保留普通遮蔽和粗糙度。未使用区域填 `[255,255,0,0]`。保留第四通道，勿将遮罩写到基色透明度。 |
| 可选切线空间法线 | 使用可无缝重复的线性 RGB 法线。着色器在两轴各平铺 32 次，按 ORM 第四通道混合。保持采样器为重复模式，避免再为法线设置独立 UV 缩放。示例为 256² 法线和 1024² ORM，尺寸可按镜头预算选择。 |

[着色器](../../src/render3d/lighting_env.wgsl)用局部法线变化近似直射光扩散和薄处逆光，适合检查鼻翼高光和孔缘。该近似不能给出实测组织厚度。近景分支优先于可选的旧 `age_skin_scatter`。省略近景开关或置为 `false` 时，保留原材质路径。需要兼容旧查看器时，另备普通 UV 比例的法线或移除微法线，旧版会按原比例读取法线。[世界材质替换](../../src/asset3d/world/instance.rs)会关闭这些皮肤标记，`keep_color_maps` 只保留颜色和发光贴图。

近场接触阴影只修正首个投影方向光。在[四向光照复测](../../tools/human_m1/nose_lights4.py)中固定仰视 30° 相机、光强和采样窗，`shadow_center` 对准镜头目标，`shadow_radius` 为 0.5 米，`shadow_size` 为 4096。分别比较左侧光、右侧光、顶光和右后逆光。换场景时先检查布景是否挡住主光，再评估翼缘明暗响应。阴影贴图每纹素覆盖的世界尺度从 2 mm 增到 5 mm 时，近场修正逐渐退出。阴影关闭、采样越界或分辨率不足时沿用普通阴影结果。

从仓库根目录运行以下检查。[导入回归](../../src/asset3d/import/tests.rs)覆盖旧开关和非法组合，[合成测试](../../tools/human_m1/test_nose_anatomy.py)检查通道、法线和灯光相机。后两条命令用于已有完整 V4 工作区，指定与拍摄时相同的查看器。新增模型还需直接运行 `age-asset validate` 和 `age-asset check` 回看实机。鉴别纯材质差异时固定几何和姿态，另拍开关对照。

```powershell
$g = 'crates/autographics-prototype'
$t = "$g/tools/human_m1"
$r = 'artifacts/age-human-m1/nose-v4'
$a = "$g/target/release/age-asset.exe"
cargo test --manifest-path "$g/Cargo.toml" --lib closeup_skin_preserves_legacy_material_and_requires_explicit_dielectric_mask
python -B "$t/test_nose_anatomy.py" -v
python -B "$t/nose_lights4.py" $r --exe $a --verify
python -B "$t/nose_v4_report.py" $r --exe $a
```

## 可直接使用的任务模板

> 为 AGE 3D 制作一个原创的海岸观测设备。输出符合 AGE v1 的 JSON 配方，项目单位为米。设计一个有台座、转动的探头、通风槽和小型警示灯的设备。保留倒角和轮廓，重复部件用 module 与 repeat。把烤漆和金属分为共享材质，优先使用 256 或 512 贴图。通过骨骼使探头在台座上独立旋转，基座保持静止。设定一个固定 seed。提供正面全景、同机位 1 秒后的 motion 帧和斜侧特写。目标为打包后 12 KiB 以内，不引入外部模型或图片。运行 validate 与 check，阅读 report.json 并查看所有 PNG。修改配方直到技术指标通过且外形符合任务，再 pack 到新文件。交付配方、独立包、截图和实际统计，并列出仍需人工检查的地方。

混合场景可以使用以下任务描述。

> 先检查项目里已有的角色模型。列出实际存在的动作、节点和材质名。做一个原创巡检场景，用程序化配方生成站台、指示牌与手持信标。把信标挂在角色的手关节，并让另一名程序化角色通过 retarget 仅跟随抬臂动作。保留两人的独立站位和配色。全景必须看见两个角色，特写必须看见信标。锁定机位，分别检查初始姿势和动作中段，报告信标可见像素数与关节穿插情况。核对静态源文件、模型贴图和生成贴图各自的预算。打包后再从新目录重载并和通过检查的原始场景对图。

## 每轮工作方法

基础建骨参考 [RIGGING.md](RIGGING.md)。按形体选择 humanoid、quadruped 或 vehicle，用 `skeleton` 检查关节名称与层级，按需要提供 landmarks。人形和四足的柔性区域应有合理的混合权重，车轮应保持单骨刚性。用同机位加关节特写检查弯曲、接地、穿插与转向。输出高分辨率纹理只需 `bake`，游戏包保留材质配方。工具不会从图片自动识别身体结构。

1. 先生成灰模和相机，确认尺度、轮廓、朝向和关节枢轴。对象特写优先以主体占画面的实际尺寸来选贴图密度。
2. 定义可共享片段。改变实例配色用材质 `color` 或实体 `tint`。改变生成的纹理才调整材质 `tint`、`seed`、`wear` 或 `bump`。可参考 [rover.lib.json](rover.lib.json) 的骨架与重复部件。
3. 运行 `age-asset validate item.json`。缺引用看错误中的模块名和 parts 下标。核对 packed_bytes、meshes、pbr_sets、estimated_pbr_bytes、batches、bones 与 instanced_triangles。不要为了满足磁盘目标而忽略显存和三角形预算。
4. 运行 `age-asset check item.json output-v1`。若返回 1，逐项读取 shots[].inspection.failures。若返回 2，修正输入或运行条件。镜头没有可见几何时，先看 Y 轴和视场。前后帧静止时，先检查骨骼挂接、clip、周期和采样相位。
5. 查看 PNG 里的构图、轮廓、接地、穿插、法线、金属高光、平铺痕迹和运动连续性。不要通过降低检查阈值或覆盖已确认基线来消除回归。把修改后的截图放到另一个输出目录。
6. 通过后执行 `age-asset pack item.json item.v1.bundle.json`，再执行 `age-asset check item.v1.bundle.json recheck --baseline output-v1`。报告要分别列出配方字节数、可执行文件体积、显存估算和实例数。

## 混合场景的额外检查

1. 先对每个源文件运行 `validate`。从 `stats.clips` 和 `stats.joints` 读取真实名称。模型默认显示绑定姿势，在清单中明确填写要播放的 `clip`。挂接使用 `attach.entity` 和可选的 `attach.bone`。位置相对于父实体或关节。实体引用使用项目内的相对路径，用 `/` 分隔。
2. 把动作映射写在接收方。每个 `retarget.bones` 项的键是目标关节，值是来源关节。先测试一条上臂链，再扩展到全身。检查两端静止姿势与朝向，重点排查手腕翻转。映射传递旋转，接触点和根位移要另行控制。
3. 每个关键镜头指定 `subjects`，每项为实体 ID。检查 `shots[].subjects` 里的可见像素数。物体只露出一角也可能通过可见性检查，仍需查看 PNG。运动比较针对整帧，角色多时增加单角色镜头。
4. 远景先用相同种子、同一模型和相同烘焙参数复用资源。查看 `stats.unique_assets`、`cache_hits`、`estimated_pbr_bytes` 和 `model_texture_bytes`。后两项分别估算生成贴图和导入贴图的占用，不含整套渲染器的显存。核对特写覆盖范围后再提高局部纹理密度。先改轮廓、倒角和分件，再分别检查底色、法线与粗糙度。提高输出尺寸不会自动增加这些细节。
5. 在清单所在目录执行下列命令。检查失败时保留报告和输入，修复后使用新的输出目录。交付时说明实际测试的设备、分辨率、打包字节数、每个镜头的检查结论以及尚未验证的内容。

```powershell
age-asset validate entities.age3d.json
age-asset check entities.age3d.json reference
age-asset bundle entities.age3d.json release
age-asset check release/entities.age3d.json verify --baseline reference
```

源码树的混合游戏工程位于 `examples/relay`。在 `crates/autographics-prototype` 下运行 `age-asset play examples/relay` 体验交互，运行 `age-asset replay examples/relay replay-v1` 获取独立的回放报告。场景可见性和交互流程需要分别验证。

## 复用库的例子

把以下配方放在 rover.lib.json 的同级目录。它只引用一个角色，适合单独检查扫描动作。

```json
{
  "version": 1,
  "libraries": ["rover.lib.json"],
  "root": [{"module":"rover","clip":"scan"}],
  "shots": [
    {"name":"idle","eye":[1.95,1.65,4.41],"target":[0,1.28,0],"fov":38},
    {"name":"scan","eye":[1.95,1.65,4.41],"target":[0,1.28,0],"fov":38,"time":1,"motion":true}
  ]
}
```
