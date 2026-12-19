# SkillManager

**本地 AI Agent 技能的桌面管理器。** 一个原生窗口，按「包」为单位把 `vault/_packs` 里的技能挂载到多个智能体目录，同时让每个技能的 `SKILL.md`、暴露脚本与启发式安全审计一目了然。

- 原生桌面应用（Tauri 2 + Rust + React 19），双击即用，不再需要 `启动.bat`、Python 或浏览器
- 96 包 / 3,257 个技能的真实规模下，冷启动与滚动保持流畅
- 只读消费技能库；挂载只创建/移除目录联接，**永不动技能文件本体**
- 许可证：[MIT](LICENSE)（SPDX: `MIT`） · 平台：Windows 10/11 x64 · 版本：`1.0.0`

![SkillManager V1.0.0 主界面：左侧虚拟化技能包列表，右侧概览、SKILL.md 与脚本审计](docs/screenshots/app.png)

## 为什么重写

旧版（V0.1.8）是 `启动.bat → Python 标准库 HTTP 服务 → 默认浏览器`：启动依赖本机 Python、固定端口、黑框、浏览器标签关闭不可靠，并且每次请求都全量装配 JSON。完整的证据与归因见 [`DIAGNOSIS.md`](DIAGNOSIS.md)，V1 的每条硬约束见 [`SPEC.md`](SPEC.md)。

## Quickstart

### 直接使用（发布产物，推荐）

从 GitHub Releases（或本地 `release/portable/`）获取任一形态：

| 产物 | 说明 |
|---|---|
| `SkillManager_1.0.0_x64-setup.exe` | NSIS 安装器（当前用户安装，无需管理员），自动包含运行所需文件 |
| `SkillManager_1.0.0_x64-portable.zip` | 便携版：解压到任意目录，双击 `skillmanager.exe` 即可 |

> 便携 zip 由 GNU 工具链构建时包含 `skillmanager.exe` 与 `WebView2Loader.dll`，两者必须放在同一目录（发布的 zip 已按此结构打包，`SHA256SUMS.txt` 一并校验）；MSVC 工具链构建则静态链接 loader，目录中只有 exe。

首次启动会自动按以下顺序寻找技能库，不需要手动运行任何脚本：

1. 环境变量 `SKILLMANAGER_HOME`（绝对路径，包含 `vault/_packs`）；
2. 上次选择的目录（保存在本地 SQLite）；
3. 便携版同目录（若存在 `vault/_packs`）；
4. `%USERPROFILE%\SkillManager`；
5. 都没有时进入引导页，选择包含 `vault/_packs` 的目录。

应用数据（仅索引数据库，可随时删除重建）位于 `%APPDATA%\io.skillmanager.desktop\skillmanager.db`（SQLite WAL + FTS5）。

如需覆盖默认智能体目录，可在应用数据目录放置 `agents.json`（只列出要覆盖或新增的目标；路径必须是绝对路径）：

```json
[
  { "id": "workbuddy", "label": "WorkBuddy", "path": "D:\\Agents\\workbuddy\\skills" },
  { "id": "claude", "label": "Claude Code", "path": "D:\\Agents\\claude\\skills" }
]
```

> Windows 10 需要 WebView2 Runtime；安装器已内嵌引导程序（`embedBootstrapper`），Windows 11 通常已自带。V1.0.0 安装包未做代码签名，SmartScreen 可能提示「未知发布者」，请核对外置 `SHA256SUMS.txt`。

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

## 功能

- **按包开关，按智能体隔离**：内置 8 个目标（通用 `.agents`、dsh、豆包、WorkBuddy、Claude Code、Codex、ZCode、Kimi），每个目标独立挂载；支持 8 个目标目录覆盖（`agents.json`）。
- **依赖跟随**：启用带硬依赖的包时自动一起启用（如 `grill-me → _companions`），失败回滚本次新建的联接；撤下不误删共享依赖。
- **双视图虚拟化列表**：左侧「包 / 技能」视图切换；500+ 包与 3,257 个技能都只挂载可见窗口，支持搜索（FTS5 trigram + 短词 LIKE 回退）、状态筛选与分类筛选。
- **批量操作栏**：勾选多个包后底部浮出批量挂载/撤下；破坏性操作走自定义确认对话框。
- **右栏工作台**：
  - **概览**：中文概述（可编辑，≤2000 字）、元数据、8 个智能体的挂载开关、硬/软依赖。
  - **SKILL.md**：包内技能选择器（虚拟化）+ frontmatter 卡片 + 文档结构 + 安全渲染的 Markdown 正文（不执行 HTML/图片/危险链接）。
  - **脚本与审计**：脚本清单（扩展名、可执行权限、shebang、风险）与启发式发现（规则、文件:行、脱敏摘录、严重度计数）。
