# Changelog

所有重要变更记录在此文件。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [Semantic Versioning](https://semver.org/lang/zh-CN/)。自 1.3.1 起版本号每次更新递增 0.0.1（patch 位 +1：1.3.0 → 1.3.1 → 1.3.2 …）。

## 1.3.5 - 2026-12-24

依据 `SPEC.md §20` 的增量规格：子技能（含单技能）简要中文描述与可复制的 `/引用命令`、SKILL.md 子技能树去掉冗余的 `skills` 显示层、批量元数据提示词附带来源链接并支持按条目勾选范围与缺失项快捷筛选。

### Added

- **子技能简要中文描述**：SQLite schema v5 新增 `skill_summaries(pack_slug, rel_dir, summary, source, updated_at)`（与每次扫描重建的 `skills` 行分开，重扫和更新都不会丢）；`get_pack_detail` / `get_skill_document` 返回 `summary`；命令 `update_skill_summary({ skillId, summary })`（≤200 字，空串清除）与 `import_skill_summaries({ packSlug, json })`（`[{relDir, summary}]`，按 relDir 匹配、失败按条隔离）。SKILL.md 标签页的文档头部新增「简要中文描述」卡片（编辑/保存）与「复制 AI 简述提示词」（`buildSkillBriefPrompt`），树头部新增「复制全部简述提示词」（`buildSkillBriefBatchPrompt`）与「批量导入…」对话框；树行在名称下方显示 `/引用名 · 简述`。单技能的根 `SKILL.md` 使用同一套字段与提示词。
- **可复制的引用命令**：`mounts::reference_names_for_pack` 为每个挂载单元计算引用名——已挂载取实际联接名（含 `agent-skills--…` 冲突前缀），未挂载按挂载规则预测；`SkillSummary` / `SkillDocument` 新增 `reference`。树行与文档头部显示 `引用命令 /brainstorming` 并提供复制按钮（复制 `/brainstorming`，提示「已复制引用命令 /brainstorming」）；未挂载时文档徽章标注「挂载后生效」。
- **批量元数据提示词增强**：`PackListItem` 新增 `description/url/branch/subpath`；`buildMetadataBatchPrompt(packs, { selectedSlugs, rewriteExisting, extraLinks })` 每行附带 `链接：<url 或 GitHub /tree/… 或（未登记来源）>` 与 `概述/描述/版本/许可` 的缺失标注，并要求结合仓库链接核对；默认只补标「缺」的字段，`rewriteExisting` 时要求重新生成。`MetadataImportDialog` 打开时取全部已安装条目，新增勾选列表（搜索、`缺概述`/`缺来源` 徽章、仓库链接）与「全选 / 清空 / 缺概述 / 缺来源 / 信息不全」快捷按钮、已选计数及「重写已有内容（覆盖已填写的概述等）」复选框；提示词只包含勾选条目。

### Changed

- `SkillDocPanel` 的子技能树按 `src/lib/skillTree.ts`（`commonSkillWrapper` / `displayRelPath`）剥离所有子技能共享的顶层目录（如 `skills/`），只影响显示：Superpowers 顶层直接是子技能，Skills for Real Engineers 顶层是 `engineering` 等分类；`relDir`、挂载与引用名不变；搜索同时匹配显示名、原始 `relDir`、`description`、`summary` 与 `reference`。
- Mock 同步 `skillSummaries`、`update_skill_summary`、`import_skill_summaries`、`summary`/`reference` 字段与 `list_packs` 新字段；store 新增 `updateSkillSummary`、`importSkillSummaries`；相关界面文案同步。
- 版本号递增为 `1.3.5`。

### Verified

- `npm run verify:web`：lint/tsc 通过；Vitest 52/52；首屏 JS 177.39 KiB gzip（181,650 bytes，预算 250 KiB）；7 个懒加载 chunk（含 `TasksDialog`）；生产包无 Mock；无 bat 启动链路。
- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通过；`cargo test` 104 passed / 0 failed / 2 ignored（新增 schema v5 迁移、简述保存/长度校验/重扫保留、简述批量导入失败隔离、`reference_names_for_pack`、`list_packs` 新字段测试）。
- 发布产物：`skillmanager.exe` 12,734,464 bytes；`SkillManager_1.3.5_x64-setup.exe` 6,310,062 bytes（SHA-256 `e79cf446ff12243abae3c8bdc5174ea9c5025fc6838354c020dcd353bdb07d75`）；`SkillManager_1.3.5_x64-portable.zip` 5,694,185 bytes（SHA-256 `73a4f924cecc80cf9875dfa56b0e353d3160811aee1f7caff2711cb2e94de0e7`）；`RELEASE_CHAIN_OK version=1.3.5`；构建后 exe/安装器扫描无本机用户名路径。
- 真实 release exe 隔离验证 `VERIFY_135_OK`：SKILL.md 子技能树剥离公共 `skills/` 层（Superpowers 顶层 15 个子技能；Skills for Real Engineers 顶层为 `engineering` 等分类，展开后 `/ask-matt`）、简述编辑/保存/重扫保留/树行显示、复制 `/引用命令` 与单条/全部简述提示词 toast、批量导入简述成功与失败隔离、批量元数据对话框条目勾选与「缺概述/缺来源/信息不全」快捷按钮、提示词仓库链接与缺失标注及「重写已有内容」开关。
- 本机 `D:\APP\SkillManager` 应用内更新实测（v1.3.4 → v1.3.5，`UPDATE_TEST_OK`）：经「设置 → 应用更新」检查到 v1.3.5、后台任务下载安装器并「退出并安装」静默升级（首次下载经代理较慢超时，重试成功）；更新后 exe/界面版本均为 `1.3.5`，首次启动数据库原地升级到 schema v5（新增 `skill_summaries`），`superpowers` 的 SKILL.md 树顶层 15 个子技能与 `/brainstorming` 引用正常，批量元数据对话框出现勾选列表；`data/skillmanager.db` 保留 7 个技能/技能包记录，技能库 1,319 个文件哈希全部不变。

## 1.3.4 - 2026-12-24

依据 `SPEC.md §19` 的增量规格：修复技能包挂载后无法在智能体 `/` 菜单里引用的问题（挂载模型改为按智能体能发现的 SKILL.md 目录建联接），并按 humanizer 方法重写面向用户的中文描述文案。

### Fixed

- **技能包无法用 `/` 引用**：智能体按 `<技能目录>/<名称>/SKILL.md` 一级结构发现技能，而技能包的 `SKILL.md` 在 `skills/<名称>/` 等子目录里，整包一条顶层联接时 `/` 菜单看不到任何子技能。现在：根目录含 `SKILL.md` 的条目仍建一条顶层联接 `<目标目录>/<slug>`；`SKILL.md` 都在子目录里的条目（技能包、嵌套单技能）为每个子技能各建一条目录联接 `<目标目录>/<子技能名>` → 对应子目录，并返回 `ToggleResult.mounted_links`。
- **同名冲突与查重按子技能处理**：跨包同名子技能自动依次尝试 `<slug>--<子技能名>`、`<slug>--<父目录名>--<子技能名>`、`<slug>--<子技能名>-2..20`；与已有/内置技能同名时只跳过该子技能并记入 `skipped`（新增 `probe::find_duplicate_for_subskill`），同一技能包的其它子技能继续挂载；全部被跳过时不启用依赖并返回 `enabled=false`。
- **旧挂载迁移与校准**：`reconcile_mounts` 把 V1.3.2/V1.3.3 的整包顶层联接迁移为子技能联接；失效自有联接（子技能已不存在）与指向同一子技能的重复联接会被清理并写入 warnings；已挂载技能缺失的子技能联接自动补齐。撤下时移除该包的全部自有联接（任意深度），不触碰真实目录与外部链接。

### Changed

- 概览「挂载到智能体」说明、组合技能提示与挂载成功 toast 都说明子技能联接与 `/子技能名` 引用方式（toast 在技能包挂载后提示子技能数量与示例）；`probe_agent` 的 `managed` 项 `name` 改为联接名；Mock 同步 `mountedLinks` 并按子技能数量自动判定 `bundle` 类型。
- **按 humanizer 方法重写面向用户的中文描述文案**：README 全文（简介、功能说明、安装/更新、工作台、安全模型与验收说明），以及 Onboarding、Sidebar、DetailPane、OverviewPanel、SettingsDialog、TasksDialog、ProbePanel、SecurityPanel、SkillDocPanel、ImportSkillDialog、MetadataImportDialog、EditProfileDialog、DuplicateSkipDialog、TitleBar 与 store 说明 toast 的描述性文字。按钮/字段标签、aria-label、命令名、路径、数字与 AI 提示词模板保持原样（提示词模板只把「子技能不单独挂载」改成「挂载和撤下由整包一个总开关控制」）；涉及旧文案的测试断言同步更新。
- 版本号递增为 `1.3.4`；三处版本号、`verify-release.mjs` 断言、`e2e-real.mjs` 报告版本、Mock 与测试同步。

### Verified

- `npm run verify:web`：lint/tsc 通过；Vitest 43/43；首屏 JS 176.14 KiB gzip（180,371 bytes，预算 250 KiB）；7 个懒加载 chunk（含 `TasksDialog`）；生产包无 Mock；无 bat 启动链路。
- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通过；`cargo test` 99 passed / 0 failed / 2 ignored（新增挂载单元、跨包前缀、子技能查重跳过、旧整包联接迁移、失效/重复联接清理与缺失补齐测试）。
- 发布产物：`skillmanager.exe` 12,694,528 bytes；`SkillManager_1.3.4_x64-setup.exe` 6,297,202 bytes（SHA-256 `1a20216bd03ddd5743b48ff32b6369d3d8807fd1ad1fea094e96ea63be96f231`）；`SkillManager_1.3.4_x64-portable.zip` 5,677,446 bytes（SHA-256 `1bd433d33ba580e6050bc68e5a1fb2342079da7079a63402c45411392159e25b`）；`RELEASE_CHAIN_OK version=1.3.4`；构建后 exe/安装器扫描无本机用户名路径。
- 真实 release exe 隔离验证 `VERIFY_134_OK`：技能包按子技能建联接（superpowers 15、agent-skills 26、同名 `agent-skills--test-driven-development`）、撤下只清自己的联接、根技能一条顶层联接、子技能查重跳过（14 联接 + `existing_conflict`，已有目录不动）、旧整包联接校准迁移（15 联接且仍显示已挂载）、概览新文案与界面挂载 toast「已挂载 15 个子技能 … /brainstorming」。
- 本机 `D:\APP\SkillManager` 应用内更新实测（v1.3.3 → v1.3.4，`UPDATE_TEST_OK`）：经「设置 → 应用更新」检查到 v1.3.4、后台任务下载安装器并「退出并安装」静默升级；更新后 exe/界面版本均为 `1.3.4`，首次启动扫描把 `~/.claude/skills` 里旧的 `superpowers` 整包联接迁移为 15 个子技能联接（`gh` / `humanizer` 顶层联接保留，共 17 个），`data/skillmanager.db` 保持 schema v4 与 7 个技能/技能包记录，技能库 1,319 个文件哈希全部不变。

## 1.3.3 - 2026-12-24

依据 `SPEC.md §18` 的增量规格：补齐「技能更新」闭环——单个技能更新纳入统一后台任务队列，支持批量更新全部可更新技能、历史备份列表与一键回滚。

### Added

- **技能更新任务化**：新任务类型 `skill_update`（`network` 通道串行，`IO` 错误按 2s/4s 自动退避重试 2 次），命令 `start_skill_update({ slug })`（同一技能已有活动任务时复用）；阶段 `检查远端 → 下载更新（进度 ≥150ms 节流）→ 解压与检查 → 备份并替换`，支持取消（下载分块/阶段边界中止并清理 staging）与手动重试；更新结果写入任务 `data`（`slug/backupPath/subSkills/message`）。移除同步命令 `update_skill`。
- **批量更新全部可更新技能**：`db::list_updatable_slugs` 与命令 `start_skill_updates`（为每个可更新技能入队一个 `skill_update` 任务，活动任务复用）；`FilterCounts.updates` 计数；左侧列表头部在有可更新技能时显示「全部更新 (N)」按钮，确认对话框说明将依次更新且每个技能更新前自动备份，确认后入队并打开「后台任务」面板。
- **历史备份与一键回滚**：`apply_skill_update` 与回滚前备份统一经 `backup_pack_dir` 写入 `<workspace>/_archive/pack-backups/<slug>-<YYYYMMDD-HHMMSS>[-<millis>]`，并写旁车 `<name>.json`（`slug/version/reason/createdAt`）；命令 `list_skill_backups({ slug }) -> [SkillBackup]` 按时间倒序列出备份（兼容无旁车旧备份：`reason=update`）；命令 `start_skill_rollback({ slug, backup? }) -> BackgroundTask`（`skill_rollback` 任务，`local` 通道，入队前校验备份存在，缺省取最新备份）；`updates::apply_skill_rollback` 先备份当前版本（`reason=rollback`，记录当前版本，便于回滚后再次更新回来），再替换目录、强制重扫该技能、协调挂载、恢复备份记录的版本，并把 `pack_updates` 状态置回 `update_available`。
- **概览「历史备份」区域**：来源与更新卡片底部列出最新 6 个备份（时间、版本徽章、「更新前备份 / 回滚前备份」标签、目录名、回滚按钮与确认对话框），并显示回滚任务阶段；「更新到最新」按钮在活动 `skill_update` 任务期间显示任务阶段并展示进度文本。
- **任务面板**：`TasksDialog` 新增类型标签「更新技能」「回滚技能版本」，说明与空状态文案补充技能更新与回滚。

### Changed

- `updates::prepare_skill_update_with` 支持阶段、下载进度与取消回调（`prepare_skill_update` 保留为无回调包装）；更新与回滚替换目录后强制重扫目标技能（移除其指纹缓存，避免新旧文件大小与 mtime 相同导致跳过重扫）。
- store 新增 `startAllSkillUpdates`、`loadSkillBackups`、`rollbackSkill` 与 `skillBackups` 状态；`updateSkill` 改走任务队列；`handleTaskUpdate` 处理 `skill_update`/`skill_rollback` 终态并刷新列表、详情与历史备份；Mock 同步实现（含备份列表、版本恢复与 `update_available` 状态回置）并移除 `update_skill`。
- 版本号递增为 `1.3.3`；三处版本号、`verify-release.mjs` 断言、`e2e-real.mjs` 报告版本、Mock 与测试同步。

### Verified

- `npm run verify:web`：lint/tsc 通过；Vitest 42/42；首屏 JS 175.81 KiB gzip（180,033 bytes，预算 250 KiB）；7 个懒加载 chunk（含 `TasksDialog`）；生产包无 Mock；无 bat 启动链路。
- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通过；`cargo test` 95 passed / 0 failed / 2 ignored。
- 发布产物：`skillmanager.exe` 12,612,608 bytes；`SkillManager_1.3.3_x64-setup.exe` 6,279,547 bytes（SHA-256 `68d5d335824d138ea76a266c79f2fa78357007942e7d2e3e5df743309b2563ce`）；`SkillManager_1.3.3_x64-portable.zip` 5,649,765 bytes（SHA-256 `4f2535f653555fadb5b837dddfbd82fe30c7c297ef63806ba0e624e191f72014`）；`RELEASE_CHAIN_OK version=1.3.3`；构建后 exe/安装器扫描无本机用户名路径。
- 真实 release exe 隔离验证 `VERIFY_133_OK`：历史备份列表与「更新前备份」标签、回滚确认对话框、本地通道 `skill_rollback` 任务成功（toast、版本 `main@rollback133`、内容标记恢复、`rollback` 安全备份、消费的备份移除、任务面板「回滚技能版本」）；`FilterCounts.updates=1`、左侧「全部更新 (1)」确认流程、`skill_update` 任务入队（`network`、`maxRetries=2`）与面板取消（`cancelled` + 未修改技能库 hint）。
- 本机 `D:\APP\SkillManager` 应用内更新实测（v1.3.2 → v1.3.3，`UPDATE_TEST_OK`）：经「设置 → 应用更新」检查到 v1.3.3、后台任务下载安装器并「退出并安装」静默升级；更新后 exe/界面版本均为 `1.3.3`，概览出现「历史备份」区域，`data/skillmanager.db` 保持 schema v4 与 7 个技能/技能包类型记录，技能库 1,319 个文件哈希全部不变。

## 1.3.2 - 2026-12-24

依据 `SPEC.md §17` 的增量规格：统一后台任务调度（并行/限流/重试）、自动扫描更新、复制能力、同名区分、概览精简、挂载目标管理、系统托盘与开机自启、分类管理、探查面板优化。

### Added

- **统一后台任务调度（R1/R6）**：`tasks.rs` 取代 `install_jobs.rs` — `network` 通道串行（上限 1）执行 GitHub 安装、技能更新扫描、应用更新下载，`local` 通道并行（上限 2）执行挂载目标扫描与内置技能探查；网络任务遇 `IO` 错误自动按 2s/4s 退避重试（校验/冲突不重试），支持手动「重试」、取消（排队即时；下载中分块中止并清理 staging）、清除已完成；事件 `task:update`；命令 `start_install_jobs` / `list_tasks` / `cancel_task` / `clear_finished_tasks` / `retry_task` / `start_agent_scan` / `start_probe_scan` / `start_app_update_download`。
- **后台任务面板**：顶栏「后台任务」入口（进行中数量徽标）+ 懒加载 `TasksDialog`（取代「安装任务」面板），展示全部任务类型、阶段/进度、重试次数、结果与错误引导，支持取消/重试/打开来源页面/清除已完成。
- **自动扫描更新（R1）**：设置「自动扫描更新」开关（默认关闭）与可手动填写的扫描间隔（1–365 天）；启动不立即扫描，界面空闲 5 秒后把技能更新扫描加入后台任务队列并按 `last_skill_scan_at` 间隔触发；应用更新下载同样进入后台任务通道。
- **复制能力（R2）**：详情标题旁「复制名称」；概览「来源仓库」与「来源与更新」保留点击跳转并提供「复制来源仓库 / 复制来源仓库链接」；无 GitHub 来源时提供「复制官方链接」。
- **同名区分（R3）**：左侧条目名称下方以小字号等宽行显示 `仓库路径\名称`（如 `mattpocock/skills\skills`）。
- **挂载目标管理（R5）**：设置 →「挂载目标」新增「手动添加目录…」与「自动扫描」（后台 `agent_scan` 任务，只读扫描候选目录，用户逐项确认后添加或忽略，不自动修改挂载目标）；新增命令 `add_agent_target`。
- **系统托盘与开机自启（R7/R8）**：设置新增「系统集成」区；「关闭后保留系统托盘图标」（默认关闭，开启后关闭窗口隐藏到托盘，左键显示主界面、右键菜单退出）；「开机自启」（默认关闭，写入 HKCU Run `"<exe>" --hidden`，随系统启动时仅保留托盘图标）。
- **分类管理（R10）**：`add_category` / `rename_category` / `delete_category` 命令与设置页「分类管理」（新增、行内重命名、删除确认），托管分类持久化到 meta `categories`（默认 13 类），重命名/删除同步更新技能分类并重建 FTS，主界面左侧分类即时同步。

### Changed

- **概览精简（R4）**：删除技能包长说明横幅与“一个顶层技能 = 挂载目录中的一条目录联接”文字，改为显示 `技能包（拥有 N 个子技能）`。
- **左侧筛选（R9/R11）**：移除「有风险」筛选；「全部分类」下拉左对齐，筛选为「全部分类 + 全部 / 已挂载」。
- **探查内置技能（R12）**：`ProbePanel` 智能体选择改为单行下拉框，标题右侧新增「扫描」按钮，探查通过后台 `probe_scan` 任务执行，不阻塞界面。
- 偏好新增 `last_skill_scan_at`、`keep_tray`、`autostart`（默认 false）并持久化；`auto_check_interval_days` 取消枚举限制改为 1–365 clamp；Mock 与测试同步；版本号递增为 `1.3.2`。

## 1.3.1 - 2026-12-23

依据 `SPEC.md §16` 的增量规格：GitHub 链接安装改为后台异步任务（不阻塞页面，可查看进度/取消），增强 GitHub 仓库解析与兼容性，无法安装时给出明确提示与手动安装引导。

### Added

- **后台安装任务**：新增命令 `start_install_jobs`（立即返回每个来源一个 `queued` 任务）、`list_install_jobs`、`cancel_install_job`、`clear_finished_install_jobs`，事件 `install-job:update`（阶段/进度/终态快照，下载进度节流 ≥150ms）；单工作线程按顺序执行「解析仓库 → 下载仓库（带进度）→ 解压与检查 → 安装并扫描」。
- **任务的查看与取消**：顶栏新增「安装任务」入口（进行中数量徽标），打开懒加载 `InstallJobsDialog`（第 7 个懒加载 chunk）：显示来源、状态、阶段、进度条、结果类型（技能 / 技能包 · N 子技能）、失败原因与引导文案、「打开来源页面」按钮；排队中/进行中任务可取消（排队任务立即取消；下载中的任务在分块循环检测到取消后中止并清理 staging）；「清除已完成」移除终态任务。
- **GitHub 解析增强**：支持 `https://github.com/owner/repo/blob/<分支>/…/SKILL.md` 链接（规范化为对应目录的 `/tree/` 语义）；单技能仓库中与根 `SKILL.md` 字节完全一致的嵌套副本（如 `blader/humanizer` 的 `skills/humanizer/SKILL.md`）在安装前去重，使仓库正确安装为「技能」而非 2 个子技能的「技能包」。
- **同名仓库目录回退**：多个同名 GitHub 合集仓库（如 `addyosmani/agent-skills` 与 `supabase/agent-skills`）的自动目录名冲突时，后者自动改用 `<owner>-<目录名>`（`supabase-agent-skills`）以便并存；手动指定的目录名不回退。
- **失败提示与手动安装引导**：仓库/子目录中没有 `SKILL.md`、子目录不存在、下载失败（404/私有仓库/分支错误）、同名冲突等情况返回带具体上下文的中文提示；任务失败附统一 `hint`：可打开仓库页面按 README 手动下载后用「本地文件夹 / ZIP」安装；**SkillManager 只检测依赖，不执行任何依赖安装**。

### Changed

- 「安装技能」对话框的 GitHub 链接来源改为提交后台任务后立即关闭对话框并打开「安装任务」面板，不再用模态框阻塞页面；本地文件夹 / ZIP 来源保持原有同步安装流程，`install_skill` / `install_skills_batch` 命令不变。
- 版本号按新规则递增为 `1.3.1`；三处版本号、`verify-release.mjs` 断言、`e2e-real.mjs` 报告版本、Mock 与测试同步；`check-bundle.mjs` 校验 7 个懒加载 chunk。
- Added `CANCELLED` 错误码（内部取消信号）；`updates::download_url_to_file_with` 支持进度/取消回调。

## 1.3.0 - 2026-12-23

依据 `SPEC.md §15` 的增量规格：区分「技能」与「技能包」两种类型（GitHub 上单技能仓库 vs 多技能合集仓库），元数据 AI 提示词按类型分别指导；技能包总开关（整包一条目录联接挂载/撤下）沿用 V1.1 模型，不变更。

### Added

- **技能 / 技能包类型判定**：扫描器按目录内 `SKILL.md` 数量自动判定——恰好 1 个 → 技能（`kind=skill`），≥2 个 → 技能包（`kind=bundle`）；`_companions` 仍为组合技能。新增 `packs.kind_source` 列（`auto|manual`），手动指定后重扫/内容更新不再自动改判；SQLite schema 升级到 v4，旧库（v1–v3）打开时原地回填类型，不删库。
- **类型手动修正与批量导入**：「编辑资料与依赖」新增「类型」下拉（技能 / 技能包）；`update_skill_profile.metadata` 与 `import_skill_metadata` 条目支持可选 `kind`（`skill` / `bundle`，导入兼容 `pack`/`type`/`skill_type` 别名），非法值报错且批量导入按条目隔离失败。
- **界面区分展示**：列表行徽章（技能显示「技能」，技能包显示「N 子技能」+类型悬停）、详情面包屑与概览「类型」项（含 自动判定/手动指定 标注）、技能包概览说明横幅（整包总开关一次性挂载/撤下）、单技能详情徽章显示「单技能」；`InstallResult` 新增 `kind`，单个/批量安装 toast 与结果列表分别标注技能与技能包数量。
- **元数据 AI 提示词按类型区分**：批量提示词说明两种类型与挂载语义、字段新增 `kind`、已安装列表附带类型列，要求先判类型再写概述（技能包概述面向整包：主题、覆盖范围、3–8 个代表性子技能、适合谁整包安装；包内子技能不得写入依赖）；单条目「AI 补全提示词」按当前类型固定 `kind` 并给出对应概述要求；README 静态模板与导入示例 JSON 同步更新。

### Changed

- 版本号三处升级为 `1.3.0`；`verify-release.mjs` 版本断言、`e2e-real.mjs` 报告版本、Mock 后端与前后端测试同步（新增类型自动判定/手动覆盖/导入校验/v3→v4 迁移测试与提示词单元测试）。
- SPEC 新增 §15（优先级最高）并修订 §13 的「不再使用技能包概念」：技能包重新作为类型标签出现，挂载模型不变。

## 1.2.0 - 2026-12-20

依据 `SPEC.md §14` 的增量规格：ZIP 多选与批量安装、元数据/官方链接编辑、批量元数据导入与 AI 提示词、GitHub 仓库链接安装和基础元数据探查。

### Added

- **ZIP 多选与批量安装**：新增 `install_skills_batch` 命令与 `InstallBatchResult { succeeded, failed }`；`ImportSkillDialog` 的 ZIP 来源使用系统多选文件框（也支持每行一个路径），逐个安装并列出成功/失败明细，单个失败不影响其它技能；准备阶段不持有核心数据库锁，全部放置后只扫描一次。
- **GitHub 仓库链接安装**：`InstallInput.kind` 支持 `github`；前端「安装技能 → GitHub 链接」支持多行仓库链接与 `/tree/<分支>/<子目录>` 链接；后端 `sources.rs` 严格校验链接（仅 github.com、拒绝凭据/`..`/非法 owner/repo），通过 GitHub Atom/仓库 API 解析分支、codeload 下载（≤150 MB）、复用 zip-slip 与体积/文件数限制；安装后自动写入 `repo/url/owner/repo_slug/branch/subpath` 并保存 `pack_updates` 基线，支持后续检查更新。
- **元数据与官方链接编辑**：`update_skill_profile` 支持可选 `metadata`（`name/description/version/license/sourceUrl/branch/subpath`）；校验并规范化 GitHub/普通官网链接，支持清空；`EditProfileDialog` 新增官方元数据与来源区；概览「来源与更新」增加「编辑来源」「填写官方链接」「从 GitHub 链接或本地安装技能」入口。
- **从 GitHub 链接探查基础元数据**：新增 `probe_source_metadata` 命令与「从链接探查」按钮，调用 GitHub 仓库 API 获取仓库描述、SPDX 许可与默认分支并按需填入表单（只探查可核实的仓库级信息，不自动编造中文概述/标签；GitHub API 未登录限流约 60 次/小时，会给出可读错误）。
- **批量元数据导入**：新增 `import_skill_metadata` 命令与 `MetadataImportDialog`（顶栏「批量元数据」按钮）；支持单个对象、对象数组或 `{"skills":[...]}`、粘贴或读取 `.json` 文件（`read_metadata_file`，≤2 MB）；按 `slug` 精确匹配并只更新提供的字段（含 `summary/category/suitableAgents/suitableModels/dependencies/sourceUrl` 等），未知 slug/无效条目单独报告，不影响其它条目。
- **AI 元数据提示词**：`buildMetadataBatchPrompt` 生成批量提示词（附带当前已安装技能 slug 列表/选中项列表），`README.md` 新增静态提示词模板与用法示例；单技能「复制 AI 补全提示词」同步升级为可直接导入的 JSON 格式（含固定 `slug`、来源链接与版本/许可字段）。

### Fixed

- 修复 ZIP 安装只能选择一个文件的问题（现支持多选批量安装）。
- 修复通过 ZIP/文件夹安装后元数据与官方链接空白且无法编辑的问题：现在元数据/官方链接可编辑并持久化，安装时可从根 `SKILL.md` 初始化官方描述/版本/许可。
- SQLite schema 升级到 v3：从现有 `skills` 记录回填 `packs` 原本为空的 `description/version/license`；新扫描的顶层技能也以根 `SKILL.md` 初始化这些字段。

### Changed

- 版本号三处升级为 `1.2.0`；新增 6 个懒加载 chunk 检查（`MetadataImportDialog`）；更新 `verify-release.mjs` 版本断言、Mock 后端与测试。
- **系统代理兼容**：所有 GitHub 请求（Atom、Releases API、仓库信息/页面探查、codeload 下载、GitHub 链接安装、应用更新下载）自动使用环境变量代理或 Windows 系统代理（Internet Settings `ProxyEnable`/`ProxyServer`），解决国内网络环境直连 GitHub 超时导致检查更新/安装/探查失败的问题。
- **应用更新 API 限流回退**：Releases API 返回 403/429 时自动改为读取 GitHub Release 页面与 `expanded_assets` 列表解析版本号与安装包资产，共享出口 IP 限流时仍可检查/下载/安装更新。
- Rust 新增 `sources.rs` 来源链接解析；`updates.rs` 暴露 GitHub 仓库信息读取与安全下载辅助；`commands.rs` / `lib.rs` 注册 `install_skills_batch`、`probe_source_metadata`、`import_skill_metadata`、`read_metadata_file`。
- 隐私与文档清理保持：README 移除「为什么重写」与「从 V0.1.8 / V1.0.0 迁移」章节，历史诊断/变更路径已脱敏，发布构建继续使用中性路径避免本机用户名进入二进制。

### Verified

- `npm run verify:web`：lint/tsc 通过；Vitest 33/33；首屏 JS 170.48 KiB gzip（174,576 bytes，预算 250 KiB）；6 个懒加载 chunk（含 `MetadataImportDialog`）；生产包无 Mock；无 bat 启动链路。
- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通过；`cargo test` 77 passed / 0 failed / 2 ignored。
- 发布产物：`skillmanager.exe` 12,189,696 bytes（SHA-256 `14a807d26dde1f45c2a4d4c0ac6d9f0e8bdfd3ef427d582cb87699d4b45a68c3`）；`SkillManager_1.2.0_x64-setup.exe` 6,154,488 bytes（SHA-256 `ae997d39c29d76d4a8f5f84863295437842755f2a51b8582299d573f6fef717d`）；`SkillManager_1.2.0_x64-portable.zip` 5,474,200 bytes（SHA-256 `831e568148271bd76b3b98400be58f6d9f50ea0433d432a3d810f82d90b71bae`）；`verify:release` `RELEASE_CHAIN_OK version=1.2.0`；中性路径构建后 exe/installer 扫描无本机用户名路径。
- 真实 release exe 隔离冒烟（WebView2 CDP）：多 ZIP 批量安装、根 frontmatter 元数据初始化、元数据/官方链接编辑保存、GitHub 链接探查、文件夹安装、批量元数据导入（含未知 slug 失败隔离）、真实 GitHub 仓库链接安装与来源登记全部通过（`V12_SMOKE_OK`）。
- 冷启动（空库 5 次中位数）：352.1 ms（最大 359.5 ms）。
- 本机 `D:\APP\SkillManager` 应用内更新实测（`UPDATE_TEST_OK`）：v1.1.0 旧版未读取系统代理，在本机需要代理访问 GitHub 的环境直连超时；实测以同代码的临时 v1.1.9 预升级包为起点（保留原 `data/` 与技能库），经「设置 → 应用更新」检查到 v1.2.0（API 限流时回退 Release 页面）、下载安装器并退出静默安装；更新后版本 1.2.0，vault 10 个文件哈希不变、`data/skillmanager.db` 保留，设置页正常打开。

## 1.1.0 - 2026-12-20

依据 `SPEC.md §13` 的增量规格，围绕 V1.0.0 交付后的使用反馈完成产品语义、数据驻留、挂载、探查、依赖、安装/更新与工作区整理。

### Added

- **数据驻留安装目录**：应用数据目录默认改为 `<exe_dir>/data/`（`skillmanager.db`、`webview/`、`updates/`、`legacy-appdata/`）；主窗口在 `setup` 中用 `WebviewWindowBuilder` 编程创建并重定向 WebView2 数据目录，localStorage/缓存随安装目录保存。首次启动检测旧 `%APPDATA%\io.skillmanager.desktop` / `%LOCALAPPDATA%` 数据：先完整复制到 `data/legacy-appdata/`，再复制 DB（含 `-wal`/`-shm`）到 `data/`，成功后移除旧目录（`SKILLMANAGER_DISABLE_LEGACY_MIGRATION=1` 可禁用，测试隔离用）。
- **SQLite schema v2 原地迁移**：`user_version=1` 的 V1.0 数据库自动升级——新增 `packs.category_source / suitable_agents / suitable_models / profile_source`、`pack_deps.source`、`pack_updates` 表；按新的 13 类体系与适用标签规则重新分类，保留原有 96 条中文概述；新增真实旧库迁移测试与验证。
- **顶层「技能」/ 内部「子技能」**：移除「技能包」概念与 3,200+ 行扁平子技能视图；左侧只展示顶层技能，挂载改为每个顶层技能一条目录联接 `<目标目录>/<slug>` → `vault/_packs/<slug>`；`reconcile_mounts` 自动把 V1.0 子技能旧链接收敛为顶层联接并清理旧自有链接；`SKILL.md` 面板改为按目录层级折叠的**子技能树**（默认只显示第一层，文件夹显示子技能数量，支持搜索保留祖先并展开）。
- **多目标挂载与顶栏 TargetBar**：标题栏下方新增目标栏，右侧以可多选芯片显示可见智能体（默认只显示本机目录存在的目标，如未安装 Kimi 则隐藏；至少保留 1 个选中），左侧显示挂载摘要与「探查内置技能」入口；列表开关/批量操作作用于全部所选目标，部分挂载显示琥珀色「部分 k/N」与半选状态；详情页仍列出全部 8 个目标的独立开关并标注「当前目标 / 已隐藏 / 目录待创建」。
- **设置界面**：挂载目标显隐（「仅显示已存在目录的目标」、逐目标清空挂载）、技能库路径与切换、只读数据目录及迁移说明、外观主题、按新规则重新分类全部技能、批量扫描技能更新（进度事件）、应用更新；偏好持久化到 `meta.prefs`（`visible_agents`、`selected_agents`、`theme`、`auto_check_updates`、`auto_check_interval_days`、`auto_update_download`、`update_repo`）。
- **只读探查与内置/重复检测**：`probe_agents` / `get_probed_skill_document` 只读列出并查看各智能体内置（如 Codex `.system/**`）、插件缓存（Claude/ZCode）、已有目录（含 WorkBuddy connectors）与 `managed` 链接；读取路径 canonicalize + 允许根前缀校验、1 MiB 上限；无任何修改/删除命令。挂载前对每个目标检测同名内置/已有技能：规范化 SKILL.md SHA-256 一致 → `*_identical`，同名内容不同 → `*_conflict`，跳过不建链并弹出只读信息对话框；依赖被内置满足视为已满足。
- **运行环境依赖探测与官方安装指引**：移植 V0.1.8 `EXT` 注册表并补全官方链接；探测 `bin`（PATH/PATHEXT、`_deps/{bin,node,npm,python/Scripts,tex/bin/windows}`、`%APPDATA%/npm`、`~/.bun/bin`）、`pip`（多 Python 解释器，含 `<workspace>/_deps/runtime/python.exe`，`importlib.metadata` 查询，60s 缓存）、`py`、`browser`、`acct`；正文 `pip/npm install` 作为「文中提及」；详情卡片显示「已具备 / 未找到 / 需配置」、复制安装命令、打开官方安装页。不捆绑、不自动安装、不修改系统环境。
- **13 类分类体系与可编辑资料**：新分类（文档办公/科研学术/软件开发/前端设计/图表可视化/视频媒体/浏览器自动化/搜索调研/写作内容/营销增长/云与安全/效率方法/综合合集）含 96 个既有 slug 显式映射 + 关键词规则；自动检测适用智能体/模型标签；`update_skill_profile` 支持编辑分类、标签与依赖（硬/软、原因），手动保存后扫描不覆盖；`reclassify_all`。
- **AI 辅助提示词（仅剪贴板）**：概览提供「复制 AI 补全提示词」（技能名、描述、子技能摘要、≤6000 字 SKILL.md 片段，要求输出中文概述/分类/适用标签/依赖 JSON），安全面板提供「复制 AI 安全复核提示词」（规则发现脱敏摘录 + 脚本清单 + 复核要求）；不内置 API Key、不自动发送内容。
- **安装技能（文件夹 / ZIP）**：`install_skill` 在 `vault/_staging` 准备后原子 `rename` 到 `vault/_packs/<slug>`；ZIP 只读解析拒绝绝对路径/`..`/盘符（zip-slip），限制 ≤200MB / ≤20,000 文件并跳过 `.git`、`node_modules`、`__MACOSX`、`.DS_Store`；同名冲突 `CONFLICT` 不覆盖；新技能默认空中文概述并可指定名称/分类；配套安装对话框。
- **技能更新（官方来源）**：`pack_updates` + `check_skill_update`（GitHub `commits/<branch>.atom` 解析最新 SHA，支持 main/master 回退，8s 超时）、`update_skill`（codeload zip 校验后备份到 `<workspace>/_archive/pack-backups/<slug>-<时间戳>/` 再替换并重扫，失败回滚）、`scan_skill_updates` 后台批量探测与进度/完成事件；详情「来源与更新」卡片与设置页批量扫描入口，列表行「可更新」徽章。
- **应用自更新（GitHub Releases，默认关闭）**：设置中配置 `owner/repo`；自动检查默认 **关**、自动下载默认 **关**，间隔可选每次启动/1/3/7/14/30 天；前端在 UI 就绪空闲 5 秒后调用 `maybe_auto_update`，绝不阻塞启动，网络失败静默记录；`check_app_update` 解析 `releases/latest` 并用语义化版本比较；`download_app_update` 只允许 https 白名单域名（github.com / objects.githubusercontent.com / api.github.com）、安全文件名与 ≤300MB，保存到 `data/updates/`；`install_app_update` 仅接受该目录内 `.exe`，确认后启动隐藏 PowerShell 助手等待 PID 退出并 `/S /D=<exe_dir>` 安装，保留 `data/`；`.zip` 仅提示手动解压。

### Changed

- 版本号三处升级为 `1.1.0`；`bootstrap` 返回 `{ version, workspace, dataDir, agents, prefs, stats: { skills, subSkills, mountedSelected, riskSkills }, categories, scan }`；`list_packs` / `get_pack_detail` / 挂载命令改为 `agent_ids` 多选语义；`ToggleResult` 增加 `skipped`。
- 便携版保持散文件目录形态（`skillmanager.exe` + 可选 `WebView2Loader.dll` + `README-PORTABLE.txt`），明确非自解压，每次启动不再解压；`README-PORTABLE.txt` 与 README 说明数据位于 `data/`、推荐 NSIS 安装器。
- 演练/脚本文档同步：`e2e-real.mjs` 改为把 exe 复制到隔离安装目录且不设置 `SKILLMANAGER_DATA_DIR`（验证默认 `<exe_dir>/data`），并验证多选挂载单顶层联接、Claude 已有同名 / Codex 内置跳过、探测 Codex `.system`、`python-docx` 已具备、子技能树默认折叠（3 个第一层节点）、设置页数据目录与显隐开关；`bench-ui.mjs` 改为检查子技能树默认折叠；`measure-startup.mjs` 默认禁用旧 AppData 迁移避免误动开发者数据；`verify-release.mjs` 按版本匹配安装器；`check-bundle.mjs` 检查 5 个懒加载 chunk。
- 工作目录整理：旧版 `SkillManager_V0.1.8/`、`历史版本/`、`启动.bat`、`当前版本.md`、`变更记录.md` 移入 `_archive/legacy-v0.1.8/`；`vault/_packs/*.bak` 移入 `_archive/vault-backups/`；`_archive/README.md` 说明来源与回退/删除方式；`legacy.rs` 仍可从 `_archive/legacy-v0.1.8/SkillManager_V*/` 只读导入旧元数据；`.gitignore` 增加 `/_archive/`。
- 开源准备：许可证改为 **MIT OR Apache-2.0** 双协议（`LICENSE-MIT`、`LICENSE-APACHE`，同步 `package.json` 与 `Cargo.toml`）；README 与 AGENTS 明确声明「本项目代码由 AI 辅助生成（DeepSeek V4.1 Flash 1214 + Claude 客户端 / Claude Code）」；GitHub Actions 构建时通过 `SKILLMANAGER_UPDATE_REPO=${{ github.repository }}` 写入默认应用更新源；仓库地址 `https://github.com/divemeow/skillmanager`。
- 隐私与文档清理：移除 README 的「为什么重写」与「从 V0.1.8 / V1.0.0 迁移」章节；诊断与历史记录中的本机用户名路径改写为 `%USERPROFILE%`；Git 提交作者统一为维护者公开身份并移除 AI 共同作者；重新构建发布产物，去除构建机绝对路径。

### Fixed

- 旧 V1.0 数据误放 `%APPDATA%` 的设计问题：现在全部生成物随安装目录保存，并提供一次性安全迁移与完整备份。
- 修复开发中发现的 schema 初始化顺序缺陷：`init_schema` 曾在 `migrate_schema` 之前写入 `user_version=2`，导致已存在的 V1 库跳过补列；已调整顺序并新增按 V1 建表的回归测试。
- 去除顶层「技能包」概念与按子技能逐个建链的冗余联接；旧子技能链接自动迁移清理。
- 修复分类体系老旧不准确问题，96 个既有技能全部进入新 13 类体系。

### Security

- 探查严格只读（无修改/删除内置技能命令，读取路径前缀校验）；挂载前重复检测不覆盖真实目录或内置技能。
- ZIP 安装防 zip-slip，限制解压体积/文件数并跳过敏感目录；技能更新先备份后替换，失败回滚。
- 应用自更新下载 URL 白名单、安全文件名、体积上限；自动安装只接受 `data/updates/` 内 `.exe` 并先经自定义确认对话框。
- 依赖探测仅执行本机 Python 版本/包元数据查询，不安装依赖、不改 PATH/注册表；AI 提示词只写剪贴板，不内置密钥、不上传技能内容。
- 运行时无本地监听端口；无 `.bat` 启动链路；继续不执行任何技能脚本。

### Verification（2026-12-20，本机 Windows 11 Pro x64）

- 前端：`npm run verify:web` 全绿 —— lint 0 警告、typecheck 0 错误、Vitest **30/30**、首屏 JS **167.2 KiB（171,217 bytes gzip）**（预算 256,000）、5 个懒加载 chunk（`SkillDocPanel`、`SecurityPanel`、`SettingsDialog`、`ProbePanel`、`ImportSkillDialog`）、生产包无 Mock、`NO_BAT_LAUNCH_CHAIN`。
- Rust：`cargo fmt --check` 通过；`cargo clippy --all-targets -- -D warnings` 0 告警；`cargo test` **66 passed / 0 failed / 2 ignored**（新增 v1→v2 迁移、单目录挂载/旧链接清理、重复与内置跳过、依赖探测 `_deps` 路径与缺失、分类器、资料/依赖编辑、zip-slip 拒绝、多目标批量、prefs、AppData 迁移、版本比较/资产选择等测试）。
- 扫描基准：合成 500 技能全量 **295 ms**、无变化增量 **227 ms**；真实库 96 技能 / 3,257 子技能全量 **2,412 ms**、无变化增量 **678 ms**（≤800 ms）。
- 冷启动（缓存态，默认 `<exe_dir>/data`，5 次）：`ready_ms` 中位数 **511.5 ms**、最大 517.5 ms、墙钟中位数 538.6 ms（预算 ≤800 ms）。
- UI 基准：挂载行数峰值 **22**（≤40；折叠子技能树 1 行）；520 行连续滚动平均 **59.0 fps**（≥55），p95 帧间隔 16.8 ms，>100 ms 长任务 0。
- 发布与 E2E：`skillmanager.exe` 11,992,064 bytes；NSIS 安装器 `SkillManager_1.1.0_x64-setup.exe` 6,089,871 bytes；便携 zip `SkillManager_1.1.0_x64-portable.zip` 5,385,740 bytes（exe + WebView2Loader.dll + README-PORTABLE.txt）；`verify:release` 输出 `RELEASE_CHAIN_OK version=1.1.0`。真实 exe 经 WebView2 CDP 完成 **release exe、便携 zip 散文件目录、NSIS 静默安装目录**三轮 E2E（`E2E_REAL_OK`：`<exe_dir>/data`、多选挂载单顶层联接往返、Claude 同名已有与 Codex 内置跳过、探查 Codex `.system` 只读、`python-docx` 已具备、子技能树默认折叠、设置页显隐与数据目录、README 新截图）。另以本机真实 V1 旧库副本模拟迁移：`user_version` 1→2、96 条概述保留、全部迁入 13 类新体系。

### Known limitations

- V1.1.0 安装包未签名，Windows SmartScreen 可能提示未知发布者。
- 自动更新依赖 GitHub Releases 的网络可达性；被限流（HTTP 403/429）或离线时显示可读错误/静默跳过，不影响本地功能。
- 应用自更新自动安装仅支持 `.exe` 安装包；`.zip` 资产需手动解压（散文件或覆盖 exe，保留 `data/`）。
- 技能来源更新基于分支最新提交（非版本标签对比）；没有登记 `owner/repo` 的本地导入技能无法在线检查更新。
- 运行环境探测依赖本机解释器/子进程输出，极慢或被安全软件拦截时可能返回「未找到」；只给官方指引，不自动安装。
- 启发式安全审计仍可能误报/漏报；不会解析或执行技能脚本。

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
