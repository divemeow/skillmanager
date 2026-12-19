# SkillManager V0.1.8 现状诊断

> 诊断日期：2026-12-19  
> 诊断对象：`%USERPROFILE%\SkillManager` 当前内容（未修改任何既有代码与数据）  
> 方法：只读检查启动脚本、Python 源码、内嵌前端、JSON 数据与目录结构；未运行旧版主程序，避免触发它对 `state.json`、挂载链接和 `catalog.json` 的写操作。

## 1. 当前架构是什么

**结论：纯 Python 标准库本地 HTTP 服务 + 浏览器页面，不是 Electron，也不是 Tauri。**

```
双击 启动.bat（GBK/ANSI，chcp 936）
      │  扫描根目录唯一的 SkillManager_V* 目录
      ▼
SkillManager_V0.1.8\start.bat
      │  顺序探测便携/系统 Python，设置 UTF-8 环境变量
      ▼
python.exe -u app.py
      │  main(): 建/读 JSON 清单 → 修复链接 → 重建挂载状态 → 启动 HTTP 服务
      ▼
ThreadingHTTPServer 127.0.0.1:8777
      │  0.7 秒后 webbrowser.open()
      ▼
系统默认浏览器打开单页应用（HTML/CSS/JS 全部内嵌在 app.py 的 PAGE 字符串中）
      │  fetch 同源 /api/*
      ▼
读写 JSON 文件（catalog.json / packs_meta.json / packs_zh.json / state.json）
并调用 cmd mklink /J 或 PowerShell New-Item 在 8 个智能体目录里建/删目录联接
```

### 代码与资产分布

| 部分 | 位置 | 事实 |
|---|---|---|
| 根启动器 | `启动.bat:1-37` | 37 行；GBK 编码，开头 `chcp 936`；枚举 `SkillManager_V*`，要求唯一，调用其 `start.bat` |
| 版本内启动器 | `SkillManager_V0.1.8/start.bat:1-50` | 顺序探测 7 类 Python 路径；找不到就 `pause`；设置 `PYTHONIOENCODING`/`PYTHONUTF8` 后运行 `app.py` |
| 后端 | `app.py` 1433 行 | 业务装配 + HTTP 路由 + 更新/扫描 + 内嵌前端全部在一个文件里 |
| 核心库 | `core.py` 643 行 | 路径常量、frontmatter 解析、依赖正则、目录联接、挂载状态 |
| 依赖体检 | `deps.py` 445 行 | 手工 + 自动依赖边、外部依赖探测（pip/npm/bin/browser） |
| 建库/更新 | `build_vault.py` 307 行、`meta.py` 90 行、`exclude.py` 53 行 | zip 解压入库、元数据生成、排除表 |
| 数据 | `vault/_packs`、`vault/_zips`、`vault/_disabled` | 当前实测：`_packs` 下 108 个目录 = catalog 内 96 个包 + 12 个 `*.bak` 更新备份；catalog 含 **96 包 / 3257 个 SKILL.md**；`vault` 共 30,137 个文件、约 622.9 MB |
| 元数据 | `catalog.json` 3.08 MB、`packs_meta.json` 96 包、`packs_zh.json` 96 条中文概述、`deps_auto.json` 52 条边、`state.json` | 全部是 JSON 文件；每次 `/api/catalog` 都重新读取并装配 |
| 运行时依赖 | 根 `_deps`（约 4.0 GB / 47,097 文件） | 便携 Python 3.13.14、pip 包、Node、浏览器缓存等；**V1 不需要把它们带进安装包** |

### 本次实测发现的结构性隐患

`SkillManager_V0.1.8` 下的 `vault`、`_deps`、`skills` **不是目录链接，而是空的真实目录**（`os.path.isjunction == False`，0 个条目）；真实数据都在根目录 `vault` 与 `_deps`。旧版 `core.ROOT` 固定为版本目录，`core.VAULT = core.ROOT/vault`，因此：

