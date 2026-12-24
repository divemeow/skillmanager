# SkillManager V1.3.5 规格说明书（SPEC）

> 状态：V1.3.5 增量已锁定（V1.0.0 基线 + §13 / §14 / §15 / §16 / §17 / §18 / §19 / §20 增补）  
> 生效日期：2026-12-24（V1.0.0 基线 2026-12-19）  
> 规格地位：**文档即源码。SPEC 是唯一真实数据源。** 任何实现必须先能追溯到本文件中的条款；实现需要偏离时，先修改本 SPEC、写明理由与影响，再改代码。  
> **优先级：§20 是 V1.3.5 的增量规格，与前文（含 §13–§19）冲突时一律以 §20 为准；§19 优先于 §18，§18 优先于 §17，§17 优先于 §16，§16 优先于 §15，§15 优先于 §14，§14 优先于 §13，§13 仍优先于 §1–§11。**  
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
| 2026-12-20 | 1.1.0 | 新增 §13（优先级最高）：数据驻留安装目录并迁移旧 AppData DB；去掉「技能包」概念、单目录挂载与子技能折叠树；顶栏多选目标与设置界面；只读探查/内置与重复检测；运行环境依赖探测与安装指引；分类体系/适用标签/资料与依赖编辑；文件夹/ZIP 安装技能；技能来源更新；应用自更新（默认关闭、空闲检查、不拖慢启动）；工作目录归档整理与 v1.1.0 发布 |
| 2026-12-20 | 1.2.0 | 新增 §14（优先级最高）：ZIP 多选与批量安装（`install_skills_batch`）；技能元数据/官方链接编辑与 schema v3 回填；批量元数据 JSON 导入与 AI 提示词；GitHub 仓库链接安装（`kind=github`）；从 GitHub 链接探查仓库级基础元数据；v1.2.0 发布与自更新验证 |
| 2026-12-23 | 1.3.0 | 新增 §15（优先级最高）：重新引入「技能包」作为**类型标签**（`kind=skill/bundle`，schema v4 + `kind_source`），按 SKILL.md 布局自动判定、可手动/批量导入修正且重扫不覆盖；安装结果与列表/详情/编辑界面区分技能与技能包；元数据 AI 提示词按类型分别指导整包/单技能概述。**修订 §13 的「不再使用技能包概念」**：理由——GitHub 上大量仓库是多技能合集，与单技能仓库不加区分会误导安装与元数据生成；技能包只是类型标签，挂载模型不变（仍一条顶层联接 + 总开关，§13.3 不变更） |
| 2026-12-23 | 1.3.1 | 新增 §16（优先级最高）：GitHub 链接安装改为后台异步任务（`start_install_jobs` / `list_install_jobs` / `cancel_install_job` / `clear_finished_install_jobs` + `install-job:update` 事件 + 顶栏「安装任务」入口与进度/取消 UI），不再用模态框阻塞页面；GitHub 解析增强（`/blob/<分支>/…/SKILL.md` 链接、单技能仓库根 SKILL.md 重复副本去重、无可解析 SKILL.md/下载失败时给出明确提示与手动安装引导）；版本号规则改为每次更新递增 0.0.1（1.3.0 → 1.3.1：patch 位 +1） |
| 2026-12-24 | 1.3.5 | 新增 §20（优先级最高）：SKILL.md 子技能树显示时剥离公共顶层目录（如 `skills/`，仅显示层）；子技能/单技能简要中文描述（schema v5 `skill_summaries`、`update_skill_summary` / `import_skill_summaries`、复制 AI 简述提示词）；每个子技能可复制的 `/引用命令`（`reference` 字段，已挂载取实际联接名、未挂载按规则预测）；批量元数据提示词附带各条目来源链接与缺失标注，对话框支持勾选范围与「全选 / 清空 / 缺概述 / 缺来源 / 信息不全」快捷按钮及「重写已有内容」开关 |
| 2026-12-24 | 1.3.4 | 新增 §19（优先级最高）：**修订 §13.3/§15 的挂载模型**——根目录含 `SKILL.md` 的条目仍挂一条顶层联接；`SKILL.md` 全在子目录中的条目（技能包、嵌套单技能）改为每个子技能一条目录联接，使智能体的 `/` 斜杠菜单能发现并引用子技能；跨包/已有同名冲突自动加 `<slug>--` 前缀或按子技能跳过；`reconcile_mounts` 把旧整包联接迁移为子技能联接并清理失效/重复联接；`ToggleResult.mounted_links` 与界面可引用提示；按 humanizer 方法重写 README 与应用内中文描述性文案 |
| 2026-12-24 | 1.3.3 | 新增 §18（优先级最高）：技能更新闭环——单个技能更新改为统一后台任务 `skill_update`（`start_skill_update`，网络通道串行、进度/取消/自动重试），移除同步命令 `update_skill`；批量更新全部可更新技能 `start_skill_updates` 与 `FilterCounts.updates` / 左侧「全部更新 (N)」确认入口；`_archive/pack-backups/` 旁车元数据、`list_skill_backups` 历史备份列表与本地任务 `skill_rollback`（`start_skill_rollback`）一键回滚，回滚前自动备份当前版本并可再次更新 |
| 2026-12-24 | 1.3.2 | 新增 §17（优先级最高）：统一后台任务调度（network 串行 / local 并行、失败自动重试退避、手动重试、取消；install / skill_update_scan / app_update_download / agent_scan / probe_scan 五类任务与 `task:update` 事件；`TasksDialog` 取代安装任务面板）；自动扫描更新开关与可填写 1–365 天间隔（空闲 5 秒入队、记录 `last_skill_scan_at`）；技能名/来源仓库链接复制；左侧名称下方显示「仓库\名称」；概览精简为「技能包（拥有 N 个子技能）」并删除旧顶层技能说明；挂载目标手动添加目录与后台扫描候选（用户确认后添加）；系统托盘留存与开机自启（默认关闭，HKCU Run `--hidden` 仅托盘启动）；移除「有风险」筛选并左对齐「全部分类」；分类管理（新增/重命名/删除并同步主界面）；探查内置技能单行下拉与后台扫描按钮 |

---

## 13. V1.1.0 增量规格（2026-12-20，优先级高于前文冲突条款）

> 需求来源：V1.0.0 交付后用户反馈。产品语义调整：顶层目录（`vault/_packs/<slug>`）在用户界面与文档中一律称 **「技能」**，其内部任意层级的 `SKILL.md` 称 **「子技能」**；不再使用「技能包」概念。内部数据库表名/命令名沿用 `packs` 等历史命名以避免无意义迁移，但所有用户可见文案必须使用「技能 / 子技能」。

### 13.1 数据驻留（所有生成物位于安装目录）

- **应用数据目录**：默认 `<exe_dir>/data/`（`SKILLMANAGER_DATA_DIR` 仍用于测试隔离）。其中包含 `skillmanager.db`、`webview/`（WebView2 用户数据目录，经 `WebviewWindowBuilder::data_directory` 重定向）、`updates/`（应用更新安装包）、`legacy-appdata/`（迁移备份）。
- **WebView2 重定向**：主窗口在 `setup` 中用 `WebviewWindowBuilder` 创建（`tauri.conf.json` 不再静态声明窗口），`data_directory(<data_dir>/webview)`；localStorage / IndexedDB / 缓存随之落在安装目录。
- **旧版迁移**：首次启动若 `<data_dir>/skillmanager.db` 不存在，而旧位置 `%APPDATA%/io.skillmanager.desktop/` 或 `%LOCALAPPDATA%/io.skillmanager.desktop/` 存在 `skillmanager.db`，则把旧目录完整复制到 `<data_dir>/legacy-appdata/`，再把 `skillmanager.db`（及存在的 `-wal`/`-shm`）复制到 `<data_dir>/`，成功后移除旧目录（失败只警告，不丢数据）。
- **Workspace 不变**：技能库仍为 workspace 的 `vault/_packs`；技能更新备份写入 `<workspace>/_archive/pack-backups/<slug>-<timestamp>/`，不写入用户目录。应用自身不再向 `%APPDATA%` / `%LOCALAPPDATA%` 写数据库。
- **便携形态**：便携 zip 为「散文件」目录（`skillmanager.exe` + 可选 `WebView2Loader.dll` + `README-PORTABLE.txt`），启动时只运行 exe，**不会每次启动解压**。GitHub Release 推荐 NSIS 安装器；安装目录可由用户选择（如 `D:\APP\SkillManager`），数据随安装目录的 `data/` 保存，升级安装保留 `data/`。

### 13.2 概念与挂载粒度（单目录挂载）

- **顶层技能 = 挂载单位**：左侧列表只展示顶层技能（约 96 个），不再提供 3,257 行扁平子技能视图。列表与详情使用「技能 / 子技能」文案。
- **挂载 = 每个顶层技能 1 条目录联接**：`<agent.path>/<slug>` → `<workspace>/vault/_packs/<slug>`。不再为每个子技能单独建链接；子技能随父目录整体可见。
- **旧链接迁移**：`reconcile_mounts` 识别 V1.0.0 留下的、指向 `vault/_packs/<slug>/…` 的自有子技能链接；为其所属顶层技能补齐新链接后删除旧自有链接；外来链接与真实目录不碰。`disable_pack` 先 preflight：仅当待删链接全部为本软件自有链接才删除该技能在目标目录下的所有自有链接（顶层 + 旧子技能链接），并删 `mounts` 行。
- **子技能树**：`SKILL.md` 面板以 `rel_dir` 构建可折叠目录树（根节点为顶层技能/根 `SKILL.md`，文件夹显示子技能数量）；默认折叠，只显示第一层节点；点击文件夹展开/收起，点击子技能加载只读文档；支持在树内搜索过滤（匹配路径保留祖先）。1,262 个子技能的技能默认只显示少量折叠节点，不一次性渲染 1,262 行。
- 详情标题/列表文案：顶层 `skillCount` 显示为「N 个子技能」；`stats` 改为 `{ skills（顶层数）, subSkills, mountedSelected, riskSkills }`。

### 13.3 多目标挂载与设置

- **顶栏右上角目标选择**：移除左侧「挂载目标」下拉；在标题栏下方新增 `TargetBar`，右侧显示可见智能体芯片（可多选），左侧显示当前技能库摘要与「探查内置技能」入口。芯片显示：标签、已挂载技能数、目录是否存在（提示用）。点击芯片切换选中；至少保留 1 个选中目标。
- **多选语义**：
  - 列表行开关：`checked` = 已挂载到**全部**所选目标；部分挂载显示琥珀色「部分 k/N」与半选视觉。点击开启 = 为所有未挂载的所选目标挂载（逐个跳过重复/内置项）；点击关闭 = 从所有已挂载的所选目标撤下。
  - `filter=enabled` = 挂载到全部所选目标；`counts.enabled` 同义。`mountedAgents` 仍返回所有已挂载目标 id。
  - 批量操作栏对所选目标集合生效；撤下确认文案列出目标名称；单目标行为与 V1.0 等价。
  - 详情「挂载到智能体」卡片列出全部 8 个目标，可逐个开关（不受顶栏隐藏影响；隐藏目标标注「已隐藏」）。
