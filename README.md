# SkillManager

**管理本地 AI Agent 技能的桌面应用。** 它管的是 `vault/_packs` 里的顶层「技能」和「技能包」：把技能挂到多个智能体的技能目录，让它们在对话里可以直接用 `/名称` 调用，同时提供只读探查、运行环境依赖检测、分类与资料编辑、安装/更新，以及一份启发式安全审计。

- 原生桌面应用（Tauri 2 + Rust + React 19），双击即用，不需要 `启动.bat`、Python 或浏览器
- **子技能简述与引用命令（V1.3.5）**：SKILL.md 树去掉公共的 `skills/` 显示层（Superpowers 直接列子技能，带分类的技能包只显示分类）；每个子技能（含单技能）可以手写或让 AI 写 30–80 字的简要中文描述，提示词一键复制；树行和文档头部都有可复制的 `/引用命令`。批量元数据的提示词带上每个条目的仓库链接，还能按「缺概述 / 缺来源 / 信息不全」快速挑出要更新的条目
- **技能包也能用 `/` 引用了（V1.3.4）**：`SKILL.md` 在根目录的条目照旧挂一条顶层联接；`SKILL.md` 都在子目录里的技能包（以及嵌套的单技能）改为给每个子技能各建一条目录联接，智能体的 `/` 菜单里就能看到并引用。跨包同名自动加 `技能包名--` 前缀；和已有或内置技能重名时只跳过那一个子技能，并在弹窗里说明
- **技能更新闭环（V1.3.3）**：单个技能更新走统一的 `skill_update` 后台任务（排队执行、下载进度、可取消、失败自动重试）；左侧「全部更新 (N)」一次更新所有可更新的技能；「来源与更新」卡片里的「历史备份」列出每次更新前的旧版本，可以一键回滚，回滚前的版本也会留一份备份
- **统一后台任务（V1.3.2）**：GitHub 安装、更新扫描、技能更新、应用更新下载在一条网络队列里排队，一次只跑一个，失败自动重试；目录扫描、内置探查和版本回滚在本机并行。顶栏「后台任务」里能看进度、取消或重试；「自动扫描更新」默认关闭，间隔可填 1–365 天
- **系统托盘与开机自启（V1.3.2）**：「关闭后保留系统托盘图标」和「开机自启」两个开关，默认都关
- **分类、复制与区分同名（V1.3.2）**：设置里可以新增、重命名、删除分类，左侧同步更新；技能名称和来源仓库链接都能复制；左侧名称下面显示 `仓库\名称`；探查面板改成下拉选择加后台扫描
- **GitHub 链接后台安装（V1.3.1）**：安装任务在后台按顺序下载、解压、安装，页面不会卡住；解析不了的仓库会说明原因，并给出手动安装办法
- 规模测试用的是 96 个技能、3,257 个子技能的真实库：左侧只列顶层条目，子技能在右侧按目录树折叠
- **所有生成物都在安装目录的 `data/` 里**（数据库、设置、WebView 数据、更新安装包、旧数据备份），不写用户目录
- 顶栏可以多选智能体目标，一次把技能挂到选中的全部目标；遇到内置或已有同名技能会跳过并说明
- 不捆绑 Python / Node 运行时：优先找本机已有的（包括旧版 `_deps/`），缺什么给什么官方安装方式
- 支持从文件夹、多个 ZIP 或 GitHub 仓库链接安装，按官方 GitHub 来源检查更新和回滚，应用本身也能自更新（默认关闭，空闲时检查）
- 可以编辑技能元数据和官方链接、从 GitHub 链接探查基础信息、批量导入 AI 生成的元数据 JSON（附带提示词模板）
- 许可证：[MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE)（SPDX: `MIT OR Apache-2.0`） · 平台：Windows 10/11 x64 · 版本：`1.3.5`
- GitHub 仓库：<https://github.com/divemeow/skillmanager>
- **AI 辅助声明**：本项目代码由 AI 辅助生成（DeepSeek V4.1 Flash 1214 + Claude 客户端 / Claude Code），并经维护者审阅、测试与验证；详见文末「AI 辅助声明」。

![SkillManager 主界面：顶栏多选挂载目标、左侧虚拟化技能列表、右侧概览与依赖卡片](docs/screenshots/app.png)

## Quickstart

### 直接使用（发布产物，推荐 NSIS 安装器）

从 GitHub Releases（或本地 `release/`）获取任一形态：

| 产物 | 说明 |
|---|---|
| `SkillManager_1.3.5_x64-setup.exe`（推荐） | NSIS 安装器，可安装到自定义目录（如 `D:\APP\SkillManager`），自动包含运行所需文件 |
| `SkillManager_1.3.5_x64-portable.zip` | 便携版散文件目录：解压到任意目录，双击 `skillmanager.exe` 就能用；每次启动不会自解压 |

> GNU 工具链构建的便携 zip 里有 `skillmanager.exe`、`WebView2Loader.dll` 和 `README-PORTABLE.txt` 三个散文件；exe 和 DLL 要放在同一目录（`SHA256SUMS.txt` 里有一并校验）。MSVC 工具链构建时 loader 是静态链接的，目录里只有 exe 和说明。启动不会产生临时解压目录。一般建议直接用 NSIS 安装器；升级安装会保留安装目录下的 `data/`。

**数据与安装目录（V1.1.0 起）**

- 应用数据目录默认是 **`<exe_dir>/data/`**（`SKILLMANAGER_DATA_DIR` 仅用于测试隔离）：
  - `skillmanager.db`（SQLite WAL + FTS5）
  - `webview/`（WebView2 用户数据目录，经 `WebviewWindowBuilder::data_directory` 重定向）
  - `updates/`（应用自更新下载的安装包）
  - `legacy-appdata/`（迁移旧数据时的完整备份）
