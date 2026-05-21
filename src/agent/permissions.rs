use crate::agent::mode::AppMode;
use anyhow::Result;

#[derive(Debug, Clone)]
pub struct Permission {
    pub tool_name: String,
    pub allowed: bool,
    pub requires_confirmation: bool,
}

pub struct PermissionChecker {
    mode: AppMode,
    custom_rules: Vec<Permission>,
}

impl PermissionChecker {
    pub fn new(mode: AppMode) -> Self {
        Self {
            mode,
            custom_rules: Vec::new(),
        }
    }

    pub fn check(&self, tool_name: &str) -> Result<Permission> {
        let requires_confirmation = self.mode.requires_confirmation(tool_name);
        let allowed = self.mode.can_execute_tools() && !requires_confirmation;

        Ok(Permission {
            tool_name: tool_name.to_string(),
            allowed,
            requires_confirmation,
        })
    }
}
