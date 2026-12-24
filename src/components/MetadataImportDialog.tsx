import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Braces, CheckCircle2, Copy, FileJson, Search, Upload, XCircle } from "lucide-react";

import { api, isTauriRuntime } from "@/lib/api";
import { buildMetadataBatchPrompt, sourceLinkForPack } from "@/lib/prompts";
import type { MetadataImportResult, PackListItem } from "@/lib/types";
import { cn, errorMessage } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import { Badge, Button, Checkbox, Dialog, DialogContent, Input, Textarea } from "./ui/primitives";

const SAMPLE_JSON = `[
  {
    "slug": "my-skill",
    "kind": "skill",
    "name": "My Skill",
    "summary": "150–250 字的中文概述，说明解决什么问题、适合什么场景与明显限制。",
    "description": "官方定位或原始描述（可选）",
    "version": "1.0.0",
    "license": "MIT",
    "category": "软件开发",
    "suitableAgents": ["claude-code", "codex"],
    "suitableModels": ["通用", "claude"],
    "dependencies": [{ "slug": "docx", "kind": "soft", "reason": "可选导出 Word" }],
    "sourceUrl": "https://github.com/owner/repo",
    "branch": "main",
    "subpath": ""
  },
  {
    "slug": "my-skills-collection",
    "kind": "bundle",
    "name": "My Skills Collection",
    "summary": "面向整包的中文概述：主题与覆盖范围、3–8 个代表性子技能、适合谁整包安装。",
    "category": "综合合集",
    "sourceUrl": "https://github.com/owner/skills"
  }
]`;

