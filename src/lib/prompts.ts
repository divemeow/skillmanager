import type { PackDetail, PackListItem } from "./types";
import { packKindLabel } from "./utils";

const MAX_EXCERPT = 6000;

const CATEGORY_PROMPT_LIST =
  "文档办公、科研学术、软件开发、前端设计、图表可视化、视频媒体、浏览器自动化、搜索调研、写作内容、营销增长、云与安全、效率方法、综合合集";

export function buildMetadataBatchPrompt(
  packs: Pick<PackListItem, "slug" | "name" | "summary" | "category" | "kind">[],
  selectedSlugs: string[] = [],
): string {
  const selected = new Set(selectedSlugs);
  const chosen = selected.size > 0 ? packs.filter((pack) => selected.has(pack.slug)) : packs;
  const listed = chosen
    .slice(0, 300)
    .map((pack) => {
      const summary = pack.summary.trim().replace(/\s+/g, " ");
      const short = summary.length > 48 ? `${summary.slice(0, 48)}…` : summary || "（暂无概述）";
      return `- ${pack.slug} | ${packKindLabel(pack.kind)} | ${pack.name} | ${short}`;
    })
    .join("\n");
  const more =
    chosen.length > 300
      ? `\n…其余 ${chosen.length - 300} 个已安装条目未列出；请以我提供的 slug 或链接为准。`
      : "";
  return [
    "你是 SkillManager 技能库的元数据编辑。SkillManager 中的顶层条目分两种类型：「技能」（目录内只有一个 SKILL.md）与「技能包」（整合多个子技能的合集，常见于 GitHub 上的 skills 合集仓库；挂载和撤下由整包一个总开关控制）。请根据我提供的链接、仓库信息与下方已安装列表，为每个条目生成可直接导入 SkillManager 的元数据 JSON。",
    '只输出一个合法 JSON 数组（或 {"skills":[...]}），不要 Markdown 代码围栏、注释或额外解释。',
    "",
    "每个条目对象字段：",
    "{",
    '  "slug": "必填：SkillManager 中 vault/_packs 下的目录名，必须与已安装列表一致",',
    '  "kind": "可选：skill（技能）或 bundle（技能包）。仓库整合多个 SKILL.md 时为 bundle；仓库只有一个 SKILL.md 时为 skill。无法确认时省略，应用会按目录内 SKILL.md 数量自动判定",',
    '  "name": "可选：显示名称",',
    '  "summary": "可选：150–250 字中文概述。技能：说明解决什么问题、适合什么场景、有哪些明显限制；技能包：概括整包主题与覆盖范围，点名 3–8 个代表性子技能，并说明适合谁整包安装。不要堆砌形容词",',
    '  "description": "可选：官方定位或原始描述（技能包用仓库/合集的官方描述）",',
    '  "version": "可选：仅填写材料中能确认的版本号",',
    '  "license": "可选：如 MIT、Apache-2.0；无法确认时省略",',
    `  "category": "可选：从以下 13 类选 1 个：${CATEGORY_PROMPT_LIST}；跨多领域的技能包通常选「综合合集」",`,
    '  "suitableAgents": ["可选：通用、claude-code、codex、cursor、gemini、kimi、workbuddy、doubao、agents、dsh、zcode"],',
    '  "suitableModels": ["可选：通用、claude、gpt、gemini、deepseek、qwen、kimi"],',
    '  "dependencies": [{"slug": "已安装条目的目录名", "kind": "hard 或 soft", "reason": "简要原因"}],',
    '  "sourceUrl": "可选：GitHub 仓库链接，或带分支/子目录的 https://github.com/owner/repo/tree/<branch>/<subpath>",',
    '  "branch": "可选：分支名；留空时应用会尝试默认 main/master",',
    '  "subpath": "可选：条目在仓库内的相对子目录（从合集仓库只装其中一个技能时填写）"',
    "}",
    "",
    "规则：",
    "1. 我可能会提供若干链接（每行一个）。请逐一分析并匹配下方已安装列表中的 slug（通常等于仓库名或子目录名的小写连字符形式）。若找不到匹配项，仍输出条目并给出建议 slug，同时在 name 中注明建议名称。",
    "2. 先判断类型再写概述：链接仓库内有多个 SKILL.md（如 skills/<name>/SKILL.md 结构）→ 技能包（kind=bundle），概述面向整包；仓库只有一个 SKILL.md → 技能（kind=skill），概述面向该技能本身。不要把技能包的概述写成其中某一个子技能的说明。",
    "3. 只填写能够从链接、仓库主页或材料中确认的内容；无法确认的字段直接省略，不要编造版本、许可或依赖。",
    "4. dependencies 只能引用下方已安装列表里实际存在的 slug；没有依赖时输出空数组。技能包内部的子技能不是依赖，不要写进 dependencies。",
    "5. summary 使用简体中文；suitableAgents / suitableModels 最多各 6 个标签。",
    "6. 多个条目输出为 JSON 数组；只有一个条目时也输出只含一个对象的数组。",
    "",
    "当前已安装条目（slug | 类型 | 名称 | 当前概述）：",
    listed || "（当前技能库为空；请以我提供的链接为准生成条目）",
    more,
  ].join("\n");
}