- 第一次启动时，如果 `<data_dir>/skillmanager.db` 还不存在，而旧位置 `%APPDATA%\io.skillmanager.desktop\`（或 `%LOCALAPPDATA%` 下的同名目录）里有 `skillmanager.db`，会先把旧目录完整复制到 `<data_dir>/legacy-appdata/`，再把数据库（连同 `-wal`/`-shm`）复制到 `<data_dir>/`，成功后移除旧目录；中途失败只告警，不会丢数据。V1.0 的 `user_version=1` 数据库第一次打开时会原地升级到 `user_version=4`：新增分类来源、适用标签、依赖来源和 `pack_updates` 表，按 13 类体系重新分类，96 条中文概述原样保留。V1.2 起会从 `skills` 表回填为空的描述、版本和许可证；V1.3 起新增 `kind_source`，按 SKILL.md 数量回填 技能 / 技能包 类型。
- 技能更新/回滚备份写入 `<workspace>/_archive/pack-backups/<slug>-<时间戳>/`（同名 `.json` 旁车记录版本与原因），同样不写入用户目录。

第一次启动会按这个顺序找技能库（workspace），不用手动跑任何脚本：

1. 环境变量 `SKILLMANAGER_HOME`（绝对路径，包含 `vault/_packs`）；
2. 上次选择的目录（保存在 SQLite）；
3. 便携版 exe 同目录（若存在 `vault/_packs`）；
4. `%USERPROFILE%\SkillManager`；
5. 都没有时进入引导页，选择包含 `vault/_packs` 的目录。

技能内容在 `<workspace>/vault/_packs/<slug>/…/SKILL.md`。`<slug>` 目录是顶层条目：只有一个 `SKILL.md` 是「技能」，有多个是「技能包」；里面任意层级的 `SKILL.md` 都叫「子技能」。挂载规则看 `SKILL.md` 放在哪：根目录有 `SKILL.md` 的条目，在目标目录里建一条顶层联接 `<目标目录>/<slug>` → `vault/_packs/<slug>`；`SKILL.md` 都在子目录里的条目（技能包，或只有一个嵌套 `SKILL.md` 的技能），给每个子技能各建一条联接 `<目标目录>/<子技能名>` → 对应子目录。子技能名被占用时依次尝试 `<slug>--<子技能名>`、`<slug>--<父目录名>--<子技能名>`。启动校准时（`reconcile_mounts`）会把旧版的整包顶层联接迁移成子技能联接，并清理失效或重复的自有联接。

要覆盖默认智能体目录，可以在**应用数据目录**（`<exe_dir>/data/agents.json`）放一个 `agents.json`，只写要覆盖或新增的目标，路径必须是绝对路径：

```json
[
  { "id": "workbuddy", "label": "WorkBuddy", "path": "D:\\Agents\\workbuddy\\skills" },
  { "id": "claude", "label": "Claude Code", "path": "D:\\Agents\\claude\\skills" }
]
```

> Windows 10 需要 WebView2 Runtime；安装器已内嵌引导程序（`embedBootstrapper`），Windows 11 通常已经自带。V1.3.5 安装包没有做代码签名，SmartScreen 可能提示「未知发布者」，请核对外置 `SHA256SUMS.txt`。

### 从源码运行

前置条件：Windows 10/11 x64、Node.js ≥ 20、Rust stable；Tauri 2 需要 MSVC 生成工具和 WebView2，详见 [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)。

```powershell
npm ci
npm run tauri dev
```

只想预览界面（不启动 Tauri，加载 520 条 Mock 数据）：

```powershell
npm run dev   # http://127.0.0.1:1420
```

## 功能（V1.3.5）

### 多目标挂载与设置

- **顶栏目标栏**：标题栏下面右侧列出当前可见的智能体（默认只显示本机目录存在的目标，没装 Kimi 就不显示），可以多选，至少保留 1 个。左侧是挂载摘要和「探查内置技能」入口。
- **多选语义**：列表行的开关作用于全部所选目标；只挂了一部分时显示琥珀色的「部分 k/N」，点一下补齐其余目标。批量操作栏也一样，撤下前会列出涉及的目标名。
- **8 个内置目标**：通用 `.agents`、dsh、豆包、WorkBuddy、Claude Code、Codex、ZCode、Kimi。详情页始终列出全部 8 个目标各自的开关，被顶栏隐藏的目标会标「已隐藏」。可以用 `agents.json` 覆盖目录或加新目标。
- **设置**（标题栏齿轮）：挂载目标的显示与隐藏（「仅显示已存在目录的目标」）、按目标清空挂载、查看和切换 workspace、只读的数据目录和迁移说明、明/暗/跟随系统主题、重新分类、扫描技能更新、分类管理、应用更新、托盘与开机自启。偏好存在 SQLite 的 `meta.prefs` 里。
- **依赖跟随与挂载方式**：启用带硬依赖的技能时会把硬依赖一起启用（如 `grill-me → _companions`），中途失败会撤掉本次新建的联接；撤下不会误删共享依赖。根目录有 `SKILL.md` 的条目建一条顶层联接；技能包和嵌套的单技能给每个子技能各建一条联接，名称冲突时自动加 `<slug>--` 前缀。

### 只读探查与内置/重复检测

- **探查内置技能**：以只读方式查看各智能体的内置技能（如 Codex 的 `.system/**`）、插件缓存（`~/.claude/plugins/cache`、`~/.zcode/cli/plugins/cache`）和已有目录（含 `~/.workbuddy/connectors/skills`）里的 `SKILL.md`，并标出本软件挂载的 `managed` 链接。后端会 `canonicalize` 读取路径并检查位于允许的根目录下，单个文件上限 1 MiB；**没有任何修改或删除内置技能的命令**。
- **挂载前查重**：目标里已有同名或内容相同的技能时跳过那一项，不建链接也不写 `mounts`。SKILL.md 内容哈希一致是 `builtin_identical` / `existing_identical`，同名但内容不同是 `builtin_conflict` / `existing_conflict`。技能包按子技能逐个检查，被跳过的会在弹窗里列出目标、已有类型、路径和原因。依赖如果已被内置技能提供，算作已满足。

### 运行环境依赖（不捆绑运行时）

- **优先探测本机**：`bin`（PATH + PATHEXT + 常见位置 + `<workspace>/_deps/{bin,node,npm,python/Scripts,tex/bin/windows}` + `%APPDATA%/npm` + `~/.bun/bin`）；`pip`（依次尝试 `python`、`py -3`、`python3`、系统 Python 与 `<workspace>/_deps/runtime/python.exe`，用 `importlib.metadata` 查询版本与位置）；`py` 版本；`browser`（系统 Chrome/Edge 与 `<workspace>/_deps/browsers`）；`acct` 恒为「需配置」。进程内缓存 60 秒，只在请求详情时运行，绝不阻塞启动。
- **明确指引**：内置一份人工核验过的依赖表（移植自 V0.1.8 `deps.py::EXT`），给出官方的 `pip install` / `npm install -g` 命令和 PyPI、官网、文档链接。缺什么可以复制安装命令，或用系统浏览器打开官方安装页。正文里提到的 `pip install` / `npm install -g` 只标成「文中提及」，不会当成必需项标红。**应用不会自动安装依赖、不修改 PATH 或注册表，也不随包带 Python / Node。**

### 分类、适用标签、元数据编辑与批量导入

- **13 类新分类体系**：文档办公、科研学术、软件开发、前端设计、图表可视化、视频媒体、浏览器自动化、搜索调研、写作内容、营销增长、云与安全、效率方法、综合合集。内置 96 个既有技能的显式映射 + 关键词规则；`category_source = auto|manual`，手动分类不会被扫描覆盖。
- **适用智能体 / 模型标签**：`suitable_agents` / `suitable_models` 自动识别并在列表与概览展示（如 `codex`、`claude-code`、`gpt`、`claude`、`通用`）；可手动编辑。
- **编辑技能资料与官方来源**：「编辑资料与依赖」可以改显示名称、**类型（技能 / 技能包）**、官方链接、分支、子目录、官方描述、版本、许可证、分类、适用智能体/模型标签和技能依赖（硬/软依赖加原因）。保存后记为手动维护，扫描不会覆盖（手动指定的类型重扫后也不会改回去）。官方链接支持 `https://github.com/owner/repo`、带 `/tree/<branch>/<subpath>` 的 GitHub 链接和普通官网链接；GitHub 链接会拆成 `owner/repo/branch/subpath`，用于「检查更新」和来源展示。
- **从链接探查基础元数据**：填好 GitHub 仓库链接后点「从链接探查」，应用通过 GitHub API 读取仓库描述、许可证和默认分支并填进表单，确认后保存；API 限流（403/429）时改为解析 GitHub 仓库页面里的同类信息。为了避免乱猜，这个功能只探查仓库级别能核实的信息，不会自动编造中文概述或适用标签；概述、分类、标签和依赖还是用 AI 提示词生成后导入更稳。
- **批量元数据导入**（顶栏「批量元数据」）：粘贴 AI 生成的 JSON、读取 `.json` 文件，或复制内置提示词。支持单个对象、对象数组或 `{"skills":[...]}`；按 `slug` 精确匹配 `vault/_packs` 目录，只更新给出的字段（`kind/name/summary/description/version/license/category/suitableAgents/suitableModels/dependencies/sourceUrl/branch/subpath`）。未知 slug 或无效条目会单独列出失败原因，不影响同批其他技能。导入后标记为手动维护并重建 FTS。对话框会列出全部已安装条目供勾选（可用「全选 / 清空 / 缺概述 / 缺来源 / 信息不全」快捷筛选，或勾选「重写已有内容」）；复制的提示词只包含勾选条目，每个条目附上仓库链接和缺失字段标注，方便 AI 顺着链接去仓库核对。
- **新装的技能没有中文概述**：概览里会显示占位，可以手动补全（≤2000 字），或点「复制 AI 补全提示词」。提示词带上技能名、类型、描述、子技能摘要和不超过 6000 字的 `SKILL.md` 片段，按类型要求 AI 生成面向单技能或整包的中文概述、分类、适用标签、依赖建议和来源 JSON，可直接粘贴到「批量元数据」。安全面板另有「复制 AI 安全复核提示词」。这些只写入剪贴板，**不内置 API Key，也不会自动向任何外部服务发送技能内容**。

#### 批量元数据 AI 提示词模板

在「批量元数据」里点「复制 AI 元数据提示词」会得到带当前已安装 slug 列表的完整版本；下面是静态模板，可以存成任意 AI 助手的系统提示词或快捷提示词：

```text
你是 SkillManager 技能库的元数据编辑。SkillManager 中的顶层条目分两种类型：「技能」（目录内只有一个 SKILL.md）与「技能包」（整合多个子技能的合集，常见于 GitHub 上的 skills 合集仓库；挂载和撤下由整包一个总开关控制）。请根据我提供的链接、仓库信息与下方已安装列表，为每个条目生成可直接导入 SkillManager 的元数据 JSON。
只输出一个合法 JSON 数组（或 {"skills":[...]}），不要 Markdown 代码围栏、注释或额外解释。

每个条目对象字段：
{
  "slug": "必填：SkillManager 中 vault/_packs 下的目录名，必须与已安装列表一致",
  "kind": "可选：skill（技能）或 bundle（技能包）。仓库整合多个 SKILL.md 时为 bundle；仓库只有一个 SKILL.md 时为 skill。无法确认时省略，应用会按目录内 SKILL.md 数量自动判定",
  "name": "可选：显示名称",
  "summary": "可选：150–250 字中文概述。技能：说明解决什么问题、适合什么场景、有哪些明显限制；技能包：概括整包主题与覆盖范围，点名 3–8 个代表性子技能，并说明适合谁整包安装。不要堆砌形容词",
  "description": "可选：官方定位或原始描述（技能包用仓库/合集的官方描述）",
  "version": "可选：仅填写材料中能确认的版本号",
  "license": "可选：如 MIT、Apache-2.0；无法确认时省略",
  "category": "可选：从以下 13 类选 1 个：文档办公、科研学术、软件开发、前端设计、图表可视化、视频媒体、浏览器自动化、搜索调研、写作内容、营销增长、云与安全、效率方法、综合合集；跨多领域的技能包通常选「综合合集」",
  "suitableAgents": ["可选：通用、claude-code、codex、cursor、gemini、kimi、workbuddy、doubao、agents、dsh、zcode"],
  "suitableModels": ["可选：通用、claude、gpt、gemini、deepseek、qwen、kimi"],
  "dependencies": [{"slug": "已安装条目的目录名", "kind": "hard 或 soft", "reason": "简要原因"}],
  "sourceUrl": "可选：GitHub 仓库链接，或带分支/子目录的 https://github.com/owner/repo/tree/<branch>/<subpath>",
  "branch": "可选：分支名；留空时应用会尝试默认 main/master",
  "subpath": "可选：条目在仓库内的相对子目录（从合集仓库只装其中一个技能时填写）"
}

规则：
1. 我可能会提供若干链接（每行一个）。请逐一分析并匹配下方已安装列表中的 slug（通常等于仓库名或子目录名的小写连字符形式）。若找不到匹配项，仍输出条目并给出建议 slug，同时在 name 中注明建议名称。
2. 先判断类型再写概述：链接仓库内有多个 SKILL.md（如 skills/<name>/SKILL.md 结构）→ 技能包（kind=bundle），概述面向整包；仓库只有一个 SKILL.md → 技能（kind=skill），概述面向该技能本身。不要把技能包的概述写成其中某一个子技能的说明。
3. 只填写能够从链接、仓库主页或材料中确认的内容；无法确认的字段直接省略，不要编造版本、许可或依赖。
4. dependencies 只能引用下方已安装列表里实际存在的 slug；没有依赖时输出空数组。技能包内部的子技能不是依赖，不要写进 dependencies。
5. summary 使用简体中文；suitableAgents / suitableModels 最多各 6 个标签。
6. 多个条目输出为 JSON 数组；只有一个条目时也输出只含一个对象的数组。

当前已安装条目（slug | 类型 | 名称 | 当前概述）：
- docx | 技能 | docx | 处理 Word 文档…
- awesome-skills | 技能包 | awesome-skills | （暂无概述）
```

用法示例：先在「安装技能 → GitHub 链接」里粘贴仓库链接安装（可以一次多行），或者本地装好 ZIP/文件夹；再到「批量元数据」复制提示词，对 AI 说“帮我补全这几个 skill 的元数据：<链接1>、<链接2>、<链接3>，按提示词输出 JSON”，把返回的 JSON 粘回去点导入就行。导入也接受 snake_case 别名（`source_url/url/repo_url/link`）；`slug` 必须与 `vault/_packs` 下的实际目录名一致（可以在左侧列表确认）。AI 也可能把 `sourceUrl` 写成普通链接；只有普通官网链接时只展示官方页面，不做 GitHub 更新。

### 安装、更新与自更新

- **安装技能**（标题栏按钮）：三种来源——
  - **本地文件夹**：选一个包含 `SKILL.md` 的文件夹；
  - **ZIP 压缩包**：系统选择框支持一次多选多个 ZIP（也可以每行写一个路径），逐个安装并汇总成功和失败。ZIP 只读解析，拒绝绝对路径、`..` 和盘符（防 zip-slip），上限 200 MB / 20,000 个文件，跳过 `.git`、`node_modules`、`__MACOSX` 和 `.DS_Store`；
  - **GitHub 链接**：每行一个 `https://github.com/owner/repo`、带 `/tree/<branch>/<subpath>` 的链接，或指向 SKILL.md 的 `/blob/<branch>/…/SKILL.md` 链接。提交后作为**后台任务**执行，对话框立即关闭、页面照常操作：`start_install_jobs` 给每个来源建一个任务，按顺序完成「解析分支 → 下载仓库 ZIP（进度节流推送）→ 解压与检查 → 写入 vault/_packs 并扫描」。没写分支时先探测 `main/master` 或读仓库默认分支。安装后会登记来源仓库并记下远端基线，之后可以直接检查更新。
  - 安装时先在 `vault/_staging/` 准备，再原子 `rename` 到 `vault/_packs/<slug>`；同名目录已存在会报 `CONFLICT`，不会覆盖。批量安装里某个失败不影响其他技能。根 `SKILL.md` 里的官方描述、版本、许可证会在为空时填入；新技能默认没有概述，可以指定分类，单个来源还能指定目录名。**安装后自动判定类型**：只有一个 `SKILL.md` 是技能，多个是技能包，安装结果和 toast 会分别标出来。
  - **后台任务面板**（顶栏「后台任务」按钮，带进行中数量徽标）：所有后台任务都在这里——GitHub 安装、更新扫描、技能更新、应用更新下载、挂载目标扫描、内置探查和版本回滚。每条显示来源或标题、状态、阶段、进度条、重试次数、结果类型和错误提示；排队中或进行中的可以取消（下载中取消会在下一个分块中止并清理 staging），失败或取消的可以重试，已完成的可以一键清除。失败任务还会给出手动安装指引：改用 `/tree/<分支>/<子目录>`（或 `/blob/`）链接，或打开仓库 README 手动下载后用「本地文件夹 / ZIP」安装；**SkillManager 只检测依赖，不执行任何依赖安装**。
  - **同名仓库并存**：GitHub 自动生成的目录名（仓库名/子目录名）和已有目录冲突时，自动改成 `<owner>-<目录名>`（如 `supabase-agent-skills`），所以多个同名合集仓库可以同时装；手动指定的目录名不会回退。
  - **单技能仓库去重**：仓库根目录有 `SKILL.md`，嵌套目录里又放了一份字节完全一致的副本时（如 `blader/humanizer`），安装前会移除这份副本，让仓库装成「技能」而不是 2 个子技能的「技能包」。
- **技能内容页（子技能树）**：SKILL.md 标签页按目录树列子技能；所有子技能共享的顶层目录（如 `skills/`）在显示时剥掉——Superpowers 顶层直接是 `brainstorming` 等子技能，带分类的合集（如 Skills for Real Engineers）顶层是 `engineering` 等分类，展开才是子技能。每个子技能行显示 `/引用名` 和一行简要中文描述，行尾有复制引用命令按钮；右侧文档头部可以编辑简要描述（≤200 字）或复制 AI 简述提示词，树头部提供「复制全部简述提示词」和「批量导入…」JSON 对话框。引用名在已挂载时取实际目录联接名（含冲突前缀），未挂载时按挂载规则预测并标注「挂载后生效」。
- **技能更新与回滚**：「来源与更新」卡片显示仓库、分支、版本和最近一次检查的状态。「检查更新」用 GitHub 提交订阅（`commits/<branch>.atom`）取最新提交 SHA，判断是基线、可更新还是已是最新；「更新到最新」先确认，再作为 `skill_update` 后台任务执行（联网队列排队、下载有进度、可取消、网络错误自动退避重试 2 次）：把 codeload zip 下到 `vault/_staging/` 校验，旧目录备份到 `<workspace>/_archive/pack-backups/<slug>-<时间戳>`（同名的 `.json` 旁车记下版本和原因），再替换、强制重扫并补齐挂载联接。左侧列表头部在有可更新技能时出现「全部更新 (N)」，确认后给每个可更新技能各排一个 `skill_update` 任务。卡片底部的「历史备份」列出最近的备份（时间、版本、更新前/回滚前标签），每条都能「回滚」：确认后先备份当前版本（`reason=rollback`），再把选中的备份换回 `vault/_packs/<slug>` 并重扫，`packs.version` 恢复为备份里记的版本，状态回到可更新（需要时可以再更新回来）。设置页可以后台批量扫描全部官方来源技能，进度通过事件推送。
- **应用自更新**（相关开关默认全关）：在设置里填更新源仓库 `owner/repo`。「启动后空闲时自动检查更新」默认关，间隔可选每次启动 / 1 / 3 / 7 / 14 / 30 天；「发现新版本后自动下载安装包」默认关。自动检查只在界面就绪并空闲 5 秒后由前端触发，后端不会在启动时阻塞联网。GitHub API 限流（403/429）时会改为读取 GitHub Release 页面和 expanded_assets 列表；断网或没有 Release 时静默记录，并在界面显示可读的状态。下载地址必须是 `https://`，host 只允许 github.com、objects.githubusercontent.com、api.github.com，安装包存到 `<data_dir>/updates/`。只有确认后才会启动隐藏的 PowerShell 助手：等当前进程退出后，把 `.exe` 安装器静默装到当前目录，保留 `data/`。

### 工作台

- **左侧虚拟化列表**：只列顶层技能（500 多行也只渲染可见窗口；行内显示子技能数、分类、适用模型、挂载目标头像、开关或部分挂载状态、「可更新」徽章）。搜索走 FTS5 trigram，短词回退 LIKE；可以按分类和状态（全部 / 已挂载）筛选；勾选后底部浮出批量挂载/撤下操作栏。确认类操作都用自定义对话框（没有 `alert/confirm/prompt`）。
- **右栏三个标签**：
  - **概览**：中文概述（可编辑，或复制 AI 补全提示词）、元数据与适用标签、全部 8 个智能体各自的挂载开关（技能包会说明子技能联接方式）、技能依赖（自动/手动来源，可编辑）、运行环境依赖（已具备 / 未找到 / 需配置，可复制安装命令或打开官方安装页）、来源与更新、历史备份。
  - **SKILL.md**：子技能目录树按 `rel_dir` 折叠（默认只显示第一层，文件夹标出子技能数量，搜索时保留祖先并展开）、frontmatter 卡片、文档结构、安全渲染的 Markdown 正文（不执行 HTML、不加载远程图片、不放行危险链接）。
  - **脚本与审计**：脚本清单（扩展名、可执行权限、shebang、风险）、8 条启发式规则的发现（规则、文件:行、脱敏摘录、严重度计数）和「复制 AI 安全复核提示词」。
- **后台扫描与监听**：Rust 端用 `rayon` 按包并行、`ignore` 遍历，按 mtime/size 指纹做增量；`notify` 监听 `vault/_packs` 自动重扫；扫描进度通过 Tauri 事件推送，不阻塞界面。

## 技术栈

| 层 | 选型 |
|---|---|
| 桌面壳 | Tauri 2（无边框自绘标题栏、单实例、`dialog` 目录选择、`opener` 外链；主窗口在 `setup` 中编程创建并重定向 WebView2 数据目录） |
| 前端 | React 19、TypeScript 5.7、Vite 6、Zustand 5、Tailwind CSS 4、Radix 原语（shadcn/ui 风格）、`@tanstack/react-virtual`、lucide-react |
| 后端 | Rust（edition 2021）、`rusqlite`（bundled SQLite，WAL + FTS5 trigram）、`rayon`、`ignore`、`notify`、`serde_yaml`、`regex`、`sha2`、`zip`、`ureq` + `rustls`（仅更新检查/下载，带超时）、`windows-sys` |
| 测试/基准 | Vitest + Testing Library + jsdom；Rust 单元/集成测试（含 2 项 ignored 基准）；`playwright-core` 驱动 Edge/Chromium 做 UI 基准与真实 `.exe` E2E |

### 数据流

```
用户打开 .exe（exe 同目录 data/，首次把旧 AppData DB 迁移到 data/legacy-appdata/ 后复制到 data/）
  └─ Rust setup：解析 workspace → 打开 SQLite（旧库原地升级到 schema v4）
       → 只读导入旧版元数据（仅空库；也识别 _archive/legacy-v0.1.8/SkillManager_V*/）
       → 校准挂载（磁盘 → mounts 表；旧整包联接迁移为子技能联接）→ 创建主窗口（data/webview）→ 启动 watcher + 后台增量扫描
  └─ 前端 bootstrap（SQLite 快照 + prefs）→ 渲染虚拟化列表 → 选中首个技能加载详情（含依赖探测）→ 两帧后 report_ui_ready
