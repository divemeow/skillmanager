# AGENTS.md — 给 AI 协作者的项目落地页

本文件是 AI 编码代理进入仓库后的第一站，与 `README.md`、`SPEC.md` 保持同步。

## 项目概览

**SkillManager V1.3.5** 是一个 Windows 桌面应用：用一个原生窗口管理本地 AI Agent 技能（`vault/_packs/<slug>/…/SKILL.md`）。顶层目录按 `SKILL.md` 数量分「技能」（1 个）与「技能包」（≥2 个，合集），其内部任意层级的 `SKILL.md` 是「子技能」（数据库/命令内部仍沿用 `packs` 等历史命名）。类型自动判定（`scanner.rs::auto_kind`）、可手动修正（`kind_source=manual` 重扫不覆盖）。根目录含 SKILL.md 的条目在目标目录创建一条顶层目录联接；SKILL.md 都在子目录里的技能包（与嵌套单技能）为每个子技能各创建一条联接，智能体可在 `/` 菜单直接引用；可同时挂载到顶栏多选的多个智能体目标；并提供只读探查、内置/重复跳过、依赖探测、分类与资料编辑、技能安装/更新、应用自更新与启发式安全审计。

- **唯一真理源**：`SPEC.md`（条款编号如 §4.4、§6.2；V1.1.0–V1.3.5 增量规格见 §13–§20，冲突时以 §20 为准）。代码是生成物。
- **AI 辅助声明**：本项目代码由 AI 辅助生成（DeepSeek V4.1 Flash 1214 + Claude 客户端 / Claude Code），并经维护者审阅、测试与验证；详见 `README.md`。
- **开源协议**：MIT OR Apache-2.0 双协议（`LICENSE-MIT`、`LICENSE-APACHE`），`package.json` / `Cargo.toml` 的 `license` 字段同步保持一致。
- **历史诊断**：`DIAGNOSIS.md` 解释了为什么重写、为什么这样分层。
- **旧版归档**：`_archive/legacy-v0.1.8/` 收纳 `SkillManager_V0.1.8/`、`历史版本/`、`启动.bat`、`当前版本.md`、`变更记录.md`；`_archive/vault-backups/` 收纳旧 `vault/_packs/*.bak`。`_archive/`、`vault/`、`_deps/` 均被 `.gitignore` 排除，不参与构建与发布；`_deps/` 仅作为运行环境依赖探测来源保留。

## 架构速览

```
React 19 + TypeScript + Vite + Zustand + Tailwind v4 + Radix 原语（src/）
        │  Tauri IPC（白名单命令，见 src/lib/api.ts 与 src-tauri/src/commands.rs）
        ▼
Rust 后端（src-tauri/src/）—— 唯一安全边界
  scanner.rs      rayon 按包并行 + ignore 遍历 + mtime 指纹增量 + frontmatter/脚本/审计
  audit.rs        8 条启发式规则（只读，不执行脚本）
  classify.rs     13 类分类体系 + 适用智能体/模型标签规则
  db.rs           SQLite（WAL）+ FTS5(trigram) 查询、详情、prefs、schema v5 迁移、元数据/批量导入/更新记录、技能/技能包类型、子技能简述表 skill_summaries
  mounts.rs       挂载单元（根技能一条顶层联接；技能包按子技能逐个联接，冲突自动 <slug>-- 前缀）；重复/内置预检按单元跳过；依赖先序、幂等、回滚、拒绝覆盖；reconcile 迁移旧整包联接；reference_names_for_pack 计算 `/引用命令`
  probe.rs        只读探查内置/插件/已有技能 + 重复检测（规范化 SHA-256）+ 只读文档读取
  runtime_deps.rs 本机运行环境依赖探测（PATH/_deps/Python importlib.metadata/浏览器/账号）
  install.rs      文件夹/多 ZIP/GitHub 安全导入（zip-slip 拒绝、staging、批量、原子 rename、进度/取消观察者、重复副本去重）
  tasks.rs        统一后台任务队列（network 串行 / local 并行、重试退避、取消、task:update 事件；skill_update / skill_rollback 任务）
  tray.rs / autostart.rs  系统托盘（关闭隐藏/单击显示/右键退出）与 HKCU Run 开机自启（--hidden）
  sources.rs      GitHub/官网来源链接解析与校验
  updates.rs      技能更新（GitHub Atom + codeload zip + 备份替换）、备份目录与回滚（pack-backups + 旁车元数据）、应用自更新与 GitHub 仓库元数据探查
  legacy.rs       首次空库只读导入 V0.1.8 JSON 元数据（也识别 _archive/legacy-v0.1.8/）
  state.rs / watcher.rs / commands.rs / lib.rs
        ▼
<workspace>/vault/_packs（技能内容，只读） + 智能体目标目录（只创建/移除目录联接）
应用数据目录：<exe_dir>/data/（skillmanager.db、webview/、updates/、legacy-appdata/；可用 SKILLMANAGER_DATA_DIR 覆盖）
旧 AppData 迁移：首次启动把 %APPDATA%\io.skillmanager.desktop 复制到 <data_dir>/legacy-appdata/ 再迁移 DB
```

