# AGE 3D 的 Auto / Atom 配置

建议新工程使用 `main.at` 编写游戏逻辑，使用 `entities.age3d.at` 声明世界，使用 `*.age3d.at` 描述程序资产。AGE 调用同一套 Auto 工具链的静态 `auto-atom` 解析器和 `auto-val` 值类型。资产读取不会执行脚本。无需把已有的 JSON、GLB、glTF 或图片转成文本。

- [手写的混合世界](../relay/relay.age3d.at) 给同一个机器人配置了两种外观。
- [程序化四足配方](../relay/assets/scout.age3d.at) 描述骨架、自动蒙皮和动作。
- [挂件配方](../relay/assets/lamp.age3d.at) 按原模型的 hand 关节挂接。
- [世界清单](WORLD.md) 和 [AI 开发规范](AI.md) 说明同一组字段如何驱动游戏。

## 最小工程

把以下两份文件放在同一个目录。世界引用一份可复用的配方，两个实例共用网格和材质，各自设置变换和颜色。

**entities.age3d.at**

```text
world {
    version: 1

    entity(west) {
        asset: "pod.age3d.at"
        position: [-0.8, 0, 0]
    }

    entity(east) {
        asset: "pod.age3d.at"
        position: [0.8, 0, 0]
        tint: [0.3, 0.84, 1]
    }

    shot(front) {
        eye: [2, 1.7, 4.3]
        target: [0, 0.4, 0]
        subjects: [west, east]
    }
}
```

**pod.age3d.at**

```text
recipe {
    version: 1
    seed: 42

    mesh(shell) {
        kind: bevel
        radius: 0.13
        segments: 4
    }

    material(paint) {
        preset: painted_plaster
        size: 512
        roughness: 0.5
    }

    root {
        mesh: shell
        material: paint
        position: [0, 0.5, 0]
    }

    shot(front) {
        eye: [1.5, 1.3, 2.4]
        target: [0, 0.5, 0]
    }
}
```

可以把某个实体的 asset 改成 `"models/actor.glb"`，再指定模型内存在的动作名。需要传递种子时使用 `asset("pod.age3d.at") { seed: 17 }`，或等价的 `asset: {source: "pod.age3d.at", seed: 17}`。

## 节点映射

| 所在位置 | Atom 写法 | 归一化后的字段 |
|---|---|---|
| world | entity(id) | entities 数组中的一个对象，id 取位置参数 |
| world、recipe | shot(name)、environment、quality | shots 数组、环境对象、质量对象 |
| recipe、library | mesh(id)、material(id)、rig(id)、module(id) | 相应字典中的具名定义 |
| world | material(id) | 世界级材质字典 |
| recipe | root | root 数组中的一个元素 |
| module | part | parts 数组中的一个元素 |
| rig | bone(name)、clip(id) | bones 数组、clips 字典 |
| clip | track(bone) | tracks 数组中的一项 |
| entity | asset(source)、attach(entity)、retarget(source) | 对应的对象及首个参数字段 |
| environment | light | lights 数组的一项 |

同类子节点按出现顺序加入数组。对同一字段选择一种写法，例如可以用 `entities: [...]`，也可以重复写 `entity(...)`。混写会报错。节点位置参数最多一个，命名属性可以放入括号或节点体。包含斜杠、点、空格的路径和名称用双引号。普通字符串可用双引号，简单枚举可直接写裸标识符。

## 兼容范围

- `.age3d.at`、`.age3d.atom` 与 `.age3d.json5` 走相同的静态数据入口。对象、数组、注释、尾逗号、裸键、单引号、Unicode 转义、十六进制、正负数和 `.5` 等常用写法均支持。也可输入完整的 JSON 对象。
- `.age3d.json` 保留旧工程的严格 JSON 语法。库可混用 `.json`、`.json5`、`.atom` 和 `.at`，文件仍限同目录。放在 Auto 游戏脚本目录的资产文件应使用 `*.age3d.at`，避免被当作普通脚本。
- 同一个目录只放一份名为 `entities.age3d.*` 的入口。原生 3D 光照宿主优先查找 main.at 所在目录，再查工程根目录。单独查看或运行 Relay 时也可以显式传入清单路径。
- 这是 AGE 资产支持的静态数据范围。标识符作为字符串使用，变量求值、函数调用、循环与插值不在加载时执行。重复键、同名定义、显式 null、NaN 和 Infinity 会报错。单文档最多 2 MiB，静态词法检查最多 64 层、262144 个词法单元。场景引用、网格、种子、骨架和 GPU 资源仍执行原有检查。
- JSON Schema 描述归一化后的字段。需要在其他工具检查时，先用 convert 转为 JSON。最终应运行 validate 和 check，检查真实资源、材质、引用和截图。

## 命令

从解压后的工具包根目录运行 `.\examples\asset3d\Verify-Atom.ps1 -Output review-atom`，可自动比较原 JSON、手写 Atom、迁移结果和紧凑发布版的六个镜头。脚本也会验证模型及图片哈希并回放游戏。从源码目录运行时可用 `-Exe .\target\release\age-asset.exe` 指定已构建的程序。

在 Windows 工具包目录运行。输出目录或文件使用新名字。

```powershell
.\age-asset.exe init new.age3d.at
.\age-asset.exe validate examples/relay/relay.age3d.at
.\age-asset.exe play examples/relay/relay.age3d.at
.\age-asset.exe convert examples/relay/relay.age3d.at inspect.json
.\age-asset.exe atomize examples/relay/entities.age3d.json editable
.\age-asset.exe convert examples/relay/relay.json editable/relay.at
.\age-asset.exe check examples/relay/entities.age3d.json before
.\age-asset.exe check editable/entities.age3d.at after --baseline before
.\age-asset.exe replay editable run-01
.\age-asset.exe bundle editable/entities.age3d.at release
```

`convert` 在两个文件之间转换，保持引用原样，需注意相对路径基准。它检查字段往返，不会执行游戏逻辑。`atomize` 加载完整场景和可达依赖，在新目录里重写程序化文件名与引用，内联合并同级库，剔除未用定义。传统模型、BIN 和贴图按原始字节复制。转换不会复制原注释。游戏规则文件独立，因此示例使用第二条 convert 转换 relay.json。

发布时 `pack` 生成单个紧凑配方，`bundle` 收集混合场景与模型依赖。发布数据使用现有紧凑 JSON 编码，保留被引用文件的相对路径。Atom 源文件用于编写和维护。源码构建需要在 auto-ui 的同级目录提供 auto-lang 仓库，预编译工具包可独立运行。
