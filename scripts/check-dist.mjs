import fs from "node:fs";
import path from "node:path";

const root = process.cwd();
const dist = path.join(root, "dist");
const tauriConfPath = path.join(root, "src-tauri", "tauri.conf.json");
const errors = [];

if (!fs.existsSync(dist)) {
  console.error("dist 不存在，请先运行 npm run build");
  process.exit(1);
}

// 1) Tauri bundle must not reference externalBin or batch/script resources.
if (!fs.existsSync(tauriConfPath)) {
  errors.push("缺少 src-tauri/tauri.conf.json");
} else {
  const conf = JSON.parse(fs.readFileSync(tauriConfPath, "utf8"));
  const externalBin = conf.bundle?.externalBin;
  if (Array.isArray(externalBin) ? externalBin.length > 0 : Boolean(externalBin)) {
    errors.push("tauri.conf.json 不应配置 externalBin（V1 无 sidecar）");
  }
  const resources = conf.bundle?.resources;
  const resourceList = Array.isArray(resources) ? resources : resources ? Object.values(resources).flat() : [];
  for (const item of resourceList) {
    if (/\.(bat|cmd|ps1|vbs)$/i.test(String(item))) {
      errors.push(`bundle.resources 包含脚本启动文件：${item}`);
    }
  }
  if (!conf.app?.security?.csp || !String(conf.app.security.csp).includes("default-src 'self'")) {
    errors.push("tauri.conf.json 缺少严格 CSP（default-src 'self'）");
  }
}

// 2) Frontend dist: no .bat/.cmd/.ps1 files, no legacy launcher references.
const walk = (dir) => {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walk(full));
    else out.push(full);
  }
  return out;
};

const files = walk(dist);
for (const file of files) {
  const rel = path.relative(root, file);
  if (/\.(bat|cmd|ps1|vbs)$/i.test(file)) {
    errors.push(`dist 中包含批处理/脚本启动文件：${rel}`);
    continue;
  }
  if (/\.(js|html|css|json|txt)$/i.test(file)) {
    const text = fs.readFileSync(file, "utf8");
    if (/启动\.bat|start\.bat|cmd\.exe|\/c\s+start\b/i.test(text)) {
      errors.push(`dist 文本引用了 bat/cmd 启动链路：${rel}`);
    }
    if (rel.endsWith("index.html") && /(localhost|127\.0\.0\.1):\d+/i.test(text)) {
      errors.push("dist/index.html 包含本地端口引用");
    }
  }
  if (path.basename(file).startsWith("mock-") && file.endsWith(".js")) {
    errors.push(`生产 dist 包含 Mock chunk：${rel}`);
  }
}

// 3) Rust source must not open listening sockets or spawn .bat launchers.
const rustDir = path.join(root, "src-tauri", "src");
if (fs.existsSync(rustDir)) {
  for (const file of walk(rustDir).filter((f) => f.endsWith(".rs"))) {
    const text = fs.readFileSync(file, "utf8");
    const rel = path.relative(root, file);
    if (/\bTcpListener\b|\bHttpServer\b|\bServer::bind\b/.test(text)) {
      errors.push(`Rust 后端不应监听网络端口：${rel}`);
    }
    if (/启动\.bat|start\.bat/i.test(text)) {
      errors.push(`Rust 后端不应引用旧 bat 启动器：${rel}`);
    }
  }
}

// 4) Capabilities must not grant shell execution.
const capPath = path.join(root, "src-tauri", "capabilities", "default.json");
if (fs.existsSync(capPath)) {
  const cap = JSON.parse(fs.readFileSync(capPath, "utf8"));
  const perms = JSON.stringify(cap.permissions ?? []);
  if (/shell:|process:allow-execute|fs:allow-write|http:/.test(perms)) {
    errors.push("capabilities 不应授予 shell/process/fs-write/http 权限");
  }
}

if (errors.length) {
  for (const error of errors) console.error(`ERROR: ${error}`);
  process.exit(1);
}
console.log(`NO_BAT_LAUNCH_CHAIN dist_files=${files.length} bundle_mode=tauri-csp-strict`);
