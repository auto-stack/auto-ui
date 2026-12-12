# 检查式桌面客户端的响应与文本类型

适用范围为 AutoUI 的 ACE 桌面桥、生成客户端以及 AV 进程内后端。依据为 PLAN-1134 的单次等待合同与 AutoLang PLAN-1337 V-03、V-04、V-06。

## HTTP 往返

生成客户端把服务端的直接返回值、`~T`、`Future<T>` 统一为一层异步结果。客户端每次调用只需一次 `.wait`。对于已检查的可选记录响应，服务端只执行一次实际调用。存在值时按已声明的字段构造 JSON 对象，缺失值返回 JSON `null`。客户端按相同的响应类型解码。普通响应的接线保持原样。

回归见 `ui::ace_back_api::tests::checked_optional_client_compiles_and_waits_once`。真实 PATCH 先返回缺失值，再返回带有 id 8 的记录。轮询至处理器完成，累计值为 9。HTTP 返回之前的初始状态不能当作最终读数。

## 组件与源码

先挂载再派发。未挂载实例须具名拒绝。含项目内依赖的应用从项目入口装载，避免丢失 BooksStore 等共享声明。已有共享记录保留自身标识，独立合成样本仍须能推导记录。

`normalize_owned_text_lists` 仅在词法边界匹配时把连续的 `List<str>` 统一到拥有所有权的文本元素。保留注释、字符串、转义引号和带前缀的标识符，重复执行结果不变。回归见 `ui::ace_source_prep`。

Vue 主题观察器在显式声明 dark_mode 时读响应式值，缺字段时从对应根元素取得模式。两条路径均须保持容器隔离。回归见 `vue_theme_container`。
