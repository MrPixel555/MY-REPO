# rdpmulti 0.3.1 - CLI build

This fork removes the graphical interface. Running `rdpmulti.exe` with no arguments starts the setup flow.

## First run

1. Open an elevated Command Prompt (Run as administrator).
2. Run `rdpmulti.exe`.
3. On first run, PowerShell securely prompts for a password for the dedicated local account `test` (input is not echoed).
4. The setup resolves matching Microsoft symbols, prepares RDP, creates `test`, adds it to the local `Administrators` and `Remote Desktop Users` groups, hides only its sign-in tile, installs the program and a named Task Scheduler task, applies the in-memory patch, and verifies the result.
5. It prints host IP addresses and the RDP port. It does not launch an RDP client.

Subsequent runs reuse the recorded account and do not reset its password. The project does not install a Windows service: it registers a named Task Scheduler task `rdpmulti`, running as `SYSTEM`, and applies the plan 30 seconds after boot. The task is visible in Task Scheduler.

## Account and sign-in visibility

The dedicated `test` account is a local administrator. Its sign-in tile is hidden from the Windows sign-in / user-switch interface using the `Winlogon\SpecialAccounts\UserList` value. The account remains visible in Local Users and Groups, Computer Management, `net user`, administrator tools, and Windows security auditing. Cleanup restores the previous registry value and removes only group memberships created by this tool. Administrators already present on the host are not changed.

## Firewall

The app creates inbound TCP and UDP rules for the current RDP port with all Windows firewall profiles and all remote addresses. This can expose RDP to any network that can route to the host. Router/NAT port forwarding is separate and is not configured by this program. Use a strong unique password and understand the exposure before enabling it.

## Commands

- `rdpmulti.exe` or `rdpmulti.exe setup` - first-time setup / idempotent repair.
- `rdpmulti.exe check` - read-only patch status.
- `rdpmulti.exe resolve` - resolve patch plan.
- `rdpmulti.exe apply --plan <path>` - apply the plan (normally invoked by the scheduled task as SYSTEM).
- `rdpmulti.exe cleanup` - restore RDP/account-visibility/firewall state and remove the boot task; installed files are kept.
- `rdpmulti.exe uninstall` - run cleanup, then remove the scheduled task and installed files.

After `cleanup`, the in-memory patch may remain until `TermService` is restarted or Windows is rebooted; restarting that service can disconnect active RDP sessions.

## Build locally

On Windows with Rust 1.82 or newer:

```cmd
cargo build --release --locked --bin rdpmulti
```

Output: `target\release\rdpmulti.exe`.

## Build on GitHub

The workflow `.github/workflows/build-windows.yml` runs on pushes to `main` / `master` and can also be started manually from **Actions -> Build Windows x64 -> Run workflow**. After it finishes, download the `rdpmulti-windows-x64-<commit>` artifact from the workflow run. It contains the EXE, ZIP package, and SHA-256 checksums. The existing `release.yml` continues to publish versioned Releases when a `vX.Y.Z` tag is pushed.

This source package has not been compiled or run in the current environment. Review and test on a VM or recoverable test machine before using it on a primary workstation.
