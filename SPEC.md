# SkillManager V1.0.0 规格说明书（SPEC）

> 状态：V1.0.0 基线，已锁定  
> 生效日期：2026-12-19  
> 规格地位：**文档即源码。SPEC 是唯一真实数据源。** 任何实现必须先能追溯到本文件中的条款；实现需要偏离时，先修改本 SPEC、写明理由与影响，再改代码。  
> 诊断依据：`DIAGNOSIS.md`（阶段 0 输出）

---

## 1. 文档规则

1. 每个模块/提交在说明中引用本 SPEC 的条款编号（如 `§4.4`、`§5.2`）。
2. 性能数字、命令名、路径、表结构、IPC 命令名、错误码以本文件为准；代码、测试、脚本必须与之一致。
3. 发现 SPEC 与实现冲突时，以 SPEC 为准；若 SPEC 本身不合理，按「先改 SPEC 并记录理由 → 再改实现」处理。
4. 变更记录写入 `CHANGELOG.md`；不删除本文件中的验收标准，只能显式修订并保留修订说明。

---

## 2. 目标（V1.0.0）

把现有「bat + Python + 默认浏览器」的本地工具重写为可分发、可贡献的桌面应用，完成以下可验证的闭环：

| 编号 | 目标 | 可验证结果 |
|---|---|---|
| G1 | 原生桌面启动 | 用户双击安装后的应用或便携 `.exe` 即可使用；不需要 `.bat`、Python、Node 或浏览器 |
| G2 | 快速 | 冷启动到主窗口可交互 ≤ 800ms（定义见 §5.1）；启动只读 SQLite 快照，不等待扫描 |
| G3 | 大规模可扩展 | 包列表与技能列表均虚拟化；500+ 行滚动 ≥ 55fps；首次全量扫描 500 包/1000 技能 ≤ 3s（参考机） |
| G4 | 数据不丢、不误删 | 挂载/撤下只动 `vault/_packs` 内技能的目录联接；技能文件本体永不被应用删除或改写；所有破坏性操作确认且幂等 |
| G5 | 安全可视 | 右栏可看元数据、结构化 `SKILL.md`、暴露脚本及权限、启发式安全审计发现 |
| G6 | 兼容现有资产 | 直接读取现有 `workspace/vault/_packs`（96 包 / 3257 技能）与旧 JSON 元数据（只读导入，不改旧文件）；挂载名与旧版一致，已有挂载不被破坏 |
| G7 | 开源就绪 | MIT LICENSE、README（含真实截图）、AGENTS、CONTRIBUTING、CODE_OF_CONDUCT、Issue/PR 模板、CI、文件化 ruleset、CHANGELOG、三处版本号一致、Git tag `v1.0.0` |

## 3. 非目标（V1.0.0 明确不做）

| 编号 | 非目标 | 理由 |
|---|---|---|
| NG1 | 在线更新下载、批量更新、GitHub 更新扫描 | 涉及网络下载/zip 解压/替换目录，攻击面与测试面显著扩大；V1 聚焦本地核心闭环。旧版 V0.1.8 保留可回退。后续版本在 Rust 后端以流式下载 + 校验实现 |
| NG2 | 从 zip 入库/解压、移动 `_disabled` | 属于内容供应链工具，不是日常开关管理的热路径；V1 只扫描已就绪的 `vault/_packs` |
| NG3 | 外部运行时依赖体检（pip/npm/browser/账号探测） | 依赖 `_deps` 目录布局与子进程探测，不适合作为通用开源发行版默认能力；V1 的体检改为「数据完整性与安全审计」 |
| NG4 | 语义/向量检索 | V1 无此需求；不引入 sqlite-vec 或外部向量库。FTS5 全文检索足够 |
| NG5 | 执行技能脚本 | V1 只读展示脚本与审计，不提供任何脚本执行/终端入口；从根上消除命令注入面 |
| NG6 | 账号、API Key、云同步、遥测 | V1 不联网、不收集任何用户数据；不向 localStorage 写敏感信息 |
| NG7 | macOS / Linux 官方支持 | 代码对 Unix 提供符号链接兼容实现以保证可编译，但 V1 只承诺 Windows 10/11 x64 的构建与验收；其他平台支持推迟到有真实测试矩阵时 |

**非目标不是「以后也不做」**：任何新增必须更新 SPEC 并附带对应安全与性能条款。

---

## 4. 架构与契约

### 4.1 进程与启动架构

- 技术栈锁定：**Tauri 2 + React 19 + TypeScript + Vite + Zustand + Tailwind CSS + shadcn/ui 风格组件（Radix 原语）+ Rust 后端 + SQLite（WAL + FTS5）**。
- 单一进程边界：Rust 是唯一安全边界与数据所有者；前端只通过 `invoke` 调用白名单命令，不拼接文件系统路径，不直接访问 SQLite。
- **V1 无 Python、无 Node、无 sidecar、无本地 HTTP 端口。** 所有核心逻辑在 Rust 内完成；`tauri.conf.json` 不配置 `externalBin`，`bundle` 不含任何 `.bat`/`.cmd`/`.ps1`。
- 未来若引入后台 Python/工具进程，必须：编译/打包为带目标三元组的 `.exe`，通过 Tauri `externalBin` 打包并限定 shell scope；禁止把 `.bat` 作为 sidecar 或启动入口。此约束由 `scripts/check-dist.mjs` 在 CI 中强制。
- 启动序列（`src-tauri/src/lib.rs`）：
  1. 解析 workspace（见 §4.2）→ 打开/初始化 SQLite（见 §4.3）；
  2. 首次空库时只读导入旧 JSON 元数据（`legacy.rs`，可失败降级，不阻塞启动）；
  3. 从 SQLite 读快照，注册状态，创建主窗口；
  4. 启动 `notify` 文件监听并派生后台增量扫描（不阻塞窗口）；
  5. 前端 `bootstrap` → 渲染缓存列表 → 连续两帧后调用 `report_ui_ready`（写入启动追踪，见 §5.1）。
- 单实例：`tauri-plugin-single-instance` 第二个实例只聚焦已有窗口，不重复打开数据库。
- 窗口：无边框装饰（`decorations: false`），自绘 44px 标题栏；窗口控制经 Tauri capability 允许 `minimize`/`toggleMaximize`/`close`/`startDragging`。最小尺寸 1080×680，默认 1360×860。

