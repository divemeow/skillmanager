import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import { chromium } from "playwright-core";

// Real-app E2E (V1.1): copies the built .exe into an isolated install directory,
// launches it with NO data-dir override so the default `<exe_dir>/data` layout is
// verified, points the 8 agent targets at isolated directories (never the developer's
// real agent dirs), and drives the WebView2 UI through CDP.

const args = process.argv.slice(2);
const getArg = (name, fallback) => {
  const index = args.indexOf(`--${name}`);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
};
const hasFlag = (name) => args.includes(`--${name}`);
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const waitUntil = async (predicate, timeoutMs, label) => {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    if (await predicate()) return;
    await sleep(150);
  }
  throw new Error(`等待条件超时：${label}`);
};

const sourceExe = path.resolve(process.cwd(), getArg("exe", "src-tauri/target/release/skillmanager.exe"));
const sourceDll = path.join(path.dirname(sourceExe), "WebView2Loader.dll");
const cdpPort = Number.parseInt(getArg("cdp-port", "9333"), 10);
const workspace = path.resolve(process.cwd(), getArg("workspace", process.env.SKILLMANAGER_HOME || process.cwd()));
const screenshot = path.resolve(process.cwd(), getArg("screenshot", "docs/screenshots/app.png"));
const keepData = hasFlag("keep-data");
const timeoutMs = Number.parseInt(getArg("timeout", "150000"), 10);

if (!fs.existsSync(sourceExe)) {
  console.error(`找不到可执行文件：${sourceExe}（先运行 npm run tauri build）`);
  process.exit(1);
}
if (!fs.existsSync(path.join(workspace, "vault", "_packs"))) {
  console.error(`workspace 不包含 vault/_packs：${workspace}`);
  process.exit(1);
}

const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "sm-e2e-"));
const appDir = path.join(tempRoot, "app");
const dataDir = path.join(appDir, "data");
const agentsRoot = path.join(tempRoot, "agents");
const traceFile = path.join(tempRoot, "startup.jsonl");
fs.mkdirSync(dataDir, { recursive: true });
fs.mkdirSync(agentsRoot, { recursive: true });

const AGENT_IDS = ["agents", "dsh", "doubao", "workbuddy", "claude", "codex", "zcode", "kimi"];
const AGENT_LABELS = ["通用 .agents", "dsh", "豆包", "WorkBuddy", "Claude Code", "Codex", "ZCode", "Kimi"];
const agentRoot = (id) => path.join(agentsRoot, id, "skills");
for (const id of AGENT_IDS) {
  fs.mkdirSync(agentRoot(id), { recursive: true });
}

// Isolated agent fixtures: Codex built-in skills (.system) + a same-name Claude directory skill.
const builtinDir = path.join(agentRoot("codex"), ".system");
for (const name of ["imagegen", "skill-creator", "skill-installer"]) {
  const dir = path.join(builtinDir, name);
  fs.mkdirSync(dir, { recursive: true });
  if (name === "skill-creator") {
    // Identical content to the library's skill-creator: must be detected as builtin_identical.
    fs.copyFileSync(path.join(workspace, "vault", "_packs", "skill-creator", "SKILL.md"), path.join(dir, "SKILL.md"));
  } else {
    fs.writeFileSync(
      path.join(dir, "SKILL.md"),
      `---\nname: ${name}\ndescription: Codex built-in ${name} (read-only fixture)\nversion: 1.0.0\n---\n\n# ${name}\n\n## 只读说明\n\n这是 Codex 内置技能 fixture，SkillManager 只能只读查看，不能修改。\n`,
    );
  }
}
const claudeExistingDocx = path.join(agentRoot("claude"), "docx");
fs.mkdirSync(claudeExistingDocx, { recursive: true });
fs.writeFileSync(path.join(claudeExistingDocx, "keep-marker.txt"), "user-owned docx directory\n");
fs.writeFileSync(
  path.join(claudeExistingDocx, "SKILL.md"),
  "---\nname: docx\ndescription: existing user docx skill with different content\n---\n\n# existing docx\n",
);

