import { useEffect, useMemo, useState } from "react";
import { Plus, Save, Trash2, X } from "lucide-react";

import type { DependencyInput, SkillProfileInput } from "@/lib/types";
import { cn } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  Input,
  Spinner,
} from "./ui/primitives";

const FALLBACK_CATEGORIES = [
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

const AGENT_SUGGESTIONS = [
  "通用",
  "claude-code",
  "codex",
  "cursor",
  "gemini",
  "kimi",
  "workbuddy",
  "doubao",
  "agents",
  "dsh",
  "zcode",
];

const MODEL_SUGGESTIONS = ["通用", "claude", "gpt", "gemini", "deepseek", "qwen", "kimi"];

function TagEditor({
  label,
  value,
  suggestions,
  onChange,
}: {
  label: string;
  value: string[];
  suggestions: string[];
  onChange: (tags: string[]) => void;
}) {
  const [custom, setCustom] = useState("");
  const allSuggestions = useMemo(
    () => Array.from(new Set([...suggestions, ...value])),
    [suggestions, value],
  );

  const toggle = (tag: string) => {
    onChange(value.includes(tag) ? value.filter((t) => t !== tag) : [...value, tag]);
  };

  const addCustom = () => {
    const tag = custom.trim();
    if (!tag) return;
    if (!value.includes(tag)) onChange([...value, tag].slice(0, 12));
    setCustom("");
  };

  return (
    <div>
      <div className="mb-1.5 text-xs font-medium text-foreground">{label}</div>
      <div className="flex flex-wrap gap-1.5">
        {allSuggestions.map((tag) => {
          const active = value.includes(tag);
          return (
            <button
              key={tag}
              type="button"
              aria-pressed={active}
              onClick={() => toggle(tag)}
              className={cn(
                "inline-flex h-6 items-center gap-1 rounded-full border px-2 text-[11.5px] font-medium outline-none transition focus-visible:ring-2 focus-visible:ring-ring/60",
                active
                  ? "border-primary/50 bg-primary text-primary-foreground"
                  : "border-border/80 bg-card text-muted-foreground hover:border-input hover:text-foreground",
              )}
            >
              {tag}
              {active && <X className="size-2.5" aria-hidden="true" />}
            </button>
          );
        })}
      </div>
      <div className="mt-2 flex gap-1.5">
        <Input
          value={custom}
          onChange={(event) => setCustom(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              addCustom();
            }
          }}
          placeholder="添加自定义标签后回车…"
          aria-label={`添加${label}`}
          className="h-7 text-xs"
          maxLength={40}
        />
        <Button variant="outline" size="sm" disabled={!custom.trim()} onClick={addCustom}>
          <Plus className="size-3.5" aria-hidden="true" />
          添加
        </Button>
      </div>
    </div>
  );
}

