# SkillManager

**本地 AI Agent 技能的桌面管理器。** 一个原生窗口管理 `vault/_packs` 里的顶层「技能」，按一条目录联接把整个技能（含内部全部「子技能」）挂载到多个智能体目标，同时提供只读探查、运行环境依赖探测、分类与资料编辑、安装/更新与启发式安全审计。

- 原生桌面应用（Tauri 2 + Rust + React 19），双击即用，不需要 `启动.bat`、Python 或浏览器
- 顶层「技能」/ 内部「子技能」：96 个技能 / 3,257 个子技能的真实规模下，列表只展示顶层技能，子技能按目录树折叠展开
- **所有生成物都在安装目录的 `data/` 中**（数据库、设置、WebView 数据、更新下载、旧数据备份），不写用户目录
- 顶栏可同时多选多个智能体目标，一次把技能挂到所选全部目标；遇到内置或已有同名技能自动跳过并提示
- 不捆绑 Python / Node 运行时：优先探测本机已有依赖（包括旧版 `_deps/`），缺失时给出官方安装指引
- 支持从文件夹 / ZIP 安装技能、按官方 GitHub 来源检查/更新技能、应用自更新（默认关闭，空闲时检查）
- 许可证：[MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE)（SPDX: `MIT OR Apache-2.0`） · 平台：Windows 10/11 x64 · 版本：`1.1.0`
- GitHub 仓库：<https://github.com/Dn8U6blymm/skillmanager>
- **AI 辅助声明**：本项目代码由 AI 辅助生成（DeepSeek V4.1 Flash 1214 + Claude 客户端 / Claude Code），并经维护者审阅、测试与验证；详见文末「AI 辅助声明」。

![SkillManager V1.1.0 主界面：顶栏多选挂载目标、左侧虚拟化技能列表、右侧概览与依赖卡片](docs/screenshots/app.png)

## 为什么重写

旧版（V0.1.8）是 `启动.bat → Python 标准库 HTTP 服务 → 默认浏览器`：启动依赖本机 Python、固定端口、黑框、浏览器标签关闭不可靠，并且每次请求都全量装配 JSON。完整的证据与归因见 [`DIAGNOSIS.md`](DIAGNOSIS.md)，V1 的每条硬约束见 [`SPEC.md`](SPEC.md)，V1.1.0 的增量规格见 `SPEC.md §13`。

## Quickstart

### 直接使用（发布产物，推荐 NSIS 安装器）

从 GitHub Releases（或本地 `release/`）获取任一形态：

| 产物 | 说明 |
|---|---|
| `SkillManager_1.1.0_x64-setup.exe`（推荐） | NSIS 安装器，可安装到自定义目录（如 `D:\APP\SkillManager`），自动包含运行所需文件 |
| `SkillManager_1.1.0_x64-portable.zip` | 便携版「散文件」目录：解压到任意目录，双击 `skillmanager.exe` 即可，**每次启动不会自解压** |

> 便携 zip 由 GNU 工具链构建时包含 `skillmanager.exe` + `WebView2Loader.dll` + `README-PORTABLE.txt` 三个散文件，exe 与 DLL 必须放在同一目录（`SHA256SUMS.txt` 一并校验）；MSVC 工具链构建静态链接 loader，目录中只有 exe 与说明。两次启动之间不会产生临时解压目录。推荐优先使用 NSIS 安装器；升级安装会保留安装目录下的 `data/`。

**数据与安装目录（V1.1.0 起）**

- 应用数据目录默认是 **`<exe_dir>/data/`**（`SKILLMANAGER_DATA_DIR` 仅用于测试隔离）：
  - `skillmanager.db`（SQLite WAL + FTS5）
  - `webview/`（WebView2 用户数据目录，经 `WebviewWindowBuilder::data_directory` 重定向）
  - `updates/`（应用自更新下载的安装包）
  - `legacy-appdata/`（迁移旧数据时的完整备份）