**应用运行时不需要 Python、Node 或 sidecar 来启动，也没有本地 HTTP 端口或 `.bat` 启动链路。** 联网只发生在更新检查/下载（`ureq` + `rustls`，显式超时、不持有 DB 锁）和用户点击外部链接时；依赖探测只会执行本机 Python 版本/包元数据查询，不自动安装。

## 安装与核心命令

环境：Windows 10/11 x64、Node ≥ 20、Rust stable、WebView2（Win11 自带）。

```powershell
npm ci
npm run tauri dev          # 开发运行（无 Tauri 时可用 npm run dev 在浏览器预览 Mock 数据）
```

| 目的 | 命令 |
|---|---|
| Lint / 类型检查 | `npm run lint`、`npm run typecheck` |
| 前端测试（Vitest） | `npm run test` |
| 生产前端构建 | `npm run build` |
| 首屏 JS 预算（≤250 KB gzip）与懒加载 chunk 检查 | `npm run size` |
| 无 bat 启动链路 / CSP / 端口审计 | `npm run check:dist` |
| 前端一键验收 | `npm run verify:web` |
| Rust 格式 / Clippy / 单测 | `cargo fmt --manifest-path src-tauri/Cargo.toml --check`、`cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`、`cargo test --manifest-path src-tauri/Cargo.toml` |
| 500 包扫描基准（合成夹具） | `cargo test --manifest-path src-tauri/Cargo.toml --release bench_scan_500 -- --ignored --nocapture` |
| 真实库扫描基线 | `$env:SKILLMANAGER_BENCH_PACKS="<workspace>\vault\_packs"; cargo test --manifest-path src-tauri/Cargo.toml --release bench_real_scan -- --ignored --nocapture` |
| 虚拟列表/帧率基准 | `npm run bench:ui` |
| 真实 `.exe` 端到端（隔离安装目录/智能体目录 + 截图） | `npm run e2e:real`（可选 `--exe <path>`、`--screenshot <path>`） |
| Tauri 构建 + 便携 zip + 发布校验 | `npm run tauri build` → `npm run package:portable` → `npm run verify:release` |
| 冷启动测量 | `node scripts/measure-startup.mjs --runs 5 --exe "src-tauri\target\release\skillmanager.exe"`（默认先预热 1 次并等待 4s 让首扫完成） |

验收标准与目标值见 `SPEC.md §5`、`§8`、`§13.11`。

## 完成定义（DoD）

一个改动只有在以下条件全部满足时才算完成：

1. 能追溯到 `SPEC.md` 条款；若新增行为，先更新 SPEC 并在 §12 记录理由。
2. 相关验收命令通过：至少 `npm run verify:web`（前端改动）或 `cargo test` + `cargo clippy -D warnings` + `cargo fmt --check`（Rust 改动）；涉及两端时全部运行。
3. 安全边界改动（路径、挂载、IPC、审计规则、CSP、capabilities）包含失败用例（越界、冲突、外来链接、注入/转义）。
4. 不新增 `.bat/.cmd` 启动链路、不新增本地监听端口、不把密钥写入 localStorage/日志/DB。
5. 首屏 JS 预算（`npm run size`）、虚拟化（挂载行数 ≤40）与启动快照路径不被破坏。
6. UI 改动在明/暗主题下可用，遵循设计 token，不使用 `alert/confirm/prompt`。
7. 文档同步：README / AGENTS / SPEC / CHANGELOG 中受影响的部分已更新。

## 约定与惯用法

