import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { chromium } from "playwright-core";

const root = process.cwd();
const port = 1431;
const baseUrl = `http://127.0.0.1:${port}`;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function findBrowser() {
  const candidates = [];
  if (process.env.CHROME_PATH) candidates.push(process.env.CHROME_PATH);
  if (process.platform === "win32") {
    candidates.push(
      "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
      "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
      "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
      "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
    );
  } else if (process.platform === "darwin") {
    candidates.push(
      "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
      "/Applications/Chromium.app/Contents/MacOS/Chromium",
      "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    );
  } else {
    candidates.push("/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser");
  }
  const bundled = path.join(root, "_deps", "browsers", "playwright");
  if (fs.existsSync(bundled)) {
    const stack = [bundled];
    while (stack.length) {
      const current = stack.pop();
      let entries = [];
      try {
        entries = fs.readdirSync(current, { withFileTypes: true });
      } catch {
        continue;
      }
      for (const entry of entries) {
        const full = path.join(current, entry.name);
        if (entry.isDirectory()) {
          if (current.split(path.sep).length - bundled.split(path.sep).length < 4) stack.push(full);
        } else if (/^(chrome|headless_shell)\.exe$/i.test(entry.name) || /^(chrome|chromium)$/i.test(entry.name)) {
          candidates.push(full);
        }
      }
    }
  }
  return candidates.find((candidate) => fs.existsSync(candidate));
}

async function waitForServer(url, timeoutMs = 30000) {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    try {
      const response = await fetch(url);
      if (response.ok) return;
    } catch {
      // server not ready yet
    }
    await sleep(250);
  }
  throw new Error(`Vite dev server 未就绪：${url}`);
}

const browserPath = findBrowser();
if (!browserPath) {
  console.error("未找到可用于基准测试的 Chromium/Edge/Chrome；可设置 CHROME_PATH");
  process.exit(1);
}

const viteBin = path.join(root, "node_modules", "vite", "bin", "vite.js");
const vite = spawn(
  process.execPath,
  [viteBin, "--port", String(port), "--strictPort", "--host", "127.0.0.1"],
  {
    cwd: root,
    env: { ...process.env, VITE_USE_MOCK: "1", BROWSER: "none" },
    stdio: ["ignore", "pipe", "pipe"],
    windowsHide: true,
  },
);
let viteLog = "";
vite.stdout?.on("data", (chunk) => {
  viteLog += chunk.toString();
});
vite.stderr?.on("data", (chunk) => {
  viteLog += chunk.toString();
});