交互
  ├─ 读：list_packs / get_pack_detail / get_skill_document / probe_agents / get_probed_skill_document
  │      / check_skill_update / check_app_update / maybe_auto_update（UI 就绪空闲 5 秒后）
  └─ 写：set_pack_enabled / batch_set_enabled / clear_agent / update_summary / update_skill_profile
         / update_prefs / install_skill / start_skill_update / start_skill_rollback / install_app_update
         └─ Rust 校验路径/名称 → Win32 junction（失败才隐藏回退 mklink）→ 更新 SQLite → 局部刷新 UI
```

## 性能与验收（本机实测，2026-12-20）

参考机：Windows 11 Pro x64，本仓库工作区（96 个真实顶层技能 / 3,257 个 `SKILL.md` / vault 约 623 MB）。测量命令与定义见 [`SPEC.md §5`](SPEC.md) 与 `§13.11`。

| 指标 | 目标 | 实测 |
|---|---|---|
| 首屏 JS（静态入口 + 预加载 chunk，gzip） | ≤ 250 KB | **170.5 KiB**（174,576 bytes） |
| 代码分割 | 重型面板懒加载、生产包无 Mock | 7 个懒加载 chunk：`SkillDocPanel`、`SecurityPanel`、`SettingsDialog`、`ProbePanel`、`ImportSkillDialog`、`MetadataImportDialog`；生产包无 `mock-*` |
| 520 行虚拟列表挂载 DOM 行数 | ≤ 40 | **22**（初始 13、滚动峰值 22；折叠子技能树 1 行） |
| 520 行连续滚动帧率（Chromium headless，3s） | ≥ 55 fps | **59.0 fps**（p95 帧间隔 16.8 ms；长任务计数 0） |
| 首次全量扫描（合成 500 技能 / 1,000 子技能） | ≤ 3.0 s | **295 ms** |
| 无变化增量扫描（合成 500 技能） | ≤ 500 ms | **227 ms**（updated_packs=0） |
| 真实库首次全量扫描（96 技能 / 3,257 子技能） | 记录基线，≤ 8 s | **2,412 ms**（后台执行，不阻塞界面） |
| 真实库无变化增量扫描 | ≤ 800 ms | **678 ms**（updated_packs=0） |
| 冷启动到主窗口可交互（缓存态，5 次中位数，data 位于 exe 同目录） | ≤ 800 ms | **352.1 ms**（V1.2.0 空库，最大 359.5 ms，墙钟中位数 376.5 ms；V1.1.0 在 96 技能真实库为 511.5 ms） |
| 首次启动（空库导入旧元数据并触发首扫，不计入冷启动） | — | 约 1.3–2.0 s 进入可交互（含首次依赖探测） |

> 完整命令和输出见下面的「验收记录」。数字都以可复现的命令为准。

## 安全模型与审计免责声明

- **Rust 是唯一安全边界**：前端只提交 `slug` / `agent_id` / `agent_ids` / `skill_id` / `summary` / 配置字段；文件路径全部由后端从数据库与配置推导并校验。
- **挂载安全**：路径经 `canonicalize` 并检查 `vault/_packs` 前缀；名称不允许路径分隔符、保留设备名和 shell 元字符；遇到真实目录或外部链接一律 `CONFLICT`，内置或已有的同名技能跳过不覆盖；一步失败就回滚本次新建的全部联接；`mounts` 表以磁盘事实为准。
- **只读探查**：探查只返回允许根（目标目录、`.system`、受控插件/连接器根）内的 `SKILL.md`；`get_probed_skill_document` 再次 canonicalize 并校验前缀，越界/外部链接返回 `PATH_ESCAPE`；不存在修改或删除内置技能的命令。
- **安装与更新输入校验**：ZIP 只读解析拒绝绝对路径、`..` 与盘符组件（zip-slip），限制体积与文件数；技能更新先备份再替换、失败回滚；应用更新仅允许下载白名单域名上的 `.exe/.zip`、安全文件名、≤300 MB，自动安装只接受 `<data_dir>/updates/` 内且扩展名为 `.exe` 的文件。
- **只读技能、不执行脚本**：V1 不提供技能脚本执行入口、终端或文件写入；`SKILL.md` 用安全 Markdown 渲染器输出 React 节点，不注入原始 HTML，不加载远程图片。
- **网络边界**：不监听任何端口。联网只发生在这些时候：用户点检查更新、更新技能、GitHub 链接安装、从链接探查、打开链接对应的外部页面，或开启自动检查且界面空闲 5 秒后（GitHub Atom 提交订阅、GitHub API 和仓库页面、codeload zip 下载），以及用户点「打开官方仓库/安装页/Release 页面」后交给系统浏览器。需要代理才能访问 GitHub 的网络会自动读取环境变量代理（`HTTPS_PROXY`/`ALL_PROXY` 等）或 Windows 系统代理（Internet Settings 注册表），不写入日志。应用不会自动上传技能内容或任何本地数据，AI 提示词只复制到剪贴板。
- **数据本地化**：数据库、设置、WebView 数据、更新包都在安装目录 `data/`；`localStorage` 仅保存 `sm.theme`；不收集 API Key/凭据。
- **启发式审计不是安全保证**：8 条规则（远程管道执行、动态代码执行、破坏性文件操作、硬编码密钥、凭据访问、指令覆盖话术、混淆载荷、网络访问）都是离线文本匹配，会误报也会漏报，**不会自动阻断**任何操作。请对照原文、脚本和「AI 安全复核提示词」自己判断。
- 发现漏洞请不要公开提交可利用细节，见 [`SECURITY.md`](SECURITY.md)。

## 平台支持

- **V1.3.5 官方支持**：Windows 10/11 x64。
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
- `src-tauri/target/release/bundle/nsis/SkillManager_1.3.5_x64-setup.exe`
- `release/portable/SkillManager_1.3.5_x64-portable.zip`（解压得到 `skillmanager.exe` + `WebView2Loader.dll` + `README-PORTABLE.txt` 三个散文件）与 `release/portable/SHA256SUMS.txt`

> 发布构建可通过编译期环境变量 `SKILLMANAGER_UPDATE_REPO` 写入应用默认更新源（GitHub Actions 使用 `${{ github.repository }}`）；当前仓库发布的 Windows 构建默认指向 `divemeow/skillmanager`，用户仍可在「设置 → 应用更新」中修改。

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
test result: ok. 77 passed; 0 failed; 2 ignored (bench_scan_500, bench_real_scan)
```

