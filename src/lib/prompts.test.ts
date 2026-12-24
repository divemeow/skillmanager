import { describe, expect, it } from "vitest";

import type { PackDetail, PackListItem } from "./types";
import { buildMetadataBatchPrompt, buildSummaryPrompt } from "./prompts";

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