# AGENTS.md — 给 AI 协作者的项目落地页

本文件是 AI 编码代理进入仓库后的第一站，与 `README.md`、`SPEC.md` 保持同步。

## 项目概览

**SkillManager V1.0.0** 是一个 Windows 桌面应用：用一个原生窗口管理本地 AI Agent 技能（`vault/_packs/<pack>/…/SKILL.md`），按「包」为单位挂载到 8 个智能体目标，并提供结构化 SKILL.md 展示与只读的启发式安全审计。

- **唯一真理源**：`SPEC.md`（条款编号如 §4.4、§6.2）。代码是生成物。
- **历史诊断**：`DIAGNOSIS.md` 解释了为什么重写、为什么这样分层。
- **旧版**：根目录的 `SkillManager_V0.1.8/`、`vault/`、`_deps/`、`启动.bat` 等是 V0.1.8 的用户数据与回退资产，已被 `.gitignore` 排除，不参与 V1 运行与构建。

## 架构速览

```
React 19 + TypeScript + Vite + Zustand + Tailwind v4 + Radix 原语（src/）
        │  Tauri IPC（白名单命令，见 src/lib/api.ts 与 src-tauri/src/commands.rs）
        ▼
Rust 后端（src-tauri/src/）—— 唯一安全边界
  scanner.rs    rayon 按包并行 + ignore 遍历 + mtime 指纹增量 + frontmatter/脚本/审计
  audit.rs      8 条启发式规则（只读，不执行脚本）
  db.rs         SQLite（WAL）+ FTS5(trigram) 查询、详情、概述更新
  mounts.rs     Windows junction（Win32 原生，失败才隐藏回退 mklink）；幂等、回滚、拒绝覆盖
  legacy.rs     首次空库时只读导入 V0.1.8 JSON 元数据
  state.rs / watcher.rs / commands.rs / lib.rs
        ▼
<workspace>/vault/_packs（技能内容，只读） + 智能体目标目录（只创建/移除目录联接）
应用数据目录：%APPDATA%\io.skillmanager.desktop\skillmanager.db（可用 SKILLMANAGER_DATA_DIR 覆盖）
```

**V1 没有 Python、没有 Node 运行时、没有 sidecar、没有本地 HTTP 端口、没有 `.bat` 启动链路。**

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
| 真实 `.exe` 端到端（隔离数据/智能体目录 + 截图） | `npm run e2e:real`（可选 `--exe <path>`、`--screenshot <path>`） |
| Tauri 构建 + 便携 zip + 发布校验 | `npm run tauri build` → `npm run package:portable` → `npm run verify:release` |
| 冷启动测量 | `node scripts/measure-startup.mjs --runs 5 --exe "src-tauri\target\release\skillmanager.exe"`（默认先预热 1 次并等待 4s 让首扫完成） |

验收标准与目标值见 `SPEC.md §5`、`§8`。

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
- **挂载**：启用是「依赖先序 + 失败回滚本次新建链接」；撤下先全量 preflight，遇到真实目录/外部链接整体拒绝；`mounts` 表由磁盘事实 `reconcile_mounts` 收敛。
- **SQLite**：所有查询在 `db.rs`；动态条件用 `params_from_iter(Vec<Value>)`，不要拼接用户输入；`query` ≥3 字符走 FTS5 trigram，1–2 字符走转义后的 `LIKE`。
- **审计规则**：在 `audit.rs::RULES` 增加 `Rule` 并同步 SPEC §4.5 与测试；`SECRET_LITERAL` 摘录必须脱敏；单 `(rule, file)` 最多 8 条。
- **发布产物**：Windows GNU 工具链构建的 `skillmanager.exe` 动态依赖同目录的 `WebView2Loader.dll`（MSVC 为静态链接）；`package-portable.mjs` 按 release 目录是否存在该 DLL 自动打 zip，`verify-release.mjs` 对应校验；NSIS 安装器会自动包含它。
- **前端状态**：`src/store/useAppStore.ts` 是唯一全局 store；异步操作必须设置 `pending[key]`、成功/失败都 `addToast`；局部更新列表，避免无谓全量重拉。
- **UI**：语义 token 定义在 `src/index.css`（`--color-*`）；组件原语在 `src/components/ui/primitives.tsx`；列表必须虚拟化（`@tanstack/react-virtual`）；重型面板用 `React.lazy` 拆包。
- **安全 Markdown**：只用 `src/lib/markdown.tsx`，禁止 `dangerouslySetInnerHTML`；链接仅 http/https，经 `openExternal` → `open_external` 交系统浏览器。
- **Mock 仅开发/基准**：`src/lib/mock.ts` 只能在非 Tauri 的 DEV 或 `VITE_USE_MOCK=1` 时动态加载；生产构建由 `check-bundle` / `check-dist` 断言不得出现 `mock-*.js`。
- **测试**：Rust 用 `tempfile` 建隔离目录；挂载测试用 `FS_LOCK` 串行。前端 jsdom 无布局，`src/test/setup.ts` 提供确定性 `clientWidth/clientHeight` 与 `ResizeObserver`。