- 本次没有触发重建，是因为 `catalog.json` 已存在，`main()` 跳过了 `build_vault.build()`，而 catalog 里的绝对路径指向根 `vault`；
- 一旦用户在旧版里点「重新扫描」，`build_vault.build()` 会读写 `SkillManager_V0.1.8/vault`（空目录），与真实库分裂；
- 这正是「版本目录 + 相对根路径 + 绝对路径写进 JSON」耦合的典型故障，V0.1.8 的 `canon_catalog`/`real_path` 只是事后修补。

**V1 决策依据：数据根与程序目录彻底解耦；程序只认显式 workspace，catalog 路径不再落盘为信任源，每次挂载前重新校验。**

## 2. 启动链路中 `启动.bat` 具体做了什么，以及为什么会慢/丑/不可靠

| 步骤 | 位置 | 问题 | 后果 |
|---|---|---|---|
| `chcp 936` + GBK 源码 | `启动.bat:2` | 控制台代码页与 UTF-8 源码/日志混用；在 UTF-8 工具里直接乱码（本次读取即显示 `�������ڱ�Ŀ¼`） | 维护困难、错误信息乱码；`start.bat` 直到 `:29` 才切 65001 |
| 枚举 `SkillManager_V*` | `启动.bat:9-15` | 依赖「根目录只能有一个版本目录」的约定；出现 `.bak`、测试副本或多版本即拒绝启动 | 版本回退/归档一错就起不来 |
| 顺序探测 Python | `start.bat:7-16` | 最多 7 个候选路径；每个候选都真实启动一次 `python.exe -c "import sys"`；其中 `start.bat:13` 硬编码 `%USERPROFILE%\.workbuddy\binaries\python\versions\*` | 便携 Python 缺失时冷启动叠加多次进程创建；换机即失效 |
| 依赖全局 Python/Node | `start.bat:8-11`、根 `README.md:9` | 用户机器上的 Python 版本/位数/编码环境不可控；`_deps` 被设计成运行时目录 | 不可移植；安装包无法自洽 |
| 黑框控制台 | `start.bat:33` 前台运行 `python -u app.py` | 整个生命周期保留一个控制台窗口；关闭窗口等于杀服务，无窗口管理 | 「丑」；误关即中断；无品牌感 |
| 端口固定 | `app.py:35`、`app.py:1413-1420` | 固定 `127.0.0.1:8777`；被占用时打印提示并 `input()` 等回车 | 第二次启动/端口冲突直接失败，还要求用户在黑框里按键 |
| 浏览器冷启动 | `app.py:1424-1425` | `threading.Timer(0.7, webbrowser.open)` 才打开系统默认浏览器 | 冷启动时间取决于浏览器进程与已有窗口；无法计入 800ms 目标；页面在浏览器标签里，容易被误关 |
| 关闭不可靠 | `app.py:1370-1381` | 前端靠 `window.close()` 关标签页，浏览器通常拦截脚本关闭非脚本打开的页面，只能停在提示页让用户手动关 | 退出体验割裂；进程与页面生命周期不同步 |
| 路径硬编码 | `core.py:23-32`、`build_vault.py:15,17` | 8 个智能体目录写死 `%USERPROFILE%\...`；旧 zip 来源写死 `%USERPROFILE%\待启用skill\原始包` | 开源/换用户名即不可用；无法作为产品分发 |
| 权限/UAC | `core.py:310-367` | 代码没有显式请求管理员权限；`mklink /J` 通常不需要 UAC，但失败后回退 PowerShell（冷启动慢、可能被策略拦截），最后 `os.symlink` 在未开开发者模式时会失败 | 不保证 UAC 弹窗，但挂载失败路径长、错误信息是 `rc/out` 原始拼接；静默或难懂 |

**结论：`启动.bat` 不是启动器，而是「一串环境探测 + 进程托孤 + 浏览器唤出」的脆弱约定。V1 必须让用户启动一个带图标的应用可执行文件，进程内完成全部初始化；V1 不使用 Python，因此不需要 sidecar；未来若引入后台 Python，必须走 Tauri `externalBin` 的 `.exe` 机制，禁止 `.bat`/`.cmd` 进入发布链路。**

## 3. 性能瓶颈的候选归因