- **文档即源码**：不要「先写代码再补文档」。发现 SPEC 与代码冲突，先改 SPEC 并说明理由。
- **Rust 错误**：统一 `AppError::new(code, 中文用户文案)`，可附 `detail`（给排障），不把堆栈返回前端。错误码常量在 `error.rs::codes`。
- **DTO 命名**：Rust 用 `#[serde(rename_all = "camelCase")]`；前端类型镜像在 `src/lib/types.ts`，新增字段两端同步改。
- **IPC 参数**：统一包成单个 `input` 结构（`invoke("cmd", { input: {...} })`），避免位置参数歧义。
- **路径安全**：任何从 DB/输入来的路径用 `paths::canonicalize` + `paths::is_under(_, packs_root)` 校验；挂载名走 `paths::validate_mount_name`。**绝不对真实目录执行递归删除**。
- **挂载**：按挂载单元（`collect_skill_units`）建联接——根目录含 `SKILL.md` 的条目创建 `<agent.path>/<slug>` 一条顶层联接；`SKILL.md` 都在子目录里的条目按子技能逐个创建 `<agent.path>/<子技能名>`（冲突时 `<slug>--…`），智能体才能在 `/` 菜单发现并引用；启用前按单元经 `probe` 检查内置/已有同名技能，命中则跳过该单元（`ToggleResult.skipped`、`mounted_links` 返回联接名）；启用是「依赖先序 + 失败回滚本次新建链接」；撤下先全量 preflight，只移除该包的自有联接（任意深度），遇到真实目录/外部链接整体拒绝；`mounts` 表由磁盘事实 `reconcile_mounts` 收敛（旧整包联接迁移为子技能联接、清理失效/重复联接、补齐缺失联接）。多目标操作对每个目标独立判定并汇总 `BatchResult`。
- **SQLite**：所有查询在 `db.rs`；动态条件用 `params_from_iter(Vec<Value>)`，不要拼接用户输入；`query` ≥3 字符走 FTS5 trigram，1–2 字符走转义后的 `LIKE`。schema 版本 `user_version=5`；`init_schema` 不得提前写入 `user_version`，必须让 `migrate_schema` 能识别旧库并原地 `ALTER TABLE` 补列、建 `skill_summaries` 并重新分类。子技能简述在 `skill_summaries(pack_slug, rel_dir)` 表里（`skills` 行每次扫描按包重建，不要把简述放到 `skills` 上）；SKILL.md 树显示剥离公共顶层目录（`src/lib/skillTree.ts`），只改显示不改 `relDir`。
- **探查只读**：探查/文档读取只允许目标目录、`.system`、受控插件/连接器根；禁止添加任何修改/删除内置技能的命令。
- **更新与网络**：技能更新源仅来自 DB 中登记的 `owner/repo_slug`（GitHub Atom + codeload zip）；应用更新下载 URL 必须通过 `https` + host 白名单 + 安全文件名校验；自动检查/自动下载默认关闭，由前端 UI 就绪空闲 5 秒后调用 `maybe_auto_update`，后端/启动路径不得主动联网。
- **审计规则**：在 `audit.rs::RULES` 增加 `Rule` 并同步 SPEC §4.5 与测试；`SECRET_LITERAL` 摘录必须脱敏；单 `(rule, file)` 最多 8 条。
- **发布产物**：Windows GNU 工具链构建的 `skillmanager.exe` 动态依赖同目录的 `WebView2Loader.dll`（MSVC 为静态链接）；`package-portable.mjs` 按 release 目录是否存在该 DLL 自动打 zip，`verify-release.mjs` 对应校验；NSIS 安装器会自动包含它。
- **前端状态**：`src/store/useAppStore.ts` 是唯一全局 store；异步操作必须设置 `pending[key]`、成功/失败都 `addToast`；局部更新列表，避免无谓全量重拉。
- **UI**：语义 token 定义在 `src/index.css`（`--color-*`）；组件原语在 `src/components/ui/primitives.tsx`；列表必须虚拟化（`@tanstack/react-virtual`）；重型面板用 `React.lazy` 拆包。
- **安全 Markdown**：只用 `src/lib/markdown.tsx`，禁止 `dangerouslySetInnerHTML`；链接仅 http/https，经 `openExternal` → `open_external` 交系统浏览器。
- **Mock 仅开发/基准**：`src/lib/mock.ts` 只能在非 Tauri 的 DEV 或 `VITE_USE_MOCK=1` 时通过 `api.ts` 中静态可判定的条件动态加载（其它模块不要直接 `import("@/lib/mock")`，否则生产构建无法摇树掉 `mock-*.js`）；生产构建由 `check-bundle` / `check-dist` 断言不得出现 `mock-*.js`。
- **AI 提示词**：`src/lib/prompts.ts` 只生成文本并用剪贴板 API 复制；不得内置 API Key 或自动向外部服务发送技能内容。
- **测试**：Rust 用 `tempfile` 建隔离目录；挂载测试用 `FS_LOCK` 串行。前端 jsdom 无布局，`src/test/setup.ts` 提供确定性 `clientWidth/clientHeight` 与 `ResizeObserver`。

## 仓库布局