- **后台增量扫描**：Rust 端 `rayon` 按包并行 + `ignore` 遍历；持久化指纹按 mtime/size 增量；`notify` 监听 `vault/_packs` 自动重扫；扫描进度通过 Tauri 事件推送，不阻塞 UI。
- **安全边界**：所有路径在 Rust 侧规范化并限制在 `vault/_packs`；挂载名白名单校验；拒绝覆盖真实目录与外来链接；不监听任何端口；前端不拼接文件路径；不执行技能脚本。
- **迁移友好**：首次空库会只读导入 V0.1.8 的 `catalog.json` / `packs_meta.json` / `packs_zh.json` / `deps_auto.json`（分类、中文概述、挂载名、依赖边），**不修改旧文件**。

## 技术栈

| 层 | 选型 |
|---|---|
| 桌面壳 | Tauri 2（无边框自绘标题栏、单实例、`dialog` 目录选择、`opener` 外链） |
| 前端 | React 19、TypeScript 5.7、Vite 6、Zustand 5、Tailwind CSS 4、Radix 原语（shadcn/ui 风格）、`@tanstack/react-virtual`、lucide-react |
| 后端 | Rust（edition 2021）、`rusqlite`（bundled SQLite，WAL + FTS5 trigram）、`rayon`、`ignore`、`notify`、`serde_yaml`、`regex`、`sha2`、`windows-sys` |
| 测试/基准 | Vitest + Testing Library + jsdom；Rust 单元/集成测试；`playwright-core` 驱动 Edge/Chromium 做 UI 基准 |

### 数据流

```
用户打开 .exe
  └─ Rust setup：解析 workspace → 打开 SQLite → 只读导入旧元数据（仅首次）
       → 校准挂载（磁盘 → mounts 表）→ 启动 watcher + 后台增量扫描（不阻塞窗口）
  └─ 前端 bootstrap（SQLite 快照）→ 渲染虚拟化列表 → 选中首包加载详情 → 两帧后 report_ui_ready
交互
  ├─ 读：invoke("list_packs" | "list_skills" | "get_pack_detail" | "get_skill_document")
  └─ 写：invoke("set_pack_enabled" | "batch_set_enabled" | "clear_agent" | "update_summary")
         └─ Rust 校验路径/名称 → Win32 junction（失败才隐藏回退 mklink）→ 更新 SQLite → 局部刷新 UI
```

## 性能与验收（本机实测，2026-12-19）

参考机：Windows 11 Pro x64，本仓库工作区（96 个真实包 / 3,257 个 `SKILL.md` / vault 约 623 MB）。测量命令与定义见 [`SPEC.md §5`](SPEC.md)。

| 指标 | 目标 | 实测 |
|---|---|---|
| 首屏 JS（静态入口 + 预加载 chunk，gzip） | ≤ 250 KB | **156.9 KiB**（160,655 bytes） |
| 代码分割 | SKILL.md / 审计面板独立动态 chunk | `SkillDocPanel`、`SecurityPanel` 独立 chunk；生产包无 Mock |
| 520 行虚拟列表挂载 DOM 行数 | ≤ 40 | **23**（包视图初始 14、滚动峰值 23；技能视图 16） |
| 520 行连续滚动帧率（Edge headless，3s） | ≥ 55 fps | **58.3 fps**（p95 帧间隔 16.8 ms；长任务计数 0，不支持 `longtask` 时以 >100ms 事件循环延迟替代） |
| 首次全量扫描（合成 500 包 / 1,000 技能） | ≤ 3.0 s | **334 ms** |
| 无变化增量扫描（合成 500 包） | ≤ 500 ms | **226 ms**（updated_packs=0） |
| 真实库首次全量扫描（96 包 / 3,257 技能） | 记录基线，≤ 8 s | **2,040 ms**（后台执行，不阻塞界面） |
| 真实库无变化增量扫描 | ≤ 800 ms | **511 ms**（updated_packs=0） |
| 冷启动到主窗口可交互（缓存态，5 次中位数） | ≤ 800 ms | **485.5 ms**（最大 492.4 ms；墙钟中位数 507.0 ms） |
| 首次启动（空库导入旧元数据并触发首扫，不计入冷启动） | — | 约 0.77–0.82 s 进入可交互 |

> 完整命令与输出见下方「验收记录」；所有数字以可复现命令为准，不用营销性描述替代测量。

## 安全模型与审计免责声明

