import { useEffect, useMemo, useState } from "react";
import { Plus, RefreshCw, Save, Trash2, X } from "lucide-react";

import { api } from "@/lib/api";
import type { DependencyInput, SkillProfileInput } from "@/lib/types";
import { cn, errorMessage } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  Input,
  Spinner,
  Textarea,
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
  const addToast = useAppStore((s) => s.addToast);

  const pack = detail?.pack;
  const [category, setCategory] = useState("");
  const [kind, setKind] = useState("skill");
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [version, setVersion] = useState("");
  const [license, setLicense] = useState("");
  const [sourceUrl, setSourceUrl] = useState("");
  const [branch, setBranch] = useState("");
  const [subpath, setSubpath] = useState("");
  const [agents, setAgents] = useState<string[]>([]);
  const [models, setModels] = useState<string[]>([]);
  const [deps, setDeps] = useState<DependencyInput[]>([]);
  const [probing, setProbing] = useState(false);

  useEffect(() => {
    if (!open || !pack) return;
    setCategory(pack.category);
    setKind(pack.kind === "bundle" || pack.kind === "companion" ? "bundle" : "skill");
    setName(pack.name);
    setDescription(pack.description);
    setVersion(pack.version);
    setLicense(pack.license);
    setSourceUrl(
      pack.url ||
        (pack.repo ? (/^https?:\/\//i.test(pack.repo) ? pack.repo : `https://github.com/${pack.repo}`) : ""),
    );
    setBranch(pack.branch);
    setSubpath(pack.subpath);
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
    if (!category.trim() || !name.trim()) return;
    const input: SkillProfileInput = {
      slug: pack.slug,
      category: category.trim(),
      suitableAgents: agents,
      suitableModels: models,
      dependencies: deps
        .filter((dep) => dep.slug.trim())
        .map((dep) => ({ slug: dep.slug.trim(), kind: dep.kind, reason: dep.reason.trim() })),
      metadata: {
        kind,
        name: name.trim(),
        description: description.trim(),
        version: version.trim(),
        license: license.trim(),
        sourceUrl: sourceUrl.trim(),
        branch: branch.trim(),
        subpath: subpath.trim(),
      },
    };
    await updateSkillProfile(input);
  };

  const probeMetadata = async () => {
    if (!sourceUrl.trim() || probing) return;
    setProbing(true);
    try {
      const result = await api.probeSourceMetadata({
        url: sourceUrl.trim(),
        branch: branch.trim() || undefined,
        subpath: subpath.trim() || undefined,
      });
      setSourceUrl(result.url);
      setBranch(result.branch);
      setSubpath(result.subpath);
      if (result.description) setDescription(result.description);
      if (result.license) setLicense(result.license);
      addToast("success", "已从链接探查元数据", `${result.message}；请检查后点击「保存资料」。`);
    } catch (error) {
      addToast("error", "探查元数据失败", errorMessage(error));
    } finally {
      setProbing(false);
    }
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
        className="w-[min(94vw,720px)]"
        title={`编辑技能资料：${pack.name}`}
        description="元数据、官方链接、分类、适用标签与依赖保存后不会因扫描而丢失；可在下方手动填写，也可从 GitHub 链接探查基础元数据。"
      >
        <div className="max-h-[64vh] space-y-4 overflow-y-auto pr-1">
          <div className="grid gap-3 sm:grid-cols-3">
            <div>
              <label htmlFor="profile-name" className="mb-1.5 block text-xs font-medium">
                显示名称
              </label>
              <Input
                id="profile-name"
                value={name}
                onChange={(event) => setName(event.target.value)}
                maxLength={120}
                className="h-8 text-[13px]"
              />
            </div>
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
            <div>
              <label htmlFor="profile-kind" className="mb-1.5 block text-xs font-medium">
                类型
              </label>
              <select
                id="profile-kind"
                value={kind}
                onChange={(event) => setKind(event.target.value)}
                className="h-8 w-full rounded-lg border border-border bg-card px-2.5 text-[13px] text-foreground outline-none focus-visible:border-primary/60 focus-visible:ring-2 focus-visible:ring-ring/25"
              >
                <option value="skill">技能（单个 SKILL.md）</option>
                <option value="bundle">技能包（整合多个子技能）</option>
              </select>
              <div className="mt-1 text-[10.5px] leading-relaxed text-muted-foreground">
                保存后记为手动指定，重扫不再自动改判。
              </div>
            </div>
          </div>

          <div className="rounded-xl border border-border/75 bg-background/35 p-3">
            <div className="mb-2.5 flex flex-wrap items-center gap-2">
              <span className="text-xs font-semibold">官方元数据与来源</span>
              <Badge tone="outline">支持 GitHub 链接或普通官网链接</Badge>
            </div>
            <div className="space-y-3">
              <div>
                <label htmlFor="profile-source-url" className="mb-1.5 block text-xs font-medium">
                  官方链接
                </label>
                <div className="flex gap-2">
                  <Input
                    id="profile-source-url"
                    value={sourceUrl}
                    onChange={(event) => setSourceUrl(event.target.value)}
                    placeholder="https://github.com/owner/repo 或 https://github.com/owner/repo/tree/main/skills/foo"
                    className="h-8 font-mono text-xs"
                    spellCheck={false}
                  />
                  <Button
                    variant="outline"
                    size="sm"
                    className="h-8 shrink-0"
                    loading={probing}
                    disabled={!sourceUrl.trim() || probing}
                    onClick={() => void probeMetadata()}
                  >
                    {!probing && <RefreshCw className="size-3.5" aria-hidden="true" />}
                    从链接探查
                  </Button>
                </div>
                <div className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                  GitHub 仓库链接会拆分为 owner/repo，用于「检查更新」和 GitHub 安装；「从链接探查」会通过 GitHub API 读取仓库描述、许可协议与默认分支并填入下方字段。
                </div>
              </div>
              <div className="grid gap-3 sm:grid-cols-2">
                <div>
                  <label htmlFor="profile-branch" className="mb-1.5 block text-xs font-medium">
                    分支（可选）
                  </label>
                  <Input
                    id="profile-branch"
                    value={branch}
                    onChange={(event) => setBranch(event.target.value)}
                    placeholder="留空自动尝试 main / master"
                    className="h-8 font-mono text-xs"
                    spellCheck={false}
                  />
                </div>
                <div>
                  <label htmlFor="profile-subpath" className="mb-1.5 block text-xs font-medium">
                    子目录（可选）
                  </label>
                  <Input
                    id="profile-subpath"
                    value={subpath}
                    onChange={(event) => setSubpath(event.target.value)}
                    placeholder="例如 skills/my-skill"
                    className="h-8 font-mono text-xs"
                    spellCheck={false}
                  />
                </div>
              </div>
              <div>
                <label htmlFor="profile-description" className="mb-1.5 block text-xs font-medium">
                  官方描述
                </label>
                <Textarea
                  id="profile-description"
                  value={description}
                  onChange={(event) => setDescription(event.target.value)}
                  rows={3}
                  placeholder="技能的官方定位或原始描述，可留空"
                  className="text-[12.5px]"
                />
              </div>
              <div className="grid gap-3 sm:grid-cols-2">
                <div>
                  <label htmlFor="profile-version" className="mb-1.5 block text-xs font-medium">
                    版本
                  </label>
                  <Input
                    id="profile-version"
                    value={version}
                    onChange={(event) => setVersion(event.target.value)}
                    placeholder="例如 1.0.0"
                    className="h-8 font-mono text-xs"
                    maxLength={80}
                  />
                </div>
                <div>
                  <label htmlFor="profile-license" className="mb-1.5 block text-xs font-medium">
                    许可协议
                  </label>
                  <Input
                    id="profile-license"
                    value={license}
                    onChange={(event) => setLicense(event.target.value)}
                    placeholder="例如 MIT、Apache-2.0"
                    className="h-8 text-xs"
                    maxLength={120}
                  />
                </div>
              </div>
            </div>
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
          <Button loading={busy} disabled={!category.trim() || !name.trim()} onClick={() => void save()}>
            <Save className="size-3.5" aria-hidden="true" />
            保存资料
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