```
.
├─ SPEC.md / DIAGNOSIS.md / README.md / AGENTS.md / CHANGELOG.md
├─ LICENSE-MIT / LICENSE-APACHE / CONTRIBUTING.md / CODE_OF_CONDUCT.md / SECURITY.md / .gitignore
├─ package.json / package-lock.json / tsconfig.json / vite.config.ts / eslint.config.js / index.html
├─ public/theme-init.js                  # 首帧前应用主题，防闪烁（CSP 允许的 self 脚本）
├─ src/
│  ├─ main.tsx / App.tsx / index.css
│  ├─ lib/        types.ts api.ts mock.ts markdown.tsx risk.ts utils.ts prompts.ts
│  ├─ store/      useAppStore.ts
│  ├─ components/ TitleBar TargetBar Sidebar DetailPane OverviewPanel EditProfileDialog
│  │              SkillDocPanel(lazy) SecurityPanel(lazy) SettingsDialog(lazy) ProbePanel(lazy)
│  │              ImportSkillDialog(lazy) MetadataImportDialog(lazy) DuplicateSkipDialog Onboarding ConfirmDialog Toaster BrandMark
│  │              ui/primitives.tsx
│  └─ test/setup.ts + 同目录 *.test.ts(x)
├─ src-tauri/
│  ├─ Cargo.toml build.rs tauri.conf.json capabilities/default.json icons/
│  └─ src/ main.rs lib.rs error.rs models.rs paths.rs sources.rs frontmatter.rs audit.rs scanner.rs
│          classify.rs db.rs legacy.rs deps.rs agents.rs mounts.rs probe.rs runtime_deps.rs
│          install.rs updates.rs state.rs watcher.rs commands.rs
├─ scripts/
│  ├─ check-bundle.mjs check-dist.mjs package-portable.mjs verify-release.mjs
│  ├─ measure-startup.mjs bench-ui.mjs e2e-real.mjs
├─ .github/workflows/ci.yml .github/rulesets/main.json .github/ISSUE_TEMPLATE/ PULL_REQUEST_TEMPLATE.md
├─ docs/screenshots/app.png
└─ assets/icon-source.png
```

本地保留但不入库：`vault/`、`_deps/`、`_archive/`、`node_modules/`、`dist/`、`src-tauri/target/`、`release/`、`.cargo/`。旧版 `SkillManager_V0.1.8/`、`历史版本/`、`启动.bat` 等已移入 `_archive/legacy-v0.1.8/`（见 `_archive/README.md`）。

## 环境变量

| 变量 | 作用 |
|---|---|
| `SKILLMANAGER_HOME` | 显式指定 workspace（必须包含 `vault/_packs` 且为绝对路径）；无效时报错不回退 |
| `SKILLMANAGER_DATA_DIR` | 覆盖应用数据目录（隔离 DB / 测试用；设置后跳过旧 AppData 自动迁移） |
| `SKILLMANAGER_DISABLE_LEGACY_MIGRATION` | 设为 `1` 时禁止 `<data_dir>` 初始化阶段自动迁移旧 `%APPDATA%` 数据（E2E/冷启动测量隔离用） |
| `SKILLMANAGER_TRACE_FILE` | 追加启动追踪 JSONL（`ui_ready` 事件，含 `ready_ms`） |
| `VITE_USE_MOCK=1` | 非 Tauri 环境强制加载 Mock 数据（仅开发/基准） |
| `CHROME_PATH` | 指定 `bench:ui` 使用的 Chromium/Edge/Chrome |

## 常见改动入口

- **新增 IPC 命令**：`commands.rs` 写薄封装（网络/重操作使用 `spawn_blocking`，不持锁过久）→ `lib.rs` 注册 → `src/lib/types.ts` + `api.ts` → store → 测试 → SPEC §4.6/§13。
- **新增扫描字段**：`scanner.rs` → `db.rs` schema/upsert/查询 → models → 前端类型/UI → 测试。注意 `user_version` 与 `migrate_schema`（V1.0 → V1.3.0 均为原地 ALTER TABLE + 回填，不删库）。
- **新增审计规则**：`audit.rs`（含测试与脱敏）→ SPEC §4.5 → `SecurityPanel` 展示会自动读取 `ruleId/title/severity`。
- **运行环境依赖**：`runtime_deps.rs::EXT` 注册表（`slug/kind/name/why`）+ `install_command`/`resolve_url` 映射；不执行安装、不修改系统。
- **分类/标签**：`classify.rs::CATEGORIES`、`LEGACY_CATEGORY`、`KEYWORD_RULES`；同步测试与 SPEC §13.6。
- **新增界面面板**：放 `src/components/`，体积较大用 `React.lazy` 并在 App 的 Suspense 中按需挂载；`npm run size` 验证首屏预算（当前 7 个懒加载 chunk 计入 `check-bundle.mjs` 列表，含 `TasksDialog`）。
- **来源链接与元数据导入**：GitHub/普通官网链接统一由 `sources.rs::resolve_source_fields` 校验规范化；`update_skill_profile` 的可选 `metadata` 与 `import_skill_metadata` 的条目都走同一套分类/标签/依赖/来源校验，错误按条目隔离；批量安装见 `install::prepare_install` + `finish_prepared_batch`（网络准备不持核心锁）。
- **发布**：更新三处版本号（`package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`）与 `scripts/verify-release.mjs` 的版本断言 → CHANGELOG → `npm run tauri build` → `package:portable` → `verify:release` → git tag。
