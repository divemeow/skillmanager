import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";

import { useAppStore } from "@/store/useAppStore";

import { ConfirmDialog } from "./ConfirmDialog";
import { Sidebar } from "./Sidebar";

async function bootedStore() {
  localStorage.clear();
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
  await useAppStore.getState().init();
  await useAppStore.getState().loadListNow();
  return useAppStore;
}

describe("Sidebar virtualized list", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("mounts only a small window of rows for 520 packs", async () => {
    const store = await bootedStore();
    expect(store.getState().packs.length).toBeGreaterThanOrEqual(500);
    render(<Sidebar />);

    await waitFor(() => {
      expect(document.querySelectorAll("[data-index]").length).toBeGreaterThan(0);
    });
    const mountedRows = document.querySelectorAll("[data-index]").length;
    expect(mountedRows).toBeLessThanOrEqual(40);
    expect(mountedRows).toBeLessThan(store.getState().packs.length / 5);

    const spacer = screen.getByTestId("virtual-list");
    const spacerHeight = Number.parseFloat(spacer.style.height);
    expect(spacerHeight).toBeGreaterThan(500 * 100);
    expect(screen.getByText("520 个技能包")).toBeInTheDocument();
  });

  it("searches packs through the backend bridge with debounce", async () => {
    await bootedStore();
    render(<Sidebar />);
    const input = screen.getByLabelText("搜索技能包或技能");
    fireEvent.change(input, { target: { value: "pdf" } });

    await waitFor(
      () => {
        expect(screen.getByText("1 个技能包")).toBeInTheDocument();
      },
      { timeout: 1500 },
    );
    expect(screen.getByText("pdf")).toBeInTheDocument();
  });

  it("shows a sticky batch bar and requires a custom confirmation dialog before batch disable", async () => {
    const store = await bootedStore();
    store.setState({ selection: ["docx", "pptx"] });
    render(
      <>
        <Sidebar />
        <ConfirmDialog />
      </>,
    );

    expect(screen.getByText("已选 2 项")).toBeInTheDocument();
    const agentLabel = store.getState().agents.find((a) => a.id === store.getState().agentId)?.label;
    fireEvent.click(screen.getByRole("button", { name: /^撤下$/ }));

    expect(await screen.findByText(`从 ${agentLabel} 撤下 2 个包？`)).toBeInTheDocument();
    expect(screen.getByText("已选 2 项")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "撤下 2 个包" }));
    await waitFor(() => {
      expect(store.getState().selection).toEqual([]);
    });
    await waitFor(() => {
      expect(store.getState().toasts.at(-1)?.kind).toBe("success");
    });
  });
});
