use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticPrefix {
    pub system_prompt: String,
    pub tools_section: String,
    pub constraints_section: String,
}

impl Default for StaticPrefix {
    fn default() -> Self {
        Self {
            system_prompt: String::new(),
            tools_section: String::new(),
            constraints_section: String::new(),
        }
    }
}

impl StaticPrefix {
    pub fn new(system_prompt: &str) -> Self {
        Self {
            system_prompt: system_prompt.to_string(),
            ..Default::default()
        }
    }

    pub fn with_tools(mut self, tools: &str) -> Self {
        self.tools_section = tools.to_string();
        self
    }

    pub fn with_constraints(mut self, constraints: &str) -> Self {
        self.constraints_section = constraints.to_string();
        self
    }

    pub fn total_len(&self) -> usize {
        self.system_prompt.len()
            + self.tools_section.len()
            + self.constraints_section.len()
    }
}
