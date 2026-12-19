import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import { chromium } from "playwright-core";

// Real-app E2E: launches the built .exe with an isolated data dir + isolated agent
// target dirs (so the developer's real agent directories are never touched), attaches
// to WebView2 through its CDP endpoint, verifies the golden path, a mount/unmount
// round-trip, and captures the README screenshot.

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

const exe = path.resolve(process.cwd(), getArg("exe", "src-tauri/target/release/skillmanager.exe"));
const cdpPort = Number.parseInt(getArg("cdp-port", "9333"), 10);
const workspace = path.resolve(process.cwd(), getArg("workspace", process.env.SKILLMANAGER_HOME || process.cwd()));
const screenshot = path.resolve(process.cwd(), getArg("screenshot", "docs/screenshots/app.png"));
const keepData = hasFlag("keep-data");
const timeoutMs = Number.parseInt(getArg("timeout", "120000"), 10);

if (!fs.existsSync(exe)) {
  console.error(`找不到可执行文件：${exe}（先运行 npm run tauri build）`);
  process.exit(1);
}
if (!fs.existsSync(path.join(workspace, "vault", "_packs"))) {
  console.error(`workspace 不包含 vault/_packs：${workspace}`);
  process.exit(1);
}

const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "sm-e2e-"));
const dataDir = path.join(tempRoot, "data");
const agentsRoot = path.join(tempRoot, "agents");
const traceFile = path.join(tempRoot, "startup.jsonl");
fs.mkdirSync(dataDir, { recursive: true });
fs.mkdirSync(agentsRoot, { recursive: true });
for (const id of ["agents", "dsh", "doubao", "workbuddy", "claude", "codex", "zcode", "kimi"]) {
  fs.mkdirSync(path.join(agentsRoot, id, "skills"), { recursive: true });
}

const AGENT_IDS = ["agents", "dsh", "doubao", "workbuddy", "claude", "codex", "zcode", "kimi"];
const AGENT_LABELS = ["通用 .agents", "dsh", "豆包", "WorkBuddy", "Claude Code", "Codex", "ZCode", "Kimi"];
fs.writeFileSync(
  path.join(dataDir, "agents.json"),
  JSON.stringify(
    AGENT_IDS.map((id, index) => ({
      id,
      label: AGENT_LABELS[index],
      path: path.join(agentsRoot, id, "skills"),
    })),
    null,
    2,
  ),
);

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

try {
  const env = {
    ...process.env,
    SKILLMANAGER_HOME: workspace,
    SKILLMANAGER_DATA_DIR: dataDir,
    SKILLMANAGER_TRACE_FILE: traceFile,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${cdpPort} --remote-allow-origins=*`,
  };
  child = spawn(exe, [], { env, stdio: "ignore", windowsHide: false });
  child.once("error", (error) => {
    console.error("启动可执行文件失败：", error);
  });

  await waitForCdp(cdpPort, 20000);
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

  // Wait for the initial background scan to finish and the cached list to refresh.
  await page.waitForFunction(
    () => {
      const text = document.body.innerText;
      return text.includes("已同步") && !text.includes("扫描中");
    },
    null,
    { timeout: timeoutMs },
  );
  await sleep(500);
  // Let the scan-complete toast auto-dismiss so the README screenshot stays clean.
  await page.waitForFunction(() => !/扫描完成/.test(document.body.innerText), null, {
    timeout: 12000,
  });

  const headerStats = await page.evaluate(() => {
    const header = document.querySelector("header")?.innerText ?? "";
    return header.replace(/\s+/g, " ").trim();
  });

  // Select a real pack via the global search. "docx" also matches other packs' summaries,
  // so wait for the exact pack-name cell inside the virtualized list.
  const search = page.locator("#global-search");
  await search.fill("docx");
  const docxRow = page
    .locator('[data-testid="sidebar-scroll"]')
    .getByText("docx", { exact: true })
    .first();
  await docxRow.waitFor({ state: "visible", timeout: 15000 });
  await docxRow.click();
  await page.waitForFunction(
    () => {
      const heading = document.querySelector("h1");
      return (
        heading?.textContent?.trim() === "docx" &&
        document.body.innerText.includes("中文概述") &&
        !document.body.innerText.includes("正在加载技能包详情")
      );
    },
    null,
    { timeout: 15000 },
  );
  await sleep(400);
  fs.mkdirSync(path.dirname(screenshot), { recursive: true });
  await page.screenshot({ path: screenshot });
  console.log(`screenshot=${path.relative(process.cwd(), screenshot)}`);

  // SKILL.md tab with safe rendering marker.
  const docTab = page.getByRole("tab", { name: /SKILL\.md/ });
  await docTab.click();
  await page.waitForFunction(
    () => document.body.innerText.includes("安全渲染 · 不执行脚本") && document.body.innerText.includes("文档结构"),
    null,
    { timeout: 15000 },
  );
  console.log("skill_doc_tab=ok");

  // Scripts & audit tab.
  const auditTab = page.getByRole("tab", { name: /脚本与审计/ });
  await auditTab.click();
  await page.waitForFunction(
    () => document.body.innerText.includes("启发式安全审计") && document.body.innerText.includes("启发式静态审计，非安全保证"),
    null,
    { timeout: 15000 },
  );
  const auditText = await page.evaluate(() => document.body.innerText);
  if (!auditText.includes("脚本与权限")) throw new Error("脚本与权限区未渲染");
  console.log("security_tab=ok");

  // Mount / unmount round-trip on the isolated agent targets.
  await page.getByRole("tab", { name: "概览" }).click();
  await page.waitForFunction(() => document.body.innerText.includes("挂载到智能体"), null, {
    timeout: 10000,
  });
  const agentRoot = path.join(agentsRoot, AGENT_IDS[0], "skills");
  const listDir = () => (fs.existsSync(agentRoot) ? fs.readdirSync(agentRoot) : []);
  // Overview rows use the labels from the isolated agents.json; pick the first target switch inside the mount card.
  const mountCard = page.locator("section", { hasText: "挂载到智能体" }).first();
  const firstSwitch = mountCard.locator('button[role="switch"]').first();
  await firstSwitch.click();
  await waitUntil(() => listDir().length > 0, 20000, "挂载后出现目录联接");
  const mountedEntries = listDir();
  const sourceSkillMd = path.join(workspace, "vault", "_packs", "docx");
  if (!fs.existsSync(sourceSkillMd)) throw new Error("源技能目录不存在");
  console.log(`mount_entries=${mountedEntries.join(",")}`);

  await firstSwitch.click();
  await waitUntil(() => listDir().length === 0, 20000, "撤下后目录联接清空");
  if (!fs.existsSync(sourceSkillMd)) throw new Error("撤下后源技能目录被误删");
  await sleep(300);
  console.log("mount_roundtrip=ok");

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
      header_stats: headerStats,
      mount_entries: mountedEntries,
      source_intact: true,
      startup_trace: trace,
      agent_root_used: agentRoot,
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
  await sleep(600);
  if (!keepData) {
    try {
      fs.rmSync(tempRoot, { recursive: true, force: true });
    } catch {
      // ignore
    }
  } else {
    console.log(`kept_data=${tempRoot}`);
  }
}
process.exit(exitCode);
