use std::collections::HashSet;

pub const CATEGORIES: &[&str] = &[
    "文档办公",
    "科研学术",
    "软件开发",
    "前端设计",
    "图表可视化",
    "视频媒体",
    "浏览器自动化",
    "搜索调研",
    "写作内容",
    "营销增长",
    "云与安全",
    "效率方法",
    "综合合集",
];

/// Curated mapping for the 96 skills shipped in the V0.1.x library.
/// New skills fall through to keyword heuristics below and can always be
/// edited manually via `update_skill_profile`.
const LEGACY_CATEGORY: &[(&str, &str)] = &[
    ("superpowers-101", "效率方法"),
    ("caveman", "效率方法"),
    ("superpowers", "效率方法"),
    ("book-to-skill", "效率方法"),
    ("i-have-adhd", "效率方法"),
    ("skill-creator", "效率方法"),
    ("karpathy-guidelines", "软件开发"),
    ("find-skills", "效率方法"),
    ("tizhi-skill", "效率方法"),
    ("ponytail", "效率方法"),
    ("mcp-builder", "软件开发"),
    ("baoyu-skills", "写作内容"),
    ("cangjie-skill", "写作内容"),
    ("knowledge-site-creator", "写作内容"),
    ("ebook-maker-skill", "写作内容"),
    ("humanizer", "写作内容"),
    ("humanizer-zh", "写作内容"),
    ("nuwa-skill", "写作内容"),
    ("emilkowalski-skills", "前端设计"),
    ("stitch-skills", "前端设计"),
    ("vercel-agent-skills", "前端设计"),
    ("flowkit-skills", "前端设计"),
    ("apple-design", "前端设计"),
    ("impeccable", "前端设计"),
    ("designed-by-ai-skills", "前端设计"),
    ("taste-skill", "前端设计"),
    ("web-design-guidelines", "前端设计"),
    ("ui-ux-pro-max", "前端设计"),
    ("frontend-design", "前端设计"),
    ("vercel-react-best-practices", "前端设计"),
    ("diagram-design", "图表可视化"),
    ("archify", "图表可视化"),
    ("graphify", "图表可视化"),
    ("tinycharts", "图表可视化"),
    ("ecc", "软件开发"),
    ("mattpocock-skills", "软件开发"),
    ("addyosmani-agent-skills", "软件开发"),
    ("understand-anything", "图表可视化"),
    ("anthropics-skills", "软件开发"),
    ("_companions", "效率方法"),
    ("self-improving-agent", "效率方法"),
    ("tdd", "软件开发"),
    ("machine-skill", "图表可视化"),
    ("setup-matt-pocock-skills", "软件开发"),
    ("diagnosing-bugs", "软件开发"),
    ("darwin-skill", "效率方法"),
    ("triage", "软件开发"),
    ("grill-me", "效率方法"),
    ("handoff", "效率方法"),
    ("vercel-skills", "软件开发"),
    ("code-review", "软件开发"),
    ("seecode", "图表可视化"),
    ("grill-with-docs", "效率方法"),
    ("improve-codebase-architecture", "软件开发"),
    ("azure-skills", "云与安全"),
    ("microsoft-foundry", "云与安全"),
    ("security-best-practices", "云与安全"),
    ("supabase-postgres-best-practices", "云与安全"),
    ("skillspector", "云与安全"),
    ("factory-skill", "图表可视化"),
    ("pdf", "文档办公"),
    ("xlsx", "文档办公"),
    ("docx", "文档办公"),
    ("guizang-ppt-skill", "文档办公"),
    ("pptx", "文档办公"),
    ("awesome-claude-skills", "综合合集"),
    ("bb-browser", "浏览器自动化"),
    ("agent-browser", "浏览器自动化"),
    ("mobile-mcp", "浏览器自动化"),
    ("webapp-testing", "浏览器自动化"),
    ("agent-reach", "浏览器自动化"),
    ("obsidian-skills", "效率方法"),
    ("last30days", "搜索调研"),
    ("notebooklm-skill", "搜索调研"),
    ("teardown", "搜索调研"),
    ("auto-empirical-research-skills", "科研学术"),
    ("scientific-agent-skills", "科研学术"),
    ("aris", "科研学术"),
    ("nature-skills", "科研学术"),
    ("deep-research-skills", "科研学术"),
    ("supervisor-skills", "科研学术"),
    ("academic-research-skills", "科研学术"),
    ("academic-figure-generator", "科研学术"),
    ("academic-humanizer", "科研学术"),
    ("paper-spine", "科研学术"),
    ("research-paper-writing", "科研学术"),
    ("marketingskills", "营销增长"),
    ("reddit-automation", "营销增长"),
    ("office-hours", "营销增长"),
    ("gencraft-skills", "视频媒体"),
    ("remotion-skills", "视频媒体"),
    ("anima", "图表可视化"),
    ("hyperframes", "视频媒体"),
    ("anatomy", "图表可视化"),
    ("media-use", "视频媒体"),
    ("remotion-best-practices", "视频媒体"),
];