- **设置界面（标题栏齿轮按钮打开 Dialog/Panel）**，至少包含：
  1. **挂载目标**：每个目标「在顶栏显示」开关；显示目录路径与是否存在；快捷「仅显示已存在目录的目标」；
  2. **技能库与数据**：workspace 路径 + 选择/切换；只读显示数据目录（默认安装目录 `data/`）与迁移说明；
  3. **外观**：主题 明/暗/跟随系统；
  4. **分类维护**：「按新规则重新分类全部技能」按钮（确认后覆盖分类并标记自动）；
  5. **技能更新**：「扫描全部技能更新」按钮、进度（事件）、最近结果（可用更新数/失败数/可用技能清单摘要）；
  6. **应用更新**：见 §13.9。
- **偏好持久化**：SQLite `meta.prefs`（JSON）保存 `visible_agents`、`selected_agents`、`theme`、`auto_check_updates`（默认 **false**）、`auto_check_interval_days`（`0=每次启动`，允许 1/3/7/14/30，默认 3）、`auto_update_download`（默认 **false**）、`update_repo`（默认编译期 `SKILLMANAGER_UPDATE_REPO` 或空）。默认 `visible_agents` = 目标目录实际存在的智能体（若一个都不存在则全部 8 个）；默认 `selected_agents` = 第一个可见目标。`update_prefs` 命令校验并保存；切换 workspace 不清空偏好。
- 后端 `list_packs` / `list_skills` 的 `ListQuery` 改为 `{ query, filter, category, agent_ids }`；`get_pack_detail` 入参 `{ slug, agent_ids }`；依赖「已启用」= 对全部所选目标启用。`bootstrap` 返回 `{ version, workspace, data_dir, agents, prefs, stats, categories, scan }`；`stats.mountedSelected` 按全部所选目标统计。

### 13.4 探查（只读）与内置/重复检测

- **只读探查范围**（按目标，禁止写入）：
  - `existing`：`<agent.path>` 下含 `SKILL.md` 的真实目录（非本软件链接）；
  - `builtin`：`<agent.path>/.system/**/SKILL.md`（如 Codex 的 `create-statusline`、`imagegen`、`match-settings-to-the-task`、`openai-docs`、`review-agent`、`skill-creator`、`skill-installer`）；
  - `plugin`：`~/.claude/plugins/cache/**/skills/**/SKILL.md`（Claude 插件缓存）、`<home>/.zcode/cli/plugins/cache/**/SKILL.md`（存在时）；`existing`：`~/.workbuddy/connectors/skills/**/SKILL.md`（存在时）；
  - `managed`：本软件创建的、指向 `vault/_packs` 的链接（仅标记，不属于只读外部技能）。
  - 递归深度 ≤8、跳过 `.git/node_modules`、单目标最多 500 条；只读文件，不跟随链接逃出允许根。
- **探查命令**：`probe_agents() -> Vec<AgentProbe { agentId, label, path, exists, skills: Vec<ProbedSkill> }>`；`ProbedSkill { key, name, kind: builtin|plugin|existing|managed, path, skillMdPath, description, version, packSlug? }`；`get_probed_skill_document({ agentId, path }) -> ProbeSkillDocument`（canonicalize 后必须位于该智能体允许的只读根内；读取上限 1 MiB；返回 frontmatter/headings/body/path/kind/readOnly=true）。**不存在任何修改/删除内置技能的命令。**
- **重复/内置检测（挂载前）**：
  - 候选名 = 归一化 `slug`，以及存在根 `SKILL.md` 时的 frontmatter `name`；归一化 = 小写、空格/下划线转 `-`、去首尾 `-`。
  - 目标已有名称集合来自该目标探查结果中的 `builtin` / `plugin` / `existing`（`managed` 不算）。
  - 开启挂载时，对每个目标、每个待启用顶层技能：若候选名命中已有名称：
    - 若源根 `SKILL.md`（无根则取首个 `SKILL.md`）规范化内容 SHA-256 与已有技能一致 → 跳过，reason = `builtin_identical`（kind 为 builtin/plugin）或 `existing_identical`；
    - 否则跳过，reason = `builtin_conflict` 或 `existing_conflict`（内容不同但同名）；
    - **不创建链接、不写 `mounts`、不覆盖已有目录**；返回 `ToggleResult.skipped: [{ agentId, name, slug, reason, existingKind, existingPath, existingName }]`，`enabled` 反映主技能是否实际挂载（全部目标均跳过则 `enabled=false`）。
  - 多目标/批量操作对每个目标独立判定：能挂的照常挂，重复的跳过并汇总；前端收到非空 `skipped` 时弹出信息 Dialog（非原生 alert），逐条列出目标、技能、已有类型（内置/插件/已有目录）、路径与「内容一致/同名但内容不同」，并说明未修改内置技能、未重复挂载。
  - 依赖闭包中若某依赖被判定为内置/已有重复：视为已满足，跳过该依赖链接，继续启用主技能。

### 13.5 运行环境依赖探测与安装指引

- **不捆绑运行时**：V1.1 仍不随包分发 Python/Node；优先定位用户电脑上已存在的依赖。探测在详情请求时进行，**绝不阻塞启动**；进程内缓存 60 秒。
- **探测来源**：
  - `bin`：`PATH`（含 `PATHEXT` 扩展）+ 常见位置 + 旧版目录 `<workspace>/_deps/{bin,node,npm,python/Scripts}` + `%APPDATA%/npm` + `~/.bun/bin`；
  - `pip`：依次尝试可用 Python 解释器（`python`、`py -3`、`python3`、`%LOCALAPPDATA%/Programs/Python/Python3*/python.exe`、`<workspace>/_deps/runtime/python.exe`），执行 `importlib.metadata` 查询（超时 5s），返回版本与安装位置；
  - `py`：检测解释器版本是否满足最低版本；
  - `browser`：检测系统 Chrome/Edge 与 `<workspace>/_deps/browsers/**/chrome.exe|headless_shell.exe`；
  - `acct`：状态恒为 `needs_config`（需登录/API Key，仅给官方链接）。
- **内置注册表**：移植 V0.1.8 `deps.py::EXT` 的人工核验条目（docx/pptx/xlsx/pdf/graphify/notebooklm/agent-browser/baoyu-skills/remotion/webapp-testing/teardown/azure-skills/…），每条补全 `install_command` 与 `official_url`（官方站点/文档/PyPI 项目页等）；未知条目给通用 `pip install <name>` 或空命令 + 搜索占位，不编造不可用链接。
- **文中提及依赖**：从技能内存正文启发式提取 `pip install X`、`npm install -g X`，标记 `source=mentioned`，仅作提示，不参与「必需」计数。
- **详情 DTO**：`PackDetail.externalDeps: [ExternalDependency]`，字段 `{ kind, name, why, state: ok|missing|needs_config, location, version, detail, installCommand, officialUrl, source: required|mentioned }`；卡片显示 `已具备 / 未找到 / 需配置`；缺失项给出安装命令（可复制）与「打开官方安装页」（经系统浏览器）；`mentioned` 项若本机缺失仅提示，不标红为必需。
- **权限与网络**：探测只执行本机 Python 版本/包查询子进程，不安装任何依赖、不修改 PATH/注册表；网络只在用户点击官方链接或应用/技能更新时发生。

### 13.6 分类、适用标签、可编辑资料与 AI 提示词

- **新分类体系（13 类）**：`文档办公`、`科研学术`、`软件开发`、`前端设计`、`图表可视化`、`视频媒体`、`浏览器自动化`、`搜索调研`、`写作内容`、`营销增长`、`云与安全`、`效率方法`、`综合合集`（未知/新增兜底归入 `效率方法` 或 `综合合集`；不再用「其他」空泛类）。
- **自动分类**：`classify.rs` 以「显式 slug 映射（覆盖既有 96 个技能）+ 关键词规则」实现；扫描新技能、首次迁移 V1.0 库、设置中「重新自动分类」都会执行；`packs.category_source` = `auto` 时扫描可自动更新分类，`manual` 时保持用户设置。
- **适用智能体/模型**：`packs.suitable_agents`、`packs.suitable_models` 以 JSON 数组字符串存储；自动检测规则：slug/摘要/正文关键词（codex、claude/claude code、cursor、gemini、gpt/openai、kimi、workbuddy、doubao 等）→ 标签如 `codex`、`claude-code`、`通用`；模型标签如 `gpt`、`claude`、`gemini`、`deepseek`、`通用`；无命中→`["通用"]`。`packs.profile_source` = `auto|manual`；手动保存后不被扫描覆盖。
- **`update_skill_profile` 命令**：入参 `{ slug, category, suitableAgents: [String], suitableModels: [String], dependencies: [{ slug, kind: hard|soft, reason }] }`；校验（分类非空 ≤40 字；标签 ≤12 个且每个 ≤40 字；依赖目标存在且非自身；去重）；保存分类/标签并置 `manual`；对 `pack_deps` 以本次列表整体替换该技能的所有依赖（`source='manual'`）；重建该技能 FTS。`update_summary` 保持。
- **UI**：「概览」展示适用标签徽章（顶栏副标题/元数据区）；新增「编辑技能资料」Dialog（分类下拉、适用智能体多选/输入、适用模型多选/输入、技能依赖编辑：目标技能下拉 + 硬/软依赖 + 原因 + 删除 + 添加）。依赖卡片提供「编辑依赖」入口。
- **新安装技能默认无中文概述**：`summary` 为空，`summary_source=""`（界面显示「暂无中文概述」+ 编辑 + 复制 AI 补全提示词）。编辑资料/概述时提供「复制 AI 补全提示词」：包含技能名、英文描述、SKILL.md 摘要片段（≤6000 字）、要求输出 JSON（中文概述 150–250 字、分类、适用智能体、适用模型、依赖建议）。安全面板提供「复制 AI 安全复核提示词」（含规则发现、脱敏摘录与复核要求）。不内置 LLM API Key，不向任何外部服务自动发送技能内容。

### 13.7 安装技能（从文件夹 / ZIP 导入）

- 标题栏新增「安装技能」按钮，打开 Dialog：来源类型 `folder|zip`、路径（输入 + 系统选择框，ZIP 使用文件选择）、可选名称/slug、可选分类。
- 命令 `install_skill_from_source({ kind, path, slug?, category? }) -> InstallResult { slug, name, subSkills, category }`：
  - 源路径必须存在且为绝对路径；文件夹：若含 `SKILL.md` 则本身为根；否则若仅有一个子目录（常见仓库包装层）则下钻（最多 4 层）直到含 `SKILL.md` 或成为多技能集合；ZIP：用 `zip` crate 只读解析，**拒绝**绝对路径/`..`/盘符组件（防 zip-slip），限制解压 ≤200MB、≤20,000 文件，跳过 `.git`、`node_modules`、`__MACOSX`、`.DS_Store`。
  - 在 `<workspace>/vault/_staging/import-<timestamp>-<rand>/` 准备内容，必须至少含一个 `SKILL.md`，否则报错并清理。
  - slug 优先级：入参 `slug` → 根 `SKILL.md` frontmatter `name` → 源文件夹/zip 名；经 `validate_mount_name` 清洗；若 `<packs_root>/<slug>` 已存在 → `CONFLICT`（不覆盖）。
  - 原子 `rename` 到 `<packs_root>/<slug>`；随后对该技能执行单技能增量扫描 + `apply_scan` + `reconcile_mounts`；新增行 `summary=''`，若入参给分类则 `category_source='manual'`，否则自动分类；适用标签自动检测。
  - 失败路径清理 staging，不留下半成品。
- 安装成功后前端刷新并选中新技能；列表/详情显示空概述占位与补全入口。

### 13.8 技能更新（来源仓库）

