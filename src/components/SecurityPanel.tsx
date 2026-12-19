import { useEffect, useState } from "react";
import {
  ChevronDown,
  Copy,
  FileCode2,
  Info,
  ShieldAlert,
  ShieldCheck,
  TerminalSquare,
} from "lucide-react";

import { buildSecurityReviewPrompt } from "@/lib/prompts";
import { RISK_META, RULE_LABELS, isRiskLevel, severityMeta } from "@/lib/risk";
import type { Finding, Severity } from "@/lib/types";
import { cn, formatBytes, formatNumber } from "@/lib/utils";
import { useAppStore } from "@/store/useAppStore";

import { Badge, Button, RiskBadge, SeverityBadge } from "./ui/primitives";

const PAGE_SIZE = 80;
const SEVERITY_KEYS: Severity[] = ["critical", "high", "medium", "low", "info"];

function FindingRow({ finding }: { finding: Finding }) {
  const meta = severityMeta(finding.severity);
  return (
    <div className="flex items-start gap-3 rounded-xl border border-border/75 bg-background/35 p-3.5">
      <div className="flex w-[52px] shrink-0 flex-col items-center gap-1">
        <SeverityBadge severity={finding.severity} />
      </div>
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="text-[13px] font-semibold text-foreground">{finding.title}</span>
          <Badge tone="outline" className="font-mono text-[10px]" title={RULE_LABELS[finding.ruleId] ?? finding.title}>
            {finding.ruleId}
          </Badge>
          <RiskBadge level={meta.risk} short className="h-[18px] px-1.5 text-[10px]" />
        </div>
        <div className="mt-1 break-all font-mono text-[11px] text-muted-foreground">
          {finding.filePath}
          <span className="text-primary/80">:{finding.line}</span>
        </div>
        {finding.excerpt && (
          <pre className="mt-2 max-h-[120px] overflow-auto whitespace-pre-wrap break-all rounded-lg border border-border/70 bg-muted/55 px-2.5 py-2 font-mono text-[11.5px] leading-relaxed text-foreground/85 selectable">
            {finding.excerpt}
          </pre>
        )}
      </div>
    </div>
  );
}

