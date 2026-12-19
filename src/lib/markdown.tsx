import { Fragment, type ReactNode } from "react";

type ListItem = { text: string; children: string[] };

export type MarkdownBlock =
  | { type: "heading"; level: number; text: string }
  | { type: "paragraph"; text: string }
  | { type: "code"; lang: string; code: string }
  | { type: "list"; ordered: boolean; items: ListItem[] }
  | { type: "quote"; text: string }
  | { type: "table"; headers: string[]; rows: string[][] }
  | { type: "hr" };

function isTableSeparator(line: string): boolean {
  return /^\s*\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?\s*$/.test(line);
}

function splitTableRow(line: string): string[] {
  const trimmed = line.trim().replace(/^\|/, "").replace(/\|$/, "");
  return trimmed.split("|").map((cell) => cell.trim());
}

function isBlockStart(line: string): boolean {
  return (
    /^\s{0,3}(#{1,6})\s+/.test(line) ||
    /^\s{0,3}(```|~~~)/.test(line) ||
    /^\s{0,3}>\s?/.test(line) ||
    /^\s{0,3}([-*_]\s*){3,}$/.test(line) ||
    /^\s{0,3}([-*+]|\d+[.)])\s+/.test(line) ||
    line.trimStart().startsWith("|")
  );
}

export function parseMarkdown(source: string): MarkdownBlock[] {
  const lines = source.replace(/\r\n?/g, "\n").split("\n");
  const blocks: MarkdownBlock[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i += 1;
      continue;
    }

    const fence = line.match(/^\s{0,3}(```+|~~~+)\s*([\w+-]*)\s*$/);
    if (fence) {
      const marker = fence[1][0];
      const lang = fence[2] ?? "";
      const code: string[] = [];
      i += 1;
      while (i < lines.length && !new RegExp(`^\\s{0,3}${marker === "`" ? "```" : "~~~"}`).test(lines[i])) {
        code.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) i += 1;
      blocks.push({ type: "code", lang, code: code.join("\n") });
      continue;
    }

    const heading = line.match(/^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$/);
    if (heading) {
      blocks.push({ type: "heading", level: heading[1].length, text: heading[2].trim() });
      i += 1;
      continue;
    }

    if (/^\s{0,3}([-*_]\s*){3,}$/.test(line)) {
      blocks.push({ type: "hr" });
      i += 1;
      continue;
    }

    if (/^\s{0,3}>\s?/.test(line)) {
      const quote: string[] = [];
      while (i < lines.length && /^\s{0,3}>\s?/.test(lines[i])) {
        quote.push(lines[i].replace(/^\s{0,3}>\s?/, ""));
        i += 1;
      }
      blocks.push({ type: "quote", text: quote.join("\n") });
      continue;
    }

    if (line.includes("|") && i + 1 < lines.length && isTableSeparator(lines[i + 1])) {
      const headers = splitTableRow(line);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].includes("|") && lines[i].trim()) {
        rows.push(splitTableRow(lines[i]));
        i += 1;
      }
      blocks.push({ type: "table", headers, rows });
      continue;
    }

    const listMatch = line.match(/^(\s*)([-*+]|\d+[.)])\s+(.*)$/);
    if (listMatch) {
      const ordered = /\d/.test(listMatch[2]);
      const items: ListItem[] = [];
      while (i < lines.length) {
        const current = lines[i];
        const match = current.match(/^(\s*)([-*+]|\d+[.)])\s+(.*)$/);
        if (!match) break;
        const isOrdered = /\d/.test(match[2]);
        const indent = match[1].replace(/\t/g, "  ").length;
        if (indent >= 2 && items.length > 0) {
          items[items.length - 1].children.push(match[3]);
          i += 1;
          continue;
        }
        if (isOrdered !== ordered) break;
        items.push({ text: match[3], children: [] });
        i += 1;
      }
      blocks.push({ type: "list", ordered, items });
      continue;
    }

    const paragraph: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() &&
      !isBlockStart(lines[i]) &&
      !(lines[i].includes("|") && i + 1 < lines.length && isTableSeparator(lines[i + 1]))
    ) {
      paragraph.push(lines[i].trim());
      i += 1;
    }
    if (paragraph.length) {
      blocks.push({ type: "paragraph", text: paragraph.join("\n") });
    } else {
      // Defensive: always make progress on unrecognized lines.
      blocks.push({ type: "paragraph", text: lines[i].trim() });
      i += 1;
    }
  }
  return blocks;
}