- 数据：`pack_updates(pack_slug PRIMARY KEY, remote_ref, remote_sha, checked_at, status, message)`；每次扫描/更新写入。`PackListItem.updateAvailable: bool`；`PackDetail.update: Option<SkillUpdateInfo>`；`SkillUpdateInfo { slug, status: up_to_date|update_available|baseline|not_configured|error, localVersion, remoteSha, remoteRef, checkedAt, message, officialUrl }`。
- **远端版本探测**：使用 GitHub 原子订阅 `https://github.com/{owner}/{repo}/commits/{branch}.atom`（`branch` 为空/`HEAD` 时依次尝试 `main`、`master`），解析首个 40 位提交 SHA 与更新时间；超时 8s、UA `SkillManager/1.1.0`，不持有数据库锁。无 `owner/repo` → `not_configured`。
- **基线逻辑**：本地 `version` 含 `@<sha≥6>` 且与远端 SHA 前缀一致 → `up_to_date`；已有 `remote_sha` 且相等 → `up_to_date`，不等 → `update_available`；否则写入基线并返回 `baseline`（提示再次检查可判断更新）。所有状态都持久化 `remote_sha/checked_at`。
- **执行更新**：`update_skill(slug)` 为异步命令，网络与解压不持锁：
  1. 解析仓库/分支/subpath；下载 `https://codeload.github.com/{owner}/{repo}/zip/refs/heads/{branch}`（≤150MB，超时 30s 连接 / 120s 读）；
  2. 解压到 `<workspace>/vault/_staging/update-<slug>-<timestamp>`，剥离 ZIP 第一层目录并按 `subpath` 定位，套用 §13.7 的路径/大小校验；必须含 `SKILL.md`；
  3. 持有核心锁：现有目录 `rename` 到 `<workspace>/_archive/pack-backups/<slug>-<YYYYMMDD-HHMMSS>/`（备份失败则中止），新目录 `rename` 到 `<packs_root>/<slug>`，失败回滚；随后仅扫描该技能并 `apply_scan`（保留分类/概述/手动资料/updates 不受影响的字段）+ `reconcile_mounts` + 清 staging；更新 `pack_updates` 为 `up_to_date`（新 SHA）。
  4. `update_skill` 返回 `{ slug, backupPath, subSkills, message }`；UI 更新前使用自定义确认 Dialog（说明将备份到 `_archive/pack-backups` 并替换当前技能目录，不影响其它技能）。
- **批量扫描**：`scan_skill_updates` 后台顺序探测所有含官方源的技能（同一时刻仅一个任务，`AtomicBool`）；事件 `skill-update:progress { done, total, current, available, failed }`、`skill-update:complete { checked, available, failed, availableSlugs }`；网络失败逐项记 `error` 不中断；默认不联网，仅用户点击时执行。
- UI：详情「来源与更新」卡片（仓库链接、版本、最近检查状态、检查更新、更新到最新）；列表行对 `updateAvailable=true` 显示「可更新」徽章；设置页「技能更新」提供批量扫描与进度。

### 13.9 应用自更新（GitHub Releases，默认关闭）

- **设置项**（`prefs`）：`update_repo`（`owner/name`，默认 `option_env!("SKILLMANAGER_UPDATE_REPO")` 或空）；`auto_check_updates` 默认 **false**；`auto_check_interval_days` ∈ {0,1,3,7,14,30}（0=每次启动）默认 3；`auto_update_download` 默认 **false**；`last_update_check_at` 存于 `meta`。
- **检查更新**：`check_app_update`（异步，网络不持锁）：`GET https://api.github.com/repos/{repo}/releases/latest`（UA + `Accept: application/vnd.github+json`，超时 10s），解析 `tag_name/name/body/html_url/published_at/assets[{name,browser_download_url,size}]`；语义化版本比较当前 `1.1.0` 与 `tag_name`（去前缀 `v`）；状态 `update_available|up_to_date|no_release|not_configured|error`。保存最近结果 JSON 到 `meta.app_update_latest` 与 `meta.last_update_check_at`。404→`no_release`；403/限流/断网→`error` + 用户可读消息。
- **自动检查**：前端在 UI 就绪且空闲 5 秒后调用 `maybe_auto_update`；后端仅当 `auto_check_updates=true`、`update_repo` 非空且满足间隔（`0` 每次启动，否则距上次检查 ≥ N 天）才发起网络检查；**绝不阻塞启动关键路径**；断网/失败静默记录到结果，不弹错误打扰。
- **自动下载（自动更新）**：`auto_update_download=true` 且发现新版本时，自动选择安装包资产（优先名称含 `setup.exe`；其次 `.exe`；否则仅提示 Release 链接）并下载到 `<data_dir>/updates/<安全文件名>`（≤300MB，流式写盘）；手动 `download_app_update(assetName)` 使用 `meta.app_update_latest` 中的 URL，校验 https 且 host ∈ {github.com, objects.githubusercontent.com, api.github.com}、文件名仅 `[A-Za-z0-9._-]+`、扩展名 `.exe|.zip`。结果记录 `downloadedPath`。
- **安装更新**：`install_app_update` 仅接受位于 `<data_dir>/updates/` 且扩展名 `.exe` 的文件；启动隐藏 PowerShell 助手：等待当前进程 PID 退出后执行 `Start-Process <installer> -ArgumentList '/S','/D=<exe_dir>' -Wait`（安装到当前目录，保留 `data/`），随后主进程退出；失败返回可读错误。`.zip` 资产不自动安装，仅提供打开所在目录/Release 页。
- **UI（设置 → 应用更新）**：显示当前版本、更新源仓库输入框（`owner/repo`）、开关「启动后空闲时自动检查更新（默认关闭）」、间隔选择（每次启动/1/3/7/14/30 天）、开关「发现新版本后自动下载安装包（仍会先询问再安装，默认关闭）」、按钮「检查更新」、最近检查时间、状态/新版本说明/Release 链接、下载进度/已下载路径、「退出并安装更新」按钮；标题栏设置齿轮在有可用更新时显示提示点。

### 13.10 工作目录整理与开源仓库

- 新建 `_archive/`（`.gitignore` 排除）：`_archive/legacy-v0.1.8/` 收纳 `SkillManager_V0.1.8/`、`历史版本/`、`启动.bat`、`当前版本.md`、`变更记录.md`；`_archive/vault-backups/` 收纳 `vault/_packs/*.bak/` 更新备份；`_archive/README.md` 说明来源、为何不参与运行、如何回退与删除。
- 工作区根目录只保留 V1.1 项目文件、`vault/`（活技能库）、`_deps/`（旧版便携运行时/依赖，V1 不依赖但作为依赖探测来源保留）、`_archive/`（归档）；`.gitignore` 增加 `/_archive/`，旧显式忽略项可保留。
- GitHub Release 推荐上传 NSIS 安装器为主产物，便携 zip 为散文件目录（非自解压）；README 明确说明。
- 版本号三处一致为 `1.1.0`；`CHANGELOG.md` 增加 `1.1.0 - 2026-12-20`；Git 标签 `v1.1.0`。

### 13.11 V1.1.0 验收补充

- 既有 §8.1–§8.4 继续通过；Rust 测试需覆盖：v1→v2 schema 迁移、单目录挂载与旧子技能链接清理、重复/内置跳过（同名冲突与内容一致）、依赖探测（Python `_deps` 路径与缺失状态）、分类器、元数据编辑持久化、zip 导入安全（zip-slip 拒绝）、版本比较/更新资产选择。
- 新增 `cargo test --release bench_real_scan`（真实库增量 ≤800ms）继续达标；冷启动中位数仍 ≤800ms（数据目录迁移到安装目录后重测）。
- `npm run e2e:real` 更新为验证：数据目录位于隔离目录 `<exe_dir>/data`（使用非 mock exe）、顶栏多选目标（同时挂载到 2 个隔离目标且每个目标只有一条顶层联接）、Codex 内置/Claude 已有同名技能的跳过提示、探查面板只读列出 Codex `.system`、依赖卡片显示 `python-docx` 已具备（来自旧 `_deps/runtime/python.exe`）、子技能树默认折叠、设置页开关与数据目录显示、以及生成新截图。

---

## 14. V1.2.0 增量规格（2026-12-20，优先级最高）

> 需求来源：用户使用 ZIP/文件夹安装后的反馈。目标：解决 ZIP 不能多选、安装后元数据/官方链接空白且无法编辑的问题，增加可批量导入的元数据格式与 AI 提示词，支持从 GitHub 仓库链接直接安装并探查基础仓库元数据。

### 14.1 ZIP 多选与批量安装

- **`InstallInput.kind`** 扩展为 `folder | zip | github`；`InstallInput` 仍为 `{ kind, path, slug?, category? }`。
- **`install_skills_batch` 命令**：入参 `{ inputs: [InstallInput] }`，返回 `InstallBatchResult { succeeded: [InstallResult], failed: [{ source, error: AppError }] }`。逐项准备与安装，同名冲突、无效 ZIP、缺少 `SKILL.md` 等仅使该条目失败，不影响同批其它条目；准备阶段（含 GitHub 下载）不持有核心数据库锁；所有成功目录放置后只做一次扫描、`apply_scan` 与 `reconcile_mounts`。
- **前端「安装技能」Dialog**：
  - 来源类型三选一：本地文件夹 / ZIP 压缩包 / GitHub 链接。
  - ZIP 系统文件选择框 `multiple: true`，可一次选择多个 `.zip`；路径输入改为多行文本，每行一个路径（自动去重、去除首尾引号）。
  - 多个来源时隐藏可选目录名（自动按各来源 SKILL.md name / ZIP 文件名 / GitHub 仓库或子目录名生成），分类对所有同批技能生效；按钮显示「安装 N 个技能」；结果 Dialog 内逐条列出成功 slug 与失败来源+错误信息，全部成功才自动关闭；部分失败保持打开以便查看/修正。
  - 单个来源仍走 `install_skill` 单条命令并兼容 V1.1 行为。
- **安全与限制**：沿用 §13.7 的 zip-slip 拒绝、200 MB / 20,000 文件上限与 staging 清理；批内任一准备失败时清理其 staging，不留下半成品。

### 14.2 元数据与官方链接编辑

- **`update_skill_profile` 入参**新增可选 `metadata: { name?, description?, version?, license?, sourceUrl?, branch?, subpath? }`（camelCase，全部字段可省略，旧客户端兼容）：
  - `name` 非空 ≤120 字；`description` ≤4000 字；`version` ≤80 字；`license` ≤120 字；均可显式传空字符串以清空描述/版本/许可；`name` 不允许清空。
  - `sourceUrl` 接受 `http/https` 链接；若为 GitHub 仓库链接（支持省略协议、`.git` 后缀、`/tree/<branch>/<subpath>`），解析为 `owner/repo_slug/branch/subpath` 并规范化 `url=https://github.com/owner/repo`、`repo=owner/repo`；普通官网链接只写入 `url` 与 `repo`，清空 GitHub 更新字段；显式传空 `sourceUrl` 清空全部来源字段。`branch`/`subpath` 在无 `/tree/` 的 GitHub 链接时作为提示使用；非法 URL、含凭据、越界子目录或非法分支返回 `INVALID_ARGUMENT`，不修改数据。
  - 保存后重建该技能 FTS；扫描不会覆盖元数据字段（`apply_scan` 冲突更新不触碰 name/description/version/license/repo/url/owner/repo_slug/branch/subpath）。
