import { describe, expect, it } from "vitest";

import { RISK_META, isRiskLevel, riskMeta, riskRank, severityMeta } from "./risk";

describe("risk metadata", () => {
  it("maps every risk level to a label and token classes", () => {
    for (const level of ["none", "low", "medium", "high", "critical"] as const) {
      const meta = riskMeta(level);
      expect(meta.label.length).toBeGreaterThan(0);
      expect(meta.bg).toContain("bg-risk-");
      expect(meta.text).toContain("text-risk-");
    }
  });

  it("falls back to none for unknown backend values", () => {
    expect(isRiskLevel("weird")).toBe(false);
    expect(riskMeta("weird")).toBe(RISK_META.none);
  });

  it("orders risk levels monotonically", () => {
    expect(riskRank("none")).toBeLessThan(riskRank("low"));
    expect(riskRank("low")).toBeLessThan(riskRank("medium"));
    expect(riskRank("medium")).toBeLessThan(riskRank("high"));
    expect(riskRank("high")).toBeLessThan(riskRank("critical"));
  });

  it("maps severities including unknown fallbacks", () => {
    expect(severityMeta("high")).toMatchObject({ label: "高危", risk: "high" });
    expect(severityMeta("unknown-sev")).toEqual({ label: "unknown-sev", risk: "none" });
  });
});