const KEYWORD_RULES: &[(&str, &[&str])] = &[
    (
        "综合合集",
        &["合集", "大全", "awesome", "collection", "directory of"],
    ),
    (
        "科研学术",
        &[
            "论文",
            "科研",
            "学术",
            "文献",
            "实验",
            "paper",
            "research",
            "academic",
            "thesis",
            "empirical",
            "scientific",
            "citation",
            "literature",
        ],
    ),
    (
        "前端设计",
        &[
            "前端",
            "ui/ux",
            "界面设计",
            "react",
            "css",
            "tailwind",
            "frontend",
            "design system",
            "figma",
            "apple hig",
        ],
    ),
    (
        "图表可视化",
        &[
            "图表",
            "可视化",
            "知识图谱",
            "diagram",
            "chart",
            "graph",
            "思维导图",
            "架构图",
            "3d",
            "等距",
        ],
    ),
    (
        "视频媒体",
        &[
            "视频",
            "音频",
            "图片生成",
            "图像生成",
            "动画",
            "video",
            "audio",
            "remotion",
            "image generation",
            "media",
            "剪辑",
        ],
    ),
    (
        "浏览器自动化",
        &[
            "浏览器",
            "browser",
            "playwright",
            "自动化",
            "爬虫",
            "scraping",
            "cdp",
            "mcp",
        ],
    ),
    (
        "云与安全",
        &[
            "azure",
            "云端",
            "部署",
            "安全",
            "security",
            "postgres",
            "数据库",
            "devops",
            "kubernetes",
            "docker",
            "云服务",
        ],
    ),
    (
        "文档办公",
        &[
            "word",
            "excel",
            "powerpoint",
            "ppt",
            "pdf",
            "docx",
            "xlsx",
            "表格",
            "幻灯片",
            "办公",
            "document",
            "spreadsheet",
        ],
    ),
    (
        "写作内容",
        &[
            "写作",
            "文案",
            "润色",
            "改写",
            "自媒体",
            "公众号",
            "writing",
            "content",
            "humaniz",
            "电子书",
            "拆书",
        ],
    ),
    (
        "营销增长",
        &[
            "营销",
            "增长",
            "市场",
            "销售",
            "marketing",
            "growth",
            "seo",
            "商业",
            "品牌",
        ],
    ),
    (
        "搜索调研",
        &[
            "搜索",
            "调研",
            "信息获取",
            "笔记",
            "search",
            "survey",
            "notebooklm",
            "资讯",
        ],
    ),
    (
        "软件开发",
        &[
            "代码",
            "编程",
            "开发",
            "测试",
            "调试",
            "评审",
            "架构",
            "工程",
            "code",
            "developer",
            "test",
            "bug",
            "review",
            "api",
            "git",
            "编程",
            "tdd",
        ],
    ),
    (
        "效率方法",
        &[
            "效率",
            "方法",
            "提示词",
            "工作流",
            "技能",
            "输出",
            "prompt",
            "workflow",
            "productivity",
            "习惯",
        ],
    ),
];

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

pub fn classify(slug: &str, name: &str, summary: &str, description: &str) -> &'static str {
    if let Some((_, category)) = LEGACY_CATEGORY.iter().find(|(key, _)| *key == slug) {
        return category;
    }
    let haystack = format!("{slug} {name} {summary} {description}").to_lowercase();
    for (category, keywords) in KEYWORD_RULES {
        if contains_any(&haystack, keywords) {
            return category;
        }
    }
    "效率方法"
}

fn push_unique(out: &mut Vec<String>, value: &str) {
    let trimmed = value.trim();
    if !trimmed.is_empty() && !out.iter().any(|item| item == trimmed) {
        out.push(trimmed.to_string());
    }
}

fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for tag in tags {
        push_unique(&mut out, &tag);
        if out.len() >= 10 {
            break;
        }
    }
    if out.is_empty() {
        out.push("通用".to_string());
    }
    out
}