- **Schema v3**：`SCHEMA_VERSION=3`。打开旧库时原地迁移（v1→v3 / v2→v3）：在 v2 迁移基础上，把 `description/version/license` 为空的 packs 从对应 `skills` 行（优先根技能 `rel_dir='.'`）回填；新扫描的 pack 也使用根技能的 description/version/license 初始化。用户手动编辑/清空后不会被扫描重新填入。
- **UI**：`EditProfileDialog` 新增「官方元数据与来源」区：官方链接（带「从链接探查」按钮）、分支、子目录、官方描述、版本、许可协议与显示名称；保存即写入上述字段。概览「来源与更新」区在无来源时提供「填写官方链接」「从 GitHub 链接或本地安装技能」入口；有来源时提供「编辑来源」按钮。
- **从链接探查基础元数据**：命令 `probe_source_metadata({ url, branch?, subpath? }) -> SourceProbeResult`。仅接受 GitHub 仓库链接，调用 `GET https://api.github.com/repos/{owner}/{repo}`（8s 连接 / 12s 读取，UA `SkillManager/{version}`，不持数据库锁），返回 `{ repo, url, owner, repoSlug, branch, subpath, description, license, message }`：描述取仓库 description、许可取 SPDX（`NOASSERTION` 视为空）、分支在未指定时取 `default_branch`；API 返回 403/429 时自动回退请求 `https://github.com/{owner}/{repo}` 页面并解析 meta description、`defaultBranch` 与 `license.spdxId`；页面也无法解析时返回限流提示。404 → 仓库不存在或私有。前端仅用非空结果填入描述/许可/链接/分支/子目录，由用户确认后保存。**不**自动生成中文概述或适用标签——这些仍由人工或 AI 提示词生成，避免不可控的自动推断。
- **GitHub 链接安装**：`kind=github`，`path` 为仓库链接或 `/tree/<branch>/<subpath>` 链接（由 `sources::parse_github_url` 严格校验 host 仅为 github.com/www.github.com、owner/repo 字符集、拒绝凭据与 `..`）。未指定分支时先用 GitHub Atom 探测 `main/master`，失败时读取仓库 API 的 `default_branch` 再重试；从 `https://codeload.github.com/{owner}/{repo}/zip/refs/heads/{branch}` 下载（≤150MB）到 staging，剥离 ZIP 第一层并按 subpath 过滤（复用 zip-slip 与大小/文件数校验）；slug 优先级：入参 → 根 `SKILL.md` name（多技能合集无根 SKILL.md 时跳过）→ 子目录末段/仓库名；安装后写入 `repo/url/owner/repo_slug/branch/subpath`，并保存一条 `pack_updates` 基线（`status=up_to_date`，`remote_sha` 为安装时提交），使后续「检查更新」可直接判断是否有新提交。安装的网络准备阶段不持有核心数据库锁。

### 14.3 批量元数据导入与 AI 提示词

- **命令 `import_skill_metadata({ json }) -> MetadataImportResult { succeeded: [slug], failed: [{ slug, error }] }`**：
  - JSON 顶层支持对象数组、单个对象，或 `{ "skills": [...] }` / `{ "items": [...] }` / `{ "metadata": [...] }`；空输入、空数组或非对象/数组返回 `INVALID_ARGUMENT`；JSON 文本 ≤2 MB。
  - 每个条目字段（camelCase；`sourceUrl` 兼容 `source_url/url/repo_url/link`）：`slug` 必填（精确匹配 `packs.slug`），可选 `name, summary, description, version, license, category, suitableAgents, suitableModels, dependencies, sourceUrl, branch, subpath`。
  - **补丁语义**：只更新提供的字段，未提供或空字符串的文本字段保持原值；`summary` 非空时写入并置 `summary_source='manual'` 与更新时间；`category` 写入并置 `category_source='manual'`；`suitableAgents/suitableModels` 各自提供时覆盖并置 `profile_source='manual'`；`dependencies` 提供时整体替换依赖（目标必须存在、非自身、kind∈{hard,soft}，`source='manual'`）；`sourceUrl` 按 §14.2 解析规则写入，`branch/subpath` 单独提供时规范化后写入；校验失败/未知 slug 仅记录该条目失败不影响其它条目；成功条目提交后重建 FTS。
  - 前端顶栏新增「批量元数据」按钮（懒加载 `MetadataImportDialog`）：可复制 AI 元数据提示词、读取 `.json` 文件（命令 `read_metadata_file({ path })`，绝对路径、文件、≤2MB）、粘贴 JSON、查看提示词模板、导入并展示成功/失败明细。概览单技能「复制 AI 补全提示词」同步输出可直接用于该导入框的 JSON 字段（含固定 slug）。
- **AI 提示词模板**：前端 `buildMetadataBatchPrompt(packs, selectedSlugs?)` 生成，提示词要求 AI 只输出合法 JSON 数组（或 `{"skills":[...]}`），列出字段说明与规则（slug 必填且匹配已安装目录名；只填可确认内容；依赖只能引用现有 slug；summary 150–250 字简体中文；标签最多各 6 个；可带 sourceUrl/branch/subpath），并附带当前已安装技能列表（有选中技能时只列选中项，否则最多列 300 个）。`README.md` 提供同一模板的静态版本与示例。
- **Mock/测试**：`src/lib/mock.ts` 实现新命令以支持 `npm run verify:web` 与 UI 预览（不进入生产构建）。

### 14.4 网络代理兼容与 GitHub API 限流回退

- `updates.rs::http_agent` 在所有 GitHub 请求（Atom、Releases API、codeload 下载、仓库信息/页面探查、GitHub 链接安装、应用更新下载）前自动解析代理：优先环境变量 `HTTPS_PROXY/https_proxy/ALL_PROXY/all_proxy/HTTP_PROXY/http_proxy`，否则在 Windows 上读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings` 的 `ProxyEnable`/`ProxyServer`（支持 `host:port` 与 `http=...;https=...` 形式）；仅接受 http/https 代理 URL，不记录代理地址或凭据。代理不可用或未配置时保持直连。应用更新检查 `check_app_update_remote` 在 GitHub Releases API 返回 403/429（或解析失败）时，回退请求 `https://github.com/{repo}/releases/latest` 跟随跳转解析 tag、`/releases/expanded_assets/{tag}` 解析资产名/大小（构造 `https://github.com/{repo}/releases/download/{tag}/{name}` 下载地址）与 release 页面 meta 描述，保证共享出口 IP 被 API 限流时仍可发现、下载并安装更新。技能更新/链接探查仍沿用 Atom + 页面回退链路。

### 14.4.1 V1.2.0 验收

- `npm run verify:web` 通过（含新增 store 测试：元数据编辑与清空链接、批量元数据导入隔离失败、批量 ZIP/GitHub 安装部分失败；6 个懒加载 chunk 且生产包无 Mock）。
- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 通过（新增 sources URL 解析、批量 ZIP 安装与 frontmatter 元数据初始化、GitHub 链接校验、元数据/来源编辑、批量元数据导入、v2→v3 回填、迁移测试）。
- 版本号三处一致为 `1.2.0`；`CHANGELOG.md` 增加 `1.2.0 - 2026-12-20`；Git 标签 `v1.2.0`；GitHub Release v1.2.0 含 NSIS 安装器、便携 zip 与 SHA256SUMS。
- 真实更新验证：在已安装的 `D:\APP\SkillManager`（v1.1.0）上通过应用内「设置 → 应用更新」检查到 v1.2.0、下载安装器并执行自动更新，验证更新后版本为 1.2.0 且 `data/` 数据保留。

---

## 15. V1.3.0 增量规格（2026-12-23，优先级最高）

> 需求来源：用户反馈——GitHub 上部分仓库是多个技能的整合包（技能包），部分仓库只有 1 个技能；安装与元数据生成需要区分这两种情况。**§13 的「不再使用技能包概念」自本节起修订**：「技能包」重新作为用户可见的**类型标签**出现，但挂载模型完全不变——每个顶层条目（无论技能还是技能包）仍只创建一条顶层目录联接，技能包整包由详情页/列表行的总开关一次性挂载/撤下（§13.3 不变更、不新增开关命令）。

### 15.1 类型模型与自动判定

- **`packs.kind`** 取值：`skill`（技能）| `bundle`（技能包）| `companion`（组合技能，仅 `_companions`，语义沿 §4 不变）。
- **自动判定（`scanner.rs::auto_kind`）**：`_companions` → `companion`；否则目录内**恰好 1 个 `SKILL.md`**（无论位于根目录还是单层包裹目录内）→ `skill`；**≥2 个 `SKILL.md`** → `bundle`。GitHub 单技能仓库安装后判为技能；skills 合集仓库（多个 `skills/<name>/SKILL.md`）判为技能包。0 个 `SKILL.md` 的目录本就被扫描/安装拒绝，不会出现。
- **`packs.kind_source`** 新列（`'auto' | 'manual'`，默认 `auto`）。`apply_scan` 冲突更新时：`kind_source='manual'` 的行保留现有 `kind`，否则写入扫描判定值。手动指定后重扫/内容更新不再自动改判。
- **Schema v4**：`SCHEMA_VERSION=4`。旧库（v1–v3）原地迁移：新增 `kind_source` 列；对 `kind_source='auto'` 的行按 `skill_count`（=1 → skill，否则 bundle，`_companions` 除外）回填。不删库、不动用户内容。

### 15.2 类型的手动修正与批量导入

- **`update_skill_profile.metadata`** 新增可选 `kind`：非空时只接受 `skill` 或 `bundle`（大小写不敏感；`pack` 视为 `bundle` 别名），其它值 `INVALID_ARGUMENT`；写入 `kind` 并置 `kind_source='manual'`。省略或空字符串不改动。`companion` 不接受手动指定（内部保留）。
- **`import_skill_metadata` 条目**新增可选 `kind`（serde 别名 `type` / `skill_type`），校验与写入同上；非法值只使该条目失败。
- **`InstallResult`** 新增 `kind` 字段（安装后从索引读取），前端单个/批量安装 toast 与结果列表据此显示「技能 / 技能包」及数量拆分。

### 15.3 UI 文案与展示

- 列表行徽章：`skill` 显示「技能」，其余显示「N 子技能」（悬停提示类型）；详情面包屑与概览「类型」项显示 技能 / 技能包 / 组合技能，并标注 自动判定 / 手动指定（`PackDetailPack.kindSource`）。
- 技能包详情概览顶部显示说明横幅：整包 N 个子技能、总开关一次性挂载/撤下、类型可在「编辑资料与依赖」修正；`companion` 横幅沿 §13 不变。
- `EditProfileDialog` 新增「类型」下拉（技能（单个 SKILL.md）/ 技能包（整合多个子技能）），保存即手动指定。
- 单技能详情徽章显示「单技能」而非「1 子技能」。

### 15.4 元数据 AI 提示词按类型区分

- **`buildMetadataBatchPrompt`**：开头说明两种类型与挂载语义；字段新增可选 `kind`（skill/bundle，无法确认时省略交由应用自动判定）；已安装列表每行附带类型（`slug | 类型 | 名称 | 概述`）；规则要求先判类型再写概述——仓库内多个 `SKILL.md` → bundle（概述面向整包：主题、覆盖范围、3–8 个代表性子技能、适合谁整包安装），只有一个 `SKILL.md` → skill；跨领域技能包建议「综合合集」分类；包内子技能不得写入 `dependencies`。
- **`buildSummaryPrompt`**：按 `pack.kind` 输出类型说明与对应概述要求，JSON 要求固定 `"kind"` 为当前类型，附类型与判定来源行；安全复核提示词附类型行。
- README 静态模板、`MetadataImportDialog` 示例 JSON（含 bundle 示例条目）与字段说明同步更新。