| 候选原因 | 是否存在 | 证据 | 判断 |
|---|---|---|---|
| 文件扫描在前端或主线程 | 否（旧版扫描在 Python 主线程/HTTP 请求线程） | `app.py:815-825` 的 `/api/refresh` 在全局 `_lock` 内同步执行 `build_vault.build()` + `deps.build_auto(force=True)` + `meta.build()` | 「重新扫描」期间整个 HTTP 服务被锁住，页面所有请求排队，等同 UI 冻结 |
| 启动时全量重扫 | **部分存在** | `app.py:1388-1409`：启动时 `meta.build()` 无条件读取 3 MB catalog + sources + packs_zh 并重写 `packs_meta.json`；`core.reconcile` 遍历 8 个目标目录与 3257 个 skill；`deps.build_auto()` 仅在 `deps_auto.json` 不存在时全量读 3257 个 SKILL.md；`build_vault.build()` 仅在 `catalog.json` 缺失时全量解压/遍历 | 稳态不全量解压，但每次启动都有 O(96×3257) 的装配与磁盘 stat/读链接开销；删掉缓存文件或换机时立即退化为全量 |
| `/api/catalog` 装配复杂度过高 | **是** | `app.py:100-158` 在每次请求/每次开关后都 `load_json(catalog 3 MB)`；`pack_view()`（`app.py:72-97`）对每个包执行 `[s for s in cat["skills"] if s["pack"] == slug]`；外层又对 96 个包各调一次，并额外多次全表推导 `requires_names`、`members`、`usable` → 约 O(P×S)=96×3257≈31 万次 Python 级比较/请求 | 每次 toggle 后前端 `load()` 重新请求全量目录，带来可感知延迟 |
| 列表一次性挂载全部行 | **前端未虚拟化** | `app.py:1079-1088` `renderPacks()` 用 `innerHTML` 一次性拼接全部卡片；`app.py:1021-1028` `load()` 后 `renderList()` 全量重建；当前按「包」展示只有 96 张卡片，尚未到 500+ 行，但代码模式在 500+ 技能列表/搜索结果下必然卡顿 | V1 必须虚拟化包列表与技能列表（3257 行） |
| 经过 HTTP 回环而不是 Rust 直接调用 | **是** | 浏览器 → `http://127.0.0.1:8777` → Python `ThreadingHTTPServer` → JSON；写操作再触发全量 `load()` | 本机回环本身不是最大项，但序列化 3 MB JSON、无缓存装配、全局锁和浏览器网络栈叠加；V1 用 Tauri IPC 直连 Rust 并只返回差分/紧凑 DTO |
| 浏览器/解释器冷启动 | **是** | `start.bat` → Python 解释器 → 导入 `app.py/core/deps/meta/build_vault` → HTTP 服务 → 默认浏览器进程 → 页面解析 71 KB 内嵌 HTML/JS | 与 ≤800ms 目标根本不兼容；V1 由 Tauri 原生窗口 + 已编译 Rust 后端承载 |
| 内嵌单文件页面无代码分割 | **是** | `app.py:830-1385` 一个 HTML 字符串包含全部 CSS/JS | 无路由拆分、无懒加载、无 tree-shaking；V1 用 Vite 构建并设首屏 JS 硬预算 |
| 每次写操作重新全量 `load()` | **是** | `app.py:1241-1247`、`1116-1120`、`1296-1301` 等：toggle 后 `await load()` | 单次开关触发高成本装配 + 全量 DOM 重建；V1 采用乐观/局部更新 + 单包刷新 + pending 状态 |

**性能结论：旧版把「启动、装配、渲染、交互刷新」四个不同量级的工作都做成同步全量路径。V1 的核心指标不能只靠替换 UI 框架，必须同时满足：(a) 启动只读 SQLite 快照，不等待扫描；(b) 扫描在 Rust 后台线程并行执行、按 mtime 增量；(c) 包与技能列表虚拟化；(d) 前端操作局部更新； (e) 首屏 JS 预算与代码分割。**

## 4. 界面问题的具体来源

