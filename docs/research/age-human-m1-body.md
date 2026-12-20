# AGE Human 2.0 · Anny 与 HM08 的兼容和反向量体

2026-12-15 · [路线图 M1](../design/autographics/age-human-2-roadmap.md#m1) · [旧版 HM08 数据说明](../../crates/autographics-prototype/src/asset3d/human/HM08.md)

## H1.2　兼容实测

使用 [NAVER Anny 0.6.2](https://pypi.org/project/anny/0.6.2/) 官方 wheel 的 `Anny(rig="makehuman", topology="makehuman")`。权重使用包内的标准绑定。模型在 CPU 上求解，未启用外部 SMPL 或 SMPL-X 拓扑。Anny 代码、内含 MPFB2 资源和标准权重分别保留原包中的 Apache-2.0、CC0 与 CC0 声明。实际构建的依赖见[官方项目](https://github.com/naver/anny)。wheel 的 SHA-256 为 `bad70bdc2be0dfa9880d60129c3a1339678f08f493184f637dc2825c3e27b8d2`。

[兼容检查](human_m1/body_model.py)使用原始 A 姿态比较。Anny 采用米制 Z 向上，转为 AGE 的米制坐标时将 XYZ 映射到 X、Z、负 Y。比较时只取 body 组，分开处理辅助点和独立眼球。随后在临时目录复跑[原烘焙器](age-hm08-bake.py)检查旧版 T 姿态。详细记录写入 `artifacts/age-human-m1/body/compatibility.json`。

| 项目 | 结果与兼容边界 |
|---|---|
| 原始网格 | 两套输入的 base.obj 字节完全一致。Anny 全量 19,158 点，body 组前 13,380 点和 13,378 个四边面与旧控制面同序。逆转坐标后的顶点最大误差低于 1e-9 mm。 |
| UV | 14,517 个可用 UV。按四边面角点比对，旧版 UNORM16 量化造成的坐标最大绝对偏差为 7.63e-6。 |
| 源骨架 | 163 个同名关节中有 13 个头端差异超过 1 微米，包括四肢第二节、两节颈骨和舌骨。最大差异 22.06 mm。 |
| 蒙皮 | 原始身体最高 9 个影响。按旧映射归并到 70 个 AGE 槽位后，54 个槽位有正权重。329 个点的前四权重截断损失超过 1e-6，最差点损失 7.63%。 |
| 回读 | 同一基础网格搭配旧骨架及权重重建 HMQ1，产物与内置文件逐字节相同。新权重未写入旧资产。 |

保留旧版权重和动作约定。检测到的关节偏差、权重截断及姿态修正仍需在 M2 动态验收。独立拓扑选项会改变点序，不能套用本检查结论。

## H1.4　人体目标与拟合

[反向求解](human_m1/body_fit.py)读取 [H1.3 四组成人统计目标](human_m1/cn-adults.at)。各例代表分性别与年龄组的合成测试对象，四项均值的组合不能用于识别或复原特定个人。使用模型自带的形态年龄映射。固定 Anny 的 `asian=1`、`african=caucasian=0` 作为本轮美术初始模板，其人群标签不能推导个人面貌。参见[官方参数说明](https://naver.github.io/anny/build/shape_parameterization.html)。

- 用 Anny 的身高、体重、肌肉、比例和腰、臀、大腿、小腿、上臂、下胸围的局部形变求解。体型参数有界，加入偏离默认值的惩罚。首轮未满足约束时更换初值与搜索范围。体积仍不足时，提高对体积误差的权重并限制肌肉滑杆，以局部围度通道分担。全程沿用同一验收容差，逐轮记录残差。
- 身高取去除鞋、头发和辅助物的控制面垂直范围。腰围在 Anny 腰线控制点平均高度取水平截面，使用躯干凸包周长。臀围在左右髋中心均高的下方 4.3% 至上方 2.7% 身高区间取 11 个等距水平截面，选最大凸包周长。原始公报未说明放置测带的精确位置。
- 以闭合 body 组的三角面有向体积乘 980 kg/m³ 估重。该密度沿用 Anny 简化假设，估重仅作为约束代理。所有数值均在合并头部和加衣之前测得。
- 本次内部拟合容差为身高 2 mm、估重 2 kg、腰臀各 5 mm。衡量的是网格与指定工程目标的接近程度。超出范围时返回失败报告，不能靠改变用户的输入目标获得通过。

| 样本 | 年龄组 | 身高残差 mm | 估重残差 kg | 腰围残差 mm | 臀围残差 mm | 尝试次数 |
|---|---|---:|---:|---:|---:|---:|
| f1 | 女 20～24 | +0.024 | −1.060 | +0.049 | +0.094 | 2 |
| m1 | 男 20～24 | +0.027 | −1.107 | +0.102 | +0.102 | 1 |
| f2 | 女 40～44 | +0.558 | −1.814 | +0.956 | +0.889 | 3 |
| m2 | 男 40～44 | +0.040 | −1.169 | +0.036 | +0.055 | 1 |

**反例与局限。** 腰围 350 mm、臀围 1500 mm 的合成冲突输入未满足高度、腰围与臀围约束，未生成该案例的几何文件。f2 的首次结果未达标，最终多项局部形变触及内部边界，需结合实机审核。群体均值和四项约束无法唯一确定四肢、肩宽、面部或体脂分布。目视、动作和真实测量精度需要分别验证。

[二次核对](human_m1/body_verify.py)从报告中的形变参数重新生成全部控制点，四组同机重放最大坐标差为零。按相同三角化复核，官方 `anny.Anthropometry` 的身高与估重读数和本脚本一致。其腰部沿网格点折线测量，比本次水平截面大 5.6～18.5 mm。不要把拟合残差解释为真人测量精度。

## 复现

从仓库根目录运行。此次在 Windows x64、Python 3.14.2、PyTorch 2.14.0 CPU、NumPy 2.5.1、SciPy 1.18.0 下验证。Python 环境需已有这些库、PyYAML、Pillow 和 requests。原有三个 CC0 输入文件放在 `artifacts/age-p4/source`，路径和版本见本页开头的 HM08 说明。以下前两条仅用于首次准备独立依赖目录。CPU 构建会生成大型缓存，勿将依赖或缓存打包进游戏。

```powershell
$deps = 'artifacts/age-human-m1/deps/anny'
python -m pip download --no-deps --only-binary=:all: --dest $deps anny==0.6.2
python -m pip install --no-deps --only-binary=:all: --target "$deps/py" "$deps/anny-0.6.2-py3-none-any.whl" roma==1.8.1 safetensors==0.8.0 trimesh==5.2.5 warp-lang==1.20.1
python -B docs/research/human_m1/body_model.py
python -B docs/research/human_m1/body_fit.py
python -B docs/research/human_m1/body_verify.py
```

可用[输入准备工具](human_m1/setup_inputs.py)替代上面手工安装步骤。默认 `--check` 只读验证，本轮实测安装目录 1,598 个文件与 wheel 相符，三份 CC0 输入摘要均通过。`--install` 可补备缺失文件，尚未从全空目录试装。

输出目录 `artifacts/age-human-m1/body/` 的 `fit.json` 包含目标、参数、逐次残差、冲突诊断和通过样例的 SHA-256，`verification.json` 包含独立复核结果。读取时以通过标志和哈希为准。自备同结构成人数据可给 `body_fit.py` 指定 `--cases` 和独立的 `--out`。复核脚本针对四个固定用例。

每个 NPZ 的 `v` 为足底归零的自然 A 姿态，`faces` 为四边面，`tex` 为每角 UV 索引，`uv` 为未量化的二维坐标。关节键见 `body_fit.py` 中的 `JOINTS`，与 `v` 坐标一致。`v_age` 仅供查看将 A 姿态相对位移旋转到旧控制面 T 姿态的近似结果，未作为实机角色或重定向依据。