### 15.5 V1.3.0 验收

- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 通过；新增测试：自动判定（单 SKILL.md → skill；多个 → bundle）、手动 `kind` 重扫保留、`metadata.kind` 与导入 `kind`（含 `pack` 别名）校验与失败隔离、v3→v4 迁移回填（含 `_companions` 与手动行）。
- `npm run verify:web` 通过；store/mock 同步支持 `metadata.kind` 与 `InstallResult.kind`。
- 版本号三处一致为 `1.3.0`（`scripts/verify-release.mjs` 断言同步）；`CHANGELOG.md` 增加 `1.3.0 - 2026-12-23`；Git 标签 `v1.3.0`；GitHub Release v1.3.0 含 NSIS 安装器、便携 zip 与 SHA256SUMS。
- 真实更新验证：在已安装的 `D:\APP\SkillManager`（v1.2.0）上通过应用内「设置 → 应用更新」检查到 v1.3.0、下载安装器并执行自动更新，验证更新后版本为 1.3.0、`data/` 数据保留且旧库自动迁移到 schema v4（类型回填正确）。

---

## 16. V1.3.1 增量规格（2026-12-23，优先级最高）

> 需求来源：用户反馈通过 GitHub 链接安装 skill / 技能包时，点击安装后模态框让页面持续停留且无法操作；GitHub 上单技能仓库与多技能合集仓库结构各异，需要增强解析、安装兼容性，并在无法安装时给出明确提示与自行安装引导。**版本号规则（自本版起）**：每次版本更新在上一版本基础上递增 `0.0.1`（patch 位 +1）：1.3.0 → 1.3.1 → 1.3.2 → … → 1.3.10。

### 16.1 GitHub 安装后台任务

- **新命令 `start_install_jobs({ inputs: [InstallInput] }) -> [InstallJob]`**：校验 workspace 存在与输入非空后立即返回（每个输入一个 `queued` 任务，`id = install-<millis>-<seq>`），不等待下载；后台单工作线程按创建顺序串行处理排队任务。阶段：`resolve`（解析链接/探测分支）→ `download`（codeload ZIP，带进度）→ `extract`（解压并校验 SKILL.md）→ `install`（写入 `vault/_packs` + 扫描 + 挂载收敛）。网络准备阶段不持核心数据库锁；`install` 阶段复用 `install_prepared_single`（短暂持核心锁）。工作线程退出与新增任务之间存在竞态时，入队方/工作线程通过 `worker_running` 原子标志 + 退出后复检重新拉起，任何 `queued` 任务都不会丢失。
- **`InstallJob` DTO**（camelCase）：`{ id, source, kind, status: queued|running|succeeded|failed|cancelled, phase, progress: number|null, message, error: AppError|null, result: InstallResult|null, hint, createdAt, startedAt, finishedAt }`。`progress` 仅在可得知总大小（`Content-Length`）时为 0–1；`hint` 为失败/取消时的引导文案（成功为空字符串）。
- **事件 `install-job:update`**：payload 为 `InstallJob`；每次状态、阶段或进度变化推送；下载进度节流（≥150 ms 一次或下载完成时）。
- **新命令**：`list_install_jobs() -> [InstallJob]`；`cancel_install_job({ id }) -> InstallJob`；`clear_finished_install_jobs() -> [InstallJob]`（只移除 `succeeded/failed/cancelled` 终态任务，进行中/排队任务保留）。
- **取消语义**：`cancel_install_job` 置任务取消标志；`queued` 任务立即标记 `cancelled`；`running` 任务在下载分块循环（`updates::download_url_to_file_with(..., on_progress(done,total) -> bool)` 返回 false 即中止并删除 `.part`）与阶段边界检测到取消后清理 staging 并标记 `cancelled`。内部取消以错误码 `CANCELLED` 传达（`error.rs::codes::CANCELLED`），任务状态记为 `cancelled` 而非 `failed`。进入 `install`（DB 写入）阶段后不再响应取消，任务会完成或失败。
- **前端 UI**：
  - 「安装技能」对话框的 GitHub 链接来源提交后调用 `startInstallJobs`，立即关闭对话框并提示「已创建 N 个后台安装任务」，页面保持可操作；本地文件夹 / ZIP 来源维持既有同步安装流程（`install_skill` / `install_skills_batch` 命令保持不变）。
  - 顶栏新增「安装任务」按钮（`aria-label="安装任务"`，进行中任务数 >0 时显示数量徽标），打开懒加载 `InstallJobsDialog`（第 7 个懒加载 chunk，`check-bundle.mjs` 同步）：逐条展示来源、状态徽章（排队中/进行中：phase + 进度条/已完成：技能或技能包与子技能数/失败：错误信息 + hint + 「打开仓库页面」按钮/已取消）、排队中/进行中任务的「取消」按钮、「清除已完成」按钮。
  - 任务进入终态时前端 `handleInstallJobUpdate` 去重处理：成功 → 成功 toast + 刷新 bootstrap 与列表（不抢当前选中焦点）；失败 → 错误 toast（包含错误信息与 hint）；取消 → 信息 toast。Mock 运行时（无事件总线）由 `start_install_jobs` 同步完成任务并返回终态任务，store 对返回结果按同一路径处理。
  - 启动时 `init` 同步调用 `list_install_jobs` 以恢复任务列表显示。

### 16.2 GitHub 仓库解析与安装兼容性

- **`/blob/` 链接**：`sources::parse_github_url` 额外接受 `https://github.com/owner/repo/blob/<分支>/…/SKILL.md`，规范化为 `branch=<分支>`、`subpath=<SKILL.md 所在目录>`（与 `/tree/<分支>/<目录>` 等价）；指向其它文件的 `/blob/` 链接仍返回 `INVALID_ARGUMENT`。
- **单技能仓库去重**：GitHub 来源解压后，若根目录存在 `SKILL.md`，且嵌套目录中存在与该根文件**字节完全一致**、且该目录树只含这一个文件的 `SKILL.md` 副本（例如 `blader/humanizer` 同时在根目录与 `skills/humanizer/` 发布同一份文件），安装前从暂存内容移除该副本目录及其变空的祖先目录；使此类仓库按「技能」而非「2 个子技能的技能包」安装。仅作用于 `kind=github` 的暂存内容，不触碰本地文件夹/ZIP 来源与技能库已有内容。
- **同名仓库目录回退**：GitHub 来源的目录名来自仓库名/子目录名（无根 `SKILL.md`、未手动指定 `slug`）且目标目录已存在时，自动改用 `<owner>-<目录名>`（如 `supabase-agent-skills`），使多个同名合集仓库（`addyosmani/agent-skills`、`supabase/agent-skills`、`vercel-labs/agent-skills`）可以并存安装；手动指定的 `slug` 不回退，仍返回 `CONFLICT`。
- **失败提示与引导**（`install.rs` 错误文案，任务失败时作为 `error.message` 展示，同时 `hint` 给出统一引导）：
  - 仓库内无 `SKILL.md`：说明无法作为技能/技能包安装，并提示可改用 `https://github.com/owner/repo/tree/<分支>/<子目录>` 链接，或打开仓库页面按 README 手动下载后用「本地文件夹 / ZIP」安装。
  - `/tree/` 子目录不存在或为空：提示核对分支与子目录；子目录无 `SKILL.md`：提示 `/tree/` 应指向包含 SKILL.md 的技能目录。
  - 下载失败：附带 `owner/repo` 与分支上下文；HTTP 404 等提示仓库可能不存在、为私有仓库或分支有误。
  - 失败任务的统一 `hint`：`可打开仓库页面查看 README 的手动安装说明，或把技能下载到本地后用「安装技能 → 本地文件夹 / ZIP」安装；SkillManager 只检测依赖，不会自动安装任何依赖。`
- **依赖边界**：SkillManager 仅做依赖探测与安装指引（`runtime_deps.rs`），任何安装流程均不执行依赖安装；本增量不新增任何依赖安装能力。
- **验证仓库**（`npm run e2e` 外的真实网络验证，2026-12-23）：`mattpocock/skills`（`skills/<领域>/<名称>/SKILL.md` 多层合集 → 技能包）、`addyosmani/agent-skills`（`skills/<名称>/SKILL.md` → 技能包）、`vercel-labs/agent-skills`（`skills/<名称>/SKILL.md` → 技能包）、`blader/humanizer`（根 `SKILL.md` + 重复副本 → 去重后技能）、`supabase/agent-skills`（`skills/<名称>/SKILL.md` → 技能包）。

### 16.3 V1.3.1 验收

- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 通过；新增测试：任务排队→成功/失败/取消状态流转（本地文件夹来源，不联网）、取消排队任务、清除终态任务、`/blob/…/SKILL.md` 链接规范化与其它 blob 链接拒绝、根 SKILL.md 重复副本去重（humanizer 布局）与无 SKILL.md 仓库的引导文案、下载进度取消回调。
- `npm run verify:web` 通过；新增 store 测试：GitHub 链接经 `startInstallJobs` 异步创建任务并完成、失败任务带 hint、取消任务；`check-bundle.mjs` 断言 7 个懒加载 chunk（含 `InstallJobsDialog`）。
- 版本号三处一致为 `1.3.1`（`scripts/verify-release.mjs` 断言同步）；`CHANGELOG.md` 增加 `1.3.1 - 2026-12-23`；Git 标签 `v1.3.1`；GitHub Release v1.3.1 含 NSIS 安装器、便携 zip 与 SHA256SUMS。
- 真实验证：以 5 个指定仓库链接在隔离环境逐个验证「解析→下载→安装→类型判定」（4 个技能包 + humanizer 技能），并额外验证一个无 SKILL.md 的仓库给出明确提示与引导；在已安装的 `D:\APP\SkillManager`（v1.3.0）上通过应用内「设置 → 应用更新」检查到 v1.3.1、下载并退出安装，验证更新后版本为 1.3.1、`data/` 数据保留。

---

## 17. V1.3.2 增量规格（2026-12-24，优先级最高）

> 需求来源：用户 12 项迭代需求（R1–R12）。核心是把所有后台工作统一到一个可并行/限流/重试的任务队列，并补齐复制、同名区分、概览精简、挂载目标管理、托盘与开机自启、筛选与分类管理、探查面板优化。版本号按 §16 规则递增为 1.3.2。

### 17.1 统一后台任务调度（R1/R6）