覆盖：schema v4 迁移与回填、技能/技能包类型判定与手动覆盖、统一后台任务队列（调度、取消、失败引导、重试退避）、技能更新与回滚（旁车备份、历史列表、回滚任务恢复版本与安全备份）、挂载单元（根技能单联接、技能包子技能逐个联接、跨包同名 `slug--` 前缀、子技能查重跳过、依赖先序与失败回滚、旧整包联接迁移与失效/重复联接清理）、只读探查与内置重复跳过、依赖探测（`_deps` 优先与缺失状态）、13 类分类器、元数据/官方链接编辑与批量导入失败隔离、zip-slip 与安装输入校验、GitHub 链接解析与代理规范化、Release 页面/资产回退解析、版本比较、偏好与 AppData 迁移。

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

### 6. 发布产物与真实 `.exe` E2E（V1.3.5）

```text
# npm run tauri build && npm run package:portable && npm run verify:release
skillmanager.exe                          12,734,464 bytes
SkillManager_1.3.5_x64-setup.exe          6,310,062 bytes (NSIS，自动包含 WebView2Loader.dll)
SkillManager_1.3.5_x64-portable.zip       5,694,185 bytes (exe + WebView2Loader.dll + README-PORTABLE.txt)
RELEASE_CHAIN_OK version=1.3.5 ... dynamic_webview2_loader=true installer=...\SkillManager_1.3.5_x64-setup.exe
```

