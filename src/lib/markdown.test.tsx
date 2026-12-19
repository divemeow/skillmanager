import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { MarkdownView, parseMarkdown } from "./markdown";

describe("parseMarkdown", () => {
  it("parses headings, paragraphs, code fences, lists, quotes, tables and hr", () => {
    const source = [
      "# Title",
      "",
      "Hello **world** with `code`.",
      "",
      "```bash",
      "echo hi",
      "```",
      "",
      "- one",
      "  - nested",
      "- two",
      "",
      "1. first",
      "2. second",
      "",
      "> quoted line",
      "",
      "| A | B |",
      "| --- | --- |",
      "| 1 | 2 |",
      "",
      "---",
    ].join("\n");
    const blocks = parseMarkdown(source);
    expect(blocks.map((b) => b.type)).toEqual([
      "heading",
      "paragraph",
      "code",
      "list",
      "list",
      "quote",
      "table",
      "hr",
    ]);
    const unordered = blocks[3];
    expect(unordered.type === "list" && unordered.items[0].children).toEqual(["nested"]);
    const ordered = blocks[4];
    expect(ordered.type === "list" && ordered.ordered).toBe(true);
    const table = blocks[6];
    expect(table.type === "table" && table.headers).toEqual(["A", "B"]);
  });

  it("does not treat headings inside fenced code as headings", () => {
    const blocks = parseMarkdown("```md\n# not a heading\n```\n# Real");
    expect(blocks[0].type).toBe("code");
    expect(blocks[1]).toMatchObject({ type: "heading", text: "Real" });
  });
});

describe("MarkdownView safety", () => {
  it("never renders raw HTML or script elements", () => {
    const { container } = render(
      <MarkdownView source={'Hello <script>window.__pwned = true</script> <img src=x onerror="alert(1)">'} />,
    );
    expect(container.querySelector("script")).toBeNull();
    expect(container.querySelector("img")).toBeNull();
    expect(container.textContent).toContain("<script>");
  });

  it("renders image syntax as text label and does not load remote images", () => {
    const { container } = render(
      <MarkdownView source={"![diagram](https://example.com/diagram.png)"} />,
    );
    expect(container.querySelector("img")).toBeNull();
    expect(screen.getByText(/图片：diagram/)).toBeInTheDocument();
  });

  it("rejects javascript: links but keeps safe https links", () => {
    const onOpen = vi.fn();
    render(
      <MarkdownView
        source={"[bad](javascript:alert(1)) and [good](https://example.com/docs)"}
        onOpenExternal={onOpen}
      />,
    );
    expect(screen.queryByRole("link", { name: "bad" })).toBeNull();
    const good = screen.getByRole("link", { name: "good" });
    expect(good).toHaveAttribute("href", "https://example.com/docs");
    fireEvent.click(good);
    expect(onOpen).toHaveBeenCalledWith("https://example.com/docs");
  });

  it("renders nested bold/italic/code inline formatting", () => {
    render(<MarkdownView source={"**bold and `code`** ~~gone~~ *italic*"} />);
    expect(screen.getByText("bold and").closest("strong")).not.toBeNull();
    expect(screen.getByText("code").tagName).toBe("CODE");
    expect(screen.getByText("gone").tagName).toBe("DEL");
    expect(screen.getByText("italic").tagName).toBe("EM");
  });
});
