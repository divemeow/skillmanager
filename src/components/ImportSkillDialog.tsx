import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FileArchive, FolderOpen, Github, PackagePlus } from "lucide-react";

import { isTauriRuntime } from "@/lib/api";
import type { InstallBatchResult, InstallInput } from "@/lib/types";
import { cn } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import { Button, Dialog, DialogContent, Input, Textarea } from "./ui/primitives";

const CATEGORY_CHOICES = [
  "文档办公",
  "科研学术",
  "软件开发",
  "前端设计",
  "图表可视化",
  "视频媒体",
  "浏览器自动化",
  "搜索调研",
  "写作内容",
  "营销增长",
  "云与安全",
  "效率方法",
  "综合合集",
];

type ImportKind = "folder" | "zip" | "github";

function cleanPath(raw: string): string {
  return raw.trim().replace(/^["']+|["']+$/g, "").trim();
}

function parseSources(kind: ImportKind, text: string): string[] {
  const parts =
    kind === "github"
      ? text.split(/[\s,，;；]+/)
      : kind === "zip"
        ? text.split(/\r?\n/)
        : [text];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const part of parts) {
    const value = cleanPath(part);
    if (!value || seen.has(value)) continue;
    seen.add(value);
    out.push(value);
  }
  return out;
}

export default function ImportSkillDialog() {
  const open_ = useAppStore((s) => s.importOpen);
  const pending = useAppStore((s) => s.pending);
  const categories = useAppStore((s) => s.categories);
  const closeImport = useAppStore((s) => s.closeImport);
  const installSkill = useAppStore((s) => s.installSkill);
  const installSkills = useAppStore((s) => s.installSkills);
  const startInstallJobs = useAppStore((s) => s.startInstallJobs);

  const [kind, setKind] = useState<ImportKind>("folder");
  const [text, setText] = useState("");
  const [slug, setSlug] = useState("");
  const [category, setCategory] = useState("");
  const [result, setResult] = useState<InstallBatchResult | null>(null);

  useEffect(() => {
    if (open_) {
      setKind("folder");
      setText("");
      setSlug("");
      setCategory("");
      setResult(null);
    }
  }, [open_]);

  const sources = useMemo(() => parseSources(kind, text), [kind, text]);
  if (!open_) return null;
  const busy = Boolean(pending[pendingKey("install")]);
  const categoryOptions = Array.from(
    new Set([...CATEGORY_CHOICES, ...categories.map((c) => c.name)]),
  );
  const isBatch = sources.length > 1;

  const pick = async () => {
    if (!isTauriRuntime()) return;
    try {
      const selected =
        kind === "folder"
          ? await open({
              directory: true,
              multiple: false,
              title: "选择包含 SKILL.md 的技能文件夹",
            })
          : await open({
              directory: false,
              multiple: true,
              title: "选择技能 ZIP 压缩包（可多选）",
              filters: [{ name: "ZIP 压缩包", extensions: ["zip"] }],
            });
      if (Array.isArray(selected)) setText(selected.join("\n"));
      else if (typeof selected === "string" && selected) setText(selected);
    } catch {
      // Cancelled or dialog unavailable; manual path input remains usable.
    }
  };

  const submit = async () => {
    if (sources.length === 0 || busy) return;
    setResult(null);
    const categoryValue = category.trim() || undefined;
    if (kind === "github") {
      const inputs: InstallInput[] = sources.map((path) => ({
        kind,
        path,
        slug: sources.length === 1 ? slug.trim() || undefined : undefined,
        category: categoryValue,
      }));
      const started = await startInstallJobs(inputs);
      if (started) closeImport();
      return;
    }
    if (sources.length === 1) {
      const ok = await installSkill({
        kind,
        path: sources[0],
        slug: slug.trim() || undefined,
        category: categoryValue,
      });
      if (ok) closeImport();
      return;
    }
    const inputs: InstallInput[] = sources.map((path) => ({
      kind,
      path,
      category: categoryValue,
    }));
    const batch = await installSkills(inputs);
    if (!batch) return;
    setResult(batch);
    if (batch.failed.length === 0 && batch.succeeded.length > 0) closeImport();
  };

  const pathLabel =
    kind === "folder"
      ? "文件夹路径"
      : kind === "zip"
        ? "ZIP 文件路径（可多选，每行一个）"
        : "GitHub 仓库链接（每行一个）";
  const placeholder =
    kind === "folder"
      ? "例如 D:\\Skills\\my-skill"
      : kind === "zip"
        ? "例如 D:\\Downloads\\skill-a.zip\nD:\\Downloads\\skill-b.zip"
        : "例如 https://github.com/owner/repo\nhttps://github.com/owner/repo/tree/main/skills/my-skill";
  const helper =
    kind === "folder"
      ? "只需包含至少一个 SKILL.md；自动过滤 .git、node_modules、__MACOSX，最大 200 MB / 20,000 个文件。"
      : kind === "zip"
        ? "支持一次选择多个 ZIP；每个包自动过滤 .git、node_modules、__MACOSX，拒绝越界路径，最大 200 MB / 20,000 个文件。"
        : "每行一个 GitHub 仓库链接，支持 /tree/<分支>/<子目录> 与指向 SKILL.md 的 /blob/ 链接。提交后作为后台任务下载安装，可关闭窗口继续操作，在顶栏「后台任务」查看进度、取消或重试；无法解析的仓库会给出明确提示与手动安装指引。";

  return (
    <Dialog open onOpenChange={(next) => !next && !busy && closeImport()}>
      <DialogContent
        className="w-[min(94vw,620px)]"
        title={
          <span className="flex items-center gap-2">
            <span className="grid size-7 place-items-center rounded-lg bg-accent text-accent-foreground">
              <PackagePlus className="size-4" aria-hidden="true" />
            </span>
            安装技能
          </span>
        }
        description="从本地文件夹、一个或多个 ZIP 压缩包、或 GitHub 仓库链接安装技能到 vault/_packs/<名称>，不会修改来源，也不会覆盖已有同名技能。"
      >
        <div className="space-y-4">
          <div>
            <div className="mb-1.5 text-xs font-medium">来源类型</div>
            <div className="grid grid-cols-3 gap-2" role="group" aria-label="来源类型">
              {(
                [
                  { value: "folder", label: "本地文件夹", icon: FolderOpen },
                  { value: "zip", label: "ZIP 压缩包", icon: FileArchive },
                  { value: "github", label: "GitHub 链接", icon: Github },
                ] as const
              ).map((option) => {
                const active = kind === option.value;
                return (
                  <button
                    key={option.value}
                    type="button"
                    aria-pressed={active}
                    onClick={() => {
                      setKind(option.value);
                      setText("");
                      setSlug("");
                      setResult(null);
                    }}
                    className={cn(
                      "flex h-9 items-center justify-center gap-1.5 rounded-lg border text-[12.5px] font-medium outline-none transition focus-visible:ring-2 focus-visible:ring-ring/60",
                      active
                        ? "border-primary/50 bg-accent text-accent-foreground"
                        : "border-border/80 bg-card text-muted-foreground hover:border-input hover:text-foreground",
                    )}
                  >
                    <option.icon className="size-3.5" aria-hidden="true" />
                    {option.label}
                  </button>
                );
              })}
            </div>
          </div>

          <div>
            <div className="mb-1.5 flex items-center justify-between gap-2">
              <label htmlFor="import-path" className="text-xs font-medium">
                {pathLabel}
              </label>
              {isTauriRuntime() && kind !== "github" && (
                <Button variant="outline" size="sm" className="h-7" onClick={() => void pick()}>
                  <FolderOpen className="size-3.5" aria-hidden="true" />
                  选择…
                </Button>
              )}
            </div>
            {kind === "folder" ? (
              <Input
                id="import-path"
                value={text}
                onChange={(event) => setText(event.target.value)}
                placeholder={placeholder}
                className="h-9 font-mono text-xs"
                spellCheck={false}
              />
            ) : (
              <Textarea
                id="import-path"
                value={text}
                onChange={(event) => setText(event.target.value)}
                placeholder={placeholder}
                rows={kind === "zip" ? 4 : 3}
                className="font-mono text-xs leading-relaxed"
                spellCheck={false}
              />
            )}
            <div className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">{helper}</div>
          </div>

          <div className="grid gap-3 sm:grid-cols-2">
            {!isBatch && (
              <div>
                <label htmlFor="import-slug" className="mb-1.5 block text-xs font-medium">
                  目录名称（可选）
                </label>
                <Input
                  id="import-slug"
                  value={slug}
                  onChange={(event) => setSlug(event.target.value)}
                  placeholder={
                    kind === "github"
                      ? "留空则用 SKILL.md 的 name 或仓库名"
                      : "留空则用 SKILL.md 的 name"
                  }
                  className="h-8 font-mono text-xs"
                  maxLength={80}
                  spellCheck={false}
                />
              </div>
            )}
            <div className={cn(isBatch && "sm:col-span-2")}>
              <label htmlFor="import-category" className="mb-1.5 block text-xs font-medium">
                分类（可选）
              </label>
              <select
                id="import-category"
                value={category}
                onChange={(event) => setCategory(event.target.value)}
                className="h-8 w-full rounded-lg border border-border bg-card px-2.5 text-[12.5px] text-foreground outline-none focus-visible:border-primary/60 focus-visible:ring-2 focus-visible:ring-ring/25"
              >
                <option value="">自动分类</option>
                {categoryOptions.map((name) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
              </select>
            </div>
          </div>

          {isBatch && (
            <div className="rounded-xl border border-border/75 bg-muted/40 px-3.5 py-2 text-[11.5px] leading-relaxed text-muted-foreground">
              已识别 {sources.length} 个来源，将按顺序逐个安装；目录名自动取 SKILL.md 的 name、ZIP 文件名或仓库/子目录名，同名冲突或无效来源会单独失败，不影响其它技能。
            </div>
          )}

          {result && (
            <div className="space-y-1.5 rounded-xl border border-border/75 bg-background/45 p-3 text-[11.5px] leading-relaxed">
              {result.succeeded.length > 0 && (
                <div className="text-success">
                  已安装 {result.succeeded.length} 个：
                  {result.succeeded
                    .map((item) => `${item.slug}（${item.kind === "skill" ? "技能" : "技能包"}）`)
                    .join("、")}
                </div>
              )}
              {result.failed.map((item, index) => (
                <div key={`${item.source}-${index}`} className="break-all text-risk-high">
                  失败：{item.source} — {item.error.message}
                </div>
              ))}
            </div>
          )}

          <div className="rounded-xl border border-border/75 bg-muted/40 px-3.5 py-2.5 text-[11.5px] leading-relaxed text-muted-foreground">
            安装完成后会自动增量扫描并选中新技能，并按 SKILL.md 数量判定类型：只有一个 SKILL.md → 技能；整合多个 SKILL.md 的合集仓库 → 技能包（整包由一个总开关挂载）。GitHub 链接以后台任务执行，可在顶栏「后台任务」查看进度、取消或重试；SkillManager 只检测依赖，不会自动安装任何依赖。元数据/官方链接可能为空，可在右侧「编辑资料与依赖」手动填写（含类型修正），或通过顶栏「批量元数据」导入 AI 生成的 JSON。
          </div>
        </div>

        <div className="mt-4 flex items-center justify-end gap-2 border-t border-border/70 pt-3">
          <Button variant="outline" disabled={busy} onClick={closeImport}>
            取消
          </Button>
          <Button loading={busy} disabled={sources.length === 0} onClick={() => void submit()}>
            <PackagePlus className="size-3.5" aria-hidden="true" />
            {kind === "github"
              ? isBatch
                ? `后台安装 ${sources.length} 个`
                : "后台安装"
              : isBatch
                ? `安装 ${sources.length} 个技能`
                : "安装技能"}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