export default function SecurityPanel() {
  const detail = useAppStore((s) => s.detail);
  const copyText = useAppStore((s) => s.copyText);
  const [visibleScripts, setVisibleScripts] = useState(PAGE_SIZE);
  const packSlug = detail?.pack.slug ?? "";

  useEffect(() => {
    setVisibleScripts(PAGE_SIZE);
  }, [packSlug]);

  if (!detail) return null;
  const { pack, findings, scripts, findingCounts, findingTotal, scriptTotal } = detail;
  const level = isRiskLevel(pack.riskLevel) ? pack.riskLevel : "none";
  const meta = RISK_META[level];
  const clean = findingTotal === 0;
  const BannerIcon = clean ? ShieldCheck : ShieldAlert;

  return (
    <div className="h-full overflow-y-auto px-6 py-5">
      <div className="mx-auto w-full max-w-[1040px] space-y-4 pb-8">
        <section className="relative overflow-hidden rounded-2xl border border-border/85 bg-card p-5 pl-6 shadow-sm">
          <div className={cn("absolute inset-y-0 left-0 w-1.5", meta.dot)} aria-hidden="true" />
          <div className="flex flex-wrap items-start gap-4">
            <div className={cn("grid size-12 shrink-0 place-items-center rounded-2xl", meta.bg, meta.text)}>
              <BannerIcon className="size-6" aria-hidden="true" />
            </div>
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-[15px] font-semibold tracking-tight">启发式安全审计</h2>
                <RiskBadge level={level} />
                <Button
                  variant="outline"
                  size="sm"
                  className="ml-auto"
                  title="复制包含启发式发现（已脱敏）与脚本清单的复核提示词，粘贴给任意 AI 做二次判断；应用不会自动发送内容"
                  onClick={() =>
                    void copyText(buildSecurityReviewPrompt(detail), "已复制 AI 安全复核提示词")
                  }
                >
                  <Copy className="size-3.5" aria-hidden="true" />
                  复制 AI 安全复核提示词
                </Button>
                <span className="font-tabular text-xs text-muted-foreground">
                  综合评分 <strong className="font-semibold text-foreground">{pack.riskScore}</strong> / 100
                </span>
              </div>
              <p className="mt-1.5 text-[12.5px] leading-relaxed text-muted-foreground">
                {clean
                  ? "当前规则集未命中风险信号。仍需结合技能说明与脚本内容做人工判断。"
                  : `共发现 ${formatNumber(findingTotal)} 条需要关注的信号，覆盖 ${Object.values(findingCounts).filter((n) => n > 0).length} 个严重度级别。`}
              </p>
              <div className="mt-3 flex flex-wrap items-center gap-1.5">
                {SEVERITY_KEYS.filter((severity) => findingCounts[severity] > 0).map((severity) => (
                  <span
                    key={severity}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-border/70 bg-background/45 py-1 pl-1 pr-2"
                  >
                    <SeverityBadge severity={severity} />
                    <span className="font-tabular text-xs font-semibold">{findingCounts[severity]}</span>
                  </span>
                ))}
                {clean && (
                  <Badge tone="success" className="h-6 px-2 text-xs">
                    <ShieldCheck className="size-3.5" aria-hidden="true" />
                    0 条发现
                  </Badge>
                )}
                <span className="ml-auto text-[11px] text-muted-foreground">
                  {formatNumber(scriptTotal)} 个脚本 · {formatNumber(findings.length)} / {formatNumber(findingTotal)} 条已展示
                </span>
              </div>
            </div>
          </div>
          <div className="mt-4 flex items-start gap-2 rounded-xl border border-border/70 bg-muted/45 px-3.5 py-2.5 text-[11.5px] leading-relaxed text-muted-foreground">
            <Info className="mt-0.5 size-3.5 shrink-0 text-primary/75" aria-hidden="true" />
            <span>
              <strong className="font-medium text-foreground/85">启发式静态审计，非安全保证：</strong>
              仅基于离线规则对 SKILL.md、README 与脚本做文本匹配；SkillManager 不会执行任何技能脚本。规则可能误报或漏报，请以原始文件为准人工复核。
            </span>
          </div>
        </section>

        <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
          <div className="mb-3 flex flex-wrap items-center gap-2">
            <ShieldAlert className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">安全发现</h2>
            <Badge className="font-tabular">{formatNumber(findingTotal)}</Badge>
            {findings.length < findingTotal && (
              <span className="ml-auto text-[11px] text-muted-foreground">
                按严重度排序，仅展示前 {findings.length} 条
              </span>
            )}
          </div>
          {findings.length === 0 ? (
            <div className="flex flex-col items-center rounded-xl border border-dashed border-border bg-background/35 px-4 py-8 text-center">
              <ShieldCheck className="size-7 text-success" aria-hidden="true" />
              <div className="mt-2 text-[13px] font-semibold">未发现命中规则的信号</div>
              <div className="mt-1 max-w-md text-xs leading-relaxed text-muted-foreground">
                这表示规则库里没有匹配项，不代表技能内脚本已经被审核为安全；首次使用前仍建议快速浏览「脚本与权限」，必要时复制 AI 安全复核提示词做二次判断。
              </div>
            </div>
          ) : (
            <div className="space-y-2">
              {findings.map((finding, index) => (
                <FindingRow key={`${finding.ruleId}-${finding.filePath}-${finding.line}-${index}`} finding={finding} />
              ))}
              {detail.findingsTruncated && (
                <div className="rounded-lg bg-muted/50 px-3 py-2 text-center text-[11.5px] text-muted-foreground">
                  还有 {formatNumber(findingTotal - findings.length)} 条发现未在列表中展示，风险评分与计数已包含全部发现。
                </div>
              )}
            </div>
          )}
        </section>

        <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
          <div className="mb-1 flex flex-wrap items-center gap-2">
            <TerminalSquare className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">脚本与权限</h2>
            <Badge className="font-tabular">{formatNumber(scriptTotal)}</Badge>
            <span className="ml-auto text-[11px] text-muted-foreground">
              只读展示 · 应用不会执行任何技能脚本
            </span>
          </div>
          <p className="mb-3 text-xs leading-relaxed text-muted-foreground">
            「可执行」表示脚本带 shebang、属于系统可执行扩展名（.exe/.cmd/.bat/.ps1/.sh）或具备 Unix 可执行位；仅用于评估暴露面，应用不会运行它们。
          </p>

          {scripts.length === 0 ? (
            <div className="flex flex-col items-center rounded-xl border border-dashed border-border bg-background/35 px-4 py-8 text-center">
              <FileCode2 className="size-7 text-muted-foreground/55" aria-hidden="true" />
              <div className="mt-2 text-[13px] font-semibold">未发现脚本或可执行文件</div>
              <div className="mt-1 text-xs text-muted-foreground">
                包内只有文档与资源文件（SKILL.md、Markdown、图片等）。
              </div>
            </div>
          ) : (
            <div className="overflow-hidden rounded-xl border border-border/75">
              <div className="hidden grid-cols-[minmax(0,1fr)_64px_156px_74px_92px] items-center gap-2 border-b border-border/75 bg-muted/55 px-3 py-2 text-[10.5px] font-semibold uppercase tracking-wider text-muted-foreground md:grid">
                <span>文件路径</span>
                <span>类型</span>
                <span>可执行权限</span>
                <span className="text-right">大小</span>
                <span className="text-right">风险</span>
              </div>
              {scripts.slice(0, visibleScripts).map((script) => (
                <div
                  key={script.relPath}
                  className="grid grid-cols-1 gap-1.5 border-b border-border/60 px-3 py-2.5 last:border-0 odd:bg-background/25 md:grid-cols-[minmax(0,1fr)_64px_156px_74px_92px] md:items-center md:gap-2"
                >
                  <div className="min-w-0">
                    <div className="break-all font-mono text-[11.5px] leading-relaxed text-foreground/90">
                      {script.relPath}
                    </div>
                    {script.skillId && (
                      <div className="truncate font-mono text-[10px] text-muted-foreground">
                        {script.skillId}
                      </div>
                    )}
                  </div>
                  <div>
                    <Badge tone="outline" className="font-mono text-[10.5px]">
                      .{script.ext}
                    </Badge>
                  </div>
                  <div className="min-w-0">
                    <Badge tone={script.executable ? "warning" : "neutral"}>
                      {script.executable ? "可执行" : "不可执行"}
                    </Badge>
                    {script.shebang && (
                      <div className="mt-0.5 truncate font-mono text-[10px] text-muted-foreground" title={script.shebang}>
                        {script.shebang}
                      </div>
                    )}
                  </div>
                  <div className="font-tabular text-right text-[11.5px] text-muted-foreground">
                    {formatBytes(script.size)}
                  </div>
                  <div className="md:text-right">
                    {script.riskLevel === "none" ? (
                      <span className="text-[11px] text-muted-foreground/70">—</span>
                    ) : (
                      <RiskBadge level={script.riskLevel} short />
                    )}
                  </div>
                </div>
              ))}
              {scripts.length > visibleScripts && (
                <div className="border-t border-border/60 bg-muted/30 p-2 text-center">
                  <Button variant="ghost" size="sm" onClick={() => setVisibleScripts((n) => n + PAGE_SIZE)}>
                    <ChevronDown className="size-3.5" aria-hidden="true" />
                    显示更多（剩余 {scripts.length - visibleScripts} 个）
                  </Button>
                </div>
              )}
            </div>
          )}
          {detail.scriptsTruncated && (
            <div className="mt-2.5 text-[11.5px] text-muted-foreground">
              共 {formatNumber(scriptTotal)} 个脚本；接口按风险排序返回前 {formatNumber(scripts.length)} 个，其余未在列表展示。
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
