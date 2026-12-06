//! Windows PnP and driver baseline helper.

use anyhow::{Context, Result, bail};

pub fn print_baseline() -> Result<()> {
    #[cfg(windows)]
    {
        let script = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("scripts")
            .join("windows-baseline.ps1");
        let output = std::process::Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script)
            .output()
            .with_context(|| format!("failed to run {}", script.display()))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        print!("{stdout}");
        if !stderr.trim().is_empty() {
            eprint!("{stderr}");
        }
        if !output.status.success() {
            bail!("PowerShell baseline exited with {}", output.status);
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        println!("Windows baseline is only available on Windows.");
        Ok(())
    }
}