- **V1.3.5 真实 exe 验证（2026-12-24，隔离安装目录 + WebView2 CDP；`VERIFY_135_OK`）**：版本 `1.3.5`；`list_packs` 返回新增的 `description/url/branch/subpath`；`superpowers` 的 SKILL.md 树顶层直接是 15 个子技能（无 `skills` 文件夹），行内显示 `/brainstorming`；文档头部显示 `引用命令 /brainstorming` 与「简要中文描述」，填写保存后树行与 `get_pack_detail`/`get_skill_document` 都返回该简述，强制`重扫`后仍保留；复制引用命令、单条简述提示词、全部简述提示词均有 toast；「批量导入…」对话框导入 `skills/writing-plans` 成功并列出 `skills/nope` 的失败原因；`skills`（Skills for Real Engineers）树顶层只剩 `engineering / in-progress / misc / productivity` 四个分类文件夹，展开 `engineering` 点 `ask-matt` 显示 `引用命令 /ask-matt`；批量元数据对话框列出全部 7 个条目与「缺概述 / 缺来源 / 信息不全」快捷按钮（`gh` 写入仓库链接后为「缺来源 (6)」），选「缺来源」时提示词不含 `gh` 且标注「链接：（未登记来源）」，全选时 `gh` 行带 `链接：https://github.com/cli/cli` 与 `概述：缺 | 描述：缺 | 版本：缺 | 许可：缺`，勾选「重写已有内容」后规则改为「重新生成可确认的字段」，复制提示词 toast 显示「（7 个条目）」。
- **V1.3.4 真实 exe 验证（2026-12-24，隔离安装目录 + WebView2 CDP；`VERIFY_134_OK`）**：版本 `1.3.4`；挂载 `superpowers` 后隔离 Claude 目标目录出现 15 个目录联接（`brainstorming/SKILL.md` 等可读），不再有顶层 `superpowers` 联接；再挂载 `agent-skills` 得到 26 个联接，其中同名子技能为 `agent-skills--test-driven-development`（与 `superpowers` 的 `test-driven-development` 指向不同仓库）；撤下 `agent-skills` 只移除它的联接；根目录含 SKILL.md 的 `gh` 仍挂成一条顶层联接 `gh`。预先放一个真实的同名 `brainstorming` 技能目录后挂载 `superpowers`：返回 `mountedLinks=14`、`skipped=[brainstorming:existing_conflict]`，已有目录未被替换或改动。构造 V1.3.3 风格的整包顶层联接 `superpowers → vault/_packs/superpowers` 后触发扫描：顶层联接被移除并迁移出 15 个子技能联接，`superpowers` 仍显示已挂载。界面侧：概览显示「挂载时会给每个子技能各建一条目录联接」「/ 菜单里直接引用」与同名前缀说明；点详情开关挂载后 toast 提示「已挂载 15 个子技能」和 `/brainstorming`，再点撤下清空 15 个联接。
- **V1.3.3 真实 exe 验证（2026-12-24，隔离安装目录 + WebView2 CDP；`VERIFY_133_OK`）**：版本 `1.3.3`；为 `humanizer` 预置一份历史备份（旁车版本 `main@rollback133` + 内容标记）后，概览「历史备份」列出该备份（「更新前备份」标签）；点击「回滚」弹出确认（说明当前版本会先备份、替换后重扫且挂载不变），确认后本地通道 `skill_rollback` 任务成功：toast「已回滚」、概览版本刷新为 `main@rollback133`、`SKILL.md` 命中备份内容标记、回滚前版本生成 `rollback` 安全备份（版本留空）、被消费的备份不再列出；「后台任务」面板显示「回滚技能版本」。随后在隔离数据库把 `agent-skills` 标记为可更新（`update_available`）并刷新：`FilterCounts.updates=1`，左侧出现「全部更新 (1)」按钮；点击后必须先确认（取消不会创建任务），确认后入队 1 个 `skill_update` 任务（`network` 通道、`maxRetries=2`）并打开「后台任务」面板（显示「更新技能」），在面板点击「取消」后任务变为 `cancelled` 且 hint 为「已清理未完成的临时文件，技能库未被修改。」
- **V1.3.2 真实 exe 验证（2026-12-24，隔离安装目录 + WebView2 CDP；`VERIFY_132_OK`）**：左侧仅「全部 / 已挂载」两个筛选、无「有风险」，`全部分类` 下拉左对齐（距侧栏 12px）；导入来源链接后左侧条目名称下方显示 `cli/cli\gh`；技能包概览显示「技能包（拥有 15 个子技能）」且旧「一个顶层技能…」与冗长横幅已删除；名称与来源仓库链接均有复制按钮并成功提示；设置含「自动扫描更新」（默认关，开启后间隔数字输入 3→7 天持久化）、「挂载目标 → 手动添加目录… / 自动扫描」、「分类管理」、「系统集成」（托盘/自启开关默认关）；后台 `agent_scan` 任务发现 8 个候选并仅经用户点击「添加」后新增 1 个挂载目标；分类新增/重命名/删除同步到侧栏分类下拉；开机自启写入/删除 `HKCU\…\Run\SkillManager = "<exe>" --hidden`；顶栏「后台任务」面板列出 `agent_scan` 任务；探查面板为单行下拉（9 个目录选项）+「扫描」按钮；`keep_tray` 开启后向主窗口发送 WM_CLOSE 进程存活且主窗口隐藏；`--hidden` 启动进程存活且无可见主窗口（仅托盘）。