- **`tasks.rs` 取代 `install_jobs.rs`**：`TaskStore` 存于 `AppStateInner.tasks`，DTO `BackgroundTask { id, taskType, lane, title, source, kind, status, phase, progress, message, error, result, data, hint, retryCount, maxRetries, createdAt, startedAt, finishedAt }`，事件 `task:update`（每次入队/状态/进度变化推送）。
- **双通道**：`network` 通道并发上限 1（串行）执行 `install`、`skill_update_scan`、`app_update_download`；`local` 通道并发上限 2（并行）执行 `agent_scan`、`probe_scan`。调度线程按各通道运行中数量派发排队任务，任务结束或新任务入队时唤醒。
- **重试 / 退避**：网络通道任务遇到 `IO` 错误且 `retryCount < maxRetries`（install 2、app_update_download 2、skill_update_scan 1）时自动回到 `queued`，延迟 `2^retryCount` 秒（2s、4s）后重试并提示「第 k/max 次」；校验类错误（`INVALID_ARGUMENT`/`CONFLICT`/`NOT_FOUND`）与本地通道不自动重试。`retry_task` 可将 `failed`/`cancelled` 任务重置后重新入队。
- **取消**：`cancel_task`；`queued` 立即标记 `cancelled`；`running` 置取消标志，在下载分块循环、扫描来源循环或阶段边界中止，清理 staging / `.part`，状态 `cancelled`（`CANCELLED` 错误码为内部中止信号）。
- **命令**：`start_install_jobs({ inputs }) -> [BackgroundTask]`、`list_tasks() -> [BackgroundTask]`、`cancel_task({ id })`、`clear_finished_tasks()`、`retry_task({ id })`、`start_agent_scan()`、`start_probe_scan()`、`start_app_update_download({ assetName })`（同一资产的活动任务复用）；`scan_skill_updates` 改为入队 `skill_update_scan`（已有活动任务返回 `SCAN_RUNNING`），任务运行中仍发出 `skill-update:progress` / `skill-update:complete` 事件驱动设置页进度条；`maybe_auto_update` 在开启自动扫描且距上次技能扫描超过间隔时入队该任务（不等待、启动时不立即执行，仍由前端空闲 5 秒后触发）。
- **应用更新下载入队**：`updates::download_app_update_asset_with` 支持进度/取消回调；手动点击下载与自动下载（`check_app_update_flow` / `maybe_auto_update` 中 `autoUpdateDownload`）均通过 `start_app_update_download` 入队，不再同步阻塞命令；任务完成更新 `app_update_latest` meta，前端收到任务终态后刷新 `appUpdate`。
- **前端**：顶栏「后台任务」按钮（`aria-label="后台任务"`，进行中数量徽标）打开懒加载 `TasksDialog`（原 `InstallJobsDialog` 移除）：显示类型（安装 / 扫描技能更新 / 下载应用更新 / 扫描挂载目标 / 探查内置技能）、来源或标题、状态、进度条、重试次数、结果类型、错误信息与 hint，提供取消、重试、打开来源页面与清除已完成。store 以 `tasks`/`tasksOpen` 及 `startInstallJobs/openTasks/closeTasks/cancelTask/clearFinishedTasks/retryTask/handleTaskUpdate` 管理；Mock 以同步事件总线 + 定时任务队列模拟。

### 17.2 自动扫描更新（R1）

- 偏好 `auto_check_updates` 语义为「自动扫描更新」（默认关闭）；`auto_check_interval_days` 允许任意 1–365 天（`sanitize_prefs` clamp，取消枚举；0→1）；新增 `last_skill_scan_at`（meta `last_skill_scan_at` 持久化，扫描任务终态记录，设置页显示）；`last_update_check_at` 继续记录应用更新检查。间隔判断：距上次记录超过 N 天才再次入队；无记录视为到期。
- 设置 →「应用更新」：开关文案改为「自动扫描更新」，间隔改为数字输入（1–365，可手动填写，回车/失焦保存）。

### 17.3 复制能力（R2）

- 详情标题旁新增「复制名称」按钮（复制技能/技能包名称）。概览「来源仓库」MetaItem 与「来源与更新」卡片在保留点击跳转的同时提供「复制来源仓库 / 复制来源仓库链接」按钮；无 GitHub 来源时提供「复制官方链接」。复制统一经 `copyText` 写入剪贴板并 toast 提示。

### 17.4 左侧同名区分（R3）

- `PackListItem` 新增 `repo`、`owner`、`repo_slug`；左侧条目名称下方新增小字号等宽行 `仓库路径\名称`（`owner/repoSlug\name`；无 owner 时 `repo\name`；否则 `本地\name`）。行高 108→124px，`PACK_ROW_HEIGHT=126`。

### 17.5 概览文案精简（R4）

- 删除概览顶部技能包长说明横幅与详情「一个顶层技能 = 挂载目录中的一条目录联接（含全部子技能）」文字；原位置显示类型摘要：技能包 `技能包（拥有 N 个子技能）`、组合技能 `组合技能（拥有 N 个子技能）`、单技能 `单技能`。

### 17.6 挂载目标管理（R5）

- 设置 →「挂载目标」新增「手动添加目录…」（系统目录选择 → `add_agent_target({ path, label?, id? }) -> Bootstrap`：绝对路径且为存在目录、按路径去重、生成唯一 id/label、写入 `data/agents.json` 并把新目标加入 `visibleAgents`）与「自动扫描」（`agent_scan` local 后台任务，只读扫描内置已知目标与 `<home>/*/skills` 候选，结果写入任务 `data.candidates`；设置页列出候选并提供逐项「添加」或「忽略全部」，**绝不自动修改挂载目标**）。
- `agents.rs` 新增 `save_agents`、`add_agent_target`、`scan_agent_candidates`；Mock 同步实现。

### 17.7 系统托盘与开机自启（R7/R8）

- 偏好新增 `keep_tray: bool`（默认 false）与 `autostart: bool`（默认 false）。
- **托盘**（`tray.rs`，Tauri `tray-icon` 特性）：`sync_tray(app, visible)` 按需创建/移除图标（id `skillmanager-tray`）；左键单击显示并聚焦主窗口，右键菜单「显示主界面」「退出 SkillManager」；`update_prefs` 在 `keep_tray` 变化时同步托盘，失败则回滚偏好并返回错误。`keep_tray=true` 时主窗口 `CloseRequested` 被阻止并隐藏到托盘；默认 false 维持关闭即完全退出。
- **开机自启**（`autostart.rs`，HKCU `Software\Microsoft\Windows\CurrentVersion\Run` 值 `SkillManager` = `"<exe>" --hidden`，不引入新依赖）：`update_prefs` 在 `autostart` 变化时写/删注册表，失败回滚并返回错误。以 `--hidden` 启动时窗口 `visible(false)` 不显示、创建托盘图标（即使 `keep_tray=false`），仅托盘运行；从托盘显示主窗口后按默认关闭行为处理。
- 设置新增「系统集成」区：两个开关（默认关闭）及说明。

### 17.8 左侧筛选与布局（R9/R11）

- 删除「有风险」筛选按钮；筛选结构为「全部分类（下拉）+ 全部 / 已挂载」；移除「全部分类」外层 `ml-auto`，按钮左对齐。风险提示仍保留在详情「脚本与审计」页。

### 17.9 分类管理（R10）

- 托管分类列表持久化到 meta `categories`（默认 = 13 类内置分类）；`managed_categories`、`category_counts`（按托管顺序列出并含 0 计数，附加存在于 packs 但不在托管列表中的分类）；`bootstrap.categories` 与 `list_packs.categories` 均返回该列表。
- 命令 `add_category({ name })`（1–40 字、非重复）、`rename_category({ from, to })`（目标不重复；批量更新 `packs.category` 并重建 FTS）、`delete_category({ name })`（至少保留一个分类；其下技能移到「效率方法」或第一个剩余分类并置 `category_source='auto'`，重建 FTS）；均返回最新 `CategoryCount[]`。
- 设置 →「分类管理」：新增输入框/按钮、逐项行内重命名、删除确认（说明技能去向）并保留「按新规则重新分类全部技能」；store 的 `addCategory/renameCategory/deleteCategory` 更新 `categories` 与当前筛选并刷新列表/详情，侧栏分类同步更新。

### 17.10 探查内置技能优化（R12）

- `probe_scan` local 任务运行 `probe::probe_agents`，结果存入 `data.probes`；`openProbe`/`loadProbes` 通过任务执行（不阻塞界面）；`ProbePanel` 智能体选择改为单行 `<select>` 下拉（无横向滚动），标题文字右侧新增「扫描」按钮（loading 绑定探查状态）。

### 17.11 V1.3.2 验收

- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 通过；新增 tasks 测试（调度执行与失败引导、排队取消与清理、网络重试退避策略、本地扫描结果）、db 分类管理与偏好测试、autostart 命令构造测试。
- `npm run verify:web` 通过（store 测试覆盖后台任务/取消/重试/清理、分类管理同步、挂载目标扫描与用户确认添加、探查任务；7 个懒加载 chunk 含 `TasksDialog`）。
- 版本号三处一致为 `1.3.2`；`CHANGELOG.md` 增加 `1.3.2 - 2026-12-24`；tag `v1.3.2`；Release v1.3.2 含安装器、便携 zip、SHA256SUMS。
- 真实 exe 验证：隔离安装目录下验证任务面板（后台安装/扫描任务/取消/重试）、设置项持久化（自动扫描、托盘、开机自启注册表值）、分类管理与挂载目标添加；`D:\APP\SkillManager` 通过应用内「设置 → 应用更新」从 v1.3.1 升级到 v1.3.2，`data/` 保留。

---

## 18. V1.3.3 增量规格（2026-12-24，优先级最高）

> 需求来源：维护者指令「进行下个版本迭代，你来主导一切」——补齐「技能更新」闭环：单个技能更新从同步命令改为统一后台任务，支持批量更新全部可更新技能，并保留与管理更新前的版本备份以支持一键回滚。版本号按 §16 规则递增为 1.3.3。

### 18.1 单个技能更新任务化（`skill_update`）

- 取消同步命令 `update_skill`；新增命令 `start_skill_update({ slug }) -> BackgroundTask`：校验 workspace 已配置、技能存在且登记了官方来源仓库（`owner`/`repo_slug` 非空，否则 `INVALID_ARGUMENT`）；同一 `slug` 已有 `queued`/`running` 的 `skill_update` 任务时复用并返回该任务。
- 任务类型 `skill_update`：`lane=network`（与安装、更新扫描、应用下载共用串行网络通道），`max_retries=2`（`IO` 错误按 2s/4s 自动退避重试），`source=slug`、`kind="skill_update"`；阶段：`检查远端` → `下载更新`（进度 0–1，按 ≥150ms 节流）→ `解压与检查` → `备份并替换` → `已完成`。
- `updates::prepare_skill_update_with(workspace, source, on_phase, on_download, is_cancelled)`：检查远端（`fetch_remote_head`）→ 下载 codeload zip（`download_url_to_file_with`，进度回调返回 `false` 即中止并清理 `.part`）→ 解压、越界校验与 `SKILL.md` 检查；任一步骤失败或取消都会清理 staging 目录。`prepare_skill_update` 保留为无回调包装。运行中调用 `cancel_task` 时在下载分块或阶段边界中止，状态 `cancelled`，技能库不被修改。
- 任务成功后结果写入 `data`：`{ slug, backupPath, subSkills, message }`（`result` 仍为安装任务专用）；失败沿用 `apply_failure` 与 `hint`（`SKILL_UPDATE_HINT`：旧版本未被替换，网络中断自动重试，也可在后台任务中手动重试）。

### 18.2 批量更新全部可更新技能（`start_skill_updates`）

- `db::list_updatable_slugs(conn)` 返回 `pack_updates.status = 'update_available'` 的技能 slug；命令 `start_skill_updates() -> [BackgroundTask]` 为每个可更新技能入队一个 `skill_update` 任务（已有活动任务的复用），无可更新技能时返回 `INVALID_ARGUMENT`「当前没有可更新的技能，请先扫描技能更新」；任务在后台网络通道依次串行执行，可在「后台任务」面板逐个取消或重试。
- `FilterCounts` 新增 `updates`（当前搜索条件下 `update_available` 的技能数）；左侧列表头部在原「开关作用于全部所选目标」位置，当 `counts.updates > 0` 时显示「全部更新 (N)」按钮：先弹确认对话框说明将依次更新 N 个技能且每个技能更新前自动备份，确认后调用 `startAllSkillUpdates`（store）入队并打开「后台任务」面板。

