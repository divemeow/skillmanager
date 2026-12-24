import { beforeEach, describe, expect, it, vi } from "vitest";

async function freshStore() {
  vi.resetModules();
  const mod = await import("@/store/useAppStore");
  return mod.useAppStore;
}

describe("app store golden paths (mock backend)", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("initializes with prefs, target bar selection and selects the first skill", async () => {
    const store = await freshStore();
    await store.getState().init();
    const state = store.getState();
    expect(state.booted).toBe(true);
    expect(state.bootError).toBeNull();
    expect(state.workspace?.configured).toBe(true);
    expect(state.dataDir).toContain("SkillManager");
    expect(state.stats.skills).toBe(520);
    expect(state.prefs?.visibleAgents).not.toContain("kimi");
    expect(state.prefs?.selectedAgents).toEqual(["workbuddy"]);
    expect(state.prefs?.autoCheckUpdates).toBe(false);
    expect(state.prefs?.autoUpdateDownload).toBe(false);
    expect(state.packs.length).toBeGreaterThanOrEqual(500);
    expect(state.selectedSlug).toBeTruthy();
    expect(state.detail?.pack.slug).toBe(state.selectedSlug);
    expect(state.detailLoading).toBe(false);
    expect(state.doc).toBeNull();
  });

  it("mounts a skill to all selected targets at once and unmounts from all of them", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().setSelectedAgentIds(["workbuddy", "claude"]);
    expect(store.getState().prefs?.selectedAgents).toEqual(["workbuddy", "claude"]);

    const slug = "security-best-practices";
    await store.getState().selectPack(slug);
    const beforeWorkbuddy = store.getState().agents.find((a) => a.id === "workbuddy")?.count ?? 0;
    const beforeClaude = store.getState().agents.find((a) => a.id === "claude")?.count ?? 0;

    await store.getState().togglePack(slug, true);
    let next = store.getState();
    const item = next.packs.find((p) => p.slug === slug);
    expect(item?.enabled).toBe(true);
    expect(item?.mountedAgents).toEqual(expect.arrayContaining(["workbuddy", "claude"]));
    expect(next.agents.find((a) => a.id === "workbuddy")?.count).toBe(beforeWorkbuddy + 1);
    expect(next.agents.find((a) => a.id === "claude")?.count).toBe(beforeClaude + 1);
    expect(next.detail?.agents.find((a) => a.id === "workbuddy")?.enabled).toBe(true);
    expect(next.detail?.agents.find((a) => a.id === "claude")?.enabled).toBe(true);
    expect(next.pending).toEqual({});
    expect(next.toasts.at(-1)).toMatchObject({ kind: "success" });
    expect(next.toasts.at(-1)?.title).toContain("已挂载");

    await store.getState().togglePack(slug, false);
    next = store.getState();
    expect(next.packs.find((p) => p.slug === slug)?.enabled).toBe(false);
    expect(next.agents.find((a) => a.id === "workbuddy")?.count).toBe(beforeWorkbuddy);
    expect(next.agents.find((a) => a.id === "claude")?.count).toBe(beforeClaude);
    expect(next.toasts.at(-1)).toMatchObject({ kind: "info" });
  });

  it("reports partial mounts and finishes mounting remaining selected targets", async () => {
    const store = await freshStore();
    await store.getState().init();
    const slug = "security-best-practices";
    await store.getState().togglePack(slug, true);
    expect(store.getState().packs.find((p) => p.slug === slug)?.mountedAgents).toContain("workbuddy");

    await store.getState().setSelectedAgentIds(["workbuddy", "claude"]);
    let item = store.getState().packs.find((p) => p.slug === slug);
    expect(item?.enabled).toBe(false);
    expect(item?.mountedAgents).toEqual(["workbuddy"]);

    await store.getState().togglePack(slug, true);
    item = store.getState().packs.find((p) => p.slug === slug);
    expect(item?.enabled).toBe(true);
    expect(item?.mountedAgents).toEqual(expect.arrayContaining(["workbuddy", "claude"]));
  });

  it("skips mounting when the target already has a same-name skill and opens the duplicate dialog", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().setSelectedAgentIds(["claude"]);
    const beforeClaude = store.getState().agents.find((a) => a.id === "claude")?.count ?? 0;
    await store.getState().selectPack("docx");
    await store.getState().togglePack("docx", true);

    const next = store.getState();
    expect(next.duplicateDialog?.length).toBe(1);
    expect(next.duplicateDialog?.[0]).toMatchObject({
      agentId: "claude",
      slug: "docx",
      existingKind: "existing",
      reason: "existing_conflict",
    });
    expect(next.packs.find((p) => p.slug === "docx")?.mountedAgents).not.toContain("claude");
    expect(next.agents.find((a) => a.id === "claude")?.count).toBe(beforeClaude);
    next.closeDuplicateDialog();
    expect(store.getState().duplicateDialog).toBeNull();
  });

  it("enables hard dependencies together and reports them in the toast", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().togglePack("grill-me", true);
    const next = store.getState();
    expect(next.packs.find((p) => p.slug === "_companions")?.enabled).toBe(true);
    expect(next.packs.find((p) => p.slug === "grill-me")?.enabled).toBe(true);
    expect(next.toasts.at(-1)?.message).toContain("同伴技能");
  });

  it("loads structured SKILL.md lazily and switches selected sub-skill", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().selectPack("docx");
    expect(store.getState().doc).toBeNull();
    await store.getState().setActiveTab("doc");
    expect(store.getState().docLoading).toBe(false);
    expect(store.getState().doc?.packSlug).toBe("docx");
    expect(store.getState().doc?.headings.length).toBeGreaterThan(0);
    const second = store.getState().detail?.skills[1];
    expect(second).toBeTruthy();
    await store.getState().selectSkill(second!.id);
    expect(store.getState().doc?.id).toBe(second!.id);
    expect(store.getState().activeTab).toBe("doc");
  });

  it("saves an edited summary and re-checks the 2000 character limit", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().selectPack("xlsx");
    const ok = await store.getState().updateSummary("  新的中文概述：用于表格处理。  ");
    expect(ok).toBe(true);
    const next = store.getState();
    expect(next.detail?.pack.summary).toBe("新的中文概述：用于表格处理。");
    expect(next.detail?.pack.summarySource).toBe("manual");
    expect(next.packs.find((p) => p.slug === "xlsx")?.summary).toBe("新的中文概述：用于表格处理。");
    expect(next.pending).toEqual({});

    const tooLong = await store.getState().updateSummary("字".repeat(2001));
    expect(tooLong).toBe(false);
    expect(store.getState().toasts.at(-1)).toMatchObject({ kind: "error", title: "保存失败" });
  });

  it("filters by query, status and new category names with debounced search", async () => {
    const store = await freshStore();
    await store.getState().init();
    store.getState().setQuery("pdf");
    await vi.waitFor(
      () => {
        expect(store.getState().packs.some((p) => p.slug === "pdf")).toBe(true);
        expect(store.getState().packs.length).toBeLessThan(20);
      },
      { timeout: 1500 },
    );
    store.getState().setQuery("");
    await vi.waitFor(() => expect(store.getState().packs.length).toBeGreaterThanOrEqual(500), {
      timeout: 1500,
    });

    await store.getState().setFilter("risk");
    expect(store.getState().packs.every((p) => p.riskLevel !== "none")).toBe(true);
    await store.getState().setFilter("all");
    await store.getState().setCategory("文档办公");
    expect(store.getState().packs.every((p) => p.category === "文档办公")).toBe(true);
    expect(store.getState().category).toBe("文档办公");
    await store.getState().setCategory("文档办公");
    expect(store.getState().category).toBeNull();
  });

  it("edits skill profile (category, tags, dependencies) and marks it manual", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().selectPack("humanizer-zh");
    const ok = await store.getState().updateSkillProfile({
      slug: "humanizer-zh",
      category: "营销增长",
      suitableAgents: ["doubao", "通用"],
      suitableModels: ["deepseek"],
      dependencies: [{ slug: "docx", kind: "soft", reason: "导出 Word" }],
    });
    expect(ok).toBe(true);
    const detail = store.getState().detail;
    expect(detail?.pack.category).toBe("营销增长");
    expect(detail?.pack.categorySource).toBe("manual");
    expect(detail?.pack.profileSource).toBe("manual");
    expect(detail?.pack.suitableModels).toEqual(["deepseek"]);
    expect(detail?.dependencies).toHaveLength(1);
    expect(detail?.dependencies[0]).toMatchObject({ slug: "docx", kind: "soft", source: "manual" });
  });

  it("edits metadata and official source link for a locally installed skill", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().selectPack("humanizer-zh");
    const ok = await store.getState().updateSkillProfile({
      slug: "humanizer-zh",
      category: "写作内容",
      suitableAgents: ["claude-code"],
      suitableModels: ["claude"],
      dependencies: [],
      metadata: {
        name: "中文润色助手",
        description: "Official description from repository",
        version: "1.0.0",
        license: "MIT",
        sourceUrl: "https://github.com/acme/humanizer/tree/dev/skills/humanizer",
        branch: "",
        subpath: "",
      },
    });
    expect(ok).toBe(true);
    let detail = store.getState().detail;
    expect(detail?.pack.name).toBe("中文润色助手");
    expect(detail?.pack.description).toBe("Official description from repository");
    expect(detail?.pack.version).toBe("1.0.0");
    expect(detail?.pack.license).toBe("MIT");
    expect(detail?.pack.owner).toBe("acme");
    expect(detail?.pack.repoSlug).toBe("humanizer");
    expect(detail?.pack.url).toBe("https://github.com/acme/humanizer");
    expect(detail?.pack.branch).toBe("dev");
    expect(detail?.pack.subpath).toBe("skills/humanizer");

    const cleared = await store.getState().updateSkillProfile({
      slug: "humanizer-zh",
      category: "写作内容",
      suitableAgents: ["claude-code"],
      suitableModels: ["claude"],
      dependencies: [],
      metadata: {
        sourceUrl: "",
        branch: "",
        subpath: "",
      },
    });
    expect(cleared).toBe(true);
    detail = store.getState().detail;
    expect(detail?.pack.url).toBe("");
    expect(detail?.pack.owner).toBe("");
    expect(detail?.pack.repoSlug).toBe("");
  });

  it("batch imports metadata JSON and reports invalid entries separately", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().selectPack("docx");
    const payload = JSON.stringify({
      skills: [
        {
          slug: "docx",
          name: "Word 文档助手",
          summary: "批量导入的中文概述",
          description: "Word toolkit",
          version: "2.0.0",
          license: "Apache-2.0",
          category: "文档办公",
          suitableAgents: ["claude-code", "codex"],
          suitableModels: ["claude"],
          dependencies: [{ slug: "pdf", kind: "soft", reason: "导出 PDF" }],
          sourceUrl: "https://github.com/acme/docx",
          branch: "main",
          subpath: "skills/docx",
        },
        { slug: "missing-skill", summary: "不会成功" },
        { slug: "pdf", dependencies: [{ slug: "missing-target", kind: "hard", reason: "bad" }] },
      ],
    });
    const result = await store.getState().importMetadata(payload);
    expect(result?.succeeded).toEqual(["docx"]);
    expect(result?.failed.map((item) => item.slug)).toEqual(["missing-skill", "pdf"]);
    const detail = store.getState().detail;
    expect(detail?.pack.name).toBe("Word 文档助手");
    expect(detail?.pack.summary).toBe("批量导入的中文概述");
    expect(detail?.pack.summarySource).toBe("manual");
    expect(detail?.pack.description).toBe("Word toolkit");
    expect(detail?.pack.version).toBe("2.0.0");
    expect(detail?.pack.license).toBe("Apache-2.0");
    expect(detail?.pack.suitableAgents).toEqual(["claude-code", "codex"]);
    expect(detail?.pack.owner).toBe("acme");
    expect(detail?.pack.branch).toBe("main");
    expect(detail?.pack.subpath).toBe("skills/docx");
    expect(detail?.dependencies[0]).toMatchObject({ slug: "pdf", kind: "soft", source: "manual" });
    expect(store.getState().toasts.at(-1)?.title).toBe("元数据导入部分完成");
  });

  it("batch installs multiple ZIPs and GitHub links with partial failure reporting", async () => {
    const store = await freshStore();
    await store.getState().init();
    const result = await store.getState().installSkills([
      { kind: "zip", path: "D:\\Downloads\\alpha.zip" },
      { kind: "zip", path: "D:\\Downloads\\beta.zip" },
      {
        kind: "github",
        path: "https://github.com/acme/demo-skill/tree/main/skills/demo-part",
      },
      { kind: "zip", path: "D:\\Downloads\\alpha.zip" },
    ]);
    expect(result?.succeeded.map((item) => item.slug)).toEqual(["alpha", "beta", "demo-part"]);
    expect(result?.failed).toHaveLength(1);
    expect(result?.failed[0].error.code).toBe("CONFLICT");
    expect(store.getState().packs.some((pack) => pack.slug === "demo-part")).toBe(true);
    await store.getState().selectPack("demo-part");
    const detail = store.getState().detail;
    expect(detail?.pack.owner).toBe("acme");
    expect(detail?.pack.repoSlug).toBe("demo-skill");
    expect(detail?.pack.branch).toBe("main");
    expect(detail?.pack.subpath).toBe("skills/demo-part");
    expect(store.getState().toasts.at(-1)?.kind).toBe("info");
  });

  it("runs GitHub installs as background tasks with progress, cancel, failure guidance, retry and clearing", async () => {
    const store = await freshStore();
    await store.getState().init();
    const waitFor = async (predicate: () => boolean, timeout = 4000) => {
      const started = Date.now();
      while (Date.now() - started < timeout) {
        if (predicate()) return;
        await new Promise((resolve) => setTimeout(resolve, 15));
      }
      throw new Error("等待后台任务超时");
    };

    const started = await store.getState().startInstallJobs([
      { kind: "github", path: "https://github.com/acme/demo-collection" },
      { kind: "github", path: "https://github.com/acme/other-skill" },
      { kind: "github", path: "https://example.com/not-github" },
    ]);
    expect(started).toBe(true);
    expect(store.getState().tasksOpen).toBe(true);
    expect(store.getState().toasts.at(-1)?.title).toContain("已创建 3 个后台任务");
    const queued = store.getState().tasks;
    expect(queued).toHaveLength(3);
    expect(queued.every((task) => task.status === "queued")).toBe(true);
    expect(queued.every((task) => task.taskType === "install" && task.lane === "network")).toBe(true);

    // Cancel the second task while it is still queued.
    await store.getState().cancelTask(queued[1].id);

    await waitFor(() =>
      store
        .getState()
        .tasks.every((task) => ["succeeded", "failed", "cancelled"].includes(task.status)),
    );
    const finalTasks = store.getState().tasks;
    const collection = finalTasks.find((task) => task.source.includes("demo-collection"));
    expect(collection?.status).toBe("succeeded");
    expect(collection?.progress).toBe(1);
    expect(collection?.result?.slug).toBe("demo-collection");
    expect(collection?.result?.kind).toBe("skill");
    const cancelled = finalTasks.find((task) => task.source.includes("other-skill"));
    expect(cancelled?.status).toBe("cancelled");
    expect(cancelled?.hint).toContain("技能库未被修改");
    const failed = finalTasks.find((task) => task.source.includes("example.com"));
    expect(failed?.status).toBe("failed");
    expect(failed?.error?.code).toBe("INVALID_ARGUMENT");
    expect(failed?.hint).toContain("不会自动安装任何依赖");

    expect(store.getState().packs.some((pack) => pack.slug === "demo-collection")).toBe(true);
    const titles = store.getState().toasts.map((toast) => toast.title);
    expect(titles.some((title) => title.includes("已安装技能 demo-collection"))).toBe(true);
    expect(titles).toContain("后台安装任务失败");
    expect(titles).toContain("安装任务已取消");

    // Retrying the failed task re-queues it and it fails again deterministically.
    await store.getState().retryTask(failed!.id);
    await waitFor(() => {
      const retried = store.getState().tasks.find((task) => task.id === failed!.id);
      return retried?.status === "failed";
    });

    await store.getState().clearFinishedTasks();
    expect(store.getState().tasks).toHaveLength(0);
    store.getState().closeTasks();
    expect(store.getState().tasksOpen).toBe(false);
  });

  it("manages categories in settings and syncs them to the sidebar list", async () => {
    const store = await freshStore();
    await store.getState().init();
    expect(store.getState().categories.length).toBe(13);

    expect(await store.getState().addCategory("数据分析")).toBe(true);
    expect(store.getState().categories.some((item) => item.name === "数据分析")).toBe(true);
    expect(await store.getState().addCategory("数据分析")).toBe(false);
    expect(store.getState().toasts.at(-1)).toMatchObject({ kind: "error", title: "新增分类失败" });

    expect(await store.getState().renameCategory("数据分析", "数据洞察")).toBe(true);
    expect(store.getState().categories.some((item) => item.name === "数据洞察")).toBe(true);
    expect(store.getState().categories.some((item) => item.name === "数据分析")).toBe(false);

    expect(await store.getState().deleteCategory("数据洞察")).toBe(true);
    expect(store.getState().categories.some((item) => item.name === "数据洞察")).toBe(false);
    expect(store.getState().categories.length).toBe(13);
  });

  it("scans agent targets in the background and adds a chosen directory", async () => {
    const store = await freshStore();
    await store.getState().init();
    const before = store.getState().agents.length;
    expect(await store.getState().startAgentScan()).toBe(true);
    const waitFor = async (predicate: () => boolean, timeout = 4000) => {
      const started = Date.now();
      while (Date.now() - started < timeout) {
        if (predicate()) return;
        await new Promise((resolve) => setTimeout(resolve, 15));
      }
      throw new Error("等待任务超时");
    };
    await waitFor(() => store.getState().agentCandidates.length > 0);
    const candidate = store.getState().agentCandidates[0];
    // Scanning alone never modifies the mount targets.
    expect(store.getState().agents.length).toBe(before);
    expect(await store.getState().addAgentTarget(candidate.path, candidate.label)).toBe(true);
    const after = store.getState().agents;
    expect(after.length).toBe(before + 1);
    expect(after.some((agent) => agent.path === candidate.path)).toBe(true);
    expect(store.getState().prefs?.visibleAgents).toContain(after[after.length - 1].id);
    expect(store.getState().agentCandidates.some((item) => item.path === candidate.path)).toBe(false);
    // Duplicate path is rejected.
    expect(await store.getState().addAgentTarget(candidate.path)).toBe(false);
  });

  it("runs built-in probe scan through the background task queue", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().openProbe();
    expect(store.getState().probeOpen).toBe(true);
    const waitFor = async (predicate: () => boolean, timeout = 4000) => {
      const started = Date.now();
      while (Date.now() - started < timeout) {
        if (predicate()) return;
        await new Promise((resolve) => setTimeout(resolve, 15));
      }
      throw new Error("等待探查任务超时");
    };
    await waitFor(() => store.getState().probes !== null && !store.getState().probesLoading);
    expect((store.getState().probes ?? []).length).toBeGreaterThan(0);
    const probeTask = store.getState().tasks.find((task) => task.taskType === "probe_scan");
    expect(probeTask?.status).toBe("succeeded");
    expect(probeTask?.lane).toBe("local");
    store.getState().closeProbe();
  });

  it("installs a local skill with empty summary and selects it", async () => {
    const store = await freshStore();
    await store.getState().init();
    const ok = await store.getState().installSkill({ kind: "folder", path: "D:\\Skills\\my-local-skill" });
    expect(ok).toBe(true);
    const next = store.getState();
    expect(next.selectedSlug).toBe("my-local-skill");
    expect(next.detail?.pack.summary).toBe("");
    expect(next.detail?.pack.summarySource).toBe("");
    expect(next.toasts.at(-1)?.title).toContain("已安装技能");

    const again = await store.getState().installSkill({ kind: "folder", path: "D:\\Skills\\my-local-skill" });
    expect(again).toBe(false);
    expect(store.getState().toasts.at(-1)?.title).toBe("安装技能失败");
  });

  it("persists prefs and validates the update repository format", async () => {
    const store = await freshStore();
    await store.getState().init();
    expect(await store.getState().updatePrefs({ autoCheckUpdates: true, autoCheckIntervalDays: 7 })).toBe(true);
    expect(store.getState().prefs?.autoCheckUpdates).toBe(true);
    expect(store.getState().prefs?.autoCheckIntervalDays).toBe(7);

    expect(await store.getState().updatePrefs({ updateRepo: "not a repo" })).toBe(false);
    expect(store.getState().toasts.at(-1)).toMatchObject({ kind: "error", title: "保存设置失败" });

    // Hiding an agent that is currently selected keeps at least one selected target.
    expect(
      await store.getState().updatePrefs({
        visibleAgents: ["claude", "workbuddy"],
        selectedAgents: ["workbuddy"],
      }),
    ).toBe(true);
    expect(store.getState().prefs?.visibleAgents).toEqual(["claude", "workbuddy"]);
  });

  it("checks, downloads and installs app updates; auto check stays off by default", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().maybeAutoUpdate();
    expect(store.getState().appUpdate).toBeNull();

    await store.getState().updatePrefs({ updateRepo: "demo/update" });
    await store.getState().checkAppUpdate();
    const info = store.getState().appUpdate;
    expect(info?.status).toBe("update_available");
    expect(info?.latestVersion).toBe("1.3.6");

    await store.getState().downloadAppUpdate("SkillManager_1.3.6_x64-setup.exe");
    const downloadStarted = Date.now();
    while (
      !store.getState().appUpdate?.downloadedPath &&
      Date.now() - downloadStarted < 4000
    ) {
      await new Promise((resolve) => setTimeout(resolve, 15));
    }
    expect(store.getState().appUpdate?.downloadedPath).toContain("SkillManager_1.3.6_x64-setup.exe");
    expect(store.getState().tasks.some((task) => task.taskType === "app_update_download" && task.status === "succeeded")).toBe(true);
    await store.getState().installAppUpdate();
    expect(store.getState().toasts.at(-1)?.title).toContain("正在退出并安装更新");
  });

  it("checks and updates a skill through the unified task queue, then rolls back from history", async () => {
    const store = await freshStore();
    await store.getState().init();
    const waitFor = async (predicate: () => boolean, timeout = 5000) => {
      const started = Date.now();
      while (Date.now() - started < timeout) {
        if (predicate()) return;
        await new Promise((resolve) => setTimeout(resolve, 15));
      }
      throw new Error("等待技能任务超时");
    };
    await store.getState().selectPack("superpowers");
    await store.getState().checkSkillUpdate("superpowers");
    expect(store.getState().detail?.update?.status).toBe("update_available");
    expect(store.getState().packs.find((p) => p.slug === "superpowers")?.updateAvailable).toBe(true);
    expect(store.getState().counts.updates).toBeGreaterThanOrEqual(1);

    await store.getState().updateSkill("superpowers");
    const task = store.getState().tasks.find((item) => item.taskType === "skill_update");
    expect(task?.source).toBe("superpowers");
    expect(task?.lane).toBe("network");
    expect(store.getState().toasts.at(-1)?.title).toContain("加入后台任务");

    await waitFor(() =>
      store
        .getState()
        .tasks.some(
          (item) =>
            item.taskType === "skill_update" &&
            item.source === "superpowers" &&
            item.status === "succeeded",
        ),
    );
    await waitFor(() => store.getState().detail?.update?.status === "up_to_date");
    expect(store.getState().packs.find((p) => p.slug === "superpowers")?.updateAvailable).toBe(false);
    expect(store.getState().toasts.some((item) => item.title.includes("已更新"))).toBe(true);
    expect(store.getState().detail?.pack.version).toContain("@9f8e7d6");
    await waitFor(() => store.getState().skillBackups.length === 1);
    const backup = store.getState().skillBackups[0];
    expect(backup.version).toBe("main@c2e7d01");
    expect(backup.reason).toBe("update");

    // Rolling back restores the previous version and keeps a safety copy of the replaced one.
    await store.getState().rollbackSkill("superpowers", backup.name);
    const rollbackTask = store.getState().tasks.find((item) => item.taskType === "skill_rollback");
    expect(rollbackTask?.lane).toBe("local");
    await waitFor(() =>
      store
        .getState()
        .tasks.some((item) => item.taskType === "skill_rollback" && item.status === "succeeded"),
    );
    await waitFor(() => store.getState().detail?.update?.status === "update_available");
    expect(store.getState().toasts.some((item) => item.title.includes("已回滚"))).toBe(true);
    expect(store.getState().detail?.pack.version).toBe("main@c2e7d01");
    await waitFor(() => store.getState().skillBackups.some((item) => item.reason === "rollback"));
    const safety = store.getState().skillBackups.find((item) => item.reason === "rollback");
    expect(safety?.version).toContain("@9f8e7d6");
  });

  it("enqueues one background update task per updatable skill via batch update", async () => {
    const store = await freshStore();
    await store.getState().init();
    const waitFor = async (predicate: () => boolean, timeout = 5000) => {
      const started = Date.now();
      while (Date.now() - started < timeout) {
        if (predicate()) return;
        await new Promise((resolve) => setTimeout(resolve, 15));
      }
      throw new Error("等待批量更新任务超时");
    };
    expect(store.getState().counts.updates).toBeGreaterThanOrEqual(1);
    expect(await store.getState().startAllSkillUpdates()).toBe(true);
    expect(store.getState().tasksOpen).toBe(true);
    const tasks = store.getState().tasks.filter((item) => item.taskType === "skill_update");
    expect(tasks.length).toBeGreaterThanOrEqual(1);
    expect(tasks.every((item) => item.lane === "network" && item.source !== "")).toBe(true);
    await waitFor(() =>
      store
        .getState()
        .tasks.every((item) => item.taskType !== "skill_update" || item.status === "succeeded"),
    );
    await waitFor(() => store.getState().counts.updates === 0);
    expect(store.getState().packs.every((p) => !p.updateAvailable)).toBe(true);

    // With nothing left to update the command reports a readable error.
    expect(await store.getState().startAllSkillUpdates()).toBe(false);
    expect(store.getState().toasts.at(-1)?.title).toBe("批量更新技能失败");
  });

  it("tells the user how to reference sub-skills after mounting a bundle or companion", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().setSelectedAgentIds(["workbuddy"]);
    await store.getState().togglePack("_companions", true);
    const toast = store.getState().toasts.at(-1);
    expect(toast?.kind).toBe("success");
    expect(toast?.title).toContain("已挂载");
    expect(toast?.message).toContain("已挂载 3 个子技能");
    expect(toast?.message).toContain("/grilling");

    await store.getState().togglePack("humanizer-zh", true);
    const single = store.getState().toasts.at(-1);
    expect(single?.title).toContain("已挂载");
    expect(single?.message).not.toContain("子技能");
  });

  it("saves and imports sub-skill brief descriptions and exposes slash references", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().selectPack("superpowers");
    const detail = store.getState().detail;
    const skill = detail?.skills.find((item) => item.relDir === "skills/brainstorming");
    expect(skill).toBeTruthy();
    expect(skill?.reference).toBe("brainstorming");
    expect(skill?.summary).toBe("");
    await store.getState().selectSkill(skill!.id);
    expect(store.getState().doc?.reference).toBe("brainstorming");

    const ok = await store.getState().updateSkillSummary(skill!.id, "  头脑风暴：把模糊想法追问成可执行方案。  ");
    expect(ok).toBe(true);
    expect(store.getState().doc?.summary).toBe("头脑风暴：把模糊想法追问成可执行方案。");
    expect(
      store.getState().detail?.skills.find((item) => item.id === skill!.id)?.summary,
    ).toBe("头脑风暴：把模糊想法追问成可执行方案。");
    expect(store.getState().toasts.at(-1)?.title).toContain("简要中文描述已保存");

    const result = await store.getState().importSkillSummaries(
      "superpowers",
      JSON.stringify([
        { relDir: "skills/writing-plans", summary: "先写实施计划再动手。" },
        { relDir: "skills/nope", summary: "未知子技能" },
      ]),
    );
    expect(result?.succeeded).toEqual(["skills/writing-plans"]);
    expect(result?.failed.length).toBe(1);
    expect(
      store.getState().detail?.skills.find((item) => item.relDir === "skills/writing-plans")?.summary,
    ).toBe("先写实施计划再动手。");

    const tooLong = await store.getState().updateSkillSummary(skill!.id, "字".repeat(201));
    expect(tooLong).toBe(false);
    expect(store.getState().toasts.at(-1)?.kind).toBe("error");
  });
});
