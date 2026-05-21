use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicConstraints {
    pub working_directory: Option<String>,
    pub git_branch: Option<String>,
    pub recent_files: Vec<String>,
    pub environment_vars: Vec<(String, String)>,
}

impl Default for DynamicConstraints {
    fn default() -> Self {
        Self {
            working_directory: None,
            git_branch: None,
            recent_files: Vec::new(),
            environment_vars: Vec::new(),
        }
    }
}

impl DynamicConstraints {
    pub fn with_cwd(mut self, cwd: &str) -> Self {
        self.working_directory = Some(cwd.to_string());
        self
    }

    pub fn with_git_branch(mut self, branch: &str) -> Self {
        self.git_branch = Some(branch.to_string());
        self
    }

    pub fn render(&self) -> String {
        let mut parts = Vec::new();

        if let Some(ref cwd) = self.working_directory {
            parts.push(format!("Working directory: {}", cwd));
        }

        if let Some(ref branch) = self.git_branch {
            parts.push(format!("Git branch: {}", branch));
        }

        if !self.recent_files.is_empty() {
            parts.push(format!("Recent files: {}", self.recent_files.join(", ")));
        }

        parts.join("\n")
    }
}
