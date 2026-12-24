import { describe, expect, it } from "vitest";

import type { PackDetail, PackListItem } from "./types";
import {
  buildMetadataBatchPrompt,
  buildSkillBriefBatchPrompt,
  buildSkillBriefPrompt,
  buildSummaryPrompt,
} from "./prompts";

function listItem(overrides: Partial<PackListItem>): PackListItem {
  return {
    slug: "demo",
    name: "demo",
    kind: "skill",
    category: "软件开发",
    summary: "",
    summarySource: "",
    skillCount: 1,
    version: "",
    license: "",
    riskLevel: "none",
    riskScore: 0,
    mountedAgents: [],
    enabled: false,
    updateAvailable: false,
    suitableAgents: [],
    suitableModels: [],
    repo: "",
    owner: "",
    repoSlug: "",
    description: "",
    url: "",
    branch: "",
    subpath: "",
    ...overrides,
  };
}

describe("buildMetadataBatchPrompt", () => {
  it("lists installed entries with their kind and explains skill vs bundle", () => {
    const prompt = buildMetadataBatchPrompt([
      listItem({ slug: "solo-skill", kind: "skill" }),
      listItem({ slug: "mega-collection", kind: "bundle", skillCount: 42 }),
    ]);
    expect(prompt).toContain("- solo-skill | 技能 |");
    expect(prompt).toContain("- mega-collection | 技能包 |");
    expect(prompt).toContain('"kind"');
    expect(prompt).toContain("bundle");
    expect(prompt).toContain("总开关");
    expect(prompt).toContain("代表性子技能");
  });

  it("attaches repo links and missing-field flags for each entry", () => {
    const prompt = buildMetadataBatchPrompt([
      listItem({
        slug: "github-skill",
        kind: "skill",
        summary: "已有概述",
        description: "官方描述",
        version: "1.0.0",
        license: "MIT",
        owner: "acme",
        repoSlug: "tools",
        repo: "acme/tools",
        url: "https://github.com/acme/tools",
        branch: "main",
        subpath: "skills/github-skill",
      }),
      listItem({ slug: "blank-skill", name: "blank-skill", kind: "skill" }),
    ]);
    expect(prompt).toContain("链接：https://github.com/acme/tools/tree/main/skills/github-skill");
    expect(prompt).toContain(
      "- blank-skill | 技能 | blank-skill | 链接：（未登记来源） | 概述：缺 | 描述：缺 | 版本：缺 | 许可：缺",
    );
    expect(prompt).toContain("| 概述：已有概述 | 描述：有 | 版本：有 | 许可：有");
    expect(prompt).toContain("只补充标注为「缺」的字段");
    const rewrite = buildMetadataBatchPrompt([listItem({ slug: "blank-skill" })], {
      rewriteExisting: true,
    });
    expect(rewrite).toContain("重新生成可确认的字段");
  });

  it("includes only the selected slugs and keeps extra links", () => {
    const prompt = buildMetadataBatchPrompt(
      [listItem({ slug: "keep-me", name: "Keep" }), listItem({ slug: "skip-me", name: "Skip" })],
      { selectedSlugs: ["keep-me"], extraLinks: ["https://github.com/acme/new-repo"] },
    );
    expect(prompt).toContain("- keep-me |");
    expect(prompt).not.toContain("- skip-me |");
    expect(prompt).toContain("https://github.com/acme/new-repo");
  });
});

describe("buildSkillBriefPrompt / buildSkillBriefBatchPrompt (V1.3.5)", () => {
  const detail = {
    pack: { slug: "superpowers", name: "Superpowers", kind: "bundle", skillCount: 15, description: "合集" },
    skills: [
      {
        id: "superpowers/skills/brainstorming",
        name: "brainstorming",
        relDir: "skills/brainstorming",
        description: "Brainstorm ideas",
      },
      {
        id: "superpowers/skills/writing-plans",
        name: "writing-plans",
        relDir: "skills/writing-plans",
        description: "Write plans",
      },
    ],
  } as unknown as PackDetail;

  it("asks for a short single paragraph for one sub-skill", () => {
    const prompt = buildSkillBriefPrompt(detail, detail.skills[0], "# Brainstorming\nAsk questions.");
    expect(prompt).toContain("30–80 个字");
    expect(prompt).toContain("技能名称：brainstorming");
    expect(prompt).toContain("superpowers/skills/brainstorming/SKILL.md");
    expect(prompt).toContain("Ask questions.");
    expect(prompt).toContain("只输出这段描述本身");
  });

  it("asks for a JSON array keyed by relDir for a whole bundle", () => {
    const prompt = buildSkillBriefBatchPrompt(detail);
    expect(prompt).toContain('"relDir"');
    expect(prompt).toContain("skills/brainstorming");
    expect(prompt).toContain("skills/writing-plans");
    expect(prompt).toContain("JSON 数组");
  });
});

describe("buildSummaryPrompt", () => {
  const base = {
    pack: {
      slug: "mega-collection",
      name: "Mega Collection",
      kind: "bundle",
      category: "综合合集",
      summary: "",
      summarySource: "",
      summaryUpdatedAt: null,
      description: "A collection of skills",
      version: "",
      license: "",
      repo: "acme/skills",
      url: "https://github.com/acme/skills",
      owner: "acme",
      repoSlug: "skills",
      branch: "main",
      subpath: "",
      ready: "",
      avail: "",
      skillCount: 42,
      fileCount: 100,
      charCount: 1000,
      riskLevel: "none",
      riskScore: 0,
      scannedAt: null,
      suitableAgents: [],
      suitableModels: [],
      categorySource: "auto",
      profileSource: "auto",
      kindSource: "auto",
    },
    skills: [],
    scripts: [],
    findings: [],
    agents: [],
    dependencies: [],
    externalDeps: [],
    update: null,
    findingCounts: { critical: 0, high: 0, medium: 0, low: 0, info: 0 },
    findingTotal: 0,
    scriptTotal: 0,
  } as unknown as PackDetail;

  it("asks for a whole-bundle summary and fixes kind=bundle", () => {
    const prompt = buildSummaryPrompt(base, "body");
    expect(prompt).toContain("技能包");
    expect(prompt).toContain('"kind": 固定为 "bundle"');
    expect(prompt).toContain("不要只描述其中某一个子技能");
  });

  it("asks for a single-skill summary and fixes kind=skill", () => {
    const detail = {
      ...base,
      pack: { ...base.pack, kind: "skill", skillCount: 1 },
    } as PackDetail;
    const prompt = buildSummaryPrompt(detail, "body");
    expect(prompt).toContain('"kind": 固定为 "skill"');
    expect(prompt).toContain("概述面向这个技能本身");
  });
});