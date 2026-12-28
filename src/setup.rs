use std::process::ExitCode;
use std::process::{Command, Stdio};

use crate::check::{self, CheckState, Unsupported};
use crate::cli::{Command as CliCommand, Invocation};
use crate::host::{HostProfile, Verdict};
use crate::plan::Plan;
use crate::win::{self, env, install, task};

pub fn run() -> ExitCode {
    if !crate::proc::is_elevated() {
        eprintln!("rdpmulti: run this program from an elevated Administrator console.");
        return ExitCode::from(1);
    }
    match run_inner() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rdpmulti setup failed: {e}");
            ExitCode::from(1)
        }
    }
}

fn run_inner() -> Result<(), String> {
    let progress = |message: &str| println!("[rdpmulti] {message}");
    progress("Detecting Windows and termsrv.dll...");
    let mut host = HostProfile::detect().map_err(|e| e.message().to_string())?;
    if let Verdict::Unsupported(message) = host.verdict() {
        return Err(message);
    }

    // Resolve the exact plan before enabling RDP or changing account/firewall state.
    let plan_path = install::plan_source_for_setup();
    let staging = plan_path == install::staging_plan();
    if staging {
        install::prepare_staging_dir()?;
    }
    let valid = !staging
        && Plan::load(&plan_path)
            .ok()
            .is_some_and(|plan| plan.validate(&host, &host.module.pe).is_ok());
    if !valid {
        progress("Resolving patch locations using the matching Microsoft symbols...");
        let invocation = Invocation {
            command: CliCommand::Resolve,
            plan: plan_path.clone(),
            out: plan_path.clone(),
            sym_dir: None,
            pdb: None,
            offline: false,
        };
        crate::resolve::run_with(&invocation, &host)
            .map_err(|e| e.message().to_string())?;
    }

    let mut prepared_this_run = false;
    if env::account_prepared() {
        if !env::recorded_account().eq_ignore_ascii_case(env::DEFAULT_ACCOUNT) {
            return Err(format!(
                "A different account ({}) is recorded in the setup state. Run cleanup before switching to {}.",
                env::recorded_account(),
                env::DEFAULT_ACCOUNT
            ));
        }
        progress("The dedicated account already exists; reusing it without resetting its password.");
        env::ensure_signin_hidden(env::DEFAULT_ACCOUNT)?;
    } else {
        progress("First run: create the dedicated local administrator account 'test'.");
        let mut password = prompt_password_twice()?;
        let prepared = env::prepare(env::DEFAULT_ACCOUNT, &password, &progress);
        unsafe { password.as_bytes_mut().fill(0); }
        if let Err(error) = prepared {
            let _ = env::cleanup(&progress);
            return Err(error);
        }
        prepared_this_run = true;
    }

    progress("Installing the executable, plan and named boot task...");
    let install_dir = match install::install(&progress) {
        Ok(path) => path,
        Err(error) => {
            if prepared_this_run {
                let _ = env::cleanup(&progress);
            }
            return Err(error);
        }
    };

    progress("Checking Remote Desktop service, listener and firewall rules...");
    let restarted = env::ensure_rdp_ready(&host, &progress)?;
    if restarted {
        progress("TermService restarted; refreshing host information.");
    }
    host = HostProfile::detect().map_err(|e| e.message().to_string())?;
    if let Verdict::Unsupported(message) = host.verdict() {
        return Err(message);
    }

    progress("Applying the in-memory patch through the registered SYSTEM task...");
    env::clear_apply_error();
    let before = task::run_now()?;
    if let Err(error) = task::wait_started(before, std::time::Duration::from_secs(10)) {
        progress(&format!("Task start is delayed: {error}; waiting for completion."));
    }
    task::wait_idle(std::time::Duration::from_secs(120))?;
    let task_code = task::last_result().unwrap_or(-1);

    progress("Verifying the live TermService memory image...");
    let check_host = HostProfile::detect().map_err(|e| e.message().to_string())?;
    let plan = Plan::load(&win::installed_plan()).map_err(|e| e.message().to_string())?;
    let check = check::run(&check_host, Some(&plan), &win::installed_plan())
        .map_err(|e| e.message().to_string())?;
    match check.state {
        CheckState::Applied => {
            println!("\
Setup complete.");
            println!("Account: {} (local Administrators group)", env::DEFAULT_ACCOUNT);
            println!("Sign-in tile: hidden; account remains visible to administrators and security auditing.");
            println!("RDP port: {}", crate::win::sys::read_rdp_port());
            for target in env::connection_targets() {
                println!("Connect from another device to: {target}");
            }
            println!("Boot task: {} (SYSTEM, 30-second startup delay)", win::TASK_NAME);
            println!("Install directory: {}", install_dir.display());
            println!("No RDP client window was opened.");
            Ok(())
        }
        CheckState::NotApplied => Err(format!(
            "The boot task ran with exit code {task_code}, but the patch is not active. {}",
            env::last_apply_error().unwrap_or_else(|| "Check the system event logs and setup report.".into())
        )),
        CheckState::Partial(count) => Err(format!(
            "Only {count}/{} patch operations are active; refusing to report success.",
            check.total
        )),
        CheckState::Unsupported(Unsupported::ModuleNotLoaded) => Err(
            "TermService has not loaded termsrv.dll. Restart Windows and run setup again.".into()
        ),
        CheckState::Unsupported(reason) => Err(reason.message().to_string()),
    }
}

