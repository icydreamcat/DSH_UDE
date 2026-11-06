# dev scripts

本地/CI 辅助脚本，不属于引擎能力。

## check-repo-hygiene.ps1

检查 tracked 文件里的本机路径、凭据、生成数据、过大文件和禁止扩展名；退出码非零即失败。

```powershell
pwsh tools/dev/check-repo-hygiene.ps1
# Windows PowerShell 5.1 fallback:
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/check-repo-hygiene.ps1
```

规则来源：[docs/git-workflow.md](../../docs/git-workflow.md)。