- **Rust 是唯一安全边界**：前端只提交 `slug` / `agent_id` / `skill_id` / `summary` / `url`；文件路径全部由后端从数据库与配置推导并校验。
- **挂载安全**：`canonicalize` + `vault/_packs` 前缀检查；名称禁止路径分隔符、保留设备名与 shell 元字符；真实目录/外来链接一律 `CONFLICT`；失败回滚本次操作；`mounts` 表以磁盘为准。
- **只读技能**：V1 不提供脚本执行入口、终端或文件写入；`SKILL.md` 用安全 Markdown 渲染器输出 React 节点，不注入原始 HTML，不加载远程图片。
- **无网络服务**：不监听端口、不发起网络请求；外链只允许 `http/https` 并经系统浏览器打开。
- **启发式审计不是安全保证**：8 条规则（远程管道执行、动态代码执行、破坏性文件操作、硬编码密钥、凭据访问、指令覆盖话术、混淆载荷、网络访问）是离线文本匹配，可能误报或漏报，**不自动阻断**任何操作。请结合原文与脚本人工复核。
- 发现漏洞请不要公开提交可利用细节，见 [`CONTRIBUTING.md`](CONTRIBUTING.md)。

## 平台支持

- **V1.0.0 官方支持**：Windows 10/11 x64。
- Rust 代码为 Unix 保留了符号链接分支以维持可编译性，但 macOS / Linux 未做构建与验收，不在 V1 承诺范围内。

## 从源码构建发布产物

```powershell
npm ci
npm run verify:web
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri build
npm run package:portable
npm run verify:release
```

产物位置：

- `src-tauri/target/release/skillmanager.exe`
- `src-tauri/target/release/bundle/nsis/SkillManager_1.0.0_x64-setup.exe`
- `release/portable/SkillManager_1.0.0_x64-portable.zip`（解压得到 `skillmanager.exe` + `WebView2Loader.dll` + `README-PORTABLE.txt`）与 `release/portable/SHA256SUMS.txt`

冷启动、真实应用 E2E 与 UI 基准：

```powershell
node scripts/measure-startup.mjs --runs 5 --exe "src-tauri\target\release\skillmanager.exe"
npm run e2e:real          # 隔离数据/智能体目录下驱动真实 exe，验证 UI、挂载往返与截图
npm run bench:ui
```

`measure-startup.mjs` 默认先做 1 次预热（导入旧元数据并让首扫完成），再测 5 次缓存态冷启动；`e2e:real` 通过 WebView2 的 CDP 端口连接真实窗口，不接触本机真实的智能体目录（使用隔离的 `agents.json` 与临时数据目录）。

## 验收记录（2026-12-19，本机实测）

**环境**：Windows 11 Pro x64（10.0.26300）；Node v24.22.2 / npm 11.19.1；Rust 1.100.1 `x86_64-pc-windows-gnu` + MinGW-w64 GCC 14.2（本机原无 Rust/MSVC，工具链安装在用户目录；CI 使用 `windows-latest` 的 MSVC 工具链）。真实库：96 包 / 3,257 个 `SKILL.md`，扫描得到 5,180 个脚本与 13,184 条启发式发现。

### 1. 前端与产物审计（`npm run verify:web`）

```text
eslint . --max-warnings=0                     # 0 problems
tsc --noEmit                                  # 0 errors
vitest run                                    # Test Files 5 passed (5), Tests 21 passed (21)
vite build                                    # 1694 modules transformed, built in ~1.5s
BUNDLE_BUDGET_OK initial_gzip_bytes=160655 limit_bytes=256000 dynamic_chunks=2
NO_BAT_LAUNCH_CHAIN dist_files=10 bundle_mode=tauri-csp-strict
```

### 2. Rust 后端（`cargo fmt --check` / `cargo clippy --all-targets -- -D warnings` / `cargo test`）

```text
FMT_OK
clippy: Finished (0 warnings, -D warnings)
test result: ok. 35 passed; 0 failed; 2 ignored (bench_scan_500, bench_real_scan)
```

### 3. 扫描基准（release）

```text
# cargo test --release bench_scan_500 -- --ignored --nocapture
full_scan_ms=334 incremental_ms=226 total_packs=500 total_skills=1000 updated_packs=0

# SKILLMANAGER_BENCH_PACKS=<workspace>/vault/_packs cargo test --release bench_real_scan -- --ignored --nocapture
real_full_scan_ms=2040 real_incremental_ms=511 total_packs=96 total_skills=3257 updated_packs=0
```

### 4. 冷启动（`node scripts/measure-startup.mjs --runs 5 --exe src-tauri/target/release/skillmanager.exe`）

