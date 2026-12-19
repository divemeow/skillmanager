# 分支保护规则集（Ruleset as Code）

`main.json` 是 GitHub Repository Ruleset 的 API 载荷，用于保护默认分支 `main`：

- 所有变更必须经 Pull Request；
- 必需状态检查：`web`、`rust`、`bundle`（来自 `.github/workflows/ci.yml`）；
- 要求线性历史（只允许 squash / rebase，禁止 merge commit）；
- 禁止强推（non-fast-forward）与删除分支；
- 必需检查必须基于最新目标分支（strict）。

## 首次导入

仓库推送到 GitHub 后，由有 `Administration: write` 权限的维护者执行（把 `OWNER/REPO` 换成实际值）：

```powershell
gh api --method POST repos/OWNER/REPO/rulesets --input .github/rulesets/main.json
```

查看已生效规则：

```powershell
gh api repos/OWNER/REPO/rulesets
```

## 更新

规则集创建后再次 `POST` 会新建同名规则，请改用 `PUT` 并带上规则集 ID：

```powershell
gh api repos/OWNER/REPO/rulesets
gh api --method PUT repos/OWNER/REPO/rulesets/<RULESET_ID> --input .github/rulesets/main.json
```

> 也可在 GitHub 仓库 **Settings → Rules → Rulesets → New ruleset → Import a ruleset** 导入本文件。
> 修改 `main.json` 必须走 PR，保持「规则即代码」。