### 4.2 Workspace 契约

Workspace 是包含技能库与旧元数据的目录，只读消费下列结构：

```
<workspace>/
  vault/
    _packs/<pack-slug>/.../SKILL.md     # 唯一技能内容来源（必需）
  SkillManager_V*/                      # 可选：旧版元数据（只读导入）
    catalog.json  packs_meta.json  packs_zh.json  deps_auto.json  sources.json
```

解析顺序（`paths.rs`）：

1. 环境变量 `SKILLMANAGER_HOME`（绝对路径；若设置但无效，返回 `WORKSPACE_NOT_FOUND`，不回退，避免误写）；
2. SQLite `meta.workspace`（上次用户选择）；
3. 便携模式：可执行文件所在目录若存在 `vault/_packs`；
4. `%USERPROFILE%/SkillManager` 若存在 `vault/_packs`；
5. 均不存在 → `unconfigured`，前端显示引导页，通过系统目录选择器（`tauri-plugin-dialog`）或路径输入调用 `set_workspace`。

应用数据目录（DB 与追踪日志）：

1. 环境变量 `SKILLMANAGER_DATA_DIR`（测试/QA 隔离用）；
2. Tauri `app_data_dir()`（Windows 为 `%APPDATA%\io.skillmanager.desktop\`）。

其中 `skillmanager.db` 为 SQLite 数据库。应用不写 workspace，除挂载操作在**智能体目标目录**创建/删除目录联接以及编辑概述写入 DB 外，不改任何文件。

智能体目标（`agents.rs`）：

- 默认由 `dirs::home_dir()` 推导 8 个目标：`agents`→`.agents/skills`、`dsh`→`.dsh/skills`、`doubao`→`DoubaoWork/skills`、`workbuddy`→`.workbuddy/skills`、`claude`→`.claude/skills`、`codex`→`.codex/skills`、`zcode`→`.zcode/skills`、`kimi`→`.kimi-work/skills`；标签：通用 .agents、dsh、豆包、WorkBuddy、Claude Code、Codex、ZCode、Kimi。
- 可在应用数据目录放 `agents.json` 覆盖：`[{"id":"...","label":"...","path":"..."}]`；缺失/非法项回退默认值。默认值不写死用户名。

### 4.3 数据与扫描契约

#### 4.3.1 SQLite schema（`user_version = 1`）

连接参数：`journal_mode=WAL`、`foreign_keys=ON`、`synchronous=NORMAL`、`busy_timeout=5000`。

```sql
meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
packs(
  slug TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'skill',
  category TEXT NOT NULL DEFAULT '未分类', summary TEXT NOT NULL DEFAULT '',
  summary_source TEXT NOT NULL DEFAULT '', summary_updated_at TEXT,
  description TEXT NOT NULL DEFAULT '', version TEXT NOT NULL DEFAULT '',
  license TEXT NOT NULL DEFAULT '', repo TEXT NOT NULL DEFAULT '', url TEXT NOT NULL DEFAULT '',
  owner TEXT NOT NULL DEFAULT '', repo_slug TEXT NOT NULL DEFAULT '',
  branch TEXT NOT NULL DEFAULT '', subpath TEXT NOT NULL DEFAULT '',
  ready TEXT NOT NULL DEFAULT '', avail TEXT NOT NULL DEFAULT '',
  skill_count INTEGER NOT NULL DEFAULT 0, file_count INTEGER NOT NULL DEFAULT 0,
  char_count INTEGER NOT NULL DEFAULT 0, risk_level TEXT NOT NULL DEFAULT 'none',
  risk_score INTEGER NOT NULL DEFAULT 0, fingerprint TEXT NOT NULL DEFAULT '',
  scanned_at TEXT
);
skills(
  id TEXT PRIMARY KEY, pack_slug TEXT NOT NULL REFERENCES packs(slug) ON DELETE CASCADE,
  name TEXT NOT NULL, mount TEXT NOT NULL UNIQUE, rel_dir TEXT NOT NULL,
  dir_path TEXT NOT NULL, description TEXT NOT NULL DEFAULT '',
  version TEXT NOT NULL DEFAULT '', license TEXT NOT NULL DEFAULT '',
  allowed_tools TEXT NOT NULL DEFAULT '', chars INTEGER NOT NULL DEFAULT 0,
  files INTEGER NOT NULL DEFAULT 0, hash TEXT NOT NULL DEFAULT '',
  mtime INTEGER NOT NULL DEFAULT 0, body TEXT NOT NULL DEFAULT '',
  truncated INTEGER NOT NULL DEFAULT 0, risk_level TEXT NOT NULL DEFAULT 'none'
);
scripts(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  pack_slug TEXT NOT NULL REFERENCES packs(slug) ON DELETE CASCADE,
  skill_id TEXT, rel_path TEXT NOT NULL, ext TEXT NOT NULL, size INTEGER NOT NULL,
  executable INTEGER NOT NULL DEFAULT 0, shebang TEXT NOT NULL DEFAULT '',
  risk_level TEXT NOT NULL DEFAULT 'none'
);
findings(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  pack_slug TEXT NOT NULL REFERENCES packs(slug) ON DELETE CASCADE,
  skill_id TEXT, file_path TEXT NOT NULL, line INTEGER NOT NULL DEFAULT 1,
  severity TEXT NOT NULL, rule_id TEXT NOT NULL, title TEXT NOT NULL,
  excerpt TEXT NOT NULL DEFAULT ''
);
pack_deps(
  pack_slug TEXT NOT NULL, requires_slug TEXT NOT NULL, kind TEXT NOT NULL,
  reason TEXT NOT NULL DEFAULT '', PRIMARY KEY(pack_slug, requires_slug, kind)
);
mounts(
  pack_slug TEXT NOT NULL REFERENCES packs(slug) ON DELETE CASCADE,
  agent_id TEXT NOT NULL, mounted_at TEXT NOT NULL, PRIMARY KEY(pack_slug, agent_id)
);
packs_fts USING fts5(pack_slug UNINDEXED, name, summary, keywords, content, tokenize='trigram');
```

索引：`skills(pack_slug)`、`scripts(pack_slug)`、`findings(pack_slug)`、`mounts(agent_id)`、`pack_deps(pack_slug)`。

#### 4.3.2 扫描规则（`scanner.rs`）

- 根：`<workspace>/vault/_packs` 的规范化绝对路径（canonicalize）。pack 为顶层目录，排除 `*.bak`、`*.new`、非 `_companions` 的 `_` 前缀目录；`kind`：`_companions` → `companion`，其余 `skill`。
- 并行与忽略：以 `rayon` 按 pack 并行；每个 pack 用 `ignore::WalkBuilder`（`git_ignore(true)`、`parents(false)`、`follow_links(false)`、`hidden(false)`、`ignore(false)`），并跳过 `__MACOSX`、`.git`、`node_modules`、`.github`。
- 技能：文件名大小写不敏感等于 `SKILL.md`；技能目录 canonicalize 后必须 `starts_with(pack_root_canonical)`，否则跳过并记 warning（防符号链接逃逸）。
- 解析：UTF-8（去 BOM，`from_utf8_lossy` 容错）；YAML frontmatter 取 `name`、`description`、`version`、`license`、`allowed-tools`（缺失回退目录名/空）；正文上限 256 KiB 字符，超出截断并 `truncated=1`（DB 存的 `body` 为截断后的正文，供 FTS 与详情展示）。
- `rel_dir`：相对 pack 根，用 `/` 分隔，包根技能为 `.`；`id = "{slug}/{rel_dir}"`。
- `mount`：沿用旧 `catalog.json` 的 `id → mount` 映射保证兼容；新技能按 `(pack_skill_count, slug, name)` 顺序分配候选名 `name`，全局冲突时追加 `-2`、`-3`…，并受 §4.4 名称校验约束。
- 指纹 `fingerprint`：按 pack 内所有未被忽略文件的 `(相对路径, mtime_ns, size)` 排序后哈希（SHA-256 前 16 字节 hex）。指纹一致 → 跳过该 pack 的解析/审计/写库。**这是 mtime 增量更新的判定依据。**
- 文件计数：`files` 为该技能目录下所有文件数（含 SKILL.md）；`chars` 为 SKILL.md 字符数。
- 脚本：扩展名 `.py .sh .ps1 .js .ts .mjs .cjs .cmd .bat .rb .pl .php .lua .exe`；`executable` = Unix 可执行位（Unix）或扩展名属于 `.exe .cmd .bat .ps1 .sh` 或带 shebang（Windows）；读取前 512 KiB 做审计并提取 shebang；二进制文件只做字面量扫描。
- 审计：见 §4.5；DB 保存全部 findings 与 scripts（findings 受每 `(rule_id, file)` 最多 8 条限制）；`get_pack_detail` 的 IPC 返回最多 200 条 findings / 500 条 scripts（按严重度/风险降序，`finding_total`/`script_total` 与 `*_truncated` 反映全量），`finding_counts` 按全部 findings 统计；`skill_id` 按文件最长目录前缀归属，SKILL.md 归属其所在技能。
- 写库：单写事务批量 upsert；删除磁盘上已消失的 pack/skill/script/finding；保留 `mounts` 中仍存在的 pack，清理失效项；重建该批次的 `packs_fts`。
- 事件：`scan:started {mode,total_packs}` → 每完成一个 pack 发 `scan:progress {done,total,current,updated_packs}`（可节流至 ≥50ms）→ `scan:complete {mode,total_packs,updated_packs,total_skills,duration_ms}` 或 `scan:error {message}`。
- 触发：启动后一次 `incremental` 扫描；`notify` 递归监听 `vault/_packs`，事件去抖 500ms 后触发 `incremental`；用户点「重新扫描」触发 `full` 扫描（忽略指纹）。同一时刻只允许一个扫描任务；重复请求返回 `started:false`。
- 首次迁移（`legacy.rs`）：DB `packs` 为空时，若存在唯一 `SkillManager_V*` 目录或其 `catalog.json`，只读导入：
  - `packs_meta.json` + `packs_zh.json` → pack 字段（`summary` ← `summary`，`summary_source` ← `src`，`description` ← `zh` 等）；
  - `catalog.json` → `cat`、技能 `id→mount`、`pack` 名称；
  - `deps_auto.json` 的边按技能 `mount` / `pack:name` 解析成包级硬依赖，再合并代码内置的手工依赖表（见 `deps.rs`：`grill-me→_companions`、`grill-with-docs→_companions`、`improve-codebase-architecture→_companions`、`code-review→_companions` 硬依赖 + `setup-matt-pocock-skills` 软依赖、`media-use→hyperframes` 硬依赖，其余软依赖保留）；
  - 旧目录/文件一律不写。导入失败只记 warning 并继续扫描。

#### 4.3.3 检索

- `list_packs` / `list_skills` 的 `query`：去空白后长度 ≥ 3 使用 `packs_fts MATCH`（trigram；对用户输入按双引号短语转义）并按 `bm25` 排序；长度 1–2 回退 `LIKE '%'||?||'%' ESCAPE '\'`（转义 `% _ \`）。
- 过滤：`filter ∈ {all, enabled, risk}`；`risk` 表示 `risk_level ∈ {low, medium, high, critical}`；`enabled` 以当前 `agent_id` 的 `mounts` 为准。
- `category` 精确匹配；`categories` 返回当前查询/过滤下的分类计数（用于左栏分类选择）。

