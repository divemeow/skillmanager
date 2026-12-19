import { spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const args = process.argv.slice(2);
const getArg = (name, fallback) => {
  const index = args.indexOf(`--${name}`);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
};
const hasFlag = (name) => args.includes(`--${name}`);

const runs = Number.parseInt(getArg("runs", "5"), 10);
const warmup = Number.parseInt(getArg("warmup", "1"), 10);
const warmupWaitMs = Number.parseInt(getArg("warmup-wait", "4000"), 10);
const timeoutMs = Number.parseInt(getArg("timeout", "15000"), 10);
const exe = path.resolve(process.cwd(), getArg("exe", "src-tauri/target/release/skillmanager.exe"));
const dataDir = getArg("data-dir", "");
const noAssert = hasFlag("no-assert");

if (!fs.existsSync(exe)) {
  console.error(`找不到可执行文件：${exe}\n请先运行 npm run tauri build`);
  process.exit(1);
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function runOnce(traceFile, waitAfterReadyMs = 0) {
  return new Promise((resolve, reject) => {
    try {
      fs.rmSync(traceFile, { force: true });
    } catch {
      // ignore
    }
    const env = {
      ...process.env,
      SKILLMANAGER_TRACE_FILE: traceFile,
      // Measurement never consumes/removes the developer's old %APPDATA% database.
      SKILLMANAGER_DISABLE_LEGACY_MIGRATION: process.env.SKILLMANAGER_DISABLE_LEGACY_MIGRATION ?? "1",
    };
    if (dataDir) env.SKILLMANAGER_DATA_DIR = path.resolve(process.cwd(), dataDir);
    const launch = performance.now();
    const child = spawn(exe, [], { env, stdio: "ignore", windowsHide: false });
    let settled = false;
    let timer;
    const cleanup = async () => {
      clearInterval(poll);
      clearTimeout(timer);
      try {
        child.kill();
      } catch {
        // ignore
      }
      await Promise.race([
        new Promise((done) => child.once("exit", done)),
        sleep(1500),
      ]);
    };

    const fail = async (error) => {
      if (settled) return;
      settled = true;
      await cleanup();
      reject(error);
    };

    const poll = setInterval(() => {
      if (settled) return;
      try {
        if (!fs.existsSync(traceFile)) return;
        const lines = fs
          .readFileSync(traceFile, "utf8")
          .split(/\r?\n/)
          .filter(Boolean);
        for (const line of lines) {
          const entry = JSON.parse(line);
          if (entry.event === "ui_ready") {
            const wallMs = performance.now() - launch;
            clearInterval(poll);
            clearTimeout(timer);
            if (waitAfterReadyMs > 0) {
              setTimeout(async () => {
                if (settled) return;
                settled = true;
                await cleanup();
                resolve({ ...entry, wall_ms: wallMs });
              }, waitAfterReadyMs);
            } else {
              settled = true;
              cleanup().then(() => resolve({ ...entry, wall_ms: wallMs }));
            }
            return;
          }
        }
      } catch (error) {
        fail(error instanceof Error ? error : new Error(String(error)));
      }
    }, 20);

    timer = setTimeout(() => {
      fail(new Error(`等待 ui_ready 超时（${timeoutMs}ms）`));
    }, timeoutMs + waitAfterReadyMs);

    child.once("error", (error) => fail(error));
    child.once("exit", (code) => {
      if (!settled) fail(new Error(`进程在 ui_ready 前退出，exit code=${code}`));
    });
  });
}

const traceBase = path.join(os.tmpdir(), `sm-startup-${process.pid}-${crypto.randomUUID()}`);
const results = [];
let warmupResult = null;
try {
  for (let i = 0; i < warmup; i += 1) {
    warmupResult = await runOnce(`${traceBase}-warmup-${i}.jsonl`, warmupWaitMs);
    console.log(
      `warmup#${i + 1} ready_ms=${warmupResult.ready_ms.toFixed(1)} wall_ms=${warmupResult.wall_ms.toFixed(1)} bootstrap_ms=${Number(warmupResult.bootstrap_ms ?? 0).toFixed(1)}`,
    );
  }
  for (let i = 0; i < runs; i += 1) {
    await sleep(400);
    const result = await runOnce(`${traceBase}-run-${i}.jsonl`);
    results.push(result);
    console.log(
      `run#${i + 1} ready_ms=${result.ready_ms.toFixed(1)} wall_ms=${result.wall_ms.toFixed(1)} bootstrap_ms=${Number(result.bootstrap_ms ?? 0).toFixed(1)} first_frame_ms=${Number(result.first_frame_ms ?? 0).toFixed(1)}`,
    );
  }
} finally {
  for (const file of fs.readdirSync(os.tmpdir())) {
    if (file.startsWith(`sm-startup-${process.pid}-`)) {
      try {
        fs.rmSync(path.join(os.tmpdir(), file), { force: true });
      } catch {
        // ignore
      }
    }
  }
}

const sorted = results.map((r) => r.ready_ms).sort((a, b) => a - b);
const mid = Math.floor(sorted.length / 2);
const median = sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
const max = sorted[sorted.length - 1];
const walls = results.map((r) => r.wall_ms);
const wallMedian = walls.sort((a, b) => a - b)[Math.floor(walls.length / 2)];

console.log(
  JSON.stringify({
    event: "cold_start_summary",
    runs,
    exe,
    data_dir: dataDir || "(default app data)",
    median_ready_ms: Number(median.toFixed(1)),
    max_ready_ms: Number(max.toFixed(1)),
    median_wall_ms: Number(wallMedian.toFixed(1)),
  }),
);

if (!noAssert && (median > 800 || max > 1200)) {
  console.error(
    `COLD_START_FAIL median_ready_ms=${median.toFixed(1)} (budget 800) max_ready_ms=${max.toFixed(1)} (budget 1200)`,
  );
  process.exit(1);
}
console.log(
  `COLD_START_OK median_ready_ms=${median.toFixed(1)} max_ready_ms=${max.toFixed(1)} runs=${runs}`,
);