fs.writeFileSync(
  path.join(dataDir, "agents.json"),
  JSON.stringify(
    AGENT_IDS.map((id, index) => ({
      id,
      label: AGENT_LABELS[index],
      path: agentRoot(id),
    })),
    null,
    2,
  ),
);

// Copy the built exe (+ dynamic loader when present) into the isolated install directory.
fs.copyFileSync(sourceExe, path.join(appDir, "skillmanager.exe"));
if (fs.existsSync(sourceDll)) {
  fs.copyFileSync(sourceDll, path.join(appDir, "WebView2Loader.dll"));
}
const exe = path.join(appDir, "skillmanager.exe");

let child;
let browser;
let exitCode = 0;

async function waitForCdp(port, timeout) {
  const started = Date.now();
  while (Date.now() - started < timeout) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`);
      if (response.ok) {
        const targets = await response.json();
        if (targets.some((t) => t.type === "page")) return;
      }
    } catch {
      // CDP endpoint not ready yet
    }
    if (child?.exitCode !== null && child?.exitCode !== undefined) {
      throw new Error(`应用进程提前退出，exit code=${child.exitCode}`);
    }
    await sleep(300);
  }
  throw new Error(`等待 WebView2 CDP 端口 ${port} 超时`);
}

async function setTargets(page, wantedLabels) {
  const chip = (label) => page.locator(`[data-testid="target-bar"] button[aria-label^="挂载目标 ${label}"]`);
  // Add wanted first (never drop below one selected target), then remove unwanted.
  for (const label of wantedLabels) {
    const locator = chip(label);
    if ((await locator.getAttribute("aria-pressed")) !== "true") {
      await locator.click();
      await page.waitForFunction(
        (wanted) => {
          const el = document.querySelector(`[data-testid="target-bar"] button[aria-label^="挂载目标 ${wanted}"]`);
          return el?.getAttribute("aria-pressed") === "true" && !el.hasAttribute("disabled");
        },
        label,
        { timeout: 15000 },
      );
    }
  }
  const labels = await page.evaluate(() =>
    [...document.querySelectorAll('[data-testid="target-bar"] button[aria-pressed]')].map((el) => ({
      label: (el.getAttribute("aria-label") ?? "").replace(/^挂载目标 /, "").replace(/（已选中）$/, ""),
      pressed: el.getAttribute("aria-pressed") === "true",
    })),
  );
  for (const item of labels) {
    if (item.pressed && !wantedLabels.includes(item.label)) {
      await chip(item.label).click();
      await page.waitForFunction(
        (label) => {
          const el = document.querySelector(`[data-testid="target-bar"] button[aria-label^="挂载目标 ${label}"]`);
          return el?.getAttribute("aria-pressed") === "false" && !el.hasAttribute("disabled");
        },
        item.label,
        { timeout: 15000 },
      );
    }
  }
  await sleep(300);
}

async function selectPack(page, slug) {
  const search = page.locator("#global-search");
  await search.fill(slug);
  const row = page
    .locator('[data-testid="sidebar-scroll"]')
    .getByText(slug, { exact: true })
    .first();
  await row.waitFor({ state: "visible", timeout: 15000 });
  await row.click();
  await page.waitForFunction(
    (wanted) => {
      const heading = document.querySelector("main h1");
      return (
        heading?.textContent?.trim() === wanted &&
        !document.body.innerText.includes("正在加载技能详情") &&
        document.body.innerText.includes("中文概述")
      );
    },
    slug,
    { timeout: 20000 },
  );
  await sleep(350);
}

async function headerSwitch(page) {
  return page.locator("main header button[role='switch']").first();
}

async function dismissToasts(page) {
  await page.waitForFunction(
    () => document.querySelectorAll('[aria-live="polite"] [role="status"], [aria-live="polite"] [role="alert"]').length === 0,
    null,
    { timeout: 15000 },
  );
}

try {
  const env = {
    ...process.env,
    SKILLMANAGER_HOME: workspace,
    SKILLMANAGER_TRACE_FILE: traceFile,
    SKILLMANAGER_DISABLE_LEGACY_MIGRATION: "1",
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${cdpPort} --remote-allow-origins=*`,
  };
  delete env.SKILLMANAGER_DATA_DIR;
  child = spawn(exe, [], { env, stdio: "ignore", windowsHide: false });
  child.once("error", (error) => {
    console.error("启动可执行文件失败：", error);
  });

  await waitForCdp(cdpPort, 25000);
  browser = await chromium.connectOverCDP(`http://127.0.0.1:${cdpPort}`);
  const context = browser.contexts()[0];
  let page = context.pages()[0];
  if (!page) {
    while (!page) {
      await sleep(200);
      page = context.pages()[0];
    }
  }
  const pageErrors = [];
  page.on("pageerror", (error) => pageErrors.push(String(error)));

  await page.waitForFunction(() => document.documentElement.dataset.appReady === "true", null, {
    timeout: 30000,
  });
  console.log("app_ready=true");

  await page.waitForFunction(
    () => {
      const text = document.body.innerText;
      return text.includes("已同步") && !text.includes("扫描中");
    },
    null,
    { timeout: timeoutMs },
  );
  await sleep(500);
  await page.waitForFunction(() => !/扫描完成/.test(document.body.innerText), null, { timeout: 12000 });

  // 1) Data directory lives under <exe_dir>/data (default, no override).
  await waitUntil(() => fs.existsSync(path.join(dataDir, "skillmanager.db")), 10000, "data/skillmanager.db 生成");
  await waitUntil(() => fs.existsSync(path.join(dataDir, "webview")), 10000, "data/webview 生成");
  if (fs.existsSync(path.join(dataDir, "legacy-appdata"))) {
    throw new Error("隔离测试不应触发旧 AppData 迁移");
  }
  console.log("data_dir_under_exe=ok");

  const headerText = await page.evaluate(() => (document.querySelector("header")?.innerText ?? "").replace(/\s+/g, " ").trim());
  if (!/96 技能/.test(headerText) || !/子技能/.test(headerText)) {
    throw new Error(`顶栏统计不符合预期：${headerText}`);
  }
  const targetBarPresent = await page.locator('[data-testid="target-bar"]').count();
  if (targetBarPresent !== 1) throw new Error("顶栏下方缺少多选目标栏");
  console.log(`header_stats=${headerText}`);

  // 2) Select docx: python-docx detected from legacy _deps/runtime/python.exe; capture screenshot.
  await selectPack(page, "docx");
  await page.waitForFunction(() => document.body.innerText.includes("python-docx") && document.body.innerText.includes("已具备"), null, {
    timeout: 30000,
  });
  console.log("external_dep_python_docx=ok");
  await dismissToasts(page);
  await sleep(300);
  fs.mkdirSync(path.dirname(screenshot), { recursive: true });
  await page.screenshot({ path: screenshot });
  console.log(`screenshot=${path.relative(process.cwd(), screenshot)}`);

  // 3) Multi-target mount: xlsx mounted to Claude Code + WorkBuddy in one switch, one junction each.
  await setTargets(page, ["Claude Code", "WorkBuddy"]);
  await selectPack(page, "xlsx");
  const xlsxSwitch = await headerSwitch(page);
  await xlsxSwitch.click();
  const isDocxLinked = (root) =>
    fs.existsSync(path.join(root, "xlsx")) && fs.lstatSync(path.join(root, "xlsx")).isSymbolicLink();
  await waitUntil(
    () =>
      fs.readdirSync(agentRoot("claude")).filter((n) => n === "xlsx").length === 1 &&
      fs.readdirSync(agentRoot("workbuddy")).filter((n) => n === "xlsx").length === 1 &&
      isDocxLinked(agentRoot("claude")) &&
      isDocxLinked(agentRoot("workbuddy")),
    20000,
    "xlsx 同时挂载到 Claude 与 WorkBuddy",
  );
  for (const id of ["claude", "workbuddy"]) {
    const entries = fs.readdirSync(agentRoot(id));
    const expected = id === "claude" ? ["docx", "xlsx"] : ["xlsx"];
    if (JSON.stringify([...entries].sort()) !== JSON.stringify(expected)) {
      throw new Error(`${id} 目标目录顶层项目不符合预期，实际：${entries.join(",")}`);
    }
    if (!fs.existsSync(path.join(agentRoot(id), "xlsx", "SKILL.md"))) {
      throw new Error(`${id} 联接内无法读取 SKILL.md`);
    }
  }
  if (fs.readdirSync(agentRoot("agents")).length !== 0) {
    throw new Error("未选中的目标目录不应出现挂载");
  }
  const xlsxSource = path.join(workspace, "vault", "_packs", "xlsx", "SKILL.md");
  await xlsxSwitch.click();
  await waitUntil(
    () =>
      JSON.stringify(fs.readdirSync(agentRoot("claude"))) === JSON.stringify(["docx"]) &&
      fs.readdirSync(agentRoot("workbuddy")).length === 0,
    20000,
    "撤下后两个目标目录恢复原状",
  );
  if (!fs.existsSync(xlsxSource)) throw new Error("撤下后源技能目录被误删");
  console.log("multi_target_single_link_roundtrip=ok");

  // 4) Duplicate skip: Claude already has an existing docx directory (different content).
  await setTargets(page, ["Claude Code"]);
  await selectPack(page, "docx");
  await (await headerSwitch(page)).click();
  await page.waitForFunction(() => document.body.innerText.includes("已跳过重复或内置技能"), null, {
    timeout: 20000,
  });
  const dupText = await page.evaluate(() => document.body.innerText);
  if (!dupText.includes("同名已有技能且内容不同，已跳过") || !dupText.includes("已有目录技能")) {
    throw new Error("Claude 已有同名技能跳过提示不完整");
  }
  await page.getByRole("button", { name: "知道了" }).click();
  if (!fs.existsSync(path.join(claudeExistingDocx, "keep-marker.txt"))) {
    throw new Error("已有 docx 目录内容被改动");
  }
  if (fs.lstatSync(claudeExistingDocx).isSymbolicLink()) {
    throw new Error("已存在的真实目录被替换为链接");
  }
  console.log("duplicate_claude_existing_skip=ok");

  // 5) Built-in skip: Codex .system/skill-creator is identical to the library skill.
  await setTargets(page, ["Codex"]);
  await selectPack(page, "skill-creator");
  await (await headerSwitch(page)).click();
  await page.waitForFunction(() => document.body.innerText.includes("已跳过重复或内置技能"), null, {
    timeout: 20000,
  });
  const builtinSkipText = await page.evaluate(() => document.body.innerText);
  if (!builtinSkipText.includes("内置技能") || !builtinSkipText.includes("内容完全一致，无需重复挂载")) {
    throw new Error("Codex 内置技能跳过提示不完整");
  }
  await page.getByRole("button", { name: "知道了" }).click();
  const codexSkillCreator = path.join(builtinDir, "skill-creator");
  if (!fs.existsSync(path.join(codexSkillCreator, "SKILL.md")) || fs.lstatSync(codexSkillCreator).isSymbolicLink()) {
    throw new Error("Codex 内置技能目录被改动");
  }
  if (fs.readdirSync(agentRoot("codex")).some((n) => n === "skill-creator")) {
    throw new Error("不应在 Codex 目标根目录重复创建 skill-creator 联接");
  }
  console.log("duplicate_codex_builtin_skip=ok");

  // 6) Read-only probe dialog lists Codex .system skills and shows read-only document.
  await page.getByRole("button", { name: /探查内置技能/ }).click();
  await page.waitForFunction(() => document.body.innerText.includes("探查内置与已有技能（只读）"), null, {
    timeout: 15000,
  });
  await page.getByRole("button", { name: /^Codex\b/ }).click();
  await page.waitForFunction(() => document.body.innerText.includes("imagegen"), null, { timeout: 15000 });
  const probeListText = await page.evaluate(() => document.body.innerText);
  if (!probeListText.includes(".system")) throw new Error("探查列表未显示 .system 路径");
  await page.getByRole("button", { name: /imagegen/ }).first().click();
  await page.waitForFunction(() => document.body.innerText.includes("只读说明") && document.body.innerText.includes("只读"), null, {
    timeout: 15000,
  });
  await page.keyboard.press("Escape");
  await page.waitForFunction(() => !document.body.innerText.includes("探查内置与已有技能（只读）"), null, {
    timeout: 10000,
  });
  console.log("probe_readonly_codex_system=ok");

  // 7) Sub-skill directory tree is collapsed by default for a 1,262-subskill skill.
  await selectPack(page, "auto-empirical-research-skills");
  await page.getByRole("tab", { name: /SKILL\.md/ }).click();
  await page.waitForFunction(
    () => document.body.innerText.includes("安全渲染 · 不执行脚本") && document.body.innerText.includes("子技能目录"),
    null,
    { timeout: 15000 },
  );
  const beforeExpand = await page.evaluate(
    () => document.querySelector('[role="tree"]')?.innerText ?? "",
  );
  if (beforeExpand.includes("01-lishix520-academic-paper-skills") || beforeExpand.includes("StatsPAI_skill")) {
    throw new Error("子技能树默认应折叠，未展开时不应渲染深层子技能");
  }
  if (!beforeExpand.includes("skills") || !beforeExpand.includes("plugins")) {
    throw new Error("子技能树未显示第一层目录");
  }
  const initialRows = await page.locator('[role="treeitem"]').count();
  if (initialRows > 20) throw new Error(`折叠状态下树节点过多：${initialRows}`);
  const skillsFolder = page.locator('[role="treeitem"]', { hasText: /^skills/ }).first();
  await skillsFolder.click();
  await page.waitForFunction(
    () => (document.querySelector('[role="tree"]')?.innerText ?? "").includes("01-lishix520-academic-paper-skills"),
    null,
    { timeout: 10000 },
  );
  console.log(`subskill_tree_collapsed_default=ok initial_rows=${initialRows}`);

  // 8) Settings dialog: data dir display and top-bar visibility switch.
  await page.getByRole("button", { name: "打开设置" }).click();
  await page.waitForFunction(() => document.body.innerText.includes("技能库与数据") && document.body.innerText.includes("应用更新"), null, {
    timeout: 15000,
  });
  const settingsText = await page.evaluate(() => document.body.innerText);
  if (!settingsText.includes("app/data") && !settingsText.includes("app\\data")) {
    throw new Error("设置页未显示安装目录 data 路径");
  }
  const kimiSwitch = page.getByRole("switch", { name: "Kimi 在顶栏显示" });
  await kimiSwitch.click();
  await page.waitForFunction(() => {
    const el = document.querySelector('[role="switch"][aria-label="Kimi 在顶栏显示"]');
    return el?.getAttribute("aria-checked") === "false" && el.getAttribute("data-state") === "unchecked";
  }, null, { timeout: 15000 });
  await sleep(400);
  await page.getByRole("button", { name: "完成" }).click();
  await page.waitForFunction(() => !document.body.innerText.includes("技能库与数据"), null, { timeout: 10000 });
  if ((await page.locator('[data-testid="target-bar"] button[aria-label^="挂载目标 Kimi"]').count()) !== 0) {
    throw new Error("隐藏 Kimi 后顶栏仍显示 Kimi 芯片");
  }
  console.log("settings_data_dir_and_visibility=ok");

  const trace = fs.existsSync(traceFile)
    ? fs
        .readFileSync(traceFile, "utf8")
        .split(/\r?\n/)
        .filter(Boolean)
        .map((line) => JSON.parse(line))
    : [];

  if (pageErrors.length) throw new Error(`页面错误：${pageErrors.join(" | ")}`);

  console.log(
    JSON.stringify({
      event: "e2e_real",
      ok: true,
      version: "1.3.3",
      data_dir: dataDir,
      source_intact: true,
      startup_trace: trace,
    }),
  );
  console.log("E2E_REAL_OK");
} catch (error) {
  console.error("E2E 失败：", error);
  exitCode = 1;
} finally {
  try {
    await browser?.close();
  } catch {
    // ignore
  }
  try {
    child?.kill();
  } catch {
    // ignore
  }
  await sleep(700);
  if (!keepData) {
    try {
      fs.rmSync(tempRoot, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
    } catch {
      // ignore
    }
  } else {
    console.log(`kept_data=${tempRoot}`);
  }
}
process.exit(exitCode);
