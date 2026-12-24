import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";

import { useAppStore } from "@/store/useAppStore";

import App from "./App";

describe("App end-to-end shell (mock backend)", () => {
  beforeEach(() => {
    localStorage.clear();
    document.documentElement.dataset.appReady = "false";
    useAppStore.setState({
      query: "",
      filter: "all",
      category: null,
      selection: [],
      confirm: null,
      confirmPending: false,
      duplicateDialog: null,
      settingsOpen: false,
      importOpen: false,
      metadataOpen: false,
      probeOpen: false,
      editProfileOpen: false,
      activeTab: "overview",
      selectedSkillId: null,
      doc: null,
      docError: null,
      detail: null,
      detailError: null,
      selectedSlug: null,
      toasts: [],
      pending: {},
    });
  });

  it("boots with target bar, multi-target chips, overview cards and lazy SKILL.md tree", async () => {
    render(<App />);

    await waitFor(
      () => {
        expect(document.documentElement.dataset.appReady).toBe("true");
      },
      { timeout: 5000 },
    );
    await act(async () => {
      await useAppStore.getState().selectPack("auto-empirical-research-skills");
    });

    expect(screen.getByTestId("target-bar")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /探查内置技能/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /挂载目标 WorkBuddy（已选中）/ })).toBeInTheDocument();
    expect(screen.getByText("520 个技能")).toBeInTheDocument();
    expect(screen.getByText("中文概述")).toBeInTheDocument();
    expect(screen.getByText("挂载到智能体")).toBeInTheDocument();
    expect(screen.getByText("运行环境依赖")).toBeInTheDocument();
    expect(screen.getByText("来源与更新")).toBeInTheDocument();
    expect(screen.getByText("pandas")).toBeInTheDocument();
    expect(screen.getByText("stata_setup")).toBeInTheDocument();
    expect(screen.getByText("已具备")).toBeInTheDocument();

    await act(async () => {
      await useAppStore.getState().selectPack("docx");
    });
    expect(await screen.findByText("python-docx")).toBeInTheDocument();

    const docTab = screen.getByRole("tab", { name: /SKILL\.md/ });
    fireEvent.mouseDown(docTab, { button: 0 });
    fireEvent.click(docTab);
    await waitFor(() => {
      expect(screen.getByText("安全渲染 · 不执行脚本")).toBeInTheDocument();
    });
    expect(screen.getByText("子技能目录")).toBeInTheDocument();
    expect(screen.getByText("文档结构")).toBeInTheDocument();

    // The redundant shared `skills/` wrapper is stripped for display: sub-skills show up at top level.
    expect(screen.getByText("docx-templates")).toBeInTheDocument();
    expect(screen.getByText("docx-redline")).toBeInTheDocument();
    expect(screen.queryByRole("treeitem", { name: /skills/ })).not.toBeInTheDocument();
    expect(screen.getByText("/docx-templates")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "复制引用命令 /docx-templates" }).length).toBeGreaterThan(0);
    const child = screen.getByText("docx-templates");
    fireEvent.click(child);
    await waitFor(() => {
      expect(useAppStore.getState().doc?.name).toBe("docx-templates");
    });
  });

  it("shows security audit with AI review prompt and external deps on the research skill", async () => {
    render(<App />);
    await waitFor(() => expect(document.documentElement.dataset.appReady).toBe("true"), { timeout: 5000 });

    await act(async () => {
      await useAppStore.getState().selectPack("auto-empirical-research-skills");
    });
    expect(screen.getByText("stata_setup")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /打开官方安装页/ })).toBeInTheDocument();
    expect(screen.getByText("已具备")).toBeInTheDocument();

    const securityTab = screen.getByRole("tab", { name: /脚本与审计/ });
    fireEvent.mouseDown(securityTab, { button: 0 });
    fireEvent.click(securityTab);
    await waitFor(
      () => {
        expect(screen.getByText("启发式安全审计")).toBeInTheDocument();
      },
      { timeout: 3000 },
    );
    expect(screen.getByText("SHELL_PIPE_EXEC")).toBeInTheDocument();
    expect(screen.getByText("启发式静态审计，不是安全保证：")).toBeInTheDocument();
    expect(screen.getByText("脚本与权限")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /复制 AI 安全复核提示词/ })).toBeInTheDocument();
  });

  it("opens settings and read-only probe dialogs", async () => {
    render(<App />);
    await waitFor(() => expect(document.documentElement.dataset.appReady).toBe("true"), { timeout: 5000 });

    fireEvent.click(screen.getByRole("button", { name: "打开设置" }));
    expect(await screen.findByText("技能库与数据")).toBeInTheDocument();
    expect(screen.getByText("应用更新")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /扫描全部技能更新/ })).toBeInTheDocument();
    expect(screen.getByText(/C:\\Users\\demo\\SkillManager\\data/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "完成" }));

    fireEvent.click(screen.getByRole("button", { name: /探查内置技能/ }));
    expect(await screen.findByText("探查内置与已有技能（只读）")).toBeInTheDocument();
    await waitFor(() => {
      expect(useAppStore.getState().probes?.length).toBe(8);
    });
    fireEvent.change(screen.getByLabelText("选择要查看的智能体目录"), { target: { value: "codex" } });
    const builtin = await screen.findByText("imagegen");
    fireEvent.click(builtin);
    await waitFor(() => {
      expect(screen.getByText(/只读说明/)).toBeInTheDocument();
    });
  });

  it("focuses global search with Ctrl+K without using alert/confirm", async () => {
    render(<App />);
    await waitFor(() => expect(document.documentElement.dataset.appReady).toBe("true"), { timeout: 5000 });
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(document.activeElement).toBe(screen.getByLabelText("搜索技能或子技能"));
  });
});
