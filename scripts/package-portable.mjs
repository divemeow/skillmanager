import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const root = process.cwd();
const pkg = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8"));
const version = pkg.version;
const releaseDir = path.join(root, "src-tauri", "target", "release");
const sourceExe = path.join(releaseDir, "skillmanager.exe");
const sourceDll = path.join(releaseDir, "WebView2Loader.dll");
const outRoot = path.join(root, "release", "portable");
const folderName = `SkillManager_${version}_x64-portable`;
const folder = path.join(outRoot, folderName);
const zipPath = path.join(outRoot, `${folderName}.zip`);

if (!fs.existsSync(sourceExe)) {
  console.error(`缺少发布文件 skillmanager.exe：${sourceExe}\n请先运行 npm run tauri build`);
  process.exit(1);
}
// GNU toolchain builds import the dynamic WebView2Loader.dll; MSVC statically links the loader.
const hasDynamicLoader = fs.existsSync(sourceDll);

fs.rmSync(folder, { recursive: true, force: true });
fs.rmSync(zipPath, { force: true });
fs.mkdirSync(folder, { recursive: true });
fs.copyFileSync(sourceExe, path.join(folder, "skillmanager.exe"));
if (hasDynamicLoader) {
  fs.copyFileSync(sourceDll, path.join(folder, "WebView2Loader.dll"));
}
fs.writeFileSync(
  path.join(folder, "README-PORTABLE.txt"),
  [
    `SkillManager ${version} 便携版（Windows x64，散文件目录，非自解压）`,
    "",
    hasDynamicLoader
      ? "1. 保持 skillmanager.exe 与 WebView2Loader.dll 在同一目录。"
      : "1. 本包为静态链接构建，只需 skillmanager.exe。",
    "2. 解压一次后直接双击 skillmanager.exe 启动；每次启动不会再解压任何内容，也不需要 .bat、Python 或 Node。",
    "3. 首次启动自动查找 workspace：环境变量 SKILLMANAGER_HOME → 已保存选择 → 本目录 → %USERPROFILE%\\SkillManager；也可在引导页手动选择包含 vault/_packs 的目录。",
    "4. 所有生成物（数据库 skillmanager.db、设置、WebView 数据 webview/、更新下载 updates/、旧数据备份 legacy-appdata/）都保存在本目录下的 data\\ 中，不写入用户目录；升级时可直接替换 exe 并保留 data\\。",
    "5. 首次启动若检测到旧版 %APPDATA%\\io.skillmanager.desktop 数据库，会先复制到 data\\legacy-appdata\\ 再迁移到 data\\，随后移除旧目录。",
    "6. 运行环境依赖（Python/Node 等）不会随包捆绑：应用优先探测本机已有依赖（含 workspace\\_deps），缺失时在技能详情中给出官方安装指引。",
    "7. 需要 Windows 10/11 x64 与 WebView2 Runtime（Windows 11 通常已自带）。",
    "8. 推荐从 GitHub Releases 下载 NSIS 安装包并安装到自定义目录（如 D:\\APP\\SkillManager）；本便携包适合免安装场景。",
    "",
  ].join("\r\n"),
);

const winTar = path.join(process.env.SystemRoot || "C:\\Windows", "System32", "tar.exe");
const tar = spawnSync(winTar, ["-a", "-c", "-f", zipPath, "-C", outRoot, folderName], {
  stdio: "inherit",
  windowsHide: true,
});
if (tar.error || tar.status !== 0) {
  console.error("创建便携 zip 失败：Windows tar.exe 不可用或返回非零状态");
  process.exit(1);
}

const hashFile = (file) => crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");
const files = [
  zipPath,
  path.join(folder, "skillmanager.exe"),
  ...(hasDynamicLoader ? [path.join(folder, "WebView2Loader.dll")] : []),
];
const sums = files
  .map((file) => `${hashFile(file)}  ${path.relative(outRoot, file).replace(/\\/g, "/")}`)
  .join("\n");
fs.writeFileSync(path.join(outRoot, "SHA256SUMS.txt"), `${sums}\n`);

console.log(`portable_zip=${path.relative(root, zipPath)}`);
console.log(`portable_dir=${path.relative(root, folder)}`);
console.log(`dynamic_webview2_loader=${hasDynamicLoader}`);
console.log(`zip_bytes=${fs.statSync(zipPath).size}`);
console.log(fs.readFileSync(path.join(outRoot, "SHA256SUMS.txt"), "utf8").trim());