- **后台安装任务与 GitHub 仓库解析真实 exe 验证（2026-12-23，隔离安装目录 + WebView2 CDP + 系统代理）**：界面流程——「安装技能 → GitHub 链接」输入 `vercel-labs/agent-skills` 与 `blader/humanizer` 两条链接，点击「后台安装 2 个」后对话框立即关闭并弹出「安装任务」面板，页面可交互；取消排队中的 humanizer 任务立即变为已取消；vercel 任务显示阶段/进度并成功安装为**技能包 · 9 子技能**，侧栏刷新出现 `agent-skills`。随后通过同一 exe 的 IPC 为其余参考仓库创建任务：`mattpocock/skills` → 技能包 `skills`（39 子技能）；`addyosmani/agent-skills` → 技能包 `addyosmani-agent-skills`（26 子技能，自动 `owner-` 前缀避开与 vercel 的同名目录冲突）；`blader/humanizer` → **技能** `humanizer`（1 子技能，根 SKILL.md 重复副本已去重）；`supabase/agent-skills` → 技能包 `supabase-agent-skills`（2 子技能）；无 SKILL.md 的仓库（`divemeow/skillmanager`）→ 失败并提示「仓库 … 中没有找到 SKILL.md …」及手动安装引导，`hint` 明确「SkillManager 只检测依赖，不会自动安装任何依赖」（`REPO_CHECK_OK`）。

