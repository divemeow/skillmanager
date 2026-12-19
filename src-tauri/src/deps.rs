use rusqlite::Connection;

/// Curated pack-level dependencies carried over from V0.1.8 (hard + soft edges).
/// Tuple: (pack, dependency, kind, reason).
pub const MANUAL_DEPS: &[(&str, &str, &str, &str)] = &[
    (
        "grill-me",
        "_companions",
        "hard",
        "SKILL.md 只是入口，实际执行的是 grilling 技能",
    ),
    (
        "grill-with-docs",
        "_companions",
        "hard",
        "要依次调用 grilling 与 domain-modeling",
    ),
    (
        "improve-codebase-architecture",
        "_companions",
        "hard",
        "需要 codebase-design 的模块/深度/接缝术语",
    ),
    (
        "code-review",
        "_companions",
        "hard",
        "双轴评审要用 codebase-design 与 domain-modeling 的判据",
    ),
    (
        "code-review",
        "setup-matt-pocock-skills",
        "soft",
        "双轴评审可配合 setup 技能使用",
    ),
    (
        "media-use",
        "hyperframes",
        "hard",
        "SKILL.md 链接到 hyperframes 的插件安装说明",
    ),
    (
        "cangjie-skill",
        "nuwa-skill",
        "soft",
        "分工不同：拆书归 cangjie，人物视角归 nuwa",
    ),
    (
        "academic-humanizer",
        "academic-research-skills",
        "soft",
        "润色通常接在写作类技能之后",
    ),
    (
        "academic-humanizer",
        "paper-spine",
        "soft",
        "润色通常接在写作类技能之后",
    ),
    (
        "academic-humanizer",
        "research-paper-writing",
        "soft",
        "润色通常接在写作类技能之后",
    ),
    (
        "triage",
        "setup-matt-pocock-skills",
        "soft",
        "标签体系由 setup 技能生成",
    ),
    (
        "handoff",
        "setup-matt-pocock-skills",
        "soft",
        "交接流程依赖 setup 技能约定",
    ),
    (
        "diagnosing-bugs",
        "setup-matt-pocock-skills",
        "soft",
        "诊断流程依赖 setup 技能约定",
    ),
];

/// Inserts manual dependency edges only when both packs exist; existing rows win.
pub fn seed_manual_deps(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(
        "INSERT OR IGNORE INTO pack_deps(pack_slug, requires_slug, kind, reason)
         SELECT ?1, ?2, ?3, ?4
         WHERE EXISTS(SELECT 1 FROM packs WHERE slug = ?1)
           AND EXISTS(SELECT 1 FROM packs WHERE slug = ?2)",
    )?;
    for (pack, requires, kind, reason) in MANUAL_DEPS {
        stmt.execute(rusqlite::params![pack, requires, kind, reason])?;
    }
    Ok(())
}
