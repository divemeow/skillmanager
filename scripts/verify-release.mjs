import fs from "node:fs";
import path from "node:path";

const root = process.cwd();
const errors = [];
const pkg = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8"));
const expectedVersion = pkg.version;

const cargoToml = fs.readFileSync(path.join(root, "src-tauri", "Cargo.toml"), "utf8");
const cargoPackage = cargoToml.match(/\[package\]([\s\S]*?)(?:\n\[|$)/);
const cargoVersion = cargoPackage?.[1].match(/^\s*version\s*=\s*"([^"]+)"/m)?.[1];
const tauriConf = JSON.parse(fs.readFileSync(path.join(root, "src-tauri", "tauri.conf.json"), "utf8"));
const tauriVersion = tauriConf.version;

if (cargoVersion !== expectedVersion) {
  errors.push(`Cargo.toml 版本 ${cargoVersion} != package.json ${expectedVersion}`);
}
if (tauriVersion !== expectedVersion) {
  errors.push(`tauri.conf.json 版本 ${tauriVersion} != package.json ${expectedVersion}`);
}
if (!/^1\.3\.4$/.test(expectedVersion)) {
  errors.push(`V1.3.4 发布版本号应为 1.3.4，当前为 ${expectedVersion}`);
}

if (Array.isArray(tauriConf.bundle?.externalBin) && tauriConf.bundle.externalBin.length > 0) {
  errors.push("tauri.conf.json 不应配置 externalBin");
}
const resources = tauriConf.bundle?.resources;
const resourceList = Array.isArray(resources) ? resources : resources ? Object.values(resources).flat() : [];
for (const item of resourceList) {
  if (/\.(bat|cmd|ps1|vbs)$/i.test(String(item))) {
    errors.push(`bundle.resources 包含脚本文件：${item}`);
  }
}

const releaseDir = path.join(root, "src-tauri", "target", "release");
const exe = path.join(releaseDir, "skillmanager.exe");
const dynamicLoaderExpected = fs.existsSync(path.join(releaseDir, "WebView2Loader.dll"));
const portableDir = path.join(root, "release", "portable", `SkillManager_${expectedVersion}_x64-portable`);
const portableExe = path.join(portableDir, "skillmanager.exe");
const portableDll = path.join(portableDir, "WebView2Loader.dll");
const portableZip = path.join(root, "release", "portable", `SkillManager_${expectedVersion}_x64-portable.zip`);
const bundleDir = path.join(root, "src-tauri", "target", "release", "bundle");
const findInstaller = (dir) => {
  if (!fs.existsSync(dir)) return null;
  const stack = [dir];
  const found = [];
  while (stack.length) {
    const current = stack.pop();
    for (const entry of fs.readdirSync(current, { withFileTypes: true })) {
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) stack.push(full);
      else if (/setup\.exe$/i.test(entry.name) || /\.msi$/i.test(entry.name)) found.push(full);
    }
  }
  const versionPattern = new RegExp(`SkillManager_${expectedVersion.replace(/\./g, "\\.")}_.*(setup\\.exe|msi)$`, "i");
  return found.find((file) => versionPattern.test(path.basename(file))) ?? found[0] ?? null;
};
const installer = findInstaller(bundleDir);

const artifacts = [
  ["release exe", exe, 1024 * 1024],
  ["portable exe", portableExe, 1024 * 1024],
  ["portable zip", portableZip, 1024 * 1024],
  ["installer", installer, 1024 * 1024],
];
if (dynamicLoaderExpected) {
  artifacts.splice(2, 0, ["portable WebView2Loader.dll", portableDll, 50 * 1024]);
}
for (const [label, file, minBytes] of artifacts) {
  if (!file || !fs.existsSync(file)) {
    errors.push(`缺少构建产物（${label}）：${file ?? "未找到"}`);
    continue;
  }
  const stat = fs.statSync(file);
  if (stat.size < minBytes) {
    errors.push(`${label} 体积异常（${stat.size} bytes）：${file}`);
  }
}

if (errors.length) {
  for (const error of errors) console.error(`ERROR: ${error}`);
  process.exit(1);
}
console.log(
  `RELEASE_CHAIN_OK version=${expectedVersion} exe=${path.relative(root, exe)} portable_zip=${path.relative(root, portableZip)} portable_dir=${path.relative(root, portableDir)} dynamic_webview2_loader=${dynamicLoaderExpected} installer=${path.relative(root, installer)}`,
);