```text
warmup#1 ready_ms=578.3 wall_ms=594.8 bootstrap_ms=127.0
run#1 ready_ms=474.1 wall_ms=507.0 bootstrap_ms=129.6 first_frame_ms=203.8
run#2 ready_ms=474.4 wall_ms=502.0 bootstrap_ms=129.9 first_frame_ms=200.2
run#3 ready_ms=492.4 wall_ms=508.2 bootstrap_ms=125.2 first_frame_ms=199.1
run#4 ready_ms=490.2 wall_ms=507.2 bootstrap_ms=131.7 first_frame_ms=210.3
run#5 ready_ms=485.5 wall_ms=505.2 bootstrap_ms=138.4 first_frame_ms=212.9
COLD_START_OK median_ready_ms=485.5 max_ready_ms=492.4 runs=5
```

### 5. UI 基准（`npm run bench:ui`，Edge headless，520 条 Mock 包）

```text
initial: rows=14, spacerHeight=58240 (520 行)
scroll: avgFps=58.3, p95FrameMs=16.8, maxRows=23, longTasks=0 (timer-lag>100ms)
skill_view: rows=16, spacerHeight=100960
UI_BENCH_OK rows_mounted_max=23 avg_fps=58.3 p95_frame_ms=16.8 long_tasks=0 skill_rows=16
```

### 6. 发布产物与启动链路

```text
# npm run tauri build && npm run package:portable && npm run verify:release
skillmanager.exe                          9,712,128 bytes
SkillManager_1.0.0_x64-setup.exe          ~5.0 MiB (NSIS，自动包含 WebView2Loader.dll)
SkillManager_1.0.0_x64-portable.zip       4,269,510 bytes (exe + WebView2Loader.dll + README)
RELEASE_CHAIN_OK version=1.0.0 ... dynamic_webview2_loader=true installer=...\SkillManager_1.0.0_x64-setup.exe
```

- **便携 zip 干净目录**：解压到仅含 `skillmanager.exe` + `WebView2Loader.dll` + `README-PORTABLE.txt` 的空目录（无 `.bat`、Python、Node），`node scripts/e2e-real.mjs --exe .../skillmanager.exe` → `E2E_REAL_OK`：标题栏显示 `96 包 · 3,257 技能`，SKILL.md 与审计标签加载成功，在隔离目标目录创建 `docx` 目录联接并成功撤下，源技能目录完好。
- **NSIS 安装器**：`/S /D=...` 静默安装到隔离目录，产物含 `skillmanager.exe`、`WebView2Loader.dll`、`uninstall.exe`；对安装后的 exe 运行同一 E2E → `E2E_REAL_OK`；随后静默卸载清理。
- **旧数据零写入**：E2E 前后 `SkillManager_V0.1.8/` 下 `catalog.json`、`packs_meta.json`、`packs_zh.json`、`deps_auto.json`、`state.json` 的 SHA-256 完全一致（`LEGACY_FILES_UNCHANGED`）。
- **README 截图**：`docs/screenshots/app.png` 由便携 zip 中的真实 `skillmanager.exe` 渲染后经 WebView2 CDP 截图（2040×1290，150% DPI），非 Mock 图。

## 从 V0.1.8 迁移

1. 关闭旧版（如果正在运行），保持 `vault/` 原位。
2. 启动 V1：若 workspace 为 `%USERPROFILE%\SkillManager`（或设置了 `SKILLMANAGER_HOME`），会自动发现 `vault/_packs`；也可在引导页手动选择。
3. 首次启动只读导入唯一的 `SkillManager_V*/` 中的旧 JSON（中文概述、分类、官方源、挂载名、自动依赖边），随后后台扫描按磁盘校正。
4. 旧挂载由 `reconcile_mounts` 按磁盘识别；旧的 `启动.bat` 与 `SkillManager_V0.1.8/` 保持原样，可随时回退（V1 不写旧文件、不写旧 JSON）。
5. 旧版的在线更新、zip 入库、外部运行时体检在 V1.0.0 中明确不做（见 [`SPEC.md §3`](SPEC.md)），回退 V0.1.8 仍可使用。

## 文档

- [`SPEC.md`](SPEC.md) — 唯一真实数据源：架构、契约、性能、UI、安全、验收命令
- [`DIAGNOSIS.md`](DIAGNOSIS.md) — 旧版现状诊断与架构决策依据
- [`AGENTS.md`](AGENTS.md) — 给 AI 协作者的落地页
- [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) · [`SECURITY.md`](SECURITY.md) · [`CHANGELOG.md`](CHANGELOG.md)
- [`.github/rulesets/`](.github/rulesets/README.md) — 文件化的分支保护规则集

## 非目标（V1.0.0）

在线更新下载与批量更新、zip 入库/解压、外部运行时依赖体检、语义/向量检索、技能脚本执行、macOS/Linux 官方支持。理由与后续路径见 `SPEC.md §3` 与 `§10`。

## License

[MIT](LICENSE) © 2026 SkillManager Contributors
