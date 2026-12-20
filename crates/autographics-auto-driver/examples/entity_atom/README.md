# 用 Atom 描述 AGE 3D 实体

从 `crates/autographics-auto-driver` 目录启动窗口。

```powershell
cargo run --bin age-3d-window -- examples/entity_atom --backend av --postfx
```

这个工程由三个文件组成。

- [main.at](main.at) 是游戏脚本，定义了相机、灯光、后处理和甲板。左侧的 `west` 方块给出了风向仪的挂载位置。
- [entities.age3d.at](entities.age3d.at) 是世界清单。`west` 替换同名方块的显示，`east` 指定自己的位置、色调、缩放和动画相位。
- [vane.age3d.at](vane.age3d.at) 是两座风向仪共用的配方。可修改 `wind` 的 `amplitude` 改变摆动角度，或修改 `bolt` 的重复次数与间隔角度调整铆钉排列。

窗口把 `*.age3d.at` 交给资产加载器，其他 `*.at` 仍按 Auto 脚本处理。入口可用以下任意一个文件名。

| 文件名 | 内容 |
| --- | --- |
| `entities.age3d.at` | Atom，推荐 |
| `entities.age3d.atom` | Atom |
| `entities.age3d.json5` | JSON5 |
| `entities.age3d.json` | [现有 JSON 格式](../entity_world/entities.age3d.json) |

窗口先查找 `main.at` 所在目录，找不到时再查找 `game.json` 所在的工程根目录。采用 `src/main.at` 布局的工程也可以省略 `game.json`。同一目录出现多个实体清单会报错，未指定实体清单则只运行原场景。引用路径相对清单解析。

可用下面的命令生成离屏截图并验证入口发现逻辑。

```powershell
cargo run --bin age-3d-window -- examples/entity_atom --backend av --postfx --size 960x540 --smoke-frames 24 --smoke-out target/wind.png
cargo test --bin age-3d-window entity_manifest
```
