import { describe, expect, it } from "vitest";

import { commonSkillWrapper, displayRelPath } from "./skillTree";

describe("commonSkillWrapper / displayRelPath (V1.3.5 §20.1)", () => {
  it("strips a shared `skills` wrapper in front of direct sub-skills (Superpowers)", () => {
    const skills = [
      { relDir: "skills/brainstorming" },
      { relDir: "skills/writing-plans" },
      { relDir: "skills/test-driven-development" },
    ];
    const wrapper = commonSkillWrapper(skills);
    expect(wrapper).toBe("skills");
    expect(displayRelPath("skills/brainstorming", wrapper)).toBe("brainstorming");
  });

  it("strips only the shared wrapper and keeps the category level (Skills for Real Engineers)", () => {
    const skills = [
      { relDir: "skills/engineering/ask-matt" },
      { relDir: "skills/engineering/code-review" },
      { relDir: "skills/writing/blogging" },
    ];
    const wrapper = commonSkillWrapper(skills);
    expect(wrapper).toBe("skills");
    expect(displayRelPath("skills/engineering/ask-matt", wrapper)).toBe("engineering/ask-matt");
    expect(displayRelPath("skills/writing/blogging", wrapper)).toBe("writing/blogging");
  });

  it("does not strip when a sub-skill is only one level deep or prefixes differ", () => {
    expect(commonSkillWrapper([{ relDir: "skills" }, { relDir: "skills/nested" }])).toBe("");
    expect(
      commonSkillWrapper([{ relDir: "pack-a/one" }, { relDir: "pack-b/two" }]),
    ).toBe("");
    expect(displayRelPath("skills/one", "")).toBe("skills/one");
  });

  it("handles root skills and packs without nested skills", () => {
    expect(commonSkillWrapper([{ relDir: "." }])).toBe("");
    expect(commonSkillWrapper([])).toBe("");
    expect(displayRelPath(".", "skills")).toBe(".");
    // A root SKILL.md next to nested skills still allows stripping the nested wrapper.
    const mixed = [{ relDir: "." }, { relDir: "skills/one" }, { relDir: "skills/two" }];
    expect(commonSkillWrapper(mixed)).toBe("skills");
    expect(displayRelPath("skills/two", "skills")).toBe("two");
  });
});
