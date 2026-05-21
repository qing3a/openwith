use serde_json::json;
use super::ToolDefinition;

pub fn built_in_tools() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition::new(
            "read_file",
            "Read the contents of a file from the file system.",
            json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "The path to the file to read"
                    }
                },
                "required": ["path"]
            }),
        ),
        ToolDefinition::new(
            "write_file",
            "Write content to a file, creating it if it doesn't exist.",
            json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "The path to the file to write"
                    },
                    "content": {
                        "type": "string",
                        "description": "The content to write to the file"
                    },
                    "create": {
                        "type": "boolean",
                        "description": "Whether to create the file if it doesn't exist",
                        "default": true
                    }
                },
                "required": ["path", "content"]
            }),
        ),
        ToolDefinition::new(
            "run_shell",
            "Execute a shell command and return its output.",
            json!({
                "type": "object",
                "properties": {
                    "command": {
                        "type": "string",
                        "description": "The shell command to execute"
                    },
                    "cwd": {
                        "type": "string",
                        "description": "The working directory for the command"
                    },
                    "timeout_secs": {
                        "type": "number",
                        "description": "Optional timeout in seconds"
                    }
                },
                "required": ["command", "cwd"]
            }),
        ),
    ]
}