export function EditProfileDialog() {
  const open = useAppStore((s) => s.editProfileOpen);
  const detail = useAppStore((s) => s.detail);
  const packs = useAppStore((s) => s.packs);
  const categories = useAppStore((s) => s.categories);
  const pending = useAppStore((s) => s.pending);
  const closeEditProfile = useAppStore((s) => s.closeEditProfile);
  const updateSkillProfile = useAppStore((s) => s.updateSkillProfile);

  const pack = detail?.pack;
  const [category, setCategory] = useState("");
  const [agents, setAgents] = useState<string[]>([]);
  const [models, setModels] = useState<string[]>([]);
  const [deps, setDeps] = useState<DependencyInput[]>([]);

  useEffect(() => {
    if (!open || !pack) return;
    setCategory(pack.category);
    setAgents(pack.suitableAgents);
    setModels(pack.suitableModels);
    setDeps(
      (detail?.dependencies ?? []).map((dep) => ({
        slug: dep.slug,
        kind: dep.kind,
        reason: dep.reason,
      })),
    );
  }, [open, pack, detail?.dependencies]);

  if (!open || !detail || !pack) return null;

  const busy = Boolean(pending[pendingKey("profile", pack.slug)]);
  const categoryOptions = Array.from(
    new Set([...FALLBACK_CATEGORIES, ...categories.map((c) => c.name), category].filter(Boolean)),
  );
  const targetOptions = Array.from(
    new Set([
      ...packs.map((p) => p.slug).filter((slug) => slug !== pack.slug),
      ...deps.map((d) => d.slug).filter((slug) => slug && slug !== pack.slug),
    ]),
  ).sort((a, b) => a.localeCompare(b));

  const save = async () => {
    if (!category.trim()) return;
    const input: SkillProfileInput = {
      slug: pack.slug,
      category: category.trim(),
      suitableAgents: agents,
      suitableModels: models,
      dependencies: deps
        .filter((dep) => dep.slug.trim())
        .map((dep) => ({ slug: dep.slug.trim(), kind: dep.kind, reason: dep.reason.trim() })),
    };
    await updateSkillProfile(input);
  };

  const addDep = () => {
    const used = new Set(deps.map((d) => d.slug));
    const candidate = targetOptions.find((slug) => !used.has(slug)) ?? targetOptions[0] ?? "";
    if (!candidate) return;
    setDeps([...deps, { slug: candidate, kind: "hard", reason: "" }]);
  };

  const updateDep = (index: number, patch: Partial<DependencyInput>) => {
    setDeps((rows) => rows.map((row, i) => (i === index ? { ...row, ...patch } : row)));
  };

  return (
    <Dialog open onOpenChange={(next) => !next && !busy && closeEditProfile()}>
      <DialogContent
        className="w-[min(94vw,680px)]"
        title={`编辑技能资料：${pack.name}`}
        description="分类、适用标签与技能依赖保存后标记为手动维护，后续扫描不会覆盖。"
      >
        <div className="max-h-[62vh] space-y-4 overflow-y-auto pr-1">
          <div>
            <label htmlFor="profile-category" className="mb-1.5 block text-xs font-medium">
              分类
            </label>
            <select
              id="profile-category"
              value={category}
              onChange={(event) => setCategory(event.target.value)}
              className="h-8 w-full rounded-lg border border-border bg-card px-2.5 text-[13px] text-foreground outline-none focus-visible:border-primary/60 focus-visible:ring-2 focus-visible:ring-ring/25"
            >
              {categoryOptions.map((name) => (
                <option key={name} value={name}>
                  {name}
                </option>
              ))}
            </select>
          </div>

          <TagEditor label="适用智能体" value={agents} suggestions={AGENT_SUGGESTIONS} onChange={setAgents} />
          <TagEditor label="适用模型" value={models} suggestions={MODEL_SUGGESTIONS} onChange={setModels} />

          <div>
            <div className="mb-1.5 flex items-center gap-2">
              <span className="text-xs font-medium">技能依赖</span>
              <Badge tone="outline">仅限技能库内已有技能</Badge>
              <Button
                variant="outline"
                size="sm"
                className="ml-auto h-7"
                disabled={targetOptions.length === 0}
                onClick={addDep}
              >
                <Plus className="size-3.5" aria-hidden="true" />
                添加依赖
              </Button>
            </div>
            {deps.length === 0 ? (
              <div className="rounded-lg border border-dashed border-border bg-background/35 px-3 py-2.5 text-xs text-muted-foreground">
                暂无依赖。挂载本技能时硬依赖会自动一起挂载；软依赖仅作提示。
              </div>
            ) : (
              <div className="space-y-2">
                {deps.map((dep, index) => (
                  <div
                    key={index}
                    className="grid gap-2 rounded-xl border border-border/75 bg-background/35 p-2.5 sm:grid-cols-[minmax(0,1.2fr)_84px_minmax(0,1fr)_32px]"
                  >
                    <select
                      aria-label={`依赖 ${index + 1} 目标技能`}
                      value={dep.slug}
                      onChange={(event) => updateDep(index, { slug: event.target.value })}
                      className="h-8 min-w-0 rounded-lg border border-border bg-card px-2 text-xs text-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring/25"
                    >
                      {targetOptions.map((slug) => (
                        <option key={slug} value={slug}>
                          {slug}
                        </option>
                      ))}
                    </select>
                    <select
                      aria-label={`依赖 ${index + 1} 类型`}
                      value={dep.kind}
                      onChange={(event) => updateDep(index, { kind: event.target.value })}
                      className="h-8 rounded-lg border border-border bg-card px-2 text-xs text-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring/25"
                    >
                      <option value="hard">硬依赖</option>
                      <option value="soft">软依赖</option>
                    </select>
                    <Input
                      value={dep.reason}
                      onChange={(event) => updateDep(index, { reason: event.target.value })}
                      placeholder="原因（可选）"
                      aria-label={`依赖 ${index + 1} 原因`}
                      className="h-8 text-xs"
                      maxLength={200}
                    />
                    <Button
                      variant="ghost"
                      size="iconSm"
                      aria-label={`删除依赖 ${dep.slug}`}
                      onClick={() => setDeps((rows) => rows.filter((_, i) => i !== index))}
                      className="text-muted-foreground hover:text-destructive"
                    >
                      <Trash2 className="size-3.5" aria-hidden="true" />
                    </Button>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>

        <div className="mt-4 flex items-center justify-end gap-2 border-t border-border/70 pt-3">
          {busy && <Spinner className="size-4" />}
          <Button variant="outline" disabled={busy} onClick={closeEditProfile}>
            取消
          </Button>
          <Button loading={busy} disabled={!category.trim()} onClick={() => void save()}>
            <Save className="size-3.5" aria-hidden="true" />
            保存资料
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
