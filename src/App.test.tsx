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
      toasts: [],
      pending: {},
    });
  });

  it("boots, becomes interactive, and navigates overview -> SKILL.md -> script/audit tabs", async () => {
    render(<App />);

    await waitFor(
      () => {
        expect(document.documentElement.dataset.appReady).toBe("true");
      },
      { timeout: 5000 },
    );

    expect(screen.getAllByText("SkillManager").length).toBeGreaterThan(0);
    expect(screen.getByText("520 个技能包")).toBeInTheDocument();
    expect(screen.getByText("中文概述")).toBeInTheDocument();
    expect(screen.getByText("挂载到智能体")).toBeInTheDocument();

    const docTab = screen.getByRole("tab", { name: /SKILL\.md/ });
    fireEvent.mouseDown(docTab, { button: 0 });
    fireEvent.click(docTab);
    await waitFor(() => {
      expect(screen.getByText("安全渲染 · 不执行脚本")).toBeInTheDocument();
    });
    expect(screen.getByText("文档结构")).toBeInTheDocument();
    expect(screen.getByText("选择子技能")).toBeInTheDocument();

    await act(async () => {
      await useAppStore.getState().selectPack("auto-empirical-research-skills");
    });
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
    expect(screen.getByText("启发式静态审计，非安全保证：")).toBeInTheDocument();
    expect(screen.getByText("脚本与权限")).toBeInTheDocument();
  });

  it("focuses global search with Ctrl+K without using alert/confirm", async () => {
    render(<App />);
    await waitFor(() => expect(document.documentElement.dataset.appReady).toBe("true"), { timeout: 5000 });
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(document.activeElement).toBe(screen.getByLabelText("搜索技能包或技能"));
  });
});
