import type { SkillSummary } from "./types";

/**
 * Returns the wrapper directory shared by every non-root sub-skill (e.g. `skills` for
 * `skills/brainstorming` and `skills/engineering/ask-matt`), or "" when there is none.
 * Display-only: relDir, mount units and references keep using the full path (V1.3.5 §20.1).
 */
export function commonSkillWrapper(skills: Pick<SkillSummary, "relDir">[]): string {
  const nested = skills
    .map((skill) =>
      skill.relDir && skill.relDir !== "." ? skill.relDir.split("/").filter(Boolean) : [],
    )
    .filter((segments) => segments.length > 0);
  if (nested.length === 0) return "";
  // Every nested skill must live at least two levels deep and share the same first directory.
  if (nested.some((segments) => segments.length < 2)) return "";
  const first = nested[0][0];
  return nested.every((segments) => segments[0] === first) ? first : "";
}

/** relDir with the shared wrapper directory stripped for display (V1.3.5 §20.1). */
export function displayRelPath(relDir: string, wrapper: string): string {
  if (!relDir || relDir === ".") return relDir;
  if (!wrapper) return relDir;
  const prefix = `${wrapper}/`;
  return relDir.startsWith(prefix) ? relDir.slice(prefix.length) : relDir;
}