- 首次启动若 `<data_dir>/skillmanager.db` 不存在，而旧位置 `%APPDATA%\io.skillmanager.desktop\`（或 `%LOCALAPPDATA%` 同名目录）存在 `skillmanager.db`，会先把旧目录完整复制到 `<data_dir>/legacy-appdata/`，再把数据库（及 `-wal`/`-shm`）复制到 `<data_dir>/`，成功后移除旧目录；失败只告警、绝不丢数据。V1.0 的 `user_version=1` 数据库会在首次打开时原地升级到 `user_version=2`（新增分类来源、适用标签、依赖来源、`pack_updates` 表，并按新 13 类体系重新分类，96 条中文概述原样保留）。
- 技能更新备份写入 `<workspace>/_archive/pack-backups/<slug>-<时间戳>/`，同样不写入用户目录。

首次启动会自动按以下顺序寻找技能库（workspace），不需要手动运行任何脚本：

1. 环境变量 `SKILLMANAGER_HOME`（绝对路径，包含 `vault/_packs`）；
2. 上次选择的目录（保存在 SQLite）；
3. 便携版 exe 同目录（若存在 `vault/_packs`）；
4. `%USERPROFILE%\SkillManager`；
5. 都没有时进入引导页，选择包含 `vault/_packs` 的目录。

技能内容位于 `<workspace>/vault/_packs/<slug>/…/SKILL.md`：`<slug>` 目录是顶层「技能」，其内部任意层级的 `SKILL.md` 是「子技能」。挂载时每个目标只创建一条顶层目录联接 `<目标目录>/<slug>` → `vault/_packs/<slug>`，不再为子技能逐个建链；旧的 V1.0 子技能链接会在启动校准（`reconcile_mounts`）时自动收敛为一条顶层联接并清理旧自有链接。

如需覆盖默认智能体目录，可在**应用数据目录**（`<exe_dir>/data/agents.json`）放置 `agents.json`（只列出要覆盖或新增的目标；路径必须是绝对路径）：

```json
[
  { "id": "workbuddy", "label": "WorkBuddy", "path": "D:\\Agents\\workbuddy\\skills" },
  { "id": "claude", "label": "Claude Code", "path": "D:\\Agents\\claude\\skills" }
]
```

> Windows 10 需要 WebView2 Runtime；安装器已内嵌引导程序（`embedBootstrapper`），Windows 11 通常已自带。V1.1.0 安装包未做代码签名，SmartScreen 可能提示「未知发布者」，请核对外置 `SHA256SUMS.txt`。

### 从源码运行

前置：Windows 10/11 x64、Node.js ≥ 20、Rust stable（Tauri 2 需要 MSVC 生成工具与 WebView2；详见 [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)）。

```powershell
npm ci
npm run tauri dev
```

只想预览界面（不启动 Tauri，加载 520 条 Mock 数据）：

```powershell
npm run dev   # http://127.0.0.1:1420
```

## 功能（V1.1.0）

### 多目标挂载与设置

- **顶栏目标栏**：标题栏下方右侧显示当前可见的智能体芯片（默认显示本机目录存在的目标，如未安装 Kimi 就不显示），点击可**多选**；至少保留 1 个选中目标。左侧显示挂载摘要与「探查内置技能」入口。
- **多选语义**：列表行开关 = 挂载到全部所选目标（部分挂载显示琥珀色「部分 k/N」与半选视觉，点击补齐剩余目标）；批量操作栏对所选目标集合生效，撤下确认文案列出目标名称。
- **8 个内置目标**：通用 `.agents`、dsh、豆包、WorkBuddy、Claude Code、Codex、ZCode、Kimi；详情页始终列出全部 8 个目标的独立开关，顶栏隐藏的目标会标注「已隐藏」。支持 `agents.json` 覆盖目录与新增目标。
- **设置界面**（标题栏齿轮）：挂载目标显隐（「仅显示已存在目录的目标」）、按目标清空挂载、workspace 显示与切换、只读数据目录与迁移说明、明/暗/跟随系统主题、按新规则重新分类全部技能、批量扫描技能更新、应用更新。偏好保存在 SQLite `meta.prefs`。
- **依赖跟随与单目录挂载**：启用带硬依赖的技能时自动一起启用（如 `grill-me → _companions`），失败回滚本次新建的联接；撤下不误删共享依赖；每个顶层技能在目标目录中只有一条目录联接。

### 只读探查与内置/重复检测

- **探查内置技能**：只读查看各智能体内置（如 Codex `.system/**`）、插件缓存（`~/.claude/plugins/cache`、`~/.zcode/cli/plugins/cache`）与已有目录（含 `~/.workbuddy/connectors/skills`）中的 `SKILL.md`；同时标记本软件挂载的 `managed` 链接。后端对读取路径做 `canonicalize` + 允许根前缀校验，单文件上限 1 MiB；**不存在任何修改/删除内置技能的命令**。
- **挂载前重复检测**：目标已有同名内置/插件/已有技能时跳过、不创建链接、不写 `mounts`：内容 SHA-256 一致 → `builtin_identical` / `existing_identical`；同名但内容不同 → `builtin_conflict` / `existing_conflict`。前端弹出信息对话框逐条列出目标、已有类型、路径与原因。依赖闭包中若某依赖被内置满足则视为已满足。

### 运行环境依赖（不捆绑运行时）

- **优先探测本机**：`bin`（PATH + PATHEXT + 常见位置 + `<workspace>/_deps/{bin,node,npm,python/Scripts,tex/bin/windows}` + `%APPDATA%/npm` + `~/.bun/bin`）；`pip`（依次尝试 `python`、`py -3`、`python3`、系统 Python 与 `<workspace>/_deps/runtime/python.exe`，用 `importlib.metadata` 查询版本与位置）；`py` 版本；`browser`（系统 Chrome/Edge 与 `<workspace>/_deps/browsers`）；`acct` 恒为「需配置」。进程内缓存 60 秒，只在请求详情时运行，绝不阻塞启动。
- **明确指引**：内置人工核验注册表（移植自 V0.1.8 `deps.py::EXT`）提供官方 `pip install` / `npm install -g` 命令与 PyPI / 官网 / 文档链接；缺失项可一键复制安装命令或经系统浏览器打开官方安装页；正文里提到的 `pip install` / `npm install -g` 作为「文中提及」提示，不标红为必需。**应用不会自动安装依赖、不修改 PATH/注册表，也不随包分发 Python/Node。**

### 分类、适用标签、资料编辑与 AI 提示词

- **13 类新分类体系**：文档办公、科研学术、软件开发、前端设计、图表可视化、视频媒体、浏览器自动化、搜索调研、写作内容、营销增长、云与安全、效率方法、综合合集。内置 96 个既有技能的显式映射 + 关键词规则；`category_source = auto|manual`，手动分类不会被扫描覆盖。
- **适用智能体 / 模型标签**：`suitable_agents` / `suitable_models` 自动识别并在列表与概览展示（如 `codex`、`claude-code`、`gpt`、`claude`、`通用`）；可手动编辑。
- **编辑技能资料**：分类下拉、适用智能体/模型标签增删、技能依赖编辑（目标技能 + 硬/软依赖 + 原因 + 删除/添加）；保存后标记手动维护并整体替换依赖。
- **新安装技能默认没有中文概述**：概览显示空概述占位，可手动补全（≤2000 字）或点击「复制 AI 补全提示词」——提示词包含技能名、描述、子技能摘要与 ≤6000 字 `SKILL.md` 片段，要求输出中文概述/分类/适用标签/依赖建议的 JSON；安全面板提供「复制 AI 安全复核提示词」。仅写入剪贴板，**不内置 API Key，不会自动向任何外部服务发送技能内容**。

### 安装、更新与自更新

- **安装技能**（标题栏按钮）：支持本地文件夹或 ZIP 压缩包，面向普通用户提供系统选择框；ZIP 只读解析，拒绝绝对路径/`..`/盘符（防 zip-slip），限制 ≤200 MB / ≤20,000 文件并跳过 `.git`、`node_modules`、`__MACOSX`、`.DS_Store`；在 `vault/_staging/` 中准备后原子 `rename` 到 `vault/_packs/<slug>`；同名目录存在则 `CONFLICT` 不覆盖；新技能默认无概述、可指定名称与分类。
- **技能更新**：详情「来源与更新」卡片显示仓库、分支、版本、最近检查状态；「检查更新」通过 GitHub 原子订阅（`commits/<branch>.atom`）取最新提交 SHA 判断基线/可更新；「更新到最新」先确认，下载 codeload zip 到 `vault/_staging/` 校验后把旧目录备份到 `<workspace>/_archive/pack-backups/` 再替换、重扫并恢复挂载；设置页可后台批量扫描全部官方来源技能（事件推送进度）。
- **应用自更新**（默认全部关闭）：设置中填写更新源仓库 `owner/repo`；「启动后空闲时自动检查更新」默认 **关**，间隔可选每次启动/1/3/7/14/30 天；「发现新版本后自动下载安装包」默认 **关**。自动检查只在 UI 就绪并空闲 5 秒后由前端触发，后端不阻塞启动；断网/限流/无 Release 静默记录并显示可读状态。下载资产仅允许 `https://` 且 host ∈ {github.com, objects.githubusercontent.com, api.github.com}，保存到 `<data_dir>/updates/`；安装仅在确认后启动隐藏 PowerShell 助手，等待当前 PID 退出后把 `.exe` 安装器静默装到当前目录并保留 `data/`。

### 工作台

- **左侧虚拟化列表**：只展示顶层技能（500+ 行仅挂载可见窗口，行内显示子技能数、分类、适用模型、挂载目标头像、开关/部分挂载状态、「可更新」徽章）；支持搜索（FTS5 trigram + 短词 LIKE 回退）、分类筛选与状态筛选（全部 / 已挂载 / 有风险）；勾选后底部浮出批量挂载/撤下操作栏；破坏性操作走自定义确认对话框（无 `alert/confirm/prompt`）。
- **右栏三标签**：
  - **概览**：中文概述（可编辑/复制 AI 补全提示词）、元数据与适用标签、全部 8 个智能体的挂载开关、技能依赖（自动/手动来源，编辑入口）、运行环境依赖卡片（已具备/未找到/需配置、安装命令复制、官方安装页）、来源与更新卡片。
  - **SKILL.md**：子技能**目录树**按 `rel_dir` 折叠展示（默认只显示第一层节点，文件夹显示子技能数量，搜索时保留祖先并自动展开）、frontmatter 卡片、文档结构、安全渲染的 Markdown 正文（不执行 HTML/图片/危险链接）。
  - **脚本与审计**：脚本清单（扩展名、可执行权限、shebang、风险）、8 条启发式规则发现（规则、文件:行、脱敏摘录、严重度计数）与「复制 AI 安全复核提示词」。
- **后台扫描与监听**：Rust 端 `rayon` 按包并行 + `ignore` 遍历；mtime/size 指纹增量；`notify` 监听 `vault/_packs` 自动重扫；扫描进度经 Tauri 事件推送，不阻塞 UI。

## 技术栈

| 层 | 选型 |
|---|---|
| 桌面壳 | Tauri 2（无边框自绘标题栏、单实例、`dialog` 目录选择、`opener` 外链；主窗口在 `setup` 中编程创建并重定向 WebView2 数据目录） |
| 前端 | React 19、TypeScript 5.7、Vite 6、Zustand 5、Tailwind CSS 4、Radix 原语（shadcn/ui 风格）、`@tanstack/react-virtual`、lucide-react |
| 后端 | Rust（edition 2021）、`rusqlite`（bundled SQLite，WAL + FTS5 trigram）、`rayon`、`ignore`、`notify`、`serde_yaml`、`regex`、`sha2`、`zip`、`ureq` + `rustls`（仅更新检查/下载，带超时）、`windows-sys` |
| 测试/基准 | Vitest + Testing Library + jsdom；Rust 单元/集成测试（66 项 + 2 项 ignored 基准）；`playwright-core` 驱动 Edge/Chromium 做 UI 基准与真实 `.exe` E2E |

### 数据流

```
用户打开 .exe（exe 同目录 data/，首次把旧 AppData DB 迁移到 data/legacy-appdata/ 后复制到 data/）
  └─ Rust setup：解析 workspace → 打开 SQLite（V1 库原地升级到 schema v2）
       → 只读导入旧版元数据（仅空库；也识别 _archive/legacy-v0.1.8/SkillManager_V*/）
       → 校准挂载（磁盘 → mounts 表）→ 创建主窗口（data/webview）→ 启动 watcher + 后台增量扫描
  └─ 前端 bootstrap（SQLite 快照 + prefs）→ 渲染虚拟化列表 → 选中首个技能加载详情（含依赖探测）→ 两帧后 report_ui_ready