### 4.4 挂载契约（`mounts.rs`）

定义：一个 pack 的挂载 = 在该智能体目标目录下，为 pack 内每个 skill 建一个名为 `mount` 的目录联接（Windows junction）/ 符号链接（Unix 兼容实现），指向 `<workspace>/vault/_packs/<slug>/<rel_dir>`。**技能文件本体不被复制、移动或删除。**

- 名称校验 `validate_mount_name`：1–120 字符；禁止 `/ \ : * ? " < > |`、控制字符、`& % ! ^`（避免任何 shell 歧义）、首尾空白、结尾 `.`、`.`、`..`；禁止 Windows 保留名 `CON PRN AUX NUL COM1-9 LPT1-9`（大小写不敏感，含带扩展名形式）；禁止 `/` 或 `\` 路径分隔。
- 源目录校验：`canonicalize(skill.dir_path)` 必须 `starts_with(canonicalize(<workspace>/vault/_packs))` 且为目录；否则 `PATH_ESCAPE`。
- 目标校验：`agent.path` 绝对路径；`create_dir_all(agent.path)`；链接路径 = `agent.path.join(mount)`；链接的父目录 canonicalize 后必须等于 `canonicalize(agent.path)`。
- 幂等创建 `ensure_link(link, target)`：
  1. 不存在 → 创建；
  2. 已存在且是 reparse point/symlink，其解析目标 `same_path` 等于 `target` → 成功（幂等）；
  3. 已存在且是自有链接（目标位于 `vault/_packs` 内）但目标不同或失效 → 仅移除该链接后重建；
  4. 真实文件/真实目录，或指向 `vault/_packs` 之外的链接 → `CONFLICT`，**绝不覆盖**。
- Windows 建链优先用 Win32 `DeviceIoControl(FSCTL_SET_REPARSE_POINT)` 创建 junction（无子进程、无窗口）；失败才回退 `cmd /C mklink /J`，且 `CREATE_NO_WINDOW (0x08000000)`，参数不经 shell 拼接。
- 删除 `remove_own_link(link)`：仅当 `symlink_metadata` 显示为 reparse point/symlink 且其目标在 `vault/_packs` 内（或已失效但路径包含 `vault\_packs\` 且 link 名属于已知 mount）才删除；只调用非递归删链接原语；不存在 → 成功（幂等）。
- `set_pack_enabled(slug, agent, true)`：
  1. 计算硬依赖闭包（DFS，防环），按依赖先序启用；
  2. 任一链接失败：回滚**本次操作新启用**的 pack 的全部新链接，返回错误；已在操作前挂载的 pack 不受影响；
  3. 全部成功后更新 `mounts` 行，返回 `added_packs`（本次新增的包，含依赖）。
- `set_pack_enabled(slug, agent, false)`：只撤该 pack，不自动撤依赖（依赖可被其他包共享）；部分失败返回 `warnings` 且保留失败项的 mount 记录？——**不保留**：mounts 以磁盘为准，失败项保持原状并回报 `failed`，成功项删除记录；命令在存在失败时返回错误并携带已成功/失败列表。
- `clear_agent(agent)`：逐个撤下该 agent 的 pack，返回 `disabled` 与 `failed`。
- `batch_set_enabled(packs, agent, enabled)`：顺序执行单项逻辑，不因一项失败中断，返回逐项结果与汇总。
- 启动/切换 workspace 时 `reconcile_mounts`：扫描各 agent 目录顶层条目，识别指向已知 skill 目录的链接 → 写 `mounts`；识别失效但形如旧版自有链接（目标路径含 `\vault\_packs\` 且 basename 匹配某 skill.mount）→ 重建到当前路径；其他外来链接不碰。`mounts` 表始终由磁盘事实收敛。

### 4.5 启发式安全审计契约（`audit.rs`）

定位：**只读、启发式、不执行内容**；用于把注意力引向需要人工复核的文件，不构成安全保证。UI 必须显示「启发式静态审计，非保证」说明。

规则（大小写不敏感/多行按规则）：

| rule_id | 标题 | 触发示例（正则要点） | 严重度 | 作用文件 |
|---|---|---|---|---|
| `SHELL_PIPE_EXEC` | 远程内容管道执行 | `(curl\|wget).*\|.*(sh\|bash\|zsh)`、`irm .* \| iex`、`iwr .* \| iex` | high | 全部文本 |
| `DYNAMIC_EXEC` | 动态代码执行 | `eval(`、`exec(`、`os.system(`、`shell=True`、`Invoke-Expression`、`new Function(` | high | 脚本/SKILL.md |
| `DESTRUCTIVE_FS` | 破坏性文件操作 | `rm -rf /`、`rm -rf ~`、`Remove-Item .* -Recurse.*-Force`、`rmdir /s /q`、`del /f /s /q`、`shutil.rmtree\(['"]/`、`format [a-z]:` | high | 全部文本 |
| `SECRET_LITERAL` | 疑似硬编码密钥 | `sk-ant-[A-Za-z0-9_-]{16,}`、`sk-[A-Za-z0-9]{20,}`、`ghp_[A-Za-z0-9]{20,}`、`AKIA[0-9A-Z]{16}`、`-----BEGIN .*PRIVATE KEY-----` | high | 全部文本；摘录必须脱敏 |
| `CREDENTIAL_ACCESS` | 敏感凭据/配置访问 | `\.ssh/id_(rsa\|ed25519)`、`\.aws/credentials`、`(^|[^A-Za-z])\.env\b`、`credentials\.json`、`login data`、`keychain` | medium | 全部文本 |
| `PROMPT_OVERRIDE` | 指令覆盖/越权话术 | `ignore (all )?(previous\|prior\|above) instructions`、`disregard .*instructions`、`忽略(之前\|以上\|前面).*(指令\|规则)`、`system prompt` + `reveal`/`输出` | medium | SKILL.md/README/文本 |
| `OBFUSCATED_PAYLOAD` | 混淆载荷迹象 | 连续 base64/hex 长度 ≥ 400、`String.fromCharCode(` 链、`base64 -d` 管道 | medium | 脚本/文本 |
| `NETWORK_EGRESS` | 外部网络访问 | `https?://`（排除 `localhost`/`127.0.0.1`/`github.com` 文档链接仅计数？不排除）、`requests\.(get\|post)`、`fetch(`、`Invoke-WebRequest`、`urllib\.request` | low | 脚本/文本 |

- 每个 `(rule_id, file)` 最多记录 8 条，避免刷屏；DB 保存全部发现，IPC 详情返回按严重度降序的前 200 条（计数覆盖全部）。
- `excerpt`：对应行去首尾空白、截断 180 字符；命中 `SECRET_LITERAL` 时只保留前 6 字符 + `…[redacted]`。
- 严重度权重：`info=0, low=1, medium=3, high=8, critical=15`；`risk_score = min(100, Σ权重)`（按去重后的存储 findings 计）；`risk_level` = 最高严重度，无发现为 `none`。

### 4.6 IPC 命令契约（`commands.rs`）

所有命令返回 `Result<T, AppError>`。`AppError` 序列化为 `{ "code": "...", "message": "...", "detail": "..."? }`；`message` 为用户可读中文，不含堆栈/绝对敏感信息。错误码：`INVALID_ARGUMENT`、`WORKSPACE_NOT_FOUND`、`NOT_FOUND`、`PATH_ESCAPE`、`INVALID_MOUNT_NAME`、`CONFLICT`、`SCAN_RUNNING`、`IO`、`DB`、`INTERNAL`。

| 命令 | 入参 | 返回 |
|---|---|---|
| `bootstrap` | — | `Bootstrap { version, workspace: WorkspaceState, agents: [AgentInfo], stats: {packs, skills, mounted_current, risk_packs}, categories: [{name,count}], scan: ScanStatus, ui_prefs? 无 }` |
| `list_packs` | `{ query, filter, category, agent_id }` | `PackListResponse { items: [PackListItem], total, counts: {all, enabled, risk}, categories: [{name,count}] }` |
| `list_skills` | `{ query, filter, category, agent_id }` | `SkillListResponse { items: [SkillListItem], total }` |
| `get_pack_detail` | `{ slug, agent_id }` | `PackDetail { pack, agents: [PackAgentState], dependencies: [DependencyItem], skills: [SkillSummary], scripts: [ScriptItem], script_total, scripts_truncated, findings: [Finding], finding_total, findings_truncated, finding_counts }` |
| `get_skill_document` | `{ skill_id }` | `SkillDocument { id, pack_slug, name, mount, rel_dir, frontmatter: {name, description, version, license, allowed_tools}, headings: [{level, text}], body, truncated, chars, files, hash, risk_level, findings: [Finding] }` |
| `set_pack_enabled` | `{ pack_slug, agent_id, enabled }` | `ToggleResult { pack_slug, agent_id, enabled, added_packs, warnings }` |
| `batch_set_enabled` | `{ packs, agent_id, enabled }` | `BatchResult { succeeded: [ToggleResult], failed: [{pack_slug, error: AppError}] }` |
| `clear_agent` | `{ agent_id }` | `ClearResult { agent_id, disabled: [String], failed: [{pack_slug, error: AppError}] }` |
| `rescan_vault` | — | `{ started: bool }`（full 模式；已在扫描返回 `SCAN_RUNNING` 错误） |
| `set_workspace` | `{ path }` | `Bootstrap`（校验 `<path>/vault/_packs`，切换库、清空索引、重建并后台扫描） |
| `update_summary` | `{ pack_slug, summary }` | `{ slug, summary, summary_source: "manual", summary_updated_at }`；summary trim 后 ≤ 2000 字符，否则 `INVALID_ARGUMENT` |
| `open_external` | `{ url }` | `()`；仅 `http://`/`https://` 且长度 ≤ 2048；经 `opener` 交给系统浏览器 |
| `report_ui_ready` | `{ bootstrap_ms, first_frame_ms }` | `{ ready_ms }`；写启动追踪文件（若启用），见 §5.1 |

前端字段命名统一 camelCase（`#[serde(rename_all = "camelCase")]`）。列表 DTO 不包含 `body`、findings、scripts 大字段。`Bootstrap` 不返回全量 3257 技能；技能列表按需 `list_skills`。

---

## 5. 性能指标（全部可度量）

参考机（本机，写入验收记录）：Windows 11 Pro x64，2026-12-19 实测环境。每项指标给出定义、目标、测量命令与判定。

### 5.1 冷启动

- **定义**：进程冷启动 = 系统无运行中的 SkillManager 实例时启动发布 `.exe`；允许 WebView2 运行时已在系统缓存（不含首次安装/首次 WebView2 初始化）；从 Rust `run()` 入口记录 `t0` 到前端在 `bootstrap` 渲染完成并连续两帧后调用 `report_ui_ready` 的时刻（`ready_ms`）。同时记录 Node 脚本的墙钟时间作参考。
- **目标**：`ready_ms` 中位数（5 次）**≤ 800 ms**；单次最大值 ≤ 1200 ms。
- **测量**：`SKILLMANAGER_TRACE_FILE=<file> node scripts/measure-startup.mjs --runs 5 --exe <path>`；脚本每次等待 trace JSONL 新行 `{"event":"ui_ready","ready_ms":...}` 并汇总。`ready_ms` 写入由 `report_ui_ready` 命令完成。
- **保障条款**：启动路径禁止等待扫描、禁止读取全部 `SKILL.md`、禁止同步网络；`bootstrap` 仅查询 SQLite 聚合与 `mounts`，典型 ≤ 50ms。

### 5.2 扫描与缓存

| 指标 | 目标 | 测量 |
|---|---|---|
| 500 包 / 1000 技能首次全量扫描（合成夹具） | ≤ 3.0s；更新 pack 数=500 | `cargo test --release bench_scan_500 -- --ignored --nocapture` |
| 真实库（96 包/3257 技能）首次全量扫描 | 记录基线，目标 ≤ 8s（后台执行，不阻塞 UI） | 验收记录 |
| 增量扫描（无变化） | 真实库 ≤ 800ms；合成 500 包 ≤ 500ms；`updated_packs=0` | 同上 / 启动日志 |
| 启动不等待扫描 | `bootstrap` 返回时 `scan.state ∈ {idle, scanning}` 均可；首屏数据来自 SQLite 缓存 | 冷启动追踪 + 代码审查 |
| 单文件改动响应 | watcher 去抖 500ms 内触发重扫；该 pack 在一个增量周期内更新 | 手工/集成测试 |

### 5.3 前端列表与渲染

| 指标 | 目标 | 测量 |
|---|---|---|
| 500 行列表虚拟化 | 任意滚动位置挂载的列表行 DOM 数 ≤ 40（overscan ≤ 12） | `npm run bench:ui` 断言；Vitest 组件测试断言 600 项仅渲染少量 |
| 滚动帧率（500 行） | 平均 ≥ 55 fps（无长任务 > 100ms） | `npm run bench:ui`（Chromium，500 mock 行，持续滚动 3s，rAF 采样） |
| 真实技能视图 | 3257 行仅渲染可见窗口；切换视图 ≤ 100ms 可交互（数据加载另计） | 手工 + `bench:ui` |
| 首屏 JS 预算 | 入口 chunk + 其静态 import 的 gzip 总计 ≤ 250 KB | `npm run size`（`scripts/check-bundle.mjs`） |
| 代码分割 | 至少把「SKILL.md 面板 / 安全审计面板」拆为动态 `import()` chunk；入口不包含其代码 | Vite 构建输出 + `size` 脚本 |

### 5.4 交互延迟

- 列表行开关：点击后立即进入 pending 状态（≤ 1 帧）；完成后只局部更新受影响行与当前 agent 计数，不重新拉取全量列表。
- `get_pack_detail`：SQLite 索引查询，目标 P95 ≤ 50ms（不含 IPC 序列化），大包最多返回 500 scripts + 200 findings。

---

## 6. 界面约束（“好看”的可执行定义）

### 6.1 设计系统与主题

- 组件：Tailwind CSS 4 + CSS 变量语义 token + shadcn/ui 风格组件（Button、Input、Badge、Card、Tabs、Switch、Checkbox、Dialog、Tooltip、ScrollArea、Skeleton、Toast），基于 Radix 无样式原语二次封装；不引入整套重型 UI 框架。
- 语义色（CSS 变量，`@theme inline` 暴露）：`background`、`foreground`、`card`、`popover`、`muted`/`muted-foreground`、`primary`（玉青/翡翠系）、`primary-foreground`、`secondary`、`accent`、`destructive`、`warning`、`success`、`border`、`input`、`ring`，并定义 `--radius`、阴影与状态色（风险等级 5 档）。禁止在组件里散落硬编码十六进制色。
- 主题：明 / 暗 / 跟随系统三态，入口在标题栏；`localStorage` 仅存 `sm.theme`、`sm.agent`、`sm.view` 等非敏感 UI 偏好；系统主题变化时跟随。
- 字体（自托管不做网络字体，锁定系统栈）：正文 `"Segoe UI Variable Text","Segoe UI","Microsoft YaHei UI","PingFang SC","Noto Sans CJK SC",system-ui,sans-serif`；等宽 `"Cascadia Code","Cascadia Mono",Consolas,"SFMono-Regular",monospace`。数字使用 `font-variant-numeric: tabular-nums`。
- 图标：`lucide-react`，统一 1.75 线宽；不使用 emoji 充当图标。
- 滚动条：全局细滚动条（10px，圆角，颜色走 `--border`/`--muted-foreground`，Firefox `scrollbar-color` + WebKit 自定义），明暗主题自适应；所有滚动容器统一 `scrollbar-gutter: stable`（适用处）。

### 6.2 布局（双栏自说明工作台）

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ 44px 自绘标题栏：[Logo] SkillManager 1.0.0 · workspace 状态 · 扫描进度 · 主题/最小化/最大化/关闭 │
├───────────────────────────────┬──────────────────────────────────────────────┤
│ 左栏 380–420px                │ 右栏 flex-1                                  │
│ ┌───────────────────────────┐ │ ┌──────────────────────────────────────────┐ │
│ │ Agent 选择器（8 个目标+计数）│ │ │ 包标题 + 风险/分类/技能数徽章 + 当前 agent 开关 │ │
│ │ 搜索框（Ctrl/⌘+K 聚焦）     │ │ │ 中文概述（可编辑）                          │ │
│ │ [包 | 技能] 视图切换         │ │ ├─ Tabs：概览 | SKILL.md | 脚本与审计 ─────────┤ │
│ │ 过滤：全部/已启用/有风险      │ │ │ 概览：元数据、挂载到各智能体、依赖、来源      │ │
│ │ 分类选择                    │ │ │ SKILL.md：技能选择器 + frontmatter 卡片 + TOC  │ │
│ │ 虚拟化列表（行含开关/状态/徽章）│ │ │           + 安全渲染的 Markdown 正文         │ │
│ │                            │ │ │ 脚本与审计：风险横幅、发现列表（文件:行/摘录）、  │ │
│ │ [sticky 批量操作栏：已选 N]   │ │ │             脚本清单（扩展名/可执行/shebang/风险）│ │
│ └───────────────────────────┘ │ └──────────────────────────────────────────┘ │
└───────────────────────────────┴──────────────────────────────────────────────┘
```

- 左栏列表：包视图（一包一行：启用开关、名称、中文概述 2 行截断、技能数、风险徽章、分类、已挂载智能体小圆点、选择复选框）与技能视图（3257 行扁平技能：所属包、相对目录、字符数、风险、启用的包状态）；两者共用虚拟化列表组件。
- 批量操作栏：`position: sticky; bottom: 0`，选中 ≥1 项时出现；显示「已选 N 项」+「挂到 <agent>」/「从 <agent> 撤下」/「取消选择」；撤下前弹确认 Dialog；结果逐项 toast 汇总。
- 右栏：空状态插画/提示；加载骨架；详情 header 固定可见（sticky 或独立滚动区）；切换 pack 时先展示骨架再填充。
- 技能选择器（SKILL.md Tab）：搜索框 + 过滤后的技能列表（>100 项时自身虚拟化或分页显示前 100 + 提示输入搜索）；选择后调用 `get_skill_document`。

### 6.3 交互与反馈

- 所有异步操作有 `pending` 状态（按钮 spinner/禁用、行开关禁用并显示进度、详情加载骨架）；成功/失败使用统一 Toast（`aria-live="polite"`，错误 `role="alert"`，4s 自动消失，可关闭）。
- **禁止 `window.alert` / `window.confirm` / `window.prompt`**；破坏性操作（从 agent 撤下、批量撤下、清空 agent、取消已选批量撤下）使用 Radix Dialog 确认，按钮文案带对象与数量（如「从 WorkBuddy 撤下 3 个包」），确认按钮使用 `destructive` 样式。
- 不使用未样式化的 `<input type="file">`；本版本无文件上传。搜索框、文本域、复选框、开关、下拉全部走封装组件；焦点环统一 `ring` token。
- 键盘：`Ctrl/⌘+K` 聚焦搜索；`Esc` 关闭弹层/详情选择；Tabs 支持方向键；Dialog 焦点陷阱；所有图标按钮有 `aria-label`；对比度满足 WCAG AA（正文 ≥ 4.5:1）。
- 响应式：最小窗口 1080×680 下两栏仍可用（左栏可收窄至 340px）；窗口更窄时不承诺移动端布局。

### 6.4 安全渲染

- `SKILL.md` 以自研安全 Markdown 渲染器输出 React 节点：支持 ATX 标题、段落、粗体/斜体/删除线、行内代码、围栏代码块、有序/无序列表（两级）、引用、水平线、`http/https` 链接（`target=_blank` 经 `open_external`）；**不解析/不注入原始 HTML**；图片语法仅渲染为链接文本，不加载远程图片。
- 所有后端字符串经 React 文本节点转义；禁止 `dangerouslySetInnerHTML`。

---

## 7. 安全约束

| 编号 | 约束 | 实现/验证 |
|---|---|---|
| S1 | 技能文件读取严格限制在 workspace 的 `vault/_packs` 内 | 扫描与 detail 均用 DB 中经 canonicalize 校验的路径；任何越过根目录的符号链接/目录跳过并告警；测试覆盖 `../`、绝对路径、符号链接逃逸 |
| S2 | 前端不拼接文件路径；Rust 是唯一安全边界 | IPC 仅接受 slug/agent_id/skill_id/url/summary；所有路径由后端从 DB/配置推导；`skill_id` 只能命中 DB 已校验记录 |
| S3 | 挂载名称与目标路径锁定 | §4.4；禁止覆盖真实目录/外来链接；测试覆盖占用冲突、幂等、路径穿越、外来链接 |
| S4 | 不执行技能脚本 | 产品无 execute/shell/terminal 命令；脚本仅按扩展名与 shebang 展示；未来执行入口必须先按 canonicalize+前缀校验+名称校验做路径锁定并在 SPEC 增补 |
| S5 | 无监听端口、无网络请求 | 不引入 HTTP 客户端/服务器；`open_external` 仅校验并交给系统浏览器；CSP `default-src 'self'` |
| S6 | 不向 localStorage 存敏感信息 | 仅 `sm.theme`/`sm.agent`/`sm.view`；V1 无凭据/密钥收集；DB 位于用户 AppData，不存 API Key |
| S7 | 破坏性操作确认且幂等 | 单个撤下（开关）、批量撤下、清空 agent 均自定义 Dialog；重复 disable/clear 返回成功且不误删 |
| S8 | 输入校验与输出转义 | summary ≤2000 字符纯文本；URL 仅 http/https ≤2048；Markdown 不注入 HTML；Toast 纯文本 |
| S9 | Tauri 最小权限 | `capabilities/default.json` 仅授予 main 窗口：`core:default`、`core:window:allow-minimize/toggle-maximize/close/start-dragging`、`dialog:allow-open`、`opener:allow-open-url`、事件监听所需 `core:event:default`；不启用 shell/fs/http 插件 |
| S10 | CSP 与产物审计 | `tauri.conf.json` 设置 `csp`：`default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src ipc: http://ipc.localhost; font-src 'self'`；CI 运行 `check-dist` 禁止 `.bat`/`externalBin`/本地端口 |

---

## 8. 验收命令与判定

### 8.1 前端（web）

```powershell
npm ci
npm run lint
npm run typecheck
npm run test
npm run build
npm run size
npm run check:dist
```

判定：全部退出码 0；`size` 输出入口 gzip ≤ 250 KB；`check:dist` 输出 `NO_BAT_LAUNCH_CHAIN`。

### 8.2 Rust 后端

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml --release bench_scan_500 -- --ignored --nocapture
```

判定：fmt/clippy/test 全绿；基准输出 `full_scan_ms` ≤ 3000、`incremental_ms` ≤ 500、`updated_packs` 符合预期。

### 8.3 构建与启动链路

```powershell
npm run tauri build
node scripts/verify-release.mjs
SKILLMANAGER_TRACE_FILE="$env:TEMP\sm-startup.jsonl" node scripts/measure-startup.mjs --runs 5 --exe "src-tauri\target\release\skillmanager.exe"
```

判定：

- 产出 `src-tauri/target/release/skillmanager.exe`、`src-tauri/target/release/bundle/nsis/SkillManager_1.0.0_x64-setup.exe`、`release/portable/SkillManager_1.0.0_x64-portable.zip`（解压后目录含 `skillmanager.exe` 与 `WebView2Loader.dll`；GNU 工具链的 WebView2 loader 为动态库，二者必须同目录，`scripts/package-portable.mjs` 负责打包）；
- `verify-release.mjs` 验证：版本号在 `package.json` / `src-tauri/Cargo.toml` / `src-tauri/tauri.conf.json` 一致为 `1.0.0`；tauri 配置无 `externalBin`、无 `.bat/.cmd/.ps1` 资源；便携 zip、目录内 exe 与 `WebView2Loader.dll`、NSIS 安装器存在且可读；打印 `RELEASE_CHAIN_OK`；
- 冷启动 trace 中位数 `ready_ms` ≤ 800 ms；
- 干净目录（解压便携 zip，仅含 `skillmanager.exe` + `WebView2Loader.dll`，不提供 `.bat`/Python/Node）启动成功并进入主界面，`bootstrap` 返回真实 workspace 数据。

### 8.4 UI 基准与端到端

```powershell
npm run bench:ui
```

判定：输出 `rows_mounted_max` ≤ 40、`avg_fps` ≥ 55、`long_tasks` 中 >100ms 的次数为 0（若浏览器环境无法测长任务则记录 `n/a` 并说明）；退出码 0。

### 8.5 Definition of Done（V1.0.0）

- [ ] `DIAGNOSIS.md`、`SPEC.md` 存在且与实现一致
- [ ] §8.1–§8.4 命令全部通过并粘贴输出
- [ ] 构建产物仅靠应用 `.exe` 启动，无任何 `.bat` 依赖
- [ ] 冷启动、扫描基准、UI 基准达标
- [ ] 现有 96 包/3257 技能正确显示；挂载/撤下在隔离目标目录实测通过且不改技能文件
- [ ] 开源清单 §9 全部满足
- [ ] `CHANGELOG.md` V1.0.0 完成，git tag `v1.0.0` 存在，工作区干净

---

## 9. 开源就绪检查清单

| # | 项 | 要求 |
|---|---|---|
| O1 | LICENSE | MIT 全文，含 `Copyright (c) 2026 SkillManager Contributors`；README 标注 SPDX `MIT` |
| O2 | README.md | 首屏：价值主张、真实界面截图（`docs/screenshots/app.png`）、Quickstart 精确命令、功能列表、技术栈、平台支持、从源码构建；不写空泛营销 |
| O3 | AGENTS.md | 给 AI 协作者的落地页：概览、安装/核心命令、完成定义、约定与惯用法、仓库布局；与 README 同步 |
| O4 | CONTRIBUTING.md、CODE_OF_CONDUCT.md | 贡献流程（分支/提交/测试/PR）、行为准则（Contributor Covenant 2.1 精神，含联系方式占位说明） |
| O5 | `.github/ISSUE_TEMPLATE/`、PR 模板 | bug_report.yml、feature_request.yml、config.yml、PULL_REQUEST_TEMPLATE.md |
| O6 | `.gitignore` | 排除 `node_modules`、`dist`、`src-tauri/target`、`.env*`、本地 DB、`.toolchains`、旧版大资产（`vault/`、`_deps/`、`SkillManager_V*/`、`历史版本/`）、截图临时文件 |
| O7 | CI（`.github/workflows/ci.yml`） | `windows-latest`：jobs `web`（lint/typecheck/test/build/size/check-dist）、`rust`（fmt/clippy/test/bench）、`bundle`（tauri build + verify-release + 上传产物）；`ci-ok` 汇总检查作为必需状态 |
| O8 | Ruleset 文件 | `.github/rulesets/main.json`：PR 必需、必需状态检查（`web`/`rust`/`bundle`）、线性历史、禁止强推、禁止删除；附导入命令 |
| O9 | 版本一致 | `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json` 均为 `1.0.0`；`CHANGELOG.md` 有 V1.0.0；Git tag `v1.0.0` 指向最终提交 |
| O10 | 二进制/生成物不入库 | 发布产物在 `release/`（gitignore），通过 CI artifact / GitHub Release 分发 |

---

## 10. 非显然决策与理由

| 决策 | 理由 | 代价/缓解 |
|---|---|---|
| 不用 Python sidecar，V1 后端全 Rust | 启动 ≤800ms、单一安全边界、无需分发数百 MB `_deps`；核心逻辑（扫描/挂载/FTS）Rust 原生更合适 | 旧版更新/体检/zip 工具暂不复刻（NG1–NG3）；旧 V0.1.8 保留回退 |
| DB 在应用数据目录，不在 workspace | workspace 视为用户数据/只读库；DB 是可重建索引，放 AppData 避免污染技能库与权限问题 | 换机重扫一次；可用 `SKILLMANAGER_DATA_DIR` 隔离 |
| 旧 JSON 元数据只读导入而非废弃 | 保留 96 条中文概述、分类、官方源、兼容旧挂载名；同时不依赖旧程序运行 | 导入失败可降级为纯扫描；后续编辑落 DB 而非写回旧 JSON |
| FTS5 用 trigram 而非 unicode61 | 中文无空格，trigram 支持中文子串匹配；1–2 字用 LIKE 回退 | DB 稍大；短查询走索引扫描但包/技能量级可接受 |
| 不存技能目录绝对路径为信任源 | 旧版因绝对路径写 JSON 在版本目录归档后全部失效 | 每次挂载 canonicalize 校验；`skills.dir_path` 仅作缓存，挂载以 DB+canonicalize 校验为准 |
| Win32 原生创建 junction，失败才隐藏回退 mklink | 不弹黑框、无 shell 引号风险、更快；仍保留兼容路径 | 需要少量 `unsafe` Win32 FFI，由 Windows 测试覆盖 |
| 审计采用启发式规则并显式免责 | V1 无 LLM/沙箱，无法做语义证明；启发式规则可解释、可离线、可测试，能定位高风险模式 | 会有误报/漏报；UI 明示「启发式静态审计，非保证」，不自动阻断 |
| 列表同时提供「包 / 技能」双视图 | 旧版仅按包（96 行），无法验证 500+ 行；技能视图（3257 行）真实覆盖大列表需求并方便按技能定位 | 技能视图只读（开关仍以包为单位），交互更简单 |
| V1 仅 Windows | 目录联接语义、安装包、验收都在 Windows；代码保留 Unix 符号链接分支但不宣称支持 | CI 单系统；README 如实写明平台支持 |
| 根仓库保留旧目录但不纳入 Git | 避免 4.6 GB 旧资产入仓；用户仍可回退 V0.1.8；V1 首次运行不依赖旧程序 | `.gitignore` 明确排除；README 说明迁移关系 |

---

## 11. 风险与迁移

- **迁移**：首次启动如检测到 `%USERPROFILE%/SkillManager` 或 `SKILLMANAGER_HOME`，直接使用现有 `vault/_packs`；旧 JSON 只读导入；旧挂载链接由 `reconcile_mounts` 识别，不改写技能文件。
- **回退**：旧版目录与 `启动.bat` 保留；若需回退 V0.1.8，可继续双击旧 `启动.bat`（V1 不修改旧版文件与状态）。DB 与旧 JSON 无写回关系。
- **DB 损坏**：删除 `%APPDATA%\io.skillmanager.desktop\skillmanager.db*` 后重启自动重建。
- **误报/漏报**：启发式审计仅作提示；用户可基于发现人工复核，不自动删除/禁用任何技能。
- **未验证事项**：首次安装时 WebView2 运行时尚未安装的耗时不计入冷启动指标；NSIS 安装器的 SmartScreen 提示取决于签名（V1 未签名，README 如实说明）。

---

## 12. 变更修订记录

| 日期 | 版本 | 说明 |
|---|---|---|
| 2026-12-19 | 1.0.0 | 初版锁定；依据 `DIAGNOSIS.md` 决策 D1–D8 |
| 2026-12-19 | 1.0.0 | 修订 §4.3.2/§4.5：DB 保存全部 findings/scripts，IPC 返回截断为 200/500，使 `finding_counts`/`finding_total` 反映全量并与 UI 一致 |
| 2026-12-19 | 1.0.0 | 修订 §8.3：Windows GNU 工具链下 Tauri 的动态 `WebView2Loader.dll` 需与 exe 同目录（已实测缺 DLL 无法启动）；便携版改为 zip 分发（含 `skillmanager.exe` + `WebView2Loader.dll`），NSIS 安装器自动包含二者；目标与「用户双击应用、不依赖 bat」不变 |