/// Heuristic applicability tags. Stored as user-editable strings; manual edits
/// are never overwritten by scans.
pub fn analyze_suitability(
    slug: &str,
    name: &str,
    summary: &str,
    description: &str,
    extra_text: &str,
) -> (Vec<String>, Vec<String>) {
    let haystack = format!("{slug} {name} {summary} {description} {extra_text}").to_lowercase();
    let mut agents = Vec::new();
    if contains_any(&haystack, &["codex", ".codex"]) {
        push_unique(&mut agents, "codex");
    }
    if contains_any(&haystack, &["claude code", "claude-code", ".claude/skills"]) {
        push_unique(&mut agents, "claude-code");
    }
    if contains_any(&haystack, &["cursor"]) {
        push_unique(&mut agents, "cursor");
    }
    if contains_any(&haystack, &["gemini cli", "gemini-cli"]) {
        push_unique(&mut agents, "gemini-cli");
    }
    if contains_any(&haystack, &["workbuddy"]) {
        push_unique(&mut agents, "workbuddy");
    }
    if contains_any(&haystack, &["doubao", "豆包"]) {
        push_unique(&mut agents, "doubao");
    }
    if contains_any(&haystack, &["zcode"]) {
        push_unique(&mut agents, "zcode");
    }
    if contains_any(&haystack, &["kimi"]) {
        push_unique(&mut agents, "kimi");
    }
    if contains_any(&haystack, &["~/.agents/skills", ".agents/skills"]) {
        push_unique(&mut agents, "通用 .agents");
    }

    let mut models = Vec::new();
    if contains_any(
        &haystack,
        &[
            "openai", "gpt-", "gpt ", "gpt4", "gpt5", "chatgpt", "o3-", "o4-",
        ],
    ) {
        push_unique(&mut models, "gpt");
    }
    if contains_any(&haystack, &["anthropic", "claude"]) {
        push_unique(&mut models, "claude");
    }
    if contains_any(&haystack, &["gemini", "google ai"]) {
        push_unique(&mut models, "gemini");
    }
    if contains_any(&haystack, &["deepseek"]) {
        push_unique(&mut models, "deepseek");
    }
    if contains_any(&haystack, &["qwen", "通义千问"]) {
        push_unique(&mut models, "qwen");
    }
    if contains_any(&haystack, &["llama"]) {
        push_unique(&mut models, "llama");
    }
    if contains_any(&haystack, &["kimi", "moonshot"]) {
        push_unique(&mut models, "kimi");
    }

    (normalize_tags(agents), normalize_tags(models))
}

pub fn parse_tag_list(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .collect()
}

pub fn encode_tag_list(tags: &[String]) -> String {
    serde_json::to_string(tags).unwrap_or_else(|_| "[]".to_string())
}

/// Validate and normalize user-supplied tags (manual edit path).
pub fn sanitize_tags(input: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in input {
        let cleaned = raw
            .split([',', '，', ';', '；'])
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().count() <= 40)
            .map(str::to_string);
        for tag in cleaned {
            if seen.insert(tag.to_lowercase()) {
                out.push(tag);
                if out.len() >= 12 {
                    break;
                }
            }
        }
        if out.len() >= 12 {
            break;
        }
    }
    normalize_tags(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_slugs_have_curated_categories() {
        assert_eq!(classify("docx", "docx", "", ""), "文档办公");
        assert_eq!(classify("awesome-claude-skills", "", "", ""), "综合合集");
        assert_eq!(classify("superpowers", "", "", ""), "效率方法");
        assert_eq!(classify("karpathy-guidelines", "", "", ""), "软件开发");
        assert_eq!(classify("frontend-design", "", "", ""), "前端设计");
        assert_eq!(classify("azure-skills", "", "", ""), "云与安全");
        assert_eq!(classify("diagram-design", "", "", ""), "图表可视化");
        assert!(LEGACY_CATEGORY.len() >= 96);
        for (_, category) in LEGACY_CATEGORY {
            assert!(CATEGORIES.contains(category), "unknown category {category}");
        }
    }

    #[test]
    fn keyword_classifier_handles_new_skills() {
        assert_eq!(
            classify("new-ppt-helper", "new-ppt-helper", "生成 PPT 幻灯片", ""),
            "文档办公"
        );
        assert_eq!(
            classify("paper-refiner", "paper-refiner", "润色论文与文献综述", ""),
            "科研学术"
        );
        assert_eq!(
            classify("browser-bot", "browser-bot", "浏览器自动化脚本", ""),
            "浏览器自动化"
        );
        assert_eq!(
            classify("mystery-skill", "mystery-skill", "???", ""),
            "效率方法"
        );
    }

    #[test]
    fn suitability_detects_agents_and_models() {
        let (agents, models) = analyze_suitability(
            "codex-only-helper",
            "Codex Helper",
            "专为 Codex 开发，也适合 Claude Code 使用",
            "works with GPT-5 and Claude",
            "",
        );
        assert!(agents.contains(&"codex".to_string()));
        assert!(agents.contains(&"claude-code".to_string()));
        assert!(models.contains(&"gpt".to_string()));
        assert!(models.contains(&"claude".to_string()));

        let (generic_agents, generic_models) =
            analyze_suitability("plain-skill", "plain", "整理待办事项", "", "");
        assert_eq!(generic_agents, vec!["通用".to_string()]);
        assert_eq!(generic_models, vec!["通用".to_string()]);
    }

    #[test]
    fn sanitize_tags_dedupes_and_bounds() {
        let tags = sanitize_tags(&[
            " Codex ".into(),
            "codex".into(),
            "claude-code, gpt".into(),
            "".into(),
        ]);
        assert_eq!(tags, vec!["Codex", "claude-code", "gpt"]);
        assert_eq!(sanitize_tags(&[]), vec!["通用".to_string()]);
    }
}