### 18.3 版本备份与一键回滚（`skill_rollback`）

- **备份元数据**：`apply_skill_update` 与回滚前备份统一由 `backup_pack_dir(workspace, dest, slug, version, reason)` 完成——在 `<workspace>/_archive/pack-backups/` 下创建唯一目录 `<slug>-<YYYYMMDD-HHMMSS>[-<millis>]` 并用 `rename` 移入旧目录，同时写入同名旁车文件 `<name>.json`：`{ slug, version, reason: update|rollback, createdAt }`（尽力而为，不阻塞主流程）。
- 命令 `list_skill_backups({ slug }) -> [SkillBackup]`（`name, slug, path, createdAt, version, reason`）：只列出 `<slug>-` 前缀且后缀为时间戳格式（`YYYYMMDD-HHMMSS` 或带 `-<millis>`）的目录，按时间倒序；无旁车文件的旧备份 `reason` 视为 `update`、`version` 为空；slug 经 `validate_mount_name` 校验。
- 命令 `start_skill_rollback({ slug, backup? }) -> BackgroundTask`：`backup` 为空时取最新备份；入队前解析并校验备份存在（无备份/不存在返回 `NOT_FOUND`，slug 非法返回 `INVALID_MOUNT_NAME`，路径越界返回 `PATH_ESCAPE`）；同一 slug 已有活动的 `skill_rollback` 任务时复用。任务类型 `skill_rollback`：`lane=local`（本机文件操作，`max_retries=0`），`source=slug`，阶段 `准备回滚` → `替换并扫描`。
- `updates::apply_skill_rollback(conn, workspace, agents, slug, backup)`：先把当前版本备份（`reason=rollback`，记录当前 `packs.version`，便于回滚后再次前进），再把目标备份目录 `rename` 回 `vault/_packs/<slug>`（失败则还原当前版本目录并报错）；随后全量重扫、`apply_scan`、`reconcile_mounts`（挂载联接路径不变）；`packs.version` 恢复为备份旁车记录的版本（缺省回退到根 `SKILL.md` 版本）；若 `pack_updates` 有 `remote_sha`，状态置回 `update_available` 并提示「已回滚到备份 …；可再次更新到最新提交」；返回 `SkillUpdateResult`（`backupPath` 为回滚前安全备份路径），`data` 写入同一结果。

### 18.4 前端与任务面板

- `TasksDialog` 类型标签新增 `skill_update: 更新技能`、`skill_rollback: 回滚技能版本`，说明文案补充技能更新与回滚；`BackgroundTask.taskType` 联合类型同步新增。
- store：`updateSkill(slug)` 改为 `api.startSkillUpdate` 入队并处理即时终态；新增 `startAllSkillUpdates()`、`loadSkillBackups(slug)`、`rollbackSkill(slug, backup?)` 与 `skillBackups` 状态（`selectPack` 时刷新、切换技能时重置）；`handleTaskUpdate` 在 `skill_update`/`skill_rollback` 终态时 toast（成功 / 失败+hint / 取消）、`refreshBootstrap`、`loadListNow({ silent: true })`，当前技能匹配时 `refreshDetail()`（同时刷新历史备份）。
- 概览「来源与更新」卡片：「更新到最新」按钮在存在活动 `skill_update` 任务时显示该任务阶段并禁用重复点击，任务运行时显示阶段/进度文本；卡片底部新增「历史备份」区域（`History` 图标 + 数量）：列出最新 6 个备份（时间、版本徽章、来源标签「更新前备份 / 回滚前备份」、目录名），每条提供「回滚」按钮 → 确认对话框说明当前版本会先备份、替换后自动重扫且挂载不变 → `rollbackSkill`；无备份时说明更新时会自动备份；超过 6 个显示其余数量（仍保存在 `_archive/pack-backups/`）。
- Mock 后端同步：`start_skill_update`、`start_skill_updates`、`start_skill_rollback`、`list_skill_backups` 与任务队列中的 `skill_update`/`skill_rollback` 模拟（含备份列表、版本恢复与 `update_available` 状态回置）；移除 `update_skill`。

### 18.5 V1.3.3 验收

- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 通过；新增测试覆盖：`list_skill_backups` 排序/旁车读取/非法名称拒绝、`start_skill_rollback` 任务执行后版本与内容恢复且回滚前版本生成安全备份、`start_skill_update`/`start_skill_updates` 的校验与去重、`FilterCounts.updates` 计数。
- `npm run verify:web` 通过；store 测试覆盖技能更新任务入队与终态刷新、全部更新、历史备份加载与回滚（含版本恢复）。
- 版本号三处一致为 `1.3.3`；`CHANGELOG.md` 增加 `1.3.3 - 2026-12-24`；tag `v1.3.3`；Release v1.3.3 含安装器、便携 zip、SHA256SUMS。
- 真实 exe 验证：隔离安装目录下验证后台任务面板显示更新/回滚任务类型、历史备份列表与回滚确认流程（可用本地构造的备份目录）；`D:\APP\SkillManager` 通过应用内「设置 → 应用更新」从 v1.3.2 升级到 v1.3.3，`data/` 保留。

---

## 19. V1.3.4 增量规格（2026-12-24，优先级最高）

> 需求来源：用户反馈技能包挂载后无法通过智能体的 `/` 斜杠菜单引用（单个技能正常），由维护者主导本版迭代；同时要求按 humanizer 方法重写软件自身的中文描述文案。**根因**：智能体按 `<技能目录>/<名称>/SKILL.md` 一级结构发现技能；技能包的 `SKILL.md` 位于 `skills/<名称>/` 或 `skills/<分类>/<名称>/` 等子目录，整包一条顶层联接时 `/` 菜单里什么也看不到（不是安装错误，也不是链接到了错误位置）。**本节修订 §13.3 / §15 的「每个顶层条目只有一条顶层目录联接」挂载模型**：根目录含 `SKILL.md` 的条目保持一条顶层联接；`SKILL.md` 全部位于子目录的条目改为每个子技能一条目录联接。版本号按 §16 规则递增为 1.3.4。

### 19.1 挂载单元（Skill Unit）与命名

- **`collect_skill_units(packs_root, slug) -> Vec<SkillUnit>`**（`mounts.rs`）：`SkillUnit { rel_dir, default_name, target }`。
  - 包根目录直接包含 `SKILL.md`（大小写不敏感）→ 单元 `rel_dir="."`、`default_name=slug`、`target=包根目录`（与旧行为一致）。
  - 递归遍历包内子目录（跳过 `.git`/`node_modules`/`__macosx`/`.github`/`.ds_store`、符号链接；深度 ≤8、访问目录数 ≤2000），凡直接包含 `SKILL.md` 的目录 → 单元 `rel_dir=<正斜杠相对路径>`、`default_name=<目录名>`、`target=<该目录>`；按 `rel_dir` 排序（`.` 在前）。
  - `SKILL.md` 位于子目录的单技能条目同样按子技能单元挂载（修复这类条目挂载后同样不可见的问题）。
- **挂载位置**：每个单元在目标目录创建 `<agent.path>/<name>` → `<单元 target>` 的目录联接。`name` 规则：
  - 根单元固定为 `<slug>`；被真实目录/外部链接占用时按旧规则报 `CONFLICT`（不覆盖）。
  - 子技能单元依次尝试：`<目录名>` → `<slug>--<目录名>` → `<slug>--<父目录名>--<目录名>`（父目录为非 `skills` 的中间目录时）→ `<slug>--<目录名>-2..20`；取第一个在目标目录中不存在（不跟随链接判断）或已是指向同一单元的自有联接的名字；被其它自有联接、真实目录/文件或外部链接占用则继续尝试下一个。名字经 `scanner::sanitize_mount_candidate` 规范并满足 `validate_mount_name`（≤120 字符）。
  - 幂等：同一单元已有任意自有联接指向其目标（含带前缀的名字）时复用该联接，不新建。
- **重复/内置检测按单元进行**：根单元沿用 `probe::find_duplicate_for_pack`；子技能单元新增 `probe::find_duplicate_for_subskill(packs_root, slug, rel_dir, probe)`（按子技能目录名与 frontmatter `name` 匹配目标目录中非 `managed` 的已有/内置/插件技能，按 SKILL.md 规范化 SHA-256 判定 `*_identical` / `*_conflict`）。命中则跳过该单元并记入 `ToggleResult.skipped`，不创建联接、不改动已有技能；同一技能包的其它子技能继续挂载。若请求的包没有任何可挂载单元（全部命中重复且未挂载）→ 早退返回 `enabled=false` 与 `skipped`（不启用依赖）。
- **`ToggleResult` 新增 `mounted_links: Vec<String>`**：启用后请求包在当前目标上的全部联接名（新建或已存在）。
- **依赖、回滚、多目标**：`closure_order` 与 `batch_set_enabled` / `toggle_for_agents` / `clear_agent` 语义不变；任一单元 `ensure_link` 失败则回滚本次新建的全部联接并删除本次新增的 `mounts` 行；`warnings` 仍用于「同时启用了依赖技能」与子技能命名失败提示。

### 19.2 撤下与校准（reconcile_mounts）

- **`disable_pack`**：扫描目标目录中所有自有联接（指向 `packs_root` 内、归属该 `slug` 的任意深度子目录），全部 preflight 通过后逐个移除（失败则还原本次已移除的联接），删除 `mounts` 行；不触碰真实目录与外部链接。
- **`reconcile_mounts`**：以磁盘事实为准重建 `mounts`：
  - 自有联接目标位于某已知包的某个当前单元目录 → 合法联接（记录 `pack_slug/agent_id`）。
  - 自有联接目标 = 某包根目录，而该包没有根 `SKILL.md`（V1.3.2/V1.3.3 的旧整包联接）→ 旧整包联接：移除后按 19.1 为全部单元建联接（至少一个成功才计入挂载），并写入迁移提示 warning。
  - 自有联接目标既不是当前单元目录、也不是待迁移的整包根目录（如更新后子技能被移除）→ 失效自有联接，移除并写入 `warnings`。
  - 对已挂载的包补齐缺失单元联接（命名规则同 19.1）；同一单元存在多条自有联接时保留名字排序靠前的一条并移除其余。
  - 重建 `mounts` 表；`warnings` 提示失败与清理原因。
- **probe 展示**：`probe_agent` 中自有联接的 `managed` 项 `name` 取联接名（子技能联接显示子技能名而非包名），`pack_slug` 仍为首段包 slug。

### 19.3 界面提示与 store

- 挂载成功 toast：技能包/组合技能挂载成功后，在「已挂载 X · 目标：…」后补充 `· 已挂载 N 个子技能，可在智能体里用 /子技能名 引用（如 /<首个联接名>）`；单技能保持原提示。
- 概览「挂载」卡片说明改为：根目录含 `SKILL.md` 的条目创建一条顶层联接；子技能位于子目录的技能包为每个子技能创建一条联接（同名冲突时自动加 `技能包名--` 前缀），因此可在智能体的 `/` 菜单里直接引用；撤下移除该包全部联接，不移动或删除技能文件本体。
- 组合技能提示保留；`DuplicateSkipDialog` 复用显示按子技能跳过的条目（`slug` 为所属包）。
- Mock 同步：`set_pack_enabled` / `batch_set_enabled` 返回 `mountedLinks`（技能包/组合技能返回其子技能名列表，单技能返回 `[slug]`）。