let browser;
let exitCode = 0;
try {
  await waitForServer(baseUrl);
  browser = await chromium.launch({
    executablePath: browserPath,
    headless: true,
    args: ["--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage"],
  });
  const page = await browser.newPage({ viewport: { width: 1360, height: 860 } });
  const pageErrors = [];
  page.on("pageerror", (error) => pageErrors.push(String(error)));
  await page.goto(baseUrl, { waitUntil: "domcontentloaded" });
  await page.waitForFunction(() => document.documentElement.dataset.appReady === "true", null, {
    timeout: 20000,
  });
  await page.waitForSelector('[data-index]', { timeout: 10000 });

  const initial = await page.evaluate(() => ({
    rows: document.querySelectorAll("[data-index]").length,
    has520: document.body.innerText.includes("520 个技能"),
    spacerHeight: Number.parseFloat(
      document.querySelector('[data-testid="virtual-list"]')?.style.height ?? "0",
    ),
  }));

  const bench = await page.evaluate(async () => {
    const scroller = document.querySelector('[data-testid="sidebar-scroll"]');
    if (!scroller) throw new Error("sidebar scroll container missing");
    let longTasks = 0;
    let longSupported = false;
    let observer = null;
    try {
      observer = new PerformanceObserver((list) => {
        longSupported = true;
        for (const entry of list.getEntries()) {
          if (entry.duration > 100) longTasks += 1;
        }
      });
      observer.observe({ entryTypes: ["longtask"] });
    } catch {
      longSupported = false;
    }

    const frames = [];
    let maxRows = 0;
    let timerLags = 0;
    let expectedTick = performance.now() + 50;
    const lagTimer = setInterval(() => {
      const now = performance.now();
      if (now - expectedTick > 100) timerLags += 1;
      expectedTick = now + 50;
    }, 50);
    const duration = 3000;
    await new Promise((resolve) => {
      let last = performance.now();
      const start = last;
      const step = (now) => {
        const dt = now - last;
        last = now;
        if (dt > 0) frames.push(dt);
        const elapsed = now - start;
        const maxScroll = Math.max(1, scroller.scrollHeight - scroller.clientHeight);
        const cycle = 1400;
        const phase = (elapsed % (cycle * 2)) / cycle;
        const t = phase <= 1 ? phase : 2 - phase;
        scroller.scrollTop = t * maxScroll;
        const rows = document.querySelectorAll("[data-index]").length;
        if (rows > maxRows) maxRows = rows;
        if (elapsed < duration) requestAnimationFrame(step);
        else resolve();
      };
      requestAnimationFrame(step);
    });
    await new Promise((resolve) => setTimeout(resolve, 120));
    clearInterval(lagTimer);
    observer?.disconnect();
    const sorted = [...frames].sort((a, b) => a - b);
    const mean = frames.reduce((sum, value) => sum + value, 0) / Math.max(1, frames.length);
    return {
      frames: frames.length,
      avgFps: 1000 / mean,
      p95FrameMs: sorted[Math.floor(sorted.length * 0.95)] ?? 0,
      maxFrameMs: sorted[sorted.length - 1] ?? 0,
      maxRows,
      longTasks: longSupported ? longTasks : timerLags,
      longSupported,
      longTaskSource: longSupported ? "longtask" : "timer-lag>100ms",
      timerLags,
    };
  });

  // Sub-skill directory tree: a skill with many sub-skills must stay collapsed by default.
  await page.getByRole("tab", { name: /SKILL\.md/ }).click();
  await page.waitForFunction(
    () => document.body.innerText.includes("子技能目录") && document.body.innerText.includes("安全渲染 · 不执行脚本"),
    null,
    { timeout: 10000 },
  );
  await sleep(350);
  const treeView = await page.evaluate(() => ({
    rows: document.querySelectorAll('[role="treeitem"]').length,
    collapsedHint: document.body.innerText.includes("按目录层级折叠展示"),
  }));

  const rowsMountedMax = Math.max(initial.rows, bench.maxRows, treeView.rows);
  console.log(
    JSON.stringify({
      event: "ui_bench",
      browser: browserPath,
      initial,
      scroll: bench,
      tree_view: treeView,
      rows_mounted_max: rowsMountedMax,
      page_errors: pageErrors,
    }),
  );

  const failures = [];
  if (!initial.has520) failures.push("Mock 未加载 520 个技能");
  if (rowsMountedMax > 40) failures.push(`挂载行数 ${rowsMountedMax} > 40`);
  if (bench.avgFps < 55) failures.push(`平均帧率 ${bench.avgFps.toFixed(1)} < 55`);
  if (bench.longTasks > 0) failures.push(`出现 ${bench.longTasks} 次 >100ms 长任务`);
  if (pageErrors.length > 0) failures.push(`页面错误：${pageErrors.join(" | ")}`);
  if (treeView.rows > 40) failures.push(`子技能树默认折叠挂载行数 ${treeView.rows} > 40`);
  if (!treeView.collapsedHint) failures.push("子技能树折叠说明未渲染");

  if (failures.length) {
    for (const failure of failures) console.error(`ERROR: ${failure}`);
    exitCode = 1;
  } else {
    console.log(
      `UI_BENCH_OK rows_mounted_max=${rowsMountedMax} avg_fps=${bench.avgFps.toFixed(1)} p95_frame_ms=${bench.p95FrameMs.toFixed(1)} long_tasks=${bench.longTasks} (${bench.longTaskSource}) tree_rows=${treeView.rows}`,
    );
  }
} catch (error) {
  console.error("UI 基准失败：", error);
  if (viteLog) console.error(viteLog.slice(-2000));
  exitCode = 1;
} finally {
  try {
    await browser?.close();
  } catch {
    // ignore
  }
  try {
    vite.kill();
  } catch {
    // ignore
  }
}
process.exit(exitCode);