export default function MetadataImportDialog() {
  const open_ = useAppStore((s) => s.metadataOpen);
  const pending = useAppStore((s) => s.pending);
  const closeMetadataImport = useAppStore((s) => s.closeMetadataImport);
  const importMetadata = useAppStore((s) => s.importMetadata);
  const copyText = useAppStore((s) => s.copyText);
  const addToast = useAppStore((s) => s.addToast);

  const [json, setJson] = useState("");
  const [result, setResult] = useState<MetadataImportResult | null>(null);
  const [loadingFile, setLoadingFile] = useState(false);
  const [allPacks, setAllPacks] = useState<PackListItem[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [filter, setFilter] = useState("");
  const [rewriteExisting, setRewriteExisting] = useState(false);

  useEffect(() => {
    if (!open_) return;
    setJson("");
    setResult(null);
    setLoadingFile(false);
    setFilter("");
    setRewriteExisting(false);
    setLoadError(null);
    setAllPacks(null);
    setChecked(new Set());
    let cancelled = false;
    const initialSelection = useAppStore.getState().selection;
    (async () => {
      try {
        const res = await api.listPacks({ query: "", filter: "all", category: null, agentIds: [] });
        if (cancelled) return;
        setAllPacks(res.items);
        const slugs = new Set(res.items.map((item) => item.slug));
        const preselect = initialSelection.filter((slug) => slugs.has(slug));
        setChecked(new Set(preselect.length > 0 ? preselect : res.items.map((item) => item.slug)));
      } catch (error) {
        if (cancelled) return;
        setAllPacks([]);
        setLoadError(errorMessage(error));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [open_]);

  const packs = useMemo(() => allPacks ?? [], [allPacks]);
  const missingSummary = useMemo(() => packs.filter((item) => !item.summary.trim()), [packs]);
  const missingSource = useMemo(() => packs.filter((item) => !sourceLinkForPack(item)), [packs]);
  const incomplete = useMemo(
    () =>
      packs.filter(
        (item) =>
          !item.summary.trim() ||
          !sourceLinkForPack(item) ||
          !item.description.trim() ||
          !item.version.trim() ||
          !item.license.trim(),
      ),
    [packs],
  );
  const filteredPacks = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return packs;
    return packs.filter((item) =>
      `${item.slug} ${item.name} ${item.summary} ${item.repo}`.toLowerCase().includes(q),
    );
  }, [packs, filter]);
  const selectedPacks = useMemo(() => packs.filter((item) => checked.has(item.slug)), [packs, checked]);
  const prompt = useMemo(() => {
    if (selectedPacks.length === 0) return "";
    return buildMetadataBatchPrompt(packs, {
      selectedSlugs: selectedPacks.map((item) => item.slug),
      rewriteExisting,
    });
  }, [packs, selectedPacks, rewriteExisting]);

  if (!open_) return null;
  const busy = Boolean(pending[pendingKey("metadataImport")]);

  const toggleOne = (slug: string) =>
    setChecked((prev) => {
      const next = new Set(prev);
      if (next.has(slug)) next.delete(slug);
      else next.add(slug);
      return next;
    });
  const selectMany = (items: PackListItem[]) => setChecked(new Set(items.map((item) => item.slug)));
  const selectAll = () => setChecked(new Set(packs.map((item) => item.slug)));
  const clearAll = () => setChecked(new Set());

  const loadFile = async () => {
    if (!isTauriRuntime() || loadingFile) return;
    setLoadingFile(true);
    try {
      const selected = await open({
        directory: false,
        multiple: false,
        title: "选择 AI 生成的元数据 JSON 文件",
        filters: [{ name: "JSON 元数据", extensions: ["json"] }],
      });
      if (typeof selected === "string" && selected) {
        const text = await api.readMetadataFile(selected);
        setJson(text);
        setResult(null);
        addToast("success", "已读取 JSON 文件", "请检查内容后点击「导入元数据」。");
      }
    } catch (error) {
      addToast("error", "读取 JSON 文件失败", errorMessage(error));
    } finally {
      setLoadingFile(false);
    }
  };

  const submit = async () => {
    if (!json.trim() || busy) return;
    const next = await importMetadata(json);
    if (next) setResult(next);
  };

  return (
    <Dialog open onOpenChange={(next) => !next && !busy && closeMetadataImport()}>
      <DialogContent
        className="w-[min(96vw,860px)]"
        title={
          <span className="flex items-center gap-2">
            <span className="grid size-7 place-items-center rounded-lg bg-accent text-accent-foreground">
              <Braces className="size-4" aria-hidden="true" />
            </span>
            批量导入元数据
          </span>
        }
        description={'粘贴 AI 按提示词生成的 JSON，或读取 .json 文件；可以是单个对象、对象数组或 {"skills":[...]}。只更新你给出的字段，没给的保持原样；未知 slug 或无效条目会单独列出。'}
      >
        <div className="space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              disabled={!prompt}
              onClick={() =>
                void copyText(prompt, `已复制 AI 元数据提示词（${selectedPacks.length} 个条目）`)
              }
            >
              <Copy className="size-3.5" aria-hidden="true" />
              复制 AI 元数据提示词
            </Button>
            {isTauriRuntime() && (
              <Button variant="outline" size="sm" loading={loadingFile} onClick={() => void loadFile()}>
                <FileJson className="size-3.5" aria-hidden="true" />
                选择 JSON 文件…
              </Button>
            )}
            <span className="ml-auto text-[11px] text-muted-foreground">
              已选 {selectedPacks.length} / {packs.length} 个条目 · 提示词只包含勾选的条目
            </span>
          </div>

          <div className="rounded-xl border border-border/75 bg-background/35 p-3">
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="mr-1 text-xs font-semibold">选择要更新的条目</span>
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="h-6 px-2 text-[11px]"
                onClick={selectAll}
              >
                全选
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="h-6 px-2 text-[11px]"
                onClick={clearAll}
              >
                清空
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="h-6 px-2 text-[11px]"
                disabled={missingSummary.length === 0}
                onClick={() => selectMany(missingSummary)}
              >
                缺概述 ({missingSummary.length})
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="h-6 px-2 text-[11px]"
                disabled={missingSource.length === 0}
                onClick={() => selectMany(missingSource)}
              >
                缺来源 ({missingSource.length})
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="h-6 px-2 text-[11px]"
                disabled={incomplete.length === 0}
                onClick={() => selectMany(incomplete)}
              >
                信息不全 ({incomplete.length})
              </Button>
              <label className="ml-auto flex cursor-pointer items-center gap-1.5 text-[11.5px] text-foreground">
                <Checkbox
                  checked={rewriteExisting}
                  onCheckedChange={(value) => setRewriteExisting(value === true)}
                  aria-label="重写已有内容"
                />
                重写已有内容（覆盖已填写的概述等）
              </label>
            </div>
            <div className="relative mt-2">
              <Search
                className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground"
                aria-hidden="true"
              />
              <Input
                value={filter}
                onChange={(event) => setFilter(event.target.value)}
                placeholder="筛选条目名称或 slug…"
                aria-label="筛选要更新元数据的条目"
                className="h-7 pl-8 text-xs"
                spellCheck={false}
              />
            </div>
            {loadError ? (
              <div className="mt-2 py-2 text-[11.5px] text-risk-high">读取已安装条目失败：{loadError}</div>
            ) : allPacks === null ? (
              <div className="mt-2 py-3 text-center text-[11.5px] text-muted-foreground">正在读取已安装条目…</div>
            ) : filteredPacks.length === 0 ? (
              <div className="mt-2 py-3 text-center text-[11.5px] text-muted-foreground">没有匹配的条目。</div>
            ) : (
              <div
                className="mt-2 max-h-[148px] space-y-0.5 overflow-y-auto pr-1"
                role="group"
                aria-label="要更新元数据的条目"
              >
                {filteredPacks.map((item) => {
                  const isChecked = checked.has(item.slug);
                  const noSummary = !item.summary.trim();
                  const noSource = !sourceLinkForPack(item);
                  const link = sourceLinkForPack(item);
                  return (
                    <label
                      key={item.slug}
                      className={cn(
                        "flex cursor-pointer items-center gap-2 rounded-md px-1.5 py-1 text-[12px] transition-colors hover:bg-muted/50",
                        isChecked && "bg-accent/35",
                      )}
                    >
                      <Checkbox
                        checked={isChecked}
                        onCheckedChange={() => toggleOne(item.slug)}
                        aria-label={`选择 ${item.name}`}
                      />
                      <span className="min-w-0 flex-1 truncate">
                        <span className="font-medium">{item.name}</span>
                        <span className="ml-1.5 font-mono text-[10.5px] text-muted-foreground">{item.slug}</span>
                      </span>
                      {noSummary && (
                        <Badge tone="warning" className="h-[18px] shrink-0 px-1.5 text-[10px]">
                          缺概述
                        </Badge>
                      )}
                      {noSource && (
                        <Badge tone="neutral" className="h-[18px] shrink-0 px-1.5 text-[10px]">
                          缺来源
                        </Badge>
                      )}
                      <span
                        className="hidden max-w-[220px] truncate font-mono text-[10px] text-muted-foreground/80 md:block"
                        title={link || "未登记来源"}
                      >
                        {link || "未登记来源"}
                      </span>
                    </label>
                  );
                })}
              </div>
            )}
            <div className="mt-1.5 text-[10.5px] leading-relaxed text-muted-foreground">
              缺概述＝还没有中文概述（新装的技能默认如此）；缺来源＝没有登记仓库或官网链接；信息不全＝缺概述、来源、官方描述、版本或许可中的任意一项。提示词会为勾选的每个条目附上仓库链接和缺失标注；不勾「重写已有内容」时只补缺失字段，不改动已填写的内容。
            </div>
          </div>

          <details className="rounded-xl border border-border/75 bg-background/35 px-3 py-2 text-[11.5px] text-muted-foreground">
            <summary className="cursor-pointer select-none font-medium text-foreground/80">
              查看提示词模板（复制给任意 AI 使用，应用不会自动上传技能内容）
            </summary>
            <pre className="mt-2 max-h-40 overflow-auto whitespace-pre-wrap rounded-lg bg-card/70 px-2.5 py-2 font-mono text-[10.5px] leading-relaxed text-muted-foreground selectable">
              {prompt || "请先在上面勾选至少一个要更新的条目。"}
            </pre>
          </details>

          <div>
            <label htmlFor="metadata-json" className="mb-1.5 block text-xs font-medium">
              AI 生成的元数据 JSON
            </label>
            <Textarea
              id="metadata-json"
              value={json}
              onChange={(event) => {
                setJson(event.target.value);
                setResult(null);
              }}
              rows={8}
              placeholder={SAMPLE_JSON}
              className="font-mono text-xs leading-relaxed"
              spellCheck={false}
            />
            <div className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
              可用字段：slug（必填，目录名）、kind（skill=技能 / bundle=技能包，省略时按 SKILL.md 数量自动判定）、name、summary、description、version、license、category、suitableAgents、suitableModels、dependencies、sourceUrl（GitHub 仓库链接或 /tree/分支/子目录 链接）、branch、subpath。完整提示词和示例见仓库 README。
            </div>
          </div>

          {result && (
            <div className="space-y-2 rounded-xl border border-border/75 bg-background/45 p-3 text-[12px] leading-relaxed">
              <div className="flex flex-wrap items-center gap-2">
                <CheckCircle2 className="size-4 text-success" aria-hidden="true" />
                <span className="font-medium">已更新 {result.succeeded.length} 个技能</span>
                {result.succeeded.length > 0 && (
                  <span className="break-all font-mono text-[11px] text-muted-foreground">
                    {result.succeeded.join("、")}
                  </span>
                )}
              </div>
              {result.failed.length > 0 && (
                <div className="space-y-1 rounded-lg border border-destructive/25 bg-risk-high-bg/40 p-2.5">
                  <div className="flex items-center gap-1.5 font-medium text-risk-high">
                    <XCircle className="size-3.5" aria-hidden="true" />
                    {result.failed.length} 个条目失败（其它条目已正常导入）
                  </div>
                  {result.failed.map((item, index) => (
                    <div key={`${item.slug}-${index}`} className="break-all text-[11.5px] text-risk-high">
                      {item.slug}：{item.error.message}
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>

        <div className="mt-4 flex items-center justify-end gap-2 border-t border-border/70 pt-3">
          <Button variant="outline" disabled={busy} onClick={closeMetadataImport}>
            取消
          </Button>
          <Button loading={busy} disabled={!json.trim()} onClick={() => void submit()}>
            <Upload className="size-3.5" aria-hidden="true" />
            导入元数据
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