export function buildSummaryPrompt(
  detail: PackDetail,
  skillBody: string,
  skillBodyMeta?: { relDir?: string; name?: string },
): string {
  const pack = detail.pack;
  const isBundle = pack.kind !== "skill";
  const excerptSource = (skillBody || "").trim();
  const excerpt =
    excerptSource.length > MAX_EXCERPT
      ? `${excerptSource.slice(0, MAX_EXCERPT)}\n…（内容已截断）`
      : excerptSource || "（未读取到 SKILL.md 正文，请根据描述与子技能列表推断）";
  const subSkills = detail.skills
    .slice(0, 40)
    .map((skill) => `- ${skill.name}（${skill.relDir}）：${skill.description.slice(0, 120)}`)
    .join("\n");
  const bodyLabel = skillBodyMeta?.relDir
    ? `${skillBodyMeta.relDir === "." ? "SKILL.md" : `${skillBodyMeta.relDir}/SKILL.md`}`
    : skillBodyMeta?.name ?? "SKILL.md";
  return [
    "你是一名严谨的技术文档编辑。请根据下面的资料，为 SkillManager 技能库中的这个条目生成结构化中文资料。",
    isBundle
      ? `该条目是「${packKindLabel(pack.kind)}」：一个整合了 ${pack.skillCount} 个子技能的合集目录，挂载和撤下由整包一个总开关控制。概述必须面向整包：概括主题与覆盖范围，点名 3–8 个代表性子技能，说明适合谁整包安装；不要只描述其中某一个子技能。`
      : "该条目是「技能」：目录内只有一个 SKILL.md。概述面向这个技能本身：说明解决什么问题、适合什么场景、有哪些明显限制。",
    "只输出一个合法的 JSON 对象，不要包含 Markdown 代码围栏或额外解释；该 JSON 可直接粘贴到 SkillManager 的「批量元数据」导入框。",
    "",
    "JSON 字段要求：",
    `- "slug": 固定为 "${pack.slug}"（必须是 SkillManager 中的目录名）。`,
    `- "kind": 固定为 "${isBundle ? "bundle" : "skill"}"（${isBundle ? "技能包" : "技能"}）。`,
    '- "summary": 150–250 字的中文概述，按上面的类型要求撰写；不要堆砌形容词。',
    '- "description": 可选，官方定位或原始描述；无法确认时省略。',
    '- "version": 可选，能确认的版本号；无法确认时省略。',
    '- "license": 可选，如 MIT、Apache-2.0；无法确认时省略。',
    `- "category": 从以下 13 类中选择 1 个：${CATEGORY_PROMPT_LIST}${isBundle ? "；跨多领域的技能包通常选「综合合集」" : ""}。`,
    '- "suitableAgents": 适用智能体标签数组（如 codex、claude-code、cursor、gemini、kimi、workbuddy、通用），最多 6 个。',
    '- "suitableModels": 适用模型标签数组（如 gpt、claude、gemini、deepseek、通用），最多 6 个。',
    '- "dependencies": 建议的内部依赖数组，每项 {"slug": "目标目录名", "kind": "hard" 或 "soft", "reason": "简要原因"}；没有把握时返回空数组。包内子技能不是依赖，不要写进来。',
    '- "sourceUrl": 可选，GitHub 仓库链接或 /tree/<分支>/<子目录> 链接；无法确认时省略。',
    "",
    `名称：${pack.name}`,
    `目录 slug：${pack.slug}`,
    `类型：${packKindLabel(pack.kind)}（${pack.kindSource === "manual" ? "手动指定" : "自动判定"}）`,
    `官方描述：${pack.description || "（无）"}`,
    `当前版本：${pack.version || "未标注"}`,
    `许可协议：${pack.license || "未标注"}`,
    `来源仓库：${pack.repo || "未登记"}`,
    `官方链接：${pack.url || "未登记"}`,
    `子技能数量：${pack.skillCount}`,
    "",
    "子技能列表（节选）：",
    subSkills || "（无）",
    "",
    `SKILL.md 摘要片段（${bodyLabel}，最多 6000 字）：`,
    "```markdown",
    excerpt,
    "```",
  ].join("\n");
}