| 症状 | 证据 | 归因 |
|---|---|---|
| 缺少设计系统 | `app.py:834-840` 只有 15 个 CSS 变量；`1054-1056` 字符串映射状态；样式集中在 991 行内联 `<style>`；卡片/按钮/徽章全是手写类名 | 没有 token 分层（语义色、间距、圆角、阴影、动效、层级 z-index），明暗主题只靠 `prefers-color-scheme`，无用户切换 |
| 原生控件裸奔 | `app.py:996` 裸 `<input type="search">`；`1281` 原生 `<input type="checkbox">`；`1285` 裸 `<textarea>`；`1122/1364-1372` 使用浏览器 `confirm()` 阻塞弹窗 | 无统一组件库；交互风格与页面割裂；无法做 pending/禁用态与键盘可达性统一 |
| 默认滚动条/字体回退 | `app.py:841` 系统字体栈；全文没有 `::-webkit-scrollbar` 或 `scrollbar-color`；滚动容器是 `aside`/`section` 浏览器默认滚动条 | 在 Windows 上出现粗灰滚动条；无统一细滚动条样式 |
| 滚动卡顿的根因 | `app.py:1079-1088` `innerHTML` 全量重建；`app.py:1021-1028` 每次操作 `renderAgents/renderCats/renderList` 全量重绘；`bind()` 每次给全部节点重新绑事件 | 虚拟化缺失 + 全量 DOM 重建 + 每次开关触发一次全量 `load()`；96 包时不明显，3257 技能或 500+ 行时卡顿 |
| 信息架构不支撑「安全审计一目了然」 | 详情弹窗 `app.py:1248-1334` 只展示中文概述、依赖、外部依赖、挂载复选框与更新；不展示脚本清单、权限、SKILL.md 结构或风险发现 | 缺少面向 V1 的「概览 / SKILL.md / 脚本与审计」右栏信息架构 |
| 反馈机制不足 | 仅 `toast()`（`app.py:1016`）；错误多靠 `confirm`/`alert` 式阻断或 textContent 拼接；无统一 pending 态（除按钮 disabled） | V1 需要统一的 pending/success/error 反馈与确认对话框 |
| 弹窗与关闭 | 详情用自绘 `.modal`（`app.py:936-947`），无焦点陷阱/Esc 关闭/ARIA；浏览器标签关闭不可靠 | 缺少可访问的 Dialog 原语 |

**界面结论：旧版有朴素的功能布局和可用的配色，但不存在可扩展的设计系统、可访问的交互原语与性能结构。V1 用 Tailwind 语义 token + Radix 原语（shadcn/ui 风格组件）+ 虚拟化 + 统一反馈，是直接针对上述根因，而不是换皮。**

## 5. 安全与数据风险

| 风险 | 证据 | V1 约束 |
|---|---|---|
| 路径硬编码、数据根与程序目录耦合 | `core.py:12-21,23-32`、`build_vault.py:15-17`、本报告 §1 空目录隐患 | workspace 显式配置；所有技能路径从扫描结果 canonicalize 并校验位于 `<workspace>/vault/_packs` 下；拒绝 `..`、绝对路径字段、符号链接逃逸 |
| 目录联接删除可能误伤真实文件 | `core.py:370-378` 用 `os.rmdir` 只删链接；但 `README.md:119` 警告 `rm -rf` 会穿透 | Rust 侧只对 reparse point 执行 `remove_dir`，且操作前确认链接目标在 vault 内；绝不对真实目录递归删除 |
| 破坏性操作确认不足 | 旧版 `confirm()` 阻塞且样式原生；清除当前智能体等操作无统一幂等语义 | 自定义 Dialog 二次确认；disable/clear 幂等；批量操作逐项报告结果；错误不静默丢弃 |
| 前端直接与 HTTP 后端通信、localhost 端口可被本机其他页面触达 | `app.py:1413` 绑定 127.0.0.1 但任何本机网页可尝试跨域/表单请求；`/api/shutdown`、`/api/refresh` 等无令牌 | Tauri IPC 命令白名单 + capability 最小权限；不监听任何端口；不暴露 HTTP API |
| 敏感数据落盘 | 旧版只把 `skm_ag` 放 localStorage（`app.py:1012`），尚未存 API Key；但 `packs_zh.json`/`state.json` 明文可写 | V1 不在 localStorage 放任何密钥；V1 不收集凭据；未来密钥只走系统密钥链；数据库位于应用数据目录 |
| 更新下载解压路径穿越 | `build_vault.py:51-72` 已有校验，但更新逻辑与大量网络代码混在主进程 | V1.0.0 不内置网络下载/解压（见 SPEC 非目标），减少攻击面；外链仅允许 http/https 并交给系统浏览器 |
| 依赖脚本被执行 | 旧版不执行技能脚本；只静态解析 `pip install`/`npm install` 等文本 | V1 不执行任何技能脚本，只读展示脚本清单与启发式审计；脚本路径严格限定在包根内 |