const INLINE_RE =
  /(!?)\[([^\]]+)\]\(([^)\s]+)(?:\s+"[^"]*")?\)|(`+)([^`]+?)\4|\*\*([^*]+?)\*\*|__([^_]+?)__|~~([^~]+?)~~|\*([^*\n]+?)\*|_([^_\n]+?)_|<(https?:\/\/[^>\s]+)>/g;

function isSafeUrl(url: string): boolean {
  return /^https?:\/\//i.test(url.trim());
}

export function renderInline(
  text: string,
  onOpenExternal?: (url: string) => void,
  keyPrefix = "i",
): ReactNode[] {
  const nodes: ReactNode[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  const regex = new RegExp(INLINE_RE.source, "g");
  let key = 0;
  while ((match = regex.exec(text)) !== null) {
    if (match.index > lastIndex) {
      nodes.push(text.slice(lastIndex, match.index));
    }
    const makeKey = `${keyPrefix}-${key++}`;
    if (match[3] !== undefined) {
      const isImage = match[1] === "!";
      const label = match[2];
      const url = match[3];
      if (isImage) {
        nodes.push(
          <span key={makeKey} className="inline-flex items-center gap-1 rounded bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">
            图片：{label}
          </span>,
        );
      } else if (isSafeUrl(url)) {
        nodes.push(
          <a
            key={makeKey}
            href={url}
            target="_blank"
            rel="noreferrer noopener"
            className="font-medium text-primary underline decoration-primary/30 underline-offset-2 transition-colors hover:decoration-primary"
            onClick={(event) => {
              if (onOpenExternal) {
                event.preventDefault();
                onOpenExternal(url);
              }
            }}
          >
            {renderInline(label, onOpenExternal, makeKey)}
          </a>,
        );
      } else {
        nodes.push(<Fragment key={makeKey}>{label}</Fragment>);
      }
    } else if (match[5] !== undefined) {
      nodes.push(
        <code
          key={makeKey}
          className="rounded-[5px] border border-border/70 bg-muted px-1.5 py-0.5 font-mono text-[0.85em] text-foreground"
        >
          {match[5]}
        </code>,
      );
    } else if (match[6] !== undefined || match[7] !== undefined) {
      const inner = match[6] ?? match[7];
      nodes.push(
        <strong key={makeKey} className="font-semibold text-foreground">
          {renderInline(inner, onOpenExternal, makeKey)}
        </strong>,
      );
    } else if (match[8] !== undefined) {
      nodes.push(
        <del key={makeKey} className="text-muted-foreground">
          {renderInline(match[8], onOpenExternal, makeKey)}
        </del>,
      );
    } else if (match[9] !== undefined || match[10] !== undefined) {
      const inner = match[9] ?? match[10];
      nodes.push(
        <em key={makeKey} className="italic">
          {renderInline(inner, onOpenExternal, makeKey)}
        </em>,
      );
    } else if (match[11] !== undefined) {
      const url = match[11];
      nodes.push(
        <a
          key={makeKey}
          href={url}
          target="_blank"
          rel="noreferrer noopener"
          className="font-medium text-primary underline decoration-primary/30 underline-offset-2 hover:decoration-primary"
          onClick={(event) => {
            if (onOpenExternal) {
              event.preventDefault();
              onOpenExternal(url);
            }
          }}
        >
          {url}
        </a>,
      );
    }
    lastIndex = match.index + match[0].length;
  }
  if (lastIndex < text.length) nodes.push(text.slice(lastIndex));
  return nodes;
}

function renderLines(text: string, onOpenExternal: ((url: string) => void) | undefined, keyPrefix: string): ReactNode[] {
  const parts = text.split("\n");
  const nodes: ReactNode[] = [];
  parts.forEach((part, index) => {
    if (index > 0) nodes.push(<br key={`${keyPrefix}-br-${index}`} />);
    nodes.push(...renderInline(part, onOpenExternal, `${keyPrefix}-${index}`));
  });
  return nodes;
}

const HEADING_CLASSES: Record<number, string> = {
  1: "mt-1 mb-4 border-b border-border/70 pb-3 text-[22px] font-semibold tracking-tight text-foreground",
  2: "mt-7 mb-3 text-[17px] font-semibold tracking-tight text-foreground",
  3: "mt-5 mb-2 text-[15px] font-semibold text-foreground",
  4: "mt-4 mb-2 text-sm font-semibold text-foreground",
  5: "mt-3 mb-1.5 text-sm font-semibold text-muted-foreground",
  6: "mt-3 mb-1.5 text-xs font-semibold uppercase tracking-wide text-muted-foreground",
};

export function MarkdownView({
  source,
  onOpenExternal,
}: {
  source: string;
  onOpenExternal?: (url: string) => void;
}) {
  const blocks = parseMarkdown(source);
  return (
    <div className="skill-markdown text-[13.5px] leading-[1.75] text-foreground/90">
      {blocks.map((block, index) => {
        const key = `b-${index}`;
        switch (block.type) {
          case "heading": {
            const level = Math.min(6, Math.max(1, block.level));
            const Tag = `h${level}` as "h1" | "h2" | "h3" | "h4" | "h5" | "h6";
            return (
              <Tag key={key} className={HEADING_CLASSES[level]}>
                {renderInline(block.text, onOpenExternal, key)}
              </Tag>
            );
          }
          case "paragraph":
            return (
              <p key={key} className="my-2.5 whitespace-pre-wrap break-words">
                {renderLines(block.text, onOpenExternal, key)}
              </p>
            );
          case "code":
            return (
              <figure key={key} className="my-4 overflow-hidden rounded-lg border border-border/80 bg-[#121816] shadow-sm">
                <figcaption className="flex items-center justify-between border-b border-white/10 px-3 py-1.5 font-mono text-[10.5px] uppercase tracking-wider text-white/50">
                  <span>{block.lang || "text"}</span>
                  <span>{block.code.split("\n").length} 行</span>
                </figcaption>
                <pre className="max-h-[420px] overflow-auto px-3.5 py-3 font-mono text-[12px] leading-relaxed text-[#dbe7e1]">
                  <code>{block.code}</code>
                </pre>
              </figure>
            );
          case "quote":
            return (
              <blockquote
                key={key}
                className="my-4 rounded-r-lg border-l-[3px] border-primary/70 bg-accent/50 px-4 py-2.5 text-[13px] text-foreground/85"
              >
                {renderLines(block.text, onOpenExternal, key)}
              </blockquote>
            );
          case "hr":
            return <hr key={key} className="my-6 border-border/70" />;
          case "list": {
            const ListTag = block.ordered ? "ol" : "ul";
            return (
              <ListTag
                key={key}
                className={`my-3 space-y-1.5 pl-5 ${block.ordered ? "list-decimal" : "list-disc"} marker:text-primary/80`}
              >
                {block.items.map((item, itemIndex) => (
                  <li key={`${key}-${itemIndex}`} className="pl-1">
                    {renderLines(item.text, onOpenExternal, `${key}-${itemIndex}`)}
                    {item.children.length > 0 && (
                      <ul className="mt-1.5 list-[circle] space-y-1 pl-5 marker:text-muted-foreground">
                        {item.children.map((child, childIndex) => (
                          <li key={childIndex}>{renderLines(child, onOpenExternal, `${key}-${itemIndex}-${childIndex}`)}</li>
                        ))}
                      </ul>
                    )}
                  </li>
                ))}
              </ListTag>
            );
          }
          case "table":
            return (
              <div key={key} className="my-4 overflow-x-auto rounded-lg border border-border/80">
                <table className="w-full border-collapse text-left text-[12.5px]">
                  <thead className="bg-muted/70">
                    <tr>
                      {block.headers.map((header, hIndex) => (
                        <th key={hIndex} className="border-b border-border/80 px-3 py-2 font-semibold text-foreground">
                          {renderInline(header, onOpenExternal, `${key}-h-${hIndex}`)}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {block.rows.map((row, rIndex) => (
                      <tr key={rIndex} className="border-b border-border/50 last:border-0">
                        {block.headers.map((_, cIndex) => (
                          <td key={cIndex} className="px-3 py-2 align-top text-foreground/85">
                            {renderInline(row[cIndex] ?? "", onOpenExternal, `${key}-${rIndex}-${cIndex}`)}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );
          default:
            return null;
        }
      })}
    </div>
  );
}
