import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { AlertCircle, ArrowRight, FolderOpen, ShieldCheck } from "lucide-react";

import { isTauriRuntime } from "@/lib/api";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import { BrandMark } from "./BrandMark";
import { Button, Input } from "./ui/primitives";

export function Onboarding() {
  const workspace = useAppStore((s) => s.workspace);
  const pending = useAppStore((s) => s.pending);
  const setWorkspace = useAppStore((s) => s.setWorkspace);
  const [path, setPath] = useState("");
  const busy = Boolean(pending[pendingKey("workspace")]);

  const pickDirectory = async () => {
    if (!isTauriRuntime()) return;
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "选择包含 vault/_packs 的技能库目录",
      });
      if (typeof selected === "string" && selected) setPath(selected);
    } catch {
      // User cancelled or dialog unavailable; manual input remains usable.
    }
  };

  const submit = async () => {
    if (!path.trim() || busy) return;
    await setWorkspace(path.trim());
  };

  return (
    <div className="bg-paper-glow flex min-h-0 flex-1 items-center justify-center overflow-auto p-8">
      <div className="w-full max-w-[620px] animate-slide-up">
        <div className="mb-6 flex items-center gap-3">
          <BrandMark className="size-10 rounded-xl [&_svg]:size-5" />
          <div>
            <div className="text-lg font-semibold tracking-tight">连接你的技能库</div>
            <div className="text-[13px] text-muted-foreground">
              SkillManager 只读取本地目录，不上传、不修改技能文件本体。
            </div>
          </div>
        </div>

        <div className="rounded-2xl border border-border bg-card p-6 shadow-xl shadow-black/[0.04]">
          {workspace?.error && (
            <div
              role="alert"
              className="mb-4 flex items-start gap-2 rounded-xl border border-destructive/25 bg-risk-high-bg px-3.5 py-2.5 text-[12.5px] leading-relaxed text-risk-high"
            >
              <AlertCircle className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
              <span>{workspace.error}</span>
            </div>
          )}

          <label htmlFor="workspace-path" className="mb-1.5 block text-xs font-medium text-foreground">
            技能库目录（Workspace）
          </label>
          <div className="flex gap-2">
            <div className="relative min-w-0 flex-1">
              <FolderOpen
                className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground"
                aria-hidden="true"
              />
              <Input
                id="workspace-path"
                value={path}
                onChange={(event) => setPath(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") void submit();
                }}
                placeholder="例如 C:\Users\you\SkillManager"
                className="h-9 pl-9 font-mono text-xs"
                spellCheck={false}
                autoFocus
              />
            </div>
            {isTauriRuntime() && (
              <Button variant="outline" size="lg" onClick={() => void pickDirectory()}>
                <FolderOpen className="size-4" aria-hidden="true" />
                选择目录…
              </Button>
            )}
            <Button size="lg" loading={busy} disabled={!path.trim()} onClick={() => void submit()}>
              使用此目录
              <ArrowRight className="size-4" aria-hidden="true" />
            </Button>
          </div>

          <div className="mt-5 rounded-xl border border-border/80 bg-muted/45 p-3.5">
            <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
              目录结构约定
            </div>
            <pre className="m-0 overflow-x-auto font-mono text-[11.5px] leading-relaxed text-foreground/85">
{`<workspace>/
  vault/
    _packs/<slug>/…/SKILL.md   ← 顶层「技能」目录，内部为「子技能」
  SkillManager_V*/              ← 可选：旧版 JSON 元数据（只读导入）`}
            </pre>
          </div>

          <div className="mt-4 flex items-start gap-2 text-xs leading-relaxed text-muted-foreground">
            <ShieldCheck className="mt-0.5 size-4 shrink-0 text-primary" aria-hidden="true" />
            <span>
              默认会自动检测 <code className="rounded bg-muted px-1 font-mono text-[11px]">%USERPROFILE%\SkillManager</code>
              ；也可用环境变量 <code className="rounded bg-muted px-1 font-mono text-[11px]">SKILLMANAGER_HOME</code> 指定。
              首次连接会只读导入旧版中文概述，并按新分类体系自动整理；数据库、设置与 WebView 数据都保存在应用所在目录的 data/ 中，不写入用户目录。
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}
