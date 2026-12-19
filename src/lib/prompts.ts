import type { PackDetail } from "./types";

const MAX_EXCERPT = 6000;

export function buildSummaryPrompt(
  detail: PackDetail,
  skillBody: string,
  skillBodyMeta?: { relDir?: string; name?: string },
): string {
  const pack = detail.pack;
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
    "你是一名严谨的技术文档编辑。请根据下面的技能资料，为 SkillManager 技能库中的这个技能生成结构化中文资料。",
    "只输出一个合法的 JSON 对象，不要包含 Markdown 代码围栏或额外解释。",
    "",
    "JSON 字段要求：",
    '- "summary": 150–250 字的中文概述，说明它解决什么问题、适合什么场景、有哪些明显限制；不要堆砌形容词。',
    '- "category": 从以下 13 类中选择 1 个：文档办公、科研学术、软件开发、前端设计、图表可视化、视频媒体、浏览器自动化、搜索调研、写作内容、营销增长、云与安全、效率方法、综合合集。',
    '- "suitableAgents": 适用智能体标签数组（如 codex、claude-code、cursor、gemini、kimi、workbuddy、通用），最多 6 个。',
    '- "suitableModels": 适用模型标签数组（如 gpt、claude、gemini、deepseek、通用），最多 6 个。',
    '- "dependencies": 建议的内部技能依赖数组，每项 {"slug": "目标技能目录名", "kind": "hard" 或 "soft", "reason": "简要原因"}；没有把握时返回空数组。',
    "",
    `技能名称：${pack.name}`,
    `目录 slug：${pack.slug}`,
    `官方描述：${pack.description || "（无）"}`,
    `当前版本：${pack.version || "未标注"}`,
    `来源仓库：${pack.repo || "未登记"}`,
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
    "你是一名应用安全评审员。下面是一个即将挂载给本地 AI 智能体的技能的静态审计结果与脚本清单。",
    "SkillManager 只做了只读的启发式文本匹配，没有执行任何脚本；请基于给出的材料做二次人工复核。",
    "请输出：",
    "1. 风险结论（低 / 中 / 高）与一句理由；",
    "2. 最需要人工打开确认的文件和代码位置（按优先级）；",
    "3. 是否存在外联、凭据读取、破坏性文件操作、提示词注入或动态执行；",
    "4. 若要安全使用，建议的最小隔离措施与注意事项。",
    "不要凭空断言未在材料中出现的行为；无法判断时明确说明需要查看哪些原始文件。",
    "",
    `技能名称：${pack.name}（${pack.slug}）`,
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
