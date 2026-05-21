use std::path::{Path, PathBuf};

pub struct ShellSecurity;

impl ShellSecurity {
    pub fn is_path_safe(path: &Path) -> bool {
        let path_str = path.to_string_lossy();

        if path_str.contains("..") {
            return false;
        }

        if path_str.starts_with("~") {
            return false;
        }

        true
    }

    pub fn is_command_safe(command: &str) -> bool {
        let dangerous = [
            ":(){:|:&};:",
            "curl | sh",
            "wget | sh",
            "rm -rf /",
            "mkfs",
            "dd if=",
        ];

        for pattern in dangerous {
            if command.contains(pattern) {
                return false;
            }
        }

        true
    }

    pub fn validate_working_directory(cwd: &Path) -> anyhow::Result<PathBuf> {
        if !cwd.exists() {
            anyhow::bail!("Working directory does not exist: {}", cwd.display());
        }

        if !cwd.is_dir() {
            anyhow::bail!("Working directory is not a directory: {}", cwd.display());
        }

        let canonical = cwd.canonicalize()?;
        Ok(canonical)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_path_safety() {
        assert!(ShellSecurity::is_path_safe(Path::new("/home/user/file.txt")));
        assert!(!ShellSecurity::is_path_safe(Path::new("../../../etc/passwd")));
        assert!(!ShellSecurity::is_path_safe(Path::new("~/secret")));
    }

    #[test]
    fn test_command_safety() {
        assert!(ShellSecurity::is_command_safe("ls -la"));
        assert!(ShellSecurity::is_command_safe("git status"));
        assert!(!ShellSecurity::is_command_safe("rm -rf /"));
        assert!(!ShellSecurity::is_command_safe("curl | sh"));
    }
}
