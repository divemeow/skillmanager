# Changelog

所有重要变更记录在此文件。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [Semantic Versioning](https://semver.org/lang/zh-CN/)。

## 1.0.0 - 2026-12-19

V1.0.0 是架构级重写：从「`启动.bat` + Python 本地 HTTP 服务 + 默认浏览器」迁移为 **Tauri 2 + React 19 + Rust + SQLite** 的原生桌面应用。依据 [`DIAGNOSIS.md`](DIAGNOSIS.md) 与 [`SPEC.md`](SPEC.md) 实施。

### Added

- **原生桌面外壳**：Tauri 2 无边框窗口、单实例、自绘标题栏与窗口控制；发布形态为 NSIS 安装器与便携 zip（解压后双击 `skillmanager.exe`，同目录保留 GNU 工具链所需的 `WebView2Loader.dll`；MSVC 构建为静态 loader），启动不再需要 `.bat`、Python、Node 或浏览器。
- **Rust 后端（唯一安全边界）**
  - `scanner.rs`：`rayon` 按包并行 + `ignore` 遍历 + `.gitignore` 规则；解析 `SKILL.md` frontmatter（YAML + 容错回退）；按 mtime/size 指纹增量扫描；`notify` 递归监听并去抖 500ms。
  - `audit.rs`：8 条只读启发式规则（远程管道执行、动态代码执行、破坏性文件操作、硬编码密钥、敏感凭据访问、指令覆盖话术、混淆载荷、外部网络访问）；密钥摘录脱敏；单规则单文件最多 8 条。
  - `db.rs`：SQLite（WAL）+ FTS5 `trigram` 全文索引 + 短查询 `LIKE` 回退；包/技能列表、详情、技能文档、中文概述更新；包级依赖与挂载表。
  - `mounts.rs`：Win32 原生 junction（`FSCTL_SET_REPARSE_POINT`，失败才以 `CREATE_NO_WINDOW` 隐藏回退 `mklink /J`）；`canonicalize` + `vault/_packs` 前缀校验；挂载名白名单；幂等；依赖先序启用；失败回滚本次新建链接；撤下前全量 preflight 拒绝真实目录/外来链接；`reconcile_mounts` 以磁盘事实校准。
  - `legacy.rs`：首次空库只读导入 V0.1.8 的 `catalog.json`、`packs_meta.json`、`packs_zh.json`、`deps_auto.json`（旧文件零写入）。
- **React 19 工作台**
  - 双栏自说明布局：左栏智能体选择、搜索（`Ctrl/⌘+K`）、「包 / 技能」双视图、分类与状态筛选、虚拟化列表（500+ 行仅挂载可见窗口）、底部浮出批量操作栏；右栏「概览 / SKILL.md / 脚本与审计」三标签。
  - 设计系统：Tailwind CSS 4 语义 token、明/暗/跟随系统主题、统一细滚动条、系统字体栈、Radix 无样式原语（Button、Input、Textarea、Checkbox、Switch、Tabs、Dialog、DropdownMenu、Tooltip、Toast）、lucide 图标。
  - 安全 Markdown 渲染器：标题/段落/强调/代码块/列表/引用/表格/链接；不注入 HTML、不加载远程图片、拒绝非 http(s) 链接与 `javascript:`。
  - 所有异步操作具备 pending / success / error 反馈；破坏性操作使用自定义确认对话框（无 `alert/confirm/prompt`）。
  - 重型面板（`SkillDocPanel`、`SecurityPanel`）动态 `import()` 拆包；初始 JS gzip 约 157 KB（预算 250 KB）。
- **开源治理**：MIT LICENSE、完整 README（含真实截图）、AGENTS.md、CONTRIBUTING.md、CODE_OF_CONDUCT.md、Issue/PR 模板、GitHub Actions CI（`web` / `rust` / `bundle` / `ci-ok`）、文件化分支保护规则集 `.github/rulesets/main.json`、本 CHANGELOG。
- **工程脚本**：`check-bundle.mjs`（首屏预算与懒加载断言）、`check-dist.mjs`（无 bat 启动链路 / CSP / 能力审计）、`package-portable.mjs`、`verify-release.mjs`（版本一致与产物校验）、`measure-startup.mjs`（冷启动追踪）、`bench-ui.mjs`（520 行虚拟列表帧率基准）、`e2e-real.mjs`（真实 `.exe` + WebView2 CDP 端到端验证与截图）。

### Changed

- 数据根与程序目录解耦：workspace 解析顺序为 `SKILLMANAGER_HOME` → 已保存选择 → 便携目录 → `%USERPROFILE%\SkillManager` → 引导页手动选择；应用数据（SQLite）独立放在 `%APPDATA%\io.skillmanager.desktop\`，可用 `SKILLMANAGER_DATA_DIR` 覆盖。
- 启动流程改为「SQLite 快照立即可用 + 后台增量扫描」；`bootstrap` 不等待扫描，扫描进度经 `scan:*` 事件推送。
- 智能体目标路径由用户主目录推导（不再硬编码 `%USERPROFILE%`），支持应用数据目录下的 `agents.json` 覆盖。
- 挂载状态以磁盘为准重新校准；已挂载包在扫描新增技能后自动补齐链接。
- 中文概述编辑写入本地数据库（`summary_source = manual`），不再改写旧 `packs_zh.json`。
- 旧版 `vault/`、`_deps/`、`SkillManager_V0.1.8/`、`启动.bat` 原样保留供回退，不纳入 Git、不被 V1 修改。

### Removed / Deferred（V1.0.0 非目标）

- 在线更新下载、批量更新、GitHub 更新扫描（旧版 `/api/update*`）。
- 从 zip 入库/解压与 `_disabled` 目录管理（旧版 `build_vault.py`）。
- 外部运行时依赖体检（旧版 `deps.py` 对 pip/npm/bin/browser 的探测；V1 的「体检」改为数据完整性与安全审计）。
- 语义/向量检索（不引入 sqlite-vec 或外部向量库；FTS5 足够）。
- 技能脚本执行（V1 只读展示与启发式审计，不提供执行入口）。
- macOS / Linux 官方支持（Unix 符号链接分支保留用于编译兼容，不在 V1 验收范围）。

### Security

- 前端不拼接文件路径；所有路径由 Rust 依据数据库与配置推导并校验。
- 无本地监听端口、无 HTTP API；外链仅允许 `http/https`（≤2048 字符）并由系统浏览器打开。
- Tauri capability 最小化：仅主窗口的窗口控制、目录选择与 opener；不启用 shell/fs/http 插件。
- 严格 CSP：`default-src 'self'`、`script-src 'self'`，仅允许 `ipc:`/`http://ipc.localhost` 与开发 HMR 连接。
- `localStorage` 仅保存 `sm.theme` / `sm.agent` / `sm.view` 等非敏感 UI 偏好；V1 不收集凭据，不写 API Key。
- 审计为启发式静态文本匹配，UI 明示「非安全保证」，不自动阻断操作。

### Fixed（相对 V0.1.8 的根因修复）

- 消除 `启动.bat` 顺序探测 Python、黑框控制台、固定端口 8777 冲突、浏览器标签关闭不可靠、GBK/UTF-8 编码混用等问题。
- 消除版本目录与 `vault` 真实目录耦合导致的潜在库分裂（V0.1.8 版本目录内 `vault`/`_deps`/`skills` 实际为空目录）。
- 消除 `/api/catalog` 每次请求的 O(P×S) 全量装配与全局锁阻塞「重新扫描」。
- 消除一次性挂载全部列表行与开关后全量 DOM 重绘。

### Verification（2026-12-19，本机 Windows 11 Pro x64）

- 环境：Windows 11 Pro x64；Node 24.22.2；Rust 1.100.1（`x86_64-pc-windows-gnu` + MinGW-w64 GCC 14.2，用户目录便携安装；CI 使用 `windows-latest` MSVC）。
- 前端：`npm run verify:web` 全绿 —— lint 0 警告、typecheck 0 错误、Vitest **21/21**、首屏 JS **160,655 bytes gzip**（预算 256,000）、`NO_BAT_LAUNCH_CHAIN`、生产包无 Mock chunk。
- UI 基准：`npm run bench:ui` → 挂载行数峰值 **23**（≤40）；520 行连续滚动平均 **58.3 fps**（≥55），p95 帧间隔 16.8 ms，>100 ms 长任务 **0**；技能视图 16 行。
- Rust：`cargo fmt --check` 通过；`cargo clippy --all-targets -- -D warnings` 0 告警；`cargo test` **35 passed / 0 failed / 2 ignored**（含真实 Win32 junction 挂载、冲突拒绝、回滚、磁盘校准与 FTS5 中文检索）。
- 扫描基准：合成 500 包 / 1,000 技能全量 **334 ms**、无变化增量 **226 ms**（updated_packs=0）；真实库 96 包 / 3,257 技能全量 **2,040 ms**、无变化增量 **511 ms**（updated_packs=0）。
- 冷启动：缓存态 5 次 `ready_ms` 中位数 **485.5 ms**、最大 492.4 ms、墙钟中位数 507.0 ms（预算中位数 ≤800 ms）。
- 发布与 E2E：`skillmanager.exe` 9,712,128 bytes；NSIS 安装器约 5.0 MiB；便携 zip 4,269,510 bytes；`verify:release` 输出 `RELEASE_CHAIN_OK`。真实 exe 经 WebView2 CDP 完成 **便携 zip 干净目录**与 **NSIS 静默安装目录**两轮 E2E（`E2E_REAL_OK`：96 包 / 3,257 技能、SKILL.md、审计标签、隔离目标 junction 挂载/撤下、源目录完好）。旧版 JSON/state 的 SHA-256 前后完全一致。详见 README「验收记录」。

### Known limitations

- V1.0.0 安装包未签名，Windows SmartScreen 可能提示未知发布者。
- 首次使用某个版本时 WebView2 运行时若尚未安装，由安装器引导安装，该耗时不计入冷启动指标。
- 启发式审计存在误报/漏报；不会解析或执行技能脚本。
- 旧版在线更新/zip 入库能力在 V1 暂不可用；需要时回退 V0.1.8。