- **`D:\APP\SkillManager` 应用内更新实测（2026-12-24，v1.3.4 → v1.3.5）**：在已安装的 v1.3.4 上经「设置 → 应用更新」检查到 v1.3.5、后台任务下载 NSIS 安装器并「退出并安装」静默升级（首次尝试因代理下载较慢在 300 秒等待处超时，重试后成功）：更新后 exe 与界面标题栏均为 `1.3.5`；首次启动把数据库原地升级到 schema v5（新增 `skill_summaries` 表）；`superpowers` 的 SKILL.md 树顶层为 15 个子技能、`/brainstorming` 引用正常，批量元数据对话框出现条目勾选列表与「缺概述 / 缺来源 / 信息不全」快捷按钮；`data/skillmanager.db` 保留全部 7 个技能/技能包记录，技能库 1,319 个文件哈希全部不变（`UPDATE_TEST_OK`）。
- **`D:\APP\SkillManager` 应用内更新实测（2026-12-24，v1.3.3 → v1.3.4）**：在已安装的 v1.3.3 上经「设置 → 应用更新」检查到 v1.3.4、后台任务下载 NSIS 安装器并「退出并安装」静默升级：更新后 exe 与界面标题栏均为 `1.3.4`；首次启动扫描把 `~/.claude/skills` 里旧的整包联接 `superpowers` 迁移为 15 个子技能联接（`brainstorming`、`writing-plans` 等可读），`gh` 与 `humanizer` 顶层联接保留（共 17 个联接），`mounts` 表仍为 gh / humanizer / superpowers；`data/skillmanager.db` 保持 schema v4 与全部 7 个技能/技能包类型记录，技能库 1,319 个文件哈希全部不变（`UPDATE_TEST_OK`）。
- **`D:\APP\SkillManager` 应用内更新实测（2026-12-24，v1.3.2 → v1.3.3）**：在已安装的 v1.3.2 上经「设置 → 应用更新」检查到 v1.3.3、后台任务下载 NSIS 安装器并「退出并安装」静默升级：更新后 exe 与界面标题栏均为 `1.3.3`，技能概览出现「历史备份」区域（无备份时说明更新时自动备份），顶栏「后台任务」入口保留；`data/skillmanager.db` 保持 schema v4 与全部 7 个技能/技能包类型记录，技能库 1,319 个文件哈希全部不变（`UPDATE_TEST_OK`）。
- **`D:\APP\SkillManager` 应用内更新实测（2026-12-24，v1.3.1 → v1.3.2）**：在已安装的 v1.3.1 上经「设置 → 应用更新」检查到 v1.3.2、下载 NSIS 安装器并「退出并安装」静默升级：更新后 exe 与界面标题栏均为 `1.3.2`；顶栏出现「后台任务」入口，左侧筛选仅「全部 / 已挂载」且有「全部分类」（无「有风险」）；`data/skillmanager.db` 保持 schema v4 与全部 7 个技能/技能包类型记录，技能库 1,319 个文件哈希全部不变（`UPDATE_TEST_OK`）。
- **`D:\APP\SkillManager` 应用内更新实测（2026-12-23，v1.3.0 → v1.3.1）**：在已安装的 v1.3.0 上经「设置 → 应用更新」检查到 v1.3.1、下载 NSIS 安装器并「退出并安装」静默升级：更新后 exe 与界面标题栏均为 `1.3.1`，顶栏出现「安装任务」入口；`data/skillmanager.db` 保持 schema v4，`gh` → 技能、`superpowers` → 技能包（类型保留），技能库 251 个文件哈希全部不变（`UPDATE_TEST_OK`）。
- **`D:\APP\SkillManager` 应用内更新实测（2026-12-23，v1.2.0 → v1.3.0）**：在已安装的 v1.2.0 上经「设置 → 应用更新」检查到 v1.3.0、下载 NSIS 安装器并「退出并安装」静默升级：更新后 exe 版本 `1.3.0`、界面标题栏 `v1.3.0`；旧库（`user_version=3`）首次启动原地升级到 `user_version=4` 并回填类型——`gh`（1 个 SKILL.md）→ 技能、`superpowers`（15 个 SKILL.md）→ 技能包（概览显示技能包横幅与总开关）；技能库 251 个文件哈希全部不变、`data/skillmanager.db` 保留（`UPDATE_TEST_OK`）。

