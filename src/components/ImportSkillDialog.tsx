import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FileArchive, FolderOpen, PackagePlus } from "lucide-react";

import { isTauriRuntime } from "@/lib/api";
import { cn } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import { Button, Dialog, DialogContent, Input } from "./ui/primitives";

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

export default function ImportSkillDialog() {
  const open_ = useAppStore((s) => s.importOpen);
  const pending = useAppStore((s) => s.pending);
  const categories = useAppStore((s) => s.categories);
  const closeImport = useAppStore((s) => s.closeImport);
  const installSkill = useAppStore((s) => s.installSkill);

  const [kind, setKind] = useState<"folder" | "zip">("folder");
  const [path, setPath] = useState("");
  const [slug, setSlug] = useState("");
  const [category, setCategory] = useState("");

  useEffect(() => {
    if (open_) {
      setKind("folder");
      setPath("");
      setSlug("");
      setCategory("");
    }
  }, [open_]);

  if (!open_) return null;
  const busy = Boolean(pending[pendingKey("install")]);
  const categoryOptions = Array.from(
    new Set([...CATEGORY_CHOICES, ...categories.map((c) => c.name)]),
  );

  const pick = async () => {
    if (!isTauriRuntime()) return;
    try {
      const selected = await open(
        kind === "folder"
          ? { directory: true, multiple: false, title: "选择包含 SKILL.md 的技能文件夹" }
          : {
              directory: false,
              multiple: false,
              title: "选择技能 ZIP 压缩包",
              filters: [{ name: "ZIP 压缩包", extensions: ["zip"] }],
            },
      );
      if (typeof selected === "string" && selected) setPath(selected);
    } catch {
      // Cancelled or dialog unavailable; manual path input remains usable.
    }
  };

  const submit = async () => {
    if (!path.trim() || busy) return;
    const ok = await installSkill({
      kind,
      path: path.trim(),
      slug: slug.trim() || undefined,
      category: category.trim() || undefined,
    });
    if (ok) closeImport();
  };

  return (
    <Dialog open onOpenChange={(next) => !next && !busy && closeImport()}>
      <DialogContent
        className="w-[min(92vw,560px)]"
        title={
          <span className="flex items-center gap-2">
            <span className="grid size-7 place-items-center rounded-lg bg-accent text-accent-foreground">
              <PackagePlus className="size-4" aria-hidden="true" />
            </span>
            安装技能
          </span>
        }
        description="从本地文件夹或 ZIP 压缩包复制一个技能到 vault/_packs/<名称>，不会修改来源，也不会覆盖已有同名技能。"
      >
        <div className="space-y-4">
          <div>
            <div className="mb-1.5 text-xs font-medium">来源类型</div>
            <div className="grid grid-cols-2 gap-2" role="group" aria-label="来源类型">
              {(
                [
                  { value: "folder", label: "本地文件夹", icon: FolderOpen },
                  { value: "zip", label: "ZIP 压缩包", icon: FileArchive },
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
                      setPath("");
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
            <label htmlFor="import-path" className="mb-1.5 block text-xs font-medium">
              {kind === "folder" ? "文件夹路径" : "ZIP 文件路径"}
            </label>
            <div className="flex gap-2">
              <Input
                id="import-path"
                value={path}
                onChange={(event) => setPath(event.target.value)}
                placeholder={kind === "folder" ? "例如 D:\\Skills\\my-skill" : "例如 D:\\Downloads\\my-skill.zip"}
                className="h-9 font-mono text-xs"
                spellCheck={false}
              />
              {isTauriRuntime() && (
                <Button variant="outline" size="lg" onClick={() => void pick()}>
                  <FolderOpen className="size-4" aria-hidden="true" />
                  选择…
                </Button>
              )}
            </div>
            <div className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
              只需包含至少一个 SKILL.md；自动过滤 .git、node_modules、__MACOSX，ZIP 拒绝越界路径，最大 200 MB / 20,000 个文件。
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label htmlFor="import-slug" className="mb-1.5 block text-xs font-medium">
                目录名称（可选）
              </label>
              <Input
                id="import-slug"
                value={slug}
                onChange={(event) => setSlug(event.target.value)}
                placeholder="留空则用 SKILL.md 的 name"
                className="h-8 font-mono text-xs"
                maxLength={80}
                spellCheck={false}
              />
            </div>
            <div>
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

          <div className="rounded-xl border border-border/75 bg-muted/40 px-3.5 py-2.5 text-[11.5px] leading-relaxed text-muted-foreground">
            安装完成后会自动增量扫描并选中新技能。新安装的技能默认<strong className="font-medium text-foreground/85">没有中文概述</strong>，可在右侧概览中手动填写或复制 AI 补全提示词补全。
          </div>
        </div>

        <div className="mt-4 flex items-center justify-end gap-2 border-t border-border/70 pt-3">
          <Button variant="outline" disabled={busy} onClick={closeImport}>
            取消
          </Button>
          <Button loading={busy} disabled={!path.trim()} onClick={() => void submit()}>
            <PackagePlus className="size-3.5" aria-hidden="true" />
            安装技能
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
