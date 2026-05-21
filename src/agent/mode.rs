#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppMode {
    #[default]
    Agent,
    Plan,
    Yolo,
}

impl AppMode {
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "agent" => Some(Self::Agent),
            "plan" => Some(Self::Plan),
            "yolo" => Some(Self::Yolo),
            "auto" => Some(Self::Agent),
            _ => None,
        }
    }

    pub fn can_execute_tools(&self) -> bool {
        matches!(self, Self::Agent | Self::Yolo)
    }

    pub fn requires_confirmation(&self, tool: &str) -> bool {
        match self {
            Self::Plan => true,
            Self::Agent => matches!(tool, "rm" | "git push" | "sudo"),
            Self::Yolo => false,
        }
    }

    pub fn to_string(&self) -> String {
        match self {
            Self::Agent => "agent".to_string(),
            Self::Plan => "plan".to_string(),
            Self::Yolo => "yolo".to_string(),
        }
    }
}