- **V1.2.0 新功能真实 exe 冒烟（2026-12-20，隔离安装目录 + WebView2 CDP）**：`multi_zip_install`（一次安装 2 个 ZIP）、`install_auto_description` / `install_auto_version_license`（从根 SKILL.md 初始化）、`probe_description` / `probe_branch_license`（从 GitHub 链接探查，走系统代理）、`metadata_and_link_saved`、`folder_install`、`batch_metadata_import_partial` / `batch_metadata_applied`、`github_link_install` / `github_link_source_registered` 全部通过（`V12_SMOKE_OK`）；另以 `measure-startup.mjs --runs 5` 测得 V1.2.0 空库冷启动中位数 352.1 ms。
- **`D:\APP\SkillManager` 应用内更新实测（2026-12-20）**：v1.1.0 旧版网络层未读取系统代理，在本机需要代理访问 GitHub 的环境会直连超时；v1.2.0 已修复并加入 Release API 限流回退。实测以同一 v1.2 代码的临时 v1.1.9 预升级包作为起点（保留原 `data/` 与 `vault/_packs/codebase-design`），在「设置 → 应用更新」检查到 v1.2.0、下载安装器并退出静默安装：更新后 exe 版本 `1.2.0`，技能库 10 个文件哈希不变、`data/skillmanager.db` 保留，设置页正常打开（`UPDATE_TEST_OK`）。
- **便携 zip 散文件目录（V1.1.0 历史记录）**：解压后仅含 `skillmanager.exe`、`WebView2Loader.dll`、`README-PORTABLE.txt`（无 `.bat`、Python、Node，非自解压），对其 `skillmanager.exe` 运行 `node scripts/e2e-real.mjs --exe ...` → `E2E_REAL_OK`。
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

## 文档

- [`SPEC.md`](SPEC.md) — 唯一真实数据源：架构、契约、性能、UI、安全、验收命令与 V1.1.0/V1.2.0/V1.3.0/V1.3.1/V1.3.2/V1.3.3/V1.3.4/V1.3.5 增量规格 §13/§14/§15/§16/§17/§18/§19/§20
- [`DIAGNOSIS.md`](DIAGNOSIS.md) — 旧版现状诊断与架构决策依据
- [`AGENTS.md`](AGENTS.md) — 给 AI 协作者的落地页
- [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) · [`SECURITY.md`](SECURITY.md) · [`CHANGELOG.md`](CHANGELOG.md)
- [`.github/rulesets/`](.github/rulesets/README.md) — 文件化的分支保护规则集

## 非目标（V1.3.5）

随包捆绑或自动安装 Python/Node 运行时、技能脚本执行、语义/向量检索、内置 LLM API Key 或自动上传技能内容、macOS/Linux 官方支持。理由与后续路径见 `SPEC.md §3`、`§10` 与 `§13`。

## AI 辅助声明

本项目代码由 **AI 辅助生成**，主要使用的模型与工具为：

- **DeepSeek V4.1 Flash 1214**
- **Claude**（Claude 客户端 / Claude Code）

AI 生成的代码与文档均经维护者审阅，并通过项目内的自动化测试、构建、基准与真实应用端到端验证（见「验收记录」）；维护者对最终提交与发布产物负责。技能内容（`SKILL.md`、脚本等）仍视为不可信数据，启发式安全审计不构成安全保证。本仓库的 Git 提交作者仅使用维护者本人账号，AI 辅助工具不作为 Git 提交共同作者或 GitHub 贡献者列出。

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option（SPDX: `MIT OR Apache-2.0`）。

© 2026 SkillManager Contributors
