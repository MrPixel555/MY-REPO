# rdpmulti 0.3.1 - CLI 版本

本版本移除了 GUI。无参数运行 `rdpmulti.exe` 即进入首次安装/检查流程。

## 首次运行

1. 使用“以管理员身份运行”的 CMD。
2. 执行 `rdpmulti.exe`。
3. 首次运行时，程序通过 PowerShell 安全提示输入本地账户 `test` 的密码（输入不回显）。
4. 程序解析匹配的 Microsoft 符号、启用 RDP、创建 `test`、将其加入本地 `Administrators` 与 `Remote Desktop Users` 组、隐藏登录磁贴、安装程序和可见的计划任务、应用内存补丁并验证结果。
5. 程序显示主机 IP 和 RDP 端口，不会自动打开 RDP 客户端。

后续运行会复用已记录的账户，不会重置密码。程序不安装 Windows Service；它会注册一个名为 `rdpmulti`、以 `SYSTEM` 身份运行的计划任务，在开机 30 秒后应用计划。该任务可在 Task Scheduler 中查看。

## 账户与登录界面

`test` 是本地管理员账户。程序只隐藏 Windows 登录/切换用户界面的账户磁贴；账户仍可在本地用户管理、Computer Management、`net user`、管理员工具和安全审计日志中查看。清理时恢复原始注册表值，并仅移除本工具新增的组成员关系。

## 防火墙

程序为当前 RDP 端口创建 TCP 和 UDP 入站规则，配置为所有 Windows 防火墙配置文件及所有远程地址。任何能路由到主机的网络都可能访问 RDP。程序不会配置路由器/NAT 端口转发。启用前请了解暴露风险并使用强且唯一的密码。

## 命令

- `rdpmulti.exe` 或 `rdpmulti.exe setup`：首次安装/幂等修复。
- `rdpmulti.exe check`：只读检查补丁状态。
- `rdpmulti.exe resolve`：定位并生成补丁计划。
- `rdpmulti.exe apply --plan <path>`：应用计划（通常由 SYSTEM 计划任务调用）。
- `rdpmulti.exe cleanup`：恢复 RDP、账户可见性和防火墙状态，并删除开机任务；保留安装文件。
- `rdpmulti.exe uninstall`：清理环境并卸载计划任务/程序。

## GitHub Actions 构建

`.github/workflows/build-windows.yml` 会在推送到 `main` / `master` 时运行，也可在 GitHub 的 **Actions -> Build Windows x64 -> Run workflow** 手动启动。完成后，从该次运行下载 `rdpmulti-windows-x64-<commit>` Artifact，其中包含 EXE、ZIP 和 SHA-256 校验文件。原有 `release.yml` 仍在推送 `vX.Y.Z` tag 时发布正式 Release。

当前环境未安装 Rust 工具链，因此此源码包尚未在这里编译或运行。请先在虚拟机或可恢复的测试系统中验证。
