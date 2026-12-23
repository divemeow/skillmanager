import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Braces, CheckCircle2, Copy, FileJson, Upload, XCircle } from "lucide-react";

import { api, isTauriRuntime } from "@/lib/api";
import { buildMetadataBatchPrompt } from "@/lib/prompts";
import type { MetadataImportResult } from "@/lib/types";
import { errorMessage } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import { Button, Dialog, DialogContent, Textarea } from "./ui/primitives";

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
  const packs = useAppStore((s) => s.packs);
  const selection = useAppStore((s) => s.selection);
  const pending = useAppStore((s) => s.pending);
  const closeMetadataImport = useAppStore((s) => s.closeMetadataImport);
  const importMetadata = useAppStore((s) => s.importMetadata);
  const copyText = useAppStore((s) => s.copyText);
  const addToast = useAppStore((s) => s.addToast);

  const [json, setJson] = useState("");
  const [result, setResult] = useState<MetadataImportResult | null>(null);
  const [loadingFile, setLoadingFile] = useState(false);

  const prompt = useMemo(() => buildMetadataBatchPrompt(packs, selection), [packs, selection]);

  useEffect(() => {
    if (open_) {
      setJson("");
      setResult(null);
      setLoadingFile(false);
    }
  }, [open_]);

  if (!open_) return null;
  const busy = Boolean(pending[pendingKey("metadataImport")]);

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
        className="w-[min(94vw,780px)]"
        title={
          <span className="flex items-center gap-2">
            <span className="grid size-7 place-items-center rounded-lg bg-accent text-accent-foreground">
              <Braces className="size-4" aria-hidden="true" />
            </span>
            批量导入元数据
          </span>
        }
        description={'粘贴 AI 按提示词生成的 JSON，或读取 .json 文件；支持单个对象、对象数组或 {"skills":[...]}。只更新提供的字段，未提供的字段保持不变，未知 slug 或无效条目会单独列出。'}
      >
        <div className="space-y-3.5">
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="outline" size="sm" onClick={() => void copyText(prompt, "已复制 AI 元数据提示词")}>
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
              {selection.length > 0
                ? `提示词已聚焦左侧选中的 ${selection.length} 个技能`
                : `提示词会附带当前 ${packs.length} 个已安装技能的 slug 列表`}
            </span>
          </div>

          <details className="rounded-xl border border-border/75 bg-background/35 px-3 py-2 text-[11.5px] text-muted-foreground">
            <summary className="cursor-pointer select-none font-medium text-foreground/80">
              查看提示词模板（复制给任意 AI 使用，应用不会自动上传技能内容）
            </summary>
            <pre className="mt-2 max-h-40 overflow-auto whitespace-pre-wrap rounded-lg bg-card/70 px-2.5 py-2 font-mono text-[10.5px] leading-relaxed text-muted-foreground selectable">
              {prompt}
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
              rows={11}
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