交互
  ├─ 读：list_packs / get_pack_detail / get_skill_document / probe_agents / get_probed_skill_document
  │      / check_skill_update / check_app_update / maybe_auto_update（UI 就绪空闲 5 秒后）
  └─ 写：set_pack_enabled / batch_set_enabled / clear_agent / update_summary / update_skill_profile
         / update_prefs / install_skill / update_skill / download_app_update / install_app_update
         └─ Rust 校验路径/名称 → Win32 junction（失败才隐藏回退 mklink）→ 更新 SQLite → 局部刷新 UI
```

## 性能与验收（本机实测，2026-12-20）

参考机：Windows 11 Pro x64，本仓库工作区（96 个真实顶层技能 / 3,257 个 `SKILL.md` / vault 约 623 MB）。测量命令与定义见 [`SPEC.md §5`](SPEC.md) 与 `§13.11`。

| 指标 | 目标 | 实测 |
|---|---|---|
| 首屏 JS（静态入口 + 预加载 chunk，gzip） | ≤ 250 KB | **167.2 KiB**（171,217 bytes） |
| 代码分割 | 重型面板懒加载、生产包无 Mock | 5 个懒加载 chunk：`SkillDocPanel`、`SecurityPanel`、`SettingsDialog`、`ProbePanel`、`ImportSkillDialog`；生产包无 `mock-*` |
| 520 行虚拟列表挂载 DOM 行数 | ≤ 40 | **22**（初始 13、滚动峰值 22；折叠子技能树 1 行） |
| 520 行连续滚动帧率（Chromium headless，3s） | ≥ 55 fps | **59.0 fps**（p95 帧间隔 16.8 ms；长任务计数 0） |
| 首次全量扫描（合成 500 技能 / 1,000 子技能） | ≤ 3.0 s | **295 ms** |
| 无变化增量扫描（合成 500 技能） | ≤ 500 ms | **227 ms**（updated_packs=0） |
| 真实库首次全量扫描（96 技能 / 3,257 子技能） | 记录基线，≤ 8 s | **2,412 ms**（后台执行，不阻塞界面） |
| 真实库无变化增量扫描 | ≤ 800 ms | **678 ms**（updated_packs=0） |
| 冷启动到主窗口可交互（缓存态，5 次中位数，data 位于 exe 同目录） | ≤ 800 ms | **511.5 ms**（最大 517.5 ms；墙钟中位数 538.6 ms） |
| 首次启动（空库导入旧元数据并触发首扫，不计入冷启动） | — | 约 1.3–2.0 s 进入可交互（含首次依赖探测） |

> 完整命令与输出见下方「验收记录」；所有数字以可复现命令为准，不用营销性描述替代测量。

## 安全模型与审计免责声明

- **Rust 是唯一安全边界**：前端只提交 `slug` / `agent_id` / `agent_ids` / `skill_id` / `summary` / 配置字段；文件路径全部由后端从数据库与配置推导并校验。
- **挂载安全**：`canonicalize` + `vault/_packs` 前缀检查；名称禁止路径分隔符、保留设备名与 shell 元字符；真实目录/外来链接一律 `CONFLICT`，内置/已有同名技能跳过不覆盖；失败回滚本次操作；`mounts` 表以磁盘为准。
- **只读探查**：探查只返回允许根（目标目录、`.system`、受控插件/连接器根）内的 `SKILL.md`；`get_probed_skill_document` 再次 canonicalize 并校验前缀，越界/外部链接返回 `PATH_ESCAPE`；不存在修改或删除内置技能的命令。
- **安装与更新输入校验**：ZIP 只读解析拒绝绝对路径、`..` 与盘符组件（zip-slip），限制体积与文件数；技能更新先备份再替换、失败回滚；应用更新仅允许下载白名单域名上的 `.exe/.zip`、安全文件名、≤300 MB，自动安装只接受 `<data_dir>/updates/` 内且扩展名为 `.exe` 的文件。
- **只读技能、不执行脚本**：V1 不提供技能脚本执行入口、终端或文件写入；`SKILL.md` 用安全 Markdown 渲染器输出 React 节点，不注入原始 HTML，不加载远程图片。
- **网络边界**：不监听任何端口。联网仅发生在：用户点击检查更新/更新技能/自动检查开关开启且空闲 5 秒后（GitHub Atom 提交订阅、GitHub Releases API、codeload zip 下载），以及用户点击「打开官方仓库/安装页/Release 页面」后交给系统浏览器。应用不会自动上传技能内容或任何本地数据；AI 提示词只复制到剪贴板。
- **数据本地化**：数据库、设置、WebView 数据、更新包都在安装目录 `data/`；`localStorage` 仅保存 `sm.theme`；不收集 API Key/凭据。
- **启发式审计不是安全保证**：8 条规则（远程管道执行、动态代码执行、破坏性文件操作、硬编码密钥、凭据访问、指令覆盖话术、混淆载荷、网络访问）是离线文本匹配，可能误报或漏报，**不自动阻断**任何操作。请结合原文、脚本与「AI 安全复核提示词」人工复核。
- 发现漏洞请不要公开提交可利用细节，见 [`SECURITY.md`](SECURITY.md)。

## 平台支持

- **V1.1.0 官方支持**：Windows 10/11 x64。
- Rust 代码为 Unix 保留了符号链接分支以维持可编译性，但 macOS / Linux 未做构建与验收，不在 V1 承诺范围内。

## 从源码构建发布产物

```powershell
npm ci
npm run verify:web
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri build
npm run package:portable
npm run verify:release
```

产物位置：

- `src-tauri/target/release/skillmanager.exe`
- `src-tauri/target/release/bundle/nsis/SkillManager_1.1.0_x64-setup.exe`
- `release/portable/SkillManager_1.1.0_x64-portable.zip`（解压得到 `skillmanager.exe` + `WebView2Loader.dll` + `README-PORTABLE.txt` 三个散文件）与 `release/portable/SHA256SUMS.txt`

> 发布构建可通过编译期环境变量 `SKILLMANAGER_UPDATE_REPO` 写入应用默认更新源（GitHub Actions 使用 `${{ github.repository }}`）；当前仓库发布的 Windows 构建默认指向 `Dn8U6blymm/skillmanager`，用户仍可在「设置 → 应用更新」中修改。

冷启动、真实应用 E2E 与 UI 基准：

```powershell
node scripts/measure-startup.mjs --runs 5 --exe "src-tauri\target\release\skillmanager.exe"
npm run e2e:real          # 把真实 exe 复制到隔离安装目录，验证默认 <exe_dir>/data、多选挂载、去重、探查、依赖、树折叠、设置与截图
npm run bench:ui
```

`measure-startup.mjs` 默认先做 1 次预热（构建缓存库，禁用旧 AppData 迁移以免误动开发者数据），再测 5 次缓存态冷启动；`e2e:real` 把构建出的 exe（或 `--exe` 指定的便携/安装版 exe）复制到临时安装目录，**不设置 `SKILLMANAGER_DATA_DIR`** 以验证默认的 `<exe_dir>/data` 布局，通过隔离的 `data/agents.json` 把 8 个智能体目标指向临时目录，不接触本机真实的智能体目录或旧 AppData 数据库。

## 验收记录（2026-12-20，本机实测）

**环境**：Windows 11 Pro x64（10.0.26300）；Node v24.22.2 / npm 11.19.1；Rust 1.100.1 `x86_64-pc-windows-gnu` + MinGW-w64 GCC 14.2（本机原无 Rust/MSVC，工具链安装在用户目录；CI 使用 `windows-latest` 的 MSVC 工具链）。真实库：96 个顶层技能 / 3,257 个 `SKILL.md`。

### 1. 前端与产物审计（`npm run verify:web`）

```text
eslint . --max-warnings=0                     # 0 problems
tsc --noEmit                                  # 0 errors
vitest run                                    # Test Files 5 passed (5), Tests 30 passed (30)
vite build                                    # 1701 modules transformed
BUNDLE_BUDGET_OK initial_gzip_bytes=171217 limit_bytes=256000 dynamic_chunks=5
NO_BAT_LAUNCH_CHAIN dist_files=14 bundle_mode=tauri-csp-strict
```

### 2. Rust 后端（`cargo fmt --check` / `cargo clippy --all-targets -- -D warnings` / `cargo test`）

```text
clippy: Finished (0 warnings, -D warnings)
test result: ok. 66 passed; 0 failed; 2 ignored (bench_scan_500, bench_real_scan)
```

覆盖：v1→v2 schema 迁移（含按 V1 建表后的原地升级）、单目录挂载与旧子技能链接清理、内置/同名重复跳过（内容一致与内容冲突）、依赖探测（`_deps` 路径优先与缺失状态）、分类器 13 类、资料与依赖手动编辑持久化、zip 导入与 zip-slip 拒绝、多目标批量挂载、偏好与 AppData 迁移、版本比较与更新资产选择。

### 3. 扫描基准（release）

```text
# cargo test --release bench_scan_500 -- --ignored --nocapture
full_scan_ms=295 incremental_ms=227 total_packs=500 total_skills=1000 updated_packs=0