export function buildSecurityReviewPrompt(detail: PackDetail): string {
  const pack = detail.pack;
  const findings = detail.findings
    .slice(0, 80)
    .map(
      (finding, index) =>
        `${index + 1}. [${finding.severity.toUpperCase()}] ${finding.ruleId} — ${finding.title}\n   文件：${finding.filePath}:${finding.line}\n   摘录：${finding.excerpt || "（空）"}`,
    )
    .join("\n");
  const scripts = detail.scripts
    .slice(0, 40)
    .map(
      (script) =>
        `- ${script.relPath}（.${script.ext}，${script.executable ? "可执行" : "不可执行"}${script.shebang ? `，shebang: ${script.shebang}` : ""}${script.riskLevel !== "none" ? `，风险: ${script.riskLevel}` : ""}）`,
    )
    .join("\n");
  return [
    "你是一名应用安全评审员。下面是一个即将挂载给本地 AI 智能体的条目的静态审计结果与脚本清单。",
    "SkillManager 只做了只读的启发式文本匹配，没有执行任何脚本；请基于给出的材料做二次人工复核。",
    "请输出：",
    "1. 风险结论（低 / 中 / 高）与一句理由；",
    "2. 最需要人工打开确认的文件和代码位置（按优先级）；",
    "3. 是否存在外联、凭据读取、破坏性文件操作、提示词注入或动态执行；",
    "4. 若要安全使用，建议的最小隔离措施与注意事项。",
    "不要凭空断言未在材料中出现的行为；无法判断时明确说明需要查看哪些原始文件。",
    "",
    `名称：${pack.name}（${pack.slug}）`,
    `类型：${packKindLabel(pack.kind)}`,
    `来源仓库：${pack.repo || "未登记"}`,
    `启发式风险评分：${pack.riskScore}/100（${pack.riskLevel}）`,
    `子技能数量：${pack.skillCount}；发现总数：${detail.findingTotal}；脚本总数：${detail.scriptTotal}`,
    "",
    "启发式发现（已脱敏摘录，按严重度排序，节选）：",
    findings || "（当前规则未命中任何发现）",
    "",
    "脚本清单（节选）：",
    scripts || "（未发现脚本或可执行文件）",
  ].join("\n");
}