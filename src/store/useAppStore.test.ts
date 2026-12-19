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

  it("initializes, loads cached list and selects the first pack for the detail pane", async () => {
    const store = await freshStore();
    await store.getState().init();
    const state = store.getState();
    expect(state.booted).toBe(true);
    expect(state.bootError).toBeNull();
    expect(state.workspace?.configured).toBe(true);
    expect(state.stats.packs).toBe(520);
    expect(state.packs.length).toBeGreaterThanOrEqual(500);
    expect(state.selectedSlug).toBeTruthy();
    expect(state.detail?.pack.slug).toBe(state.selectedSlug);
    expect(state.detailLoading).toBe(false);
    expect(state.doc).toBeNull();
  });

  it("toggles a pack for the current agent and updates list, counts and detail locally", async () => {
    const store = await freshStore();
    await store.getState().init();
    const state = store.getState();
    const agentId = state.agentId;
    const beforeCount = state.agents.find((a) => a.id === agentId)?.count ?? 0;
    const slug = "security-best-practices";
    await store.getState().selectPack(slug);

    await store.getState().togglePack(slug, true);
    let next = store.getState();
    expect(next.packs.find((p) => p.slug === slug)?.enabled).toBe(true);
    expect(next.agents.find((a) => a.id === agentId)?.count).toBe(beforeCount + 1);
    expect(next.stats.mountedCurrent).toBe(beforeCount + 1);
    expect(next.detail?.agents.find((a) => a.id === agentId)?.enabled).toBe(true);
    expect(next.pending).toEqual({});
    expect(next.toasts.at(-1)).toMatchObject({ kind: "success" });
    expect(next.toasts.at(-1)?.title).toContain("已挂载");

    await store.getState().togglePack(slug, false);
    next = store.getState();
    expect(next.packs.find((p) => p.slug === slug)?.enabled).toBe(false);
    expect(next.agents.find((a) => a.id === agentId)?.count).toBe(beforeCount);
    expect(next.toasts.at(-1)).toMatchObject({ kind: "info" });
  });

  it("enables hard dependencies together and reports them in the toast and addedPacks", async () => {
    const store = await freshStore();
    await store.getState().init();
    await store.getState().togglePack("grill-me", true);
    const next = store.getState();
    const companion = next.packs.find((p) => p.slug === "_companions");
    const grill = next.packs.find((p) => p.slug === "grill-me");
    expect(companion?.enabled).toBe(true);
    expect(grill?.enabled).toBe(true);
    expect(next.toasts.at(-1)?.message).toContain("同伴技能");
  });

  it("loads structured SKILL.md lazily and switches selected skill", async () => {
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

  it("filters by query, status and category with debounced search", async () => {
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
    await store.getState().setCategory("文档与办公");
    expect(store.getState().packs.every((p) => p.category === "文档与办公")).toBe(true);
    expect(store.getState().category).toBe("文档与办公");
    await store.getState().setCategory("文档与办公");
    expect(store.getState().category).toBeNull();
  });
});