# SKILLMANAGER_BENCH_PACKS=<workspace>/vault/_packs cargo test --release bench_real_scan -- --ignored --nocapture
real_full_scan_ms=2412 real_incremental_ms=678 total_packs=96 total_skills=3257 updated_packs=0
```

### 4. 冷启动（`node scripts/measure-startup.mjs --runs 5 --exe src-tauri/target/release/skillmanager.exe`）

```text
warmup#1 ready_ms=539.7 wall_ms=560.0 bootstrap_ms=143.5
run#1 ready_ms=511.5 wall_ms=546.0 bootstrap_ms=81.5 first_frame_ms=234.9
run#2 ready_ms=505.7 wall_ms=529.7 bootstrap_ms=135.1 first_frame_ms=238.3
run#3 ready_ms=517.5 wall_ms=544.6 bootstrap_ms=141.1 first_frame_ms=234.7
run#4 ready_ms=514.8 wall_ms=538.6 bootstrap_ms=145.2 first_frame_ms=244.1
run#5 ready_ms=506.2 wall_ms=531.4 bootstrap_ms=138.1 first_frame_ms=238.0
COLD_START_OK median_ready_ms=511.5 max_ready_ms=517.5 runs=5
```

### 5. UI 基准（`npm run bench:ui`，Chromium headless，520 条 Mock 技能）

```text
initial: rows=13, spacerHeight=60320 (520 行)
scroll: avgFps=59.0, p95FrameMs=16.8, maxRows=22, longTasks=0 (timer-lag>100ms)
tree_view: rows=1, collapsedHint=true (子技能目录默认折叠)
UI_BENCH_OK rows_mounted_max=22 avg_fps=59.0 p95_frame_ms=16.8 long_tasks=0 (timer-lag>100ms) tree_rows=1
```

### 6. 发布产物与真实 `.exe` E2E

```text
# npm run tauri build && npm run package:portable && npm run verify:release
skillmanager.exe                          11,992,064 bytes
SkillManager_1.1.0_x64-setup.exe          6,089,871 bytes (NSIS，自动包含 WebView2Loader.dll)
SkillManager_1.1.0_x64-portable.zip       5,385,740 bytes (exe + WebView2Loader.dll + README-PORTABLE.txt)
RELEASE_CHAIN_OK version=1.1.0 ... dynamic_webview2_loader=true installer=...\SkillManager_1.1.0_x64-setup.exe
```

- **便携 zip 散文件目录**：解压后仅含 `skillmanager.exe`、`WebView2Loader.dll`、`README-PORTABLE.txt`（无 `.bat`、Python、Node，非自解压），对其 `skillmanager.exe` 运行 `node scripts/e2e-real.mjs --exe ...` → `E2E_REAL_OK`。
- **NSIS 安装器**：`/S /D=...` 静默安装到隔离目录，产物含 `skillmanager.exe`、`WebView2Loader.dll`、`uninstall.exe`；对安装后的 exe 运行同一 E2E → `E2E_REAL_OK`，随后静默卸载清理。
- **E2E 实测项（`npm run e2e:real`，真实 exe + WebView2 CDP，不接触真实智能体目录）**：
  - 把 exe 复制到隔离安装目录、不设置 `SKILLMANAGER_DATA_DIR`：验证数据库生成于 `<exe_dir>/data/skillmanager.db`、`data/webview/` 存在、未触发旧 AppData 迁移；
  - 顶栏显示 `96 技能 · 3,257 子技能`、多选目标栏与「探查内置技能」入口；
  - `docx` 详情依赖卡片显示 `python-docx` **已具备**（来自旧 `_deps/runtime/python.exe`），并输出 README 截图；
  - 多选 Claude Code + WorkBuddy 后一次开关把 `xlsx` 同时挂到两个隔离目标，每个目标目录只有一条顶层目录联接且可读取 `SKILL.md`；撤下后两目录恢复原状、源目录完好；
  - Claude 已有同名 `docx` 目录（内容不同）时挂载被跳过并弹出信息对话框（`existing_conflict`），真实目录与标记文件未被改动；Codex 内置 `.system/skill-creator`（内容一致）被跳过（`builtin_identical`），内置目录未被改动且未在目标根目录建重复联接；
  - 探查面板只读列出 Codex `.system` 的 `imagegen` 等内置技能并渲染只读 `SKILL.md`；
  - 对 1,262 个子技能的 `auto-empirical-research-skills`，子技能树默认折叠（仅 3 个第一层节点），点击 `skills` 文件夹后才出现深层节点；
  - 设置页显示安装目录 `data` 路径；关闭 Kimi 的「在顶栏显示」后顶栏 Kimi 芯片消失。
- **真实旧数据迁移验证**：复制本机旧 `%APPDATA%\io.skillmanager.desktop\skillmanager.db`（`user_version=1`，96 技能 / 3,257 子技能）到隔离数据目录并用真实 exe 启动：自动升级为 `user_version=2`，新增列与 `pack_updates` 表就位，96 条中文概述全部保留，全部分类迁入 13 类新体系（如 5 个文档办公、11 个科研学术…），96 行标记 `category_source=auto` 并生成适用标签；界面正常渲染旧概述与新卡片。
- **旧数据只读**：对归档的 `_archive/legacy-v0.1.8/SkillManager_V0.1.8/` 中旧 JSON 元数据只做只读导入，不写回任何旧文件。
- **README 截图**：`docs/screenshots/app.png` 由真实 `skillmanager.exe`（非 Mock）渲染后经 WebView2 CDP 截图（2040×1290，150% DPI）。

## 从 V0.1.8 / V1.0.0 迁移

1. 旧版文件已归档到 [`_archive/legacy-v0.1.8/`](_archive/README.md)（`SkillManager_V0.1.8/`、`历史版本/`、`启动.bat`、`当前版本.md`、`变更记录.md`）；`vault/_packs/*.bak` 旧备份移到 `_archive/vault-backups/`。工作区根目录只保留 V1.1 项目文件、`vault/`（活技能库）、`_deps/`（仅作依赖探测来源）与 `_archive/`。
2. 关闭旧版，保持 `vault/` 原位，启动 V1.1：首次启动把旧 `%APPDATA%\io.skillmanager.desktop\` 复制到 `<exe_dir>/data/legacy-appdata/` 并迁移数据库到 `<exe_dir>/data/`，成功后移除旧目录；旧的 `user_version=1` 索引原地升级到 schema v2。
3. 若数据库为空，会只读导入 `SkillManager_V*/` 或 `_archive/legacy-v0.1.8/SkillManager_V*/` 中的旧 JSON（中文概述、分类、官方源、挂载名、依赖边），不写回旧文件。
4. 旧挂载由 `reconcile_mounts` 按磁盘识别；V1.0 留下的逐子技能链接会自动补齐对应顶层联接并清理旧自有链接，真实目录与外来链接绝不触碰。
5. 旧版 `启动.bat` 与 `SkillManager_V0.1.8/` 仅作历史归档，可随时回退（V1 不修改旧文件）。

## 文档

- [`SPEC.md`](SPEC.md) — 唯一真实数据源：架构、契约、性能、UI、安全、验收命令与 V1.1.0 增量规格 §13
- [`DIAGNOSIS.md`](DIAGNOSIS.md) — 旧版现状诊断与架构决策依据
- [`AGENTS.md`](AGENTS.md) — 给 AI 协作者的落地页
- [`_archive/README.md`](_archive/README.md) — 本地归档说明（不参与运行与发布）
- [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) · [`SECURITY.md`](SECURITY.md) · [`CHANGELOG.md`](CHANGELOG.md)
- [`.github/rulesets/`](.github/rulesets/README.md) — 文件化的分支保护规则集

## 非目标（V1.1.0）

随包捆绑或自动安装 Python/Node 运行时、技能脚本执行、语义/向量检索、内置 LLM API Key 或自动上传技能内容、macOS/Linux 官方支持。理由与后续路径见 `SPEC.md §3`、`§10` 与 `§13`。

## AI 辅助声明

本项目代码由 **AI 辅助生成**，主要使用的模型与工具为：

- **DeepSeek V4.1 Flash 1214**
- **Claude**（Claude 客户端 / Claude Code）

AI 生成的代码与文档均经维护者审阅，并通过项目内的自动化测试、构建、基准与真实应用端到端验证（见「验收记录」）；维护者对最终提交与发布产物负责。技能内容（`SKILL.md`、脚本等）仍视为不可信数据，启发式安全审计不构成安全保证。本仓库的 Git 提交作者仅使用维护者本人账号，AI 辅助工具不作为 Git 提交共同作者或 GitHub 贡献者列出。

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option（SPDX: `MIT OR Apache-2.0`）。

© 2026 SkillManager Contributors