## 仓库布局

```
.
├─ SPEC.md / DIAGNOSIS.md / README.md / AGENTS.md / CHANGELOG.md
├─ LICENSE / CONTRIBUTING.md / CODE_OF_CONDUCT.md / SECURITY.md / .gitignore
├─ package.json / package-lock.json / tsconfig.json / vite.config.ts / eslint.config.js / index.html
├─ public/theme-init.js                  # 首帧前应用主题，防闪烁（CSP 允许的 self 脚本）
├─ src/
│  ├─ main.tsx / App.tsx / index.css
│  ├─ lib/        types.ts api.ts mock.ts markdown.tsx risk.ts utils.ts
│  ├─ store/      useAppStore.ts
│  ├─ components/ TitleBar Sidebar DetailPane OverviewPanel SkillDocPanel(lazy) SecurityPanel(lazy)
│  │              Onboarding ConfirmDialog Toaster BrandMark ui/primitives.tsx
│  └─ test/setup.ts + 同目录 *.test.ts(x)
├─ src-tauri/
│  ├─ Cargo.toml build.rs tauri.conf.json capabilities/default.json icons/
│  └─ src/ main.rs lib.rs error.rs models.rs paths.rs frontmatter.rs audit.rs scanner.rs
│          db.rs legacy.rs deps.rs agents.rs mounts.rs state.rs watcher.rs commands.rs
├─ scripts/
│  ├─ check-bundle.mjs check-dist.mjs package-portable.mjs verify-release.mjs
│  ├─ measure-startup.mjs bench-ui.mjs e2e-real.mjs
├─ .github/workflows/ci.yml .github/rulesets/main.json .github/ISSUE_TEMPLATE/ PULL_REQUEST_TEMPLATE.md
├─ docs/screenshots/app.png
└─ assets/icon-source.png
```

本地保留但不入库：`vault/`、`_deps/`、`SkillManager_V0.1.8/`、`历史版本/`、`启动.bat`、`当前版本.md`、`变更记录.md`、`node_modules/`、`dist/`、`src-tauri/target/`、`release/`。

## 环境变量

| 变量 | 作用 |
|---|---|
| `SKILLMANAGER_HOME` | 显式指定 workspace（必须包含 `vault/_packs` 且为绝对路径）；无效时报错不回退 |
| `SKILLMANAGER_DATA_DIR` | 覆盖应用数据目录（隔离 DB / 测试用） |
| `SKILLMANAGER_TRACE_FILE` | 追加启动追踪 JSONL（`ui_ready` 事件，含 `ready_ms`） |
| `VITE_USE_MOCK=1` | 非 Tauri 环境强制加载 Mock 数据（仅开发/基准） |
| `CHROME_PATH` | 指定 `bench:ui` 使用的 Chromium/Edge/Chrome |

## 常见改动入口

- **新增 IPC 命令**：`commands.rs` 写薄封装 → `lib.rs` 注册 → `src/lib/types.ts` + `api.ts` → store → 测试 → SPEC §4.6。
- **新增扫描字段**：`scanner.rs` → `db.rs` schema/upsert/查询 → models → 前端类型/UI → 测试。注意 `user_version` 与旧 DB 重建策略（V1 直接重建索引文件）。
- **新增审计规则**：`audit.rs`（含测试与脱敏）→ SPEC §4.5 → `SecurityPanel` 展示会自动读取 `ruleId/title/severity`。
- **新增界面面板**：放 `src/components/`，若体积较大用 `React.lazy`；`npm run size` 验证首屏预算。
- **发布**：更新三处版本号（`package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`）→ CHANGELOG → `npm run tauri build` → `package:portable` → `verify:release` → git tag。
