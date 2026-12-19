# 参与贡献（Contributing）

感谢你愿意改进 SkillManager。开始之前请先阅读 `SPEC.md` 与 `AGENTS.md`：本项目的硬性规则是**文档即源码，先改 SPEC 再改代码**。

## 开发环境

- Windows 10/11 x64（V1.1.0 官方支持平台）
- Node.js ≥ 20（开发使用 24，CI 使用 22）
- Rust stable（推荐 MSVC 工具链；Tauri 2 在 Windows 上需要 WebView2 运行时）
- 可选：Visual Studio Build Tools 的「使用 C++ 的桌面开发」工作负载

```powershell
npm ci
npm run tauri dev        # 启动桌面应用（自动拉起 Vite）
```

如果本机没有会自动检测 `%USERPROFILE%\SkillManager`，可在启动前指定技能库目录：

```powershell
$env:SKILLMANAGER_HOME = "C:\path\to\SkillManager"
npm run tauri dev
```

## 常用命令

| 目的 | 命令 |
|---|---|
| 前端 lint / 类型检查 | `npm run lint`、`npm run typecheck` |
| 前端测试 | `npm run test` |
| 前端构建 + 体积预算 + 产物审计 | `npm run build && npm run size && npm run check:dist` |
| 前端一键验收 | `npm run verify:web` |
| Rust 格式 / Clippy / 测试 | `cargo fmt --manifest-path src-tauri/Cargo.toml --check`、`cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`、`cargo test --manifest-path src-tauri/Cargo.toml` |
| 扫描基准 | `cargo test --manifest-path src-tauri/Cargo.toml --release bench_scan_500 -- --ignored --nocapture` |
| UI 虚拟列表基准 | `npm run bench:ui` |
| 构建安装包与便携版 | `npm run tauri build && npm run package:portable && npm run verify:release` |
| 真实 `.exe` E2E（隔离环境，不碰本机智能体目录） | `npm run e2e:real` |
| 冷启动测量 | `node scripts/measure-startup.mjs --runs 5 --exe src-tauri/target/release/skillmanager.exe` |

完整的验收定义见 `SPEC.md §8`。

## 修改流程

1. **先读 SPEC**：确认改动对应哪一条款；如果需求超出 SPEC，先在 `SPEC.md` 增补/修订条款并在 §12 记录理由，再写代码。
2. **小步提交**：一个提交只做一件可说明的事；提交信息使用 `feat:` / `fix:` / `docs:` / `test:` / `refactor:` / `chore:` 前缀。
3. **补测试**：Rust 逻辑放 `src-tauri/src/**` 的 `#[cfg(test)]` 或 `tests/`；前端放 `src/**/*.test.ts(x)`。
4. **跑验收**：至少运行与你改动相关的命令；涉及安全边界（路径、挂载、IPC、审计规则）必须补齐失败用例。
5. **提交 PR**：填写 PR 模板，说明对应 SPEC 条款、验证命令输出、风险与回滚方式。

## 代码约定

- **Rust**：`cargo fmt` 必须通过；`clippy -D warnings` 零告警；命令错误统一返回 `AppError { code, message, detail? }`，用户可见文案用中文且不泄露堆栈。
- **TypeScript/React**：严格模式，无 `any`（确需时写明原因）；组件走 `src/components/ui/primitives.tsx` 的设计 token 与 Radix 原语；禁止 `dangerouslySetInnerHTML`、`window.alert/confirm/prompt`。
- **样式**：只用语义 token（`bg-card`、`text-muted-foreground`、`bg-primary` 等）；不散落硬编码颜色；明暗主题必须同时可用。
- **安全**：前端绝不拼接文件系统路径；所有文件访问经 Rust 命令并验证位于 `vault/_packs` 内；不覆盖真实目录或外来链接；不新增网络监听、遥测或密钥落盘。
- **启动链路**：生产包不得引入 `.bat`/`.cmd` 启动器或 sidecar；如需后台进程，必须走 Tauri `externalBin` 的 `.exe` 并同步修订 SPEC。Windows GNU 工具链的 `WebView2Loader.dll` 必须与 `skillmanager.exe` 同目录随便携 zip 分发（打包脚本已处理；MSVC 构建为静态链接）。
- **性能**：不破坏虚拟化与启动快照路径；新增首屏依赖会经过 `npm run size` 预算检查，超预算请动态 `import()` 拆包。

## 报告安全问题

请不要在公开 Issue 中披露可利用细节。通过仓库 Security 页面的私密漏洞报告功能联系维护者，或在 Issue 中只说明「需要私下联系」。我们会在确认后尽快修复并致谢。

## 提交许可

提交贡献即表示你同意以 **MIT OR Apache-2.0** 双协议授权你的贡献（由接收方任选其一），并确认你拥有提交该内容的权利。详见 [`LICENSE-MIT`](LICENSE-MIT) 与 [`LICENSE-APACHE`](LICENSE-APACHE)。