## 6. 诊断结论 → 架构决策 → SPEC 条款

| 编号 | 诊断结论 | 架构决策 | 对应 SPEC 条款 |
|---|---|---|---|
| D1 | bat → Python → 浏览器链路把启动时间交给多进程与浏览器，且黑框/端口/关闭都不可靠 | Tauri 2 原生壳 + 编译型 Rust 后端；发布物为 `.exe` 安装器与便携 `.exe`；V1 无 Python，无 sidecar；生产包禁止 `.bat` 链路 | SPEC §2 目标、§3 非目标、§4.1 启动架构、§9.1 发布形态 |
| D2 | 启动时同步重读 JSON、O(P×S) 装配、全局锁 | SQLite（WAL）+ FTS5 作为唯一运行时索引；启动只读快照；后台 rayon + ignore 并行扫描；mtime 指纹增量；watcher 触发增量；事件推送进度 | SPEC §4.3 数据与扫描、§5 性能指标、§8 验收命令 |
| D3 | 数据路径写死且版本目录与库耦合 | workspace 显式配置（环境变量 / 应用配置 / 首次选择），数据根下只认 `vault/_packs`；程序目录只读；首次迁移导入旧 JSON 元数据但不依赖旧程序运行 | SPEC §4.2 Workspace 契约、§7 安全约束 |
| D4 | 列表无虚拟化、全量重渲染、原生控件 | React 19 + TypeScript + Vite + Zustand + Tailwind 语义 token + shadcn/ui 风格 Radix 原语 + `@tanstack/react-virtual`；包与技能双视图；自定义确认/Toast/骨架屏；首屏 JS 预算 | SPEC §6 界面约束、§5.3 前端性能 |
| D5 | 挂载用 shell 回退、错误难懂、可能误操作 | Rust 统一挂载引擎：Windows junction（隐藏窗口创建），目标/源路径 canonicalize 白名单校验；占用不覆盖；幂等；失败回滚；只删自有链接 | SPEC §4.4 挂载契约、§7 安全约束 |
| D6 | 旧版只展示概述，不展示脚本/权限/风险 | 新增只读安全审计：frontmatter 结构化、脚本清单与可执行属性、启发式规则发现、包/技能风险等级；明确「启发式、不执行」 | SPEC §4.5 审计契约、§6.3 右栏信息架构 |
| D7 | 旧版更新/解压/体检与主进程强耦合，V1 时间盒内先稳固核心闭环 | V1.0.0 明确非目标：在线更新下载、zip 入库、外部运行时依赖体检、语义检索、技能脚本执行；旧 V0.1.8 保留可回退 | SPEC §3 非目标、§10 风险与迁移 |
| D8 | 源码、脚本、数据全混在一起，缺开源治理 | 根目录作为 V1 仓库；旧版本目录/大资产全部 `.gitignore`；MIT + README + AGENTS + CONTRIBUTING + CODE_OF_CONDUCT + Issue/PR 模板 + CI + `.github/rulesets/` 文件化规则集 + 版本三处一致 + Git tag | SPEC §9 开源就绪、§11 清单 |

## 7. 诊断结论（一句话版）

旧版的问题不是「Python 不够快」，而是**启动链路依赖外部环境、状态装配每次全量、数据路径与版本目录耦合、交互层没有虚拟化与设计系统**；因此 V1 是一次边界重画：**Tauri 壳 + Rust 单一安全边界 + SQLite 快照 + 后台增量扫描 + 虚拟化双栏工作台**，而不是给旧页面套一层新皮肤。
