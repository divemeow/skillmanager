import type { RiskLevel, Severity } from "./types";

export interface RiskMeta {
  label: string;
  short: string;
  text: string;
  bg: string;
  dot: string;
}

export const RISK_META: Record<RiskLevel, RiskMeta> = {
  none: {
    label: "未发现风险",
    short: "干净",
    text: "text-risk-none",
    bg: "bg-risk-none-bg",
    dot: "bg-risk-none",
  },
  low: {
    label: "低风险提示",
    short: "低",
    text: "text-risk-low",
    bg: "bg-risk-low-bg",
    dot: "bg-risk-low",
  },
  medium: {
    label: "中风险",
    short: "中",
    text: "text-risk-medium",
    bg: "bg-risk-medium-bg",
    dot: "bg-risk-medium",
  },
  high: {
    label: "高风险",
    short: "高",
    text: "text-risk-high",
    bg: "bg-risk-high-bg",
    dot: "bg-risk-high",
  },
  critical: {
    label: "严重风险",
    short: "严重",
    text: "text-risk-critical",
    bg: "bg-risk-critical-bg",
    dot: "bg-risk-critical",
  },
};

export const SEVERITY_META: Record<Severity, { label: string; risk: RiskLevel }> = {
  critical: { label: "严重", risk: "critical" },
  high: { label: "高危", risk: "high" },
  medium: { label: "中危", risk: "medium" },
  low: { label: "低危", risk: "low" },
  info: { label: "提示", risk: "none" },
};

export function riskRank(level: RiskLevel): number {
  return { none: 0, low: 1, medium: 2, high: 3, critical: 4 }[level] ?? 0;
}

export function isRiskLevel(level: string): level is RiskLevel {
  return level === "none" || level === "low" || level === "medium" || level === "high" || level === "critical";
}

export function riskMeta(level: string): RiskMeta {
  return RISK_META[isRiskLevel(level) ? level : "none"];
}

export function severityMeta(severity: string): { label: string; risk: RiskLevel } {
  if (severity in SEVERITY_META) return SEVERITY_META[severity as Severity];
  return { label: severity, risk: "none" };
}

export const RULE_LABELS: Record<string, string> = {
  SHELL_PIPE_EXEC: "远程内容管道执行",
  DYNAMIC_EXEC: "动态代码执行",
  DESTRUCTIVE_FS: "破坏性文件操作",
  SECRET_LITERAL: "疑似硬编码密钥",
  CREDENTIAL_ACCESS: "敏感凭据/配置访问",
  PROMPT_OVERRIDE: "指令覆盖/越权话术",
  OBFUSCATED_PAYLOAD: "混淆载荷迹象",
  NETWORK_EGRESS: "外部网络访问",
};