fn prompt_password_twice() -> Result<String, String> {
    let first = prompt_secure("Set password for local account 'test': ")?;
    let second = prompt_secure("Confirm password: ")?;
    if first != second {
        return Err("The passwords did not match. No account was created.".into());
    }
    if first.is_empty() {
        return Err("A non-empty password is required by Windows for RDP accounts.".into());
    }
    Ok(first)
}

fn prompt_secure(prompt: &str) -> Result<String, String> {
    // Read-Host -AsSecureString disables console echo. The password is returned
    // only as hex over the child process pipe and is never placed in arguments.
    let escaped = prompt.replace('\'', "''");
    let script = format!(
        "$ErrorActionPreference='Stop'; $s=Read-Host '{}' -AsSecureString; $b=[Runtime.InteropServices.Marshal]::SecureStringToBSTR($s); try {{ $p=[Runtime.InteropServices.Marshal]::PtrToStringBSTR($b); [Console]::Out.Write(([BitConverter]::ToString([Text.Encoding]::UTF8.GetBytes($p))).Replace('-', '')) }} finally {{ [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($b) }}",
        escaped
    );
    let mut child = Command::new("powershell.exe")
        .arg("-NoLogo")
        .arg("-NoProfile")
        .arg("-Command")
        .arg(&script)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("Could not start PowerShell secure password prompt: {e}"))?;
    let output = child
        .wait_with_output()
        .map_err(|e| format!("Could not read PowerShell password prompt result: {e}"))?;
    if !output.status.success() {
        return Err("PowerShell secure password prompt failed.".into());
    }
    let hex = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if hex.len() % 2 != 0 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("PowerShell returned an invalid password encoding.".into());
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().chunks_exact(2) {
        let text = std::str::from_utf8(pair).map_err(|e| e.to_string())?;
        bytes.push(u8::from_str_radix(text, 16).map_err(|e| e.to_string())?);
    }
    String::from_utf8(bytes).map_err(|e| format!("Password is not valid UTF-8: {e}"))
}

/// Restore the environment while keeping the installed CLI and boot task.
pub fn cleanup() -> ExitCode {
    if !crate::proc::is_elevated() {
        eprintln!("rdpmulti: cleanup requires an elevated Administrator console.");
        return ExitCode::from(1);
    }
    let progress = |message: &str| println!("[rdpmulti] {message}");
    match env::cleanup(&progress) {
        Ok(message) => {
            if let Err(error) = task::delete() {
                eprintln!("rdpmulti: environment restored, but deleting the boot task failed: {error}");
                return ExitCode::from(1);
            }
            println!("{message}");
            println!("Boot task removed. The installed files were kept.");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("rdpmulti cleanup failed: {error}");
            ExitCode::from(1)
        }
    }
}

/// Restore the environment first, then remove the visible boot task and files.
pub fn uninstall() -> ExitCode {
    if !crate::proc::is_elevated() {
        eprintln!("rdpmulti: uninstall requires an elevated Administrator console.");
        return ExitCode::from(1);
    }
    let progress = |message: &str| println!("[rdpmulti] {message}");
    if env::state_path().exists() {
        match env::cleanup(&progress) {
            Ok(message) => println!("{message}"),
            Err(error) => {
                eprintln!("rdpmulti uninstall stopped; cleanup failed: {error}");
                return ExitCode::from(1);
            }
        }
    }
    match install::uninstall(&progress) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("rdpmulti uninstall failed: {error}");
            ExitCode::from(1)
        }
    }
}
