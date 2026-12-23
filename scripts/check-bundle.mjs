import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const root = process.cwd();
const dist = path.join(root, "dist");
const indexHtml = path.join(dist, "index.html");
const budgetBytes = 250 * 1024;

if (!fs.existsSync(indexHtml)) {
  console.error("dist/index.html 不存在，请先运行 npm run build");
  process.exit(1);
}

const html = fs.readFileSync(indexHtml, "utf8");
const initialRefs = new Set();
for (const match of html.matchAll(/<script[^>]+src="([^"]+\.js)"/g)) {
  initialRefs.add(match[1].replace(/^\//, ""));
}
for (const match of html.matchAll(/<link[^>]+rel="modulepreload"[^>]+href="([^"]+\.js)"/g)) {
  initialRefs.add(match[1].replace(/^\//, ""));
}

const gzipSize = (file) => zlib.gzipSync(fs.readFileSync(file), { level: 9 }).length;
let total = 0;
const rows = [];
for (const ref of [...initialRefs].sort()) {
  const file = path.join(dist, ref);
  if (!fs.existsSync(file)) {
    console.error(`入口引用的文件不存在：${ref}`);
    process.exit(1);
  }
  const size = gzipSize(file);
  total += size;
  rows.push({ ref, size });
}

const assetsDir = path.join(dist, "assets");
const assets = fs.existsSync(assetsDir) ? fs.readdirSync(assetsDir) : [];
const dynamicChunks = assets.filter((name) =>
  /^(SkillDocPanel|SecurityPanel|SettingsDialog|ProbePanel|ImportSkillDialog|MetadataImportDialog|InstallJobsDialog)-.*\.js$/.test(name),
);
const mockChunks = assets.filter((name) => /^mock-.*\.js$/.test(name));

for (const row of rows) {
  console.log(`initial  ${(row.size / 1024).toFixed(2).padStart(8)} KB gzip  ${row.ref}`);
}
console.log(`initial  ${(total / 1024).toFixed(2).padStart(8)} KB gzip  TOTAL (budget ${(budgetBytes / 1024).toFixed(0)} KB)`);
for (const chunk of dynamicChunks) {
  const size = gzipSize(path.join(assetsDir, chunk));
  console.log(`dynamic  ${(size / 1024).toFixed(2).padStart(8)} KB gzip  assets/${chunk}`);
}

const errors = [];
if (total > budgetBytes) {
  errors.push(`首屏 JS gzip 体积 ${total} 超过预算 ${budgetBytes}`);
}
if (!dynamicChunks.some((name) => name.startsWith("SkillDocPanel-"))) {
  errors.push("缺少懒加载的 SkillDocPanel chunk");
}
if (!dynamicChunks.some((name) => name.startsWith("SecurityPanel-"))) {
  errors.push("缺少懒加载的 SecurityPanel chunk");
}
if (!dynamicChunks.some((name) => name.startsWith("MetadataImportDialog-"))) {
  errors.push("缺少懒加载的 MetadataImportDialog chunk");
}
if (!dynamicChunks.some((name) => name.startsWith("InstallJobsDialog-"))) {
  errors.push("缺少懒加载的 InstallJobsDialog chunk");
}
if (mockChunks.length > 0) {
  errors.push(`生产构建不应包含 Mock chunk：${mockChunks.join(", ")}`);
}
for (const ref of initialRefs) {
  if (/^(SkillDocPanel|SecurityPanel|SettingsDialog|ProbePanel|ImportSkillDialog|MetadataImportDialog|InstallJobsDialog|mock)-/.test(path.basename(ref))) {
    errors.push(`懒加载 chunk 不应出现在首屏静态引用中：${ref}`);
  }
}

if (errors.length) {
  for (const error of errors) console.error(`ERROR: ${error}`);
  process.exit(1);
}
console.log(
  `BUNDLE_BUDGET_OK initial_gzip_bytes=${total} limit_bytes=${budgetBytes} dynamic_chunks=${dynamicChunks.length}`,
);
