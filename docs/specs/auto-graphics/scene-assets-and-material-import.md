# AGE 静态场景资产与材质导入

PLAN-100 交付共同图形引擎和 AGE AV 的静态场景资产 profile v1。入口 `age-scene-player <project-directory> <output.png>` 读取项目的 `main.at`、`resources.at` 和声明的本地资产，通过生产 3D surface 渲染并回读 PNG。嵌入宿主可用 `SceneAssetSession` 安装、更新和关闭同一路径。

## 作者源

```auto
let room = scene3d.load("assets/room.gltf")
```

```auto
use resources: room
node AssetDemo {
    view-3d {
        model3d left {
            asset: room
            instance: "left"
        }
        model3d right {
            asset: room
            instance: "right"
            position: (0.5, 0.0, 0.0)
        }
    }
}
```

`asset` 绑定模块声明的 `SceneAsset`。行内 `instance` 是选中场景里唯一的非空节点标签，引用所选节点及其子树。可选 `position` 是三项有限 Float 字面量构成的世界平移，缺省为零。标签和偏移通过共享前门、验证和 AV 执行进入场景投影。宿主依路径字面量读取受限闭包，宿主回调 `age.scene3d.load.v1` 返回闭包 SHA-256 和根文件原字节数。

## 格式、身份与预算

支持 GLB 2.0 和本地 glTF 2.0 的单个静态三角形场景，包含位置、法线、UV0、u16/u32 索引或顺序索引、节点 TRS 或仿射矩阵。glTF 可以引用多个相对路径的二进制 buffer 和 PNG。GLB 可以引用 PNG 或在 buffer view 中内嵌 PNG。资源读取只接受授权根内的本地普通文件，拒绝绝对路径、父目录段、链接、网络与 data URI。每个 buffer view 和 accessor 经长度、乘法、索引、几何与变换检查。

保留根文件 SHA-256、各依赖 URI、依赖 SHA-256 和原字节数。闭包 SHA-256 编入版本、原根身份与按 URI 排序的依赖记录。同一根文件的依赖内容变更会生成新闭包。子资源键由根 SHA-256、场景内子路径和版本组成，标签、父子关系、局部与世界矩阵和材质绑定随候选图保存。网格的 primitive 按本地坐标存一次，实例保有独立世界变换，同设备上共享闭包内的不可变 mesh 和纹理上传。

单个源文件至多 8 MiB，JSON 至多 1 MiB，每个闭包至多八个外置文件，原字节预算 32 MiB。静态准入最多 128 个 glTF 节点、16 个展开 primitive、262144 顶点和 786432 索引。PNG 边长至多 2048，封闭候选和已安装的闭包并集各按 64 MiB CPU／GPU 几何与图像上限计量。一份 surface 最多安装八个不同资产路径、512 个 primitive 绘制实例。

当前材质读取保留名称、baseColor、metallic 和 roughness。生产渲染沿现有不透明 baseColor 与 PNG 采样，metallic 和 roughness 作为元数据供后续 PBR 消费。蒙皮、morph、动画、扩展、透明材质和超出 profile 的资源得到具名诊断。既有 GLB baked profile 继续使用其独立准入与资源身份。

## 更新、恢复与生命周期

`SceneAsset::restore` 冷读实际文件并核对已保存的 `SceneIdentity`，错误或旧闭包拒绝恢复。修复文件后重新导入可产生可持久化的新身份。文件准入、选择与上传在候选里完成，成功后一次替换当前 surface 数据。失败、放弃候选或递交旧会话／旧代候选会保留当前图和已接受源。最后实例销毁后释放 store 所有权，显式外部 pin 持有到最后一次释放。关闭事务在另有视图或挂载时保留原 view，可移除额外 owner 后重试。

AutoUI 的 `plan100_asset` 覆盖实际 CPU 和 GPU 消费、失败恢复、镜像 winding、全宽索引、共享上传和 20 轮生命周期。AC、A2R 和 AG031 联合验收按各自后续交接接收。