### 19.4 文案重写（humanizer）

- 按 humanizer 技能的方法重写**面向用户的中文描述性文案**：`README.md` 的叙述与功能说明；应用内说明段落、提示语、空状态与确认对话框描述（Onboarding、Sidebar、DetailPane、OverviewPanel、SettingsDialog、TasksDialog、ProbePanel、SecurityPanel、SkillDocPanel、ImportSkillDialog、MetadataImportDialog、EditProfileDialog、DuplicateSkipDialog、TargetBar、TitleBar、App 等组件）以及 store 中用作说明的 toast 文案。
- 保留：按钮/字段标签、aria-label、命令名、路径、数字与单位、许可与链接、AI 提示词模板（`prompts.ts`，属指令性技术文本）、错误码与错误语义、SPEC/CHANGELOG/AGENTS 等工程记录文档（除挂载模型相关的事实修订）。
- 重写原则：删去空泛转折与口号（「并非……而是」「不仅仅是……」「真正的……」）、舞台式开场、强行三段式、装饰性加粗、夸大意义和营销词；直接说清功能、操作与限制；保留全部事实、数字、限制与失败提示。断言旧文案的测试与脚本同步更新。

### 19.5 V1.3.4 验收

- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 通过；新增/更新测试覆盖：技能包子技能逐个联接（主名、幂等、撤下清理全部联接）、跨包同名冲突自动 `<slug>--` 前缀、与已有/内置同名技能按子技能跳过（`skipped`）但不影响其它子技能、依赖先序与失败回滚、旧整包联接校准迁移为子技能联接、失效联接清理、`mounted_links` 返回。
- `npm run verify:web` 通过；store 测试覆盖技能包挂载 toast 可引用提示与 `mountedLinks`；文案断言同步。
- 版本号三处一致为 `1.3.4`；`CHANGELOG.md` 增加 `1.3.4 - 2026-12-24`；tag `v1.3.4`；Release v1.3.4 含安装器、便携 zip、SHA256SUMS。
- 真实 exe 验证：隔离安装目录下挂载真实技能包（如 superpowers / skills），核对目标目录出现子技能联接（`<目标目录>/<子技能名>/SKILL.md` 可读）、跨包同名子技能获得 `skills--…` 前缀、撤下后全部联接移除且源目录完好；`D:\APP\SkillManager` 通过应用内「设置 → 应用更新」从 v1.3.3 升级到 v1.3.4，`data/` 与技能库保留，首次启动把旧整包联接迁移为子技能联接。

---

## 20. V1.3.5 增量规格（2026-12-24，优先级最高）

> 需求来源：用户反馈（2026-12-24）——技能包的子技能在 SKILL.md 树里多一层 `skills/`，要逐个点开才知道怎么用；希望子技能有简短的 AI/手动中文描述和可复制的 `/引用命令`；同时批量元数据提示词需要附带每个条目的原始仓库链接，并支持只挑一部分条目生成提示词（含「新装未补全」「缺来源」「信息不全」等快捷选择）。版本号按 §16 规则递增为 1.3.5。

### 20.1 SKILL.md 子技能树：剥离公共顶层目录（仅显示）

- `src/lib/skillTree.ts`：`commonSkillWrapper(skills)` —— 所有非根子技能的 `relDir` 都至少有两段路径且第一段相同（如 `skills/brainstorming`、`skills/engineering/ask-matt` 的首段都是 `skills`）时返回该首段（如 `skills`）；否则返回空串。`displayRelPath(relDir, wrapper)` 去掉该前缀（`skills/brainstorming` → `brainstorming`；`skills/engineering/ask-matt` → `engineering/ask-matt`），只影响界面显示。
- `SkillDocPanel.tsx::buildTree` 用显示路径建节点：Superpowers（`skills/<子技能>`）顶层直接是子技能；Skills for Real Engineers（`skills/<分类>/<子技能>`）顶层是分类文件夹 `engineering` 等，展开才是子技能。`title` 悬浮提示保留原始相对路径 `skill.relDir`；搜索同时匹配显示名、原始 `relDir`、`description` 与 `summary`。数据库、挂载单元与引用名计算仍使用原始 `relDir`。

### 20.2 子技能简要中文描述

- **存储**：SQLite schema v5，新增表 `skill_summaries(pack_slug TEXT NOT NULL, rel_dir TEXT NOT NULL, summary TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT 'manual', updated_at TEXT, PRIMARY KEY(pack_slug, rel_dir))`；`migrate_schema` 原地建表并把 `user_version` 4→5（不删库；`skills` 行重建不影响简述）。
- **读取**：`get_pack_detail` 的 `skills[]` 与 `get_skill_document` 返回 `summary`（无记录为空串）；根 `SKILL.md`（`rel_dir="."`，含单技能）与子技能一视同仁。
- **写入**：命令 `update_skill_summary({ skillId, summary }) -> SkillSummaryResult { id, summary, summarySource, summaryUpdatedAt }`：summary trim 后 ≤200 字（超长 `INVALID_ARGUMENT`），空串删除记录；`skillId` 不存在 `NOT_FOUND`。命令 `import_skill_summaries({ packSlug, json }) -> MetadataImportResult`：JSON 为 `[{ "relDir": "...", "summary": "..." }]` 或 `{"skills":[...]}`，按 `relDir` 精确匹配该包已有子技能并覆盖写入（`source=ai`），未知 relDir/超长条目单独记入 `failed`（`slug` 字段放 relDir），不影响其它条目。
- **提示词**（`src/lib/prompts.ts`，只写入剪贴板）：`buildSkillBriefPrompt(detail, skill, skillBody)` 生成单条提示词——包含技能包与子技能名称/路径、frontmatter 描述、≤4000 字 SKILL.md 片段，要求输出 30–80 字、一小段、简体中文，说明做什么、什么时候用，只输出正文；`buildSkillBriefBatchPrompt(detail)` 为整包生成批量提示词，要求输出 `[{ "relDir": "<子技能的 relDir>", "summary": "..." }]` JSON（列出现有子技能的 relDir、名称与描述）。
- **界面**（SKILL.md 标签页）：树行在名称下方显示 `/引用名 · 简述`（简述为空时只显示引用名），截断；右侧文档头部新增「简要中文描述」卡片：显示当前简述，可编辑保存（≤200 字，空即清除），「复制 AI 简述提示词」按钮复制单条提示词；树头部新增「复制全部简述提示词」与「批量导入简述…」（对话框粘贴 JSON → `importSkillSummaries` → 显示成功/失败明细并刷新详情）。单技能使用同一套字段与提示词。

### 20.3 引用命令（可复制）

- `mounts::reference_names_for_pack(packs_root, agents, slug) -> HashMap<rel_dir, reference>`：对每个挂载单元，若任一智能体目标目录中存在指向该单元的自有联接，取其联接名（含冲突前缀，如 `agent-skills--test-driven-development`）；否则按 §19.1 命名规则预测（根单元为 `slug`；嵌套单元取 `candidate_unit_names` 中第一个对首个存在的目标目录可用的名字，无目标目录时取默认名）。
- `SkillSummary` 与 `SkillDocument` 新增 `reference: String`（不带斜杠）；`get_pack_detail` / `get_skill_document` 填充。
- 界面：树行与文档头部引用徽章展示 `引用命令 /<reference>` 并提供复制按钮（复制 `/<reference>`，toast「已复制引用命令 /brainstorming」）；`aria-label="复制引用命令 /<reference>"`。未挂载时显示预测名并在文档徽章标注「挂载后生效」。

### 20.4 批量元数据提示词增强

- `PackListItem` 新增 `description`、`url`、`branch`、`subpath`（`list_packs` SQL 一并查出；Mock 同步），供提示词附带来源链接。
- `buildMetadataBatchPrompt(packs, options?: { selectedSlugs?: string[]; rewriteExisting?: boolean })`：
  - 已安装列表每行：`- slug | 类型 | 名称 | 链接：<url 或 https://github.com/owner/repo[/tree/branch/subpath] 或（未登记来源）> | 概述：<摘要或「缺」> | 描述：有/缺 | 版本：有/缺 | 许可：有/缺`；
  - 规则新增：只处理列出的条目；`rewriteExisting=false` 时只补充标注为「缺」的字段，已填写且没有标「缺」的字段不要输出（避免覆盖用户内容）；`rewriteExisting=true` 时按仓库重写全部可确认字段；明确要求结合每个条目的仓库链接核对官方信息。
- `MetadataImportDialog`：打开时通过 `api.listPacks` 取全部已安装条目（不受侧栏筛选影响）；新增「选择要更新的条目」区：搜索框 + 快捷按钮「全选」「清空」「缺概述」「缺来源」「信息不全」+ 可滚动的复选列表（名称、slug、`缺概述`/`缺来源` 徽章）与已选计数；快捷按钮定义：缺概述 = `summary.trim()===""`；缺来源 = 无 `url` 且无 `owner/repoSlug`；信息不全 = 上述任一或 `description`/`version`/`license` 为空。侧栏有选中项时默认勾选这些条目，否则默认全选。新增「重写已有内容（覆盖已填写的概述等）」复选框（默认不勾）。复制提示词只包含勾选条目；无勾选时禁用并提示。JSON 导入逻辑不变。

### 20.5 界面与 Mock

- `useAppStore` 新增 `updateSkillSummary(skillId, summary)`（更新 `detail.skills` 与 `doc`，toast）与 `importSkillSummaries(packSlug, json)`（调用命令、刷新详情、toast 结果）；Mock 同步 `skillSummaries` 状态与 `update_skill_summary` / `import_skill_summaries`，`get_pack_detail` / `get_skill_document` 返回 `summary` 与 `reference`（根技能 `slug`，嵌套技能默认名），`list_packs` 返回新增字段。

### 20.6 V1.3.5 验收

- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 通过；新增测试覆盖：schema v4→v5 迁移与 `skill_summaries` 建表、简述保存/长度校验/重扫后保留、批量导入成功与失败隔离、`reference_names_for_pack`（根技能、未挂载预测、已挂载实际名与冲突前缀）、`list_packs` 新字段。
- `npm run verify:web` 通过；新增 `src/lib/skillTree.test.ts`（`commonSkillWrapper` / `displayRelPath`：单层子技能、分类层、含根技能、不共享首段）；`prompts.test.ts` 覆盖批量提示词附带链接/缺失标注/选择与重写开关、简述提示词；store 测试覆盖 `updateSkillSummary`、`importSkillSummaries` 与 mock 的 `reference`/`summary`。
- 版本号三处一致为 `1.3.5`；`CHANGELOG.md` 增加 `1.3.5 - 2026-12-24`；tag `v1.3.5`；Release v1.3.5 含安装器、便携 zip、SHA256SUMS。
- 真实 exe 验证：隔离目录下 `superpowers` 的 SKILL.md 树顶层直接是子技能、`skills` 分类包顶层是 `engineering` 等分类文件夹；文档头部显示 `引用命令 /brainstorming` 与简要描述编辑，保存后重扫仍保留；批量导入简述与复制提示词 toast 正常；批量元数据对话框的条目勾选、快捷按钮、「缺概述/缺来源」徽章与提示词中的仓库链接与缺失标注可见；`D:\APP\SkillManager` 通过应用内「设置 → 应用更新」从 v1.3.4 升级到 v1.3.5，`data/` 保留。
