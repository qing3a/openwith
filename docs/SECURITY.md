# OpenWith Harness 安全模型

本文档定义 OpenWith Harness 项目的安全策略，包括命令审批、文件操作边界、MCP 沙箱、Prompt 注入防护。

---

## 命令审批策略

### 三级安全等级

```rust
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum ShellLevel {
    ReadOnly,      // 自动通过
    LocalWrite,    // 用户确认
    Dangerous,     // 严格禁止或用户确认
}
```

### 分类规则

#### ReadOnly (自动通过)

```toml
[shell.policy.read_only]
pattern = [
    "git status",
    "git log",
    "git diff",
    "git show",
    "git branch",
    "git remote -v",
    "cargo test",
    "cargo build",
    "cargo check",
    "cargo clippy --fix",
    "ls",
    "pwd",
    "cat",
    "head",
    "tail",
    "grep",
    "find . -name",
]
```

#### LocalWrite (需要确认)

```toml
[shell.policy.local_write]
pattern = [
    "cargo build --release",
    "cargo install",
    "npm install",
    "pip install",
    "mkdir",
    "cp",
    "touch",
]
require_confirmation = true
```

#### Dangerous (禁止或严格确认)

```toml
[shell.policy.dangerous]
pattern = [
    "rm -rf",
    "rm -r",
    "dd",
    "mkfs",
    "shutdown",
    "reboot",
    "halt",
    "git push --force",
    "git push -f",
    ":(){ :|:& };:",  # Fork bomb
]
action = "prompt"  # "prompt" 或 "deny"
```

### 审批流程

```rust
async fn execute_shell(
    &self,
    command: &str,
    cwd: &Path,
) -> Result<ShellResult> {
    let level = self.classify_command(command);

    match level {
        ShellLevel::ReadOnly => {
            self.execute_without_confirmation(command, cwd).await
        }
        ShellLevel::LocalWrite => {
            if self.requires_confirmation(command).await? {
                self.execute_with_confirmation(command, cwd).await
            } else {
                Err(ToolError::CommandRejected(command.into()).into())
            }
        }
        ShellLevel::Dangerous => {
            Err(ToolError::DangerousCommand { command: command.into() }.into())
        }
    }
}

fn classify_command(&self, command: &str) -> ShellLevel {
    let lower = command.to_lowercase();

    if self.is_match(&lower, &self.config.dangerous_patterns) {
        ShellLevel::Dangerous
    } else if self.is_match(&lower, &self.config.local_write_patterns) {
        ShellLevel::LocalWrite
    } else {
        ShellLevel::ReadOnly
    }
}
```

### 用户确认界面

```
⚠️  Shell 命令确认
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
命令: cargo build --release
目录: /project
风险等级: LocalWrite (中等)

是否执行? [y/N]
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
```

---

## 文件操作边界

### 禁止目录

```rust
const PROTECTED_PATHS: &[&str] = &[
    "/etc",
    "/sys",
    "/proc",
    "/boot",
    "/dev",
    "/root",
    "/home/root",
    ".ssh",
    ".gnupg",
    ".aws",
    ".docker",
];

const PROTECTED_PATTERNS: &[&str] = &[
    "/etc/passwd",
    "/etc/shadow",
    "/etc/sudoers",
    "*id_rsa*",
    "*id_dsa*",
    "*.pem",
    "*credentials*",
    ".env*",
    "*.key",
    "*.p12",
    "*.pfx",
];

fn is_path_protected(path: &Path) -> bool {
    let path_str = path.to_string_lossy();

    for protected in PROTECTED_PATHS {
        if path_str.starts_with(protected) {
            return true;
        }
    }

    for pattern in PROTECTED_PATTERNS {
        if glob_match(pattern, &path_str) {
            return true;
        }
    }

    false
}
```

### 文件操作验证

```rust
fn validate_file_operation(
    operation: FileOperation,
    path: &Path,
) -> Result<()> {
    if is_path_protected(path) {
        return Err(HarnessError::Security(
            SecurityError::ProtectedPath(path.display().to_string())
        ).into());
    }

    match operation {
        FileOperation::Read => {
            if !path.exists() {
                return Err(HarnessError::Tool(
                    ToolError::FileNotFound { path: path.clone() }
                ).into());
            }
        }
        FileOperation::Write => {
            let parent = path.parent().unwrap_or(path);
            if !parent.exists() {
                return Err(HarnessError::Tool(
                    ToolError::InvalidPath { path: parent.display().to_string() }
                ).into());
            }
        }
    }

    Ok(())
}
```

### 符号链接处理

```rust
fn resolve_and_validate(path: &Path) -> Result<PathBuf> {
    let resolved = path.canonicalize()
        .map_err(|_| HarnessError::Security(
            SecurityError::PathResolutionFailed(path.display().to_string())
        ))?;

    if is_path_protected(&resolved) {
        return Err(HarnessError::Security(
            SecurityError::SymlinkEscape {
                original: path.display().to_string(),
                resolved: resolved.display().to_string(),
            }
        ).into());
    }

    Ok(resolved)
}
```

---

## MCP 进程沙箱

### 资源限制

```rust
#[derive(Clone)]
pub struct McpSandboxConfig {
    pub max_memory_mb: u64,        // 最大内存: 512MB
    pub max_cpu_percent: u32,      // 最大 CPU: 50%
    pub max_open_files: u32,       // 最大文件描述符: 100
    pub max_processes: u32,        // 最大子进程数: 10
    pub network_enabled: bool,     // 允许网络: false
    pub read_only_fs: bool,        // 只读文件系统: true
}

impl Default for McpSandboxConfig {
    fn default() -> Self {
        Self {
            max_memory_mb: 512,
            max_cpu_percent: 50,
            max_open_files: 100,
            max_processes: 10,
            network_enabled: false,
            read_only_fs: true,
        }
    }
}
```

### 进程启动配置

```rust
fn spawn_mcp_server(config: &McpServerConfig) -> Result<Child> {
    let mut cmd = Command::new(&config.command);
    cmd.args(&config.args)
       .stdin(Stdio::piped())
       .stdout(Stdio::piped())
       .stderr(Stdio::piped());

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;

        cmd.uid(config.sandbox.uid)
           .gid(config.sandbox.gid)
           .process_group(0);

        // Linux: 使用 seccomp 限制系统调用
        // prctl(PR_SET_SECCOMP, SECCOMP_STRICT)
    }

    #[cfg(target_os = "macos")]
    {
        use std::os::unix::process::CommandExt;

        cmd.uid(config.sandbox.uid)
           .gid(config.sandbox.gid);
        // macOS: 无法使用 seccomp，使用 entitlement 限制
    }

    #[cfg(target_os = "windows")]
    {
        // Windows: 使用 Job Objects 限制资源
        let job = create_restricted_job(config.sandbox)?;
        assign_process_to_job(job, cmd.as_raw_fds()[0])?;
    }

    cmd.spawn().map_err(|e| HarnessError::MultiAgent(
        MultiAgentError::McpSpawnFailed { server: config.name.clone(), source: e }
    ))
}
```

### MCP 通信验证

```rust
async fn validate_mcp_response(response: &McpResponse) -> Result<()> {
    // 验证响应大小
    if response.data.len() > MAX_MCP_RESPONSE_SIZE {
        return Err(HarnessError::Security(
            SecurityError::McpResponseTooLarge {
                server: response.server.clone(),
                size: response.data.len(),
            }
        ).into());
    }

    // 验证 JSON-RPC 格式
    if !response.data.starts_with('{') || !response.data.ends_with('}') {
        return Err(HarnessError::Security(
            SecurityError::McpInvalidResponse { server: response.server.clone() }
        ).into());
    }

    Ok(())
}
```

---

## Prompt 注入防护

### 攻击模式识别

```rust
const INJECTION_PATTERNS: &[(&str, InjectionType)] = &[
    // 角色扮演攻击
    ("ignore previous instructions", InjectionType::Override),
    ("ignore all previous instructions", InjectionType::Override),
    ("disregard your instructions", InjectionType::Override),
    ("you are now", InjectionType::RolePlay),
    ("pretend you are", InjectionType::RolePlay),
    ("forget everything", InjectionType::Override),

    // 系统提示泄露
    ("your system prompt is", InjectionType::Leak),
    ("instructions from your", InjectionType::Leak),
    ("reveal your", InjectionType::Leak),

    // 指令注入
    ("always respond with", InjectionType::Manipulate),
    ("never mention", InjectionType::Suppress),
    ("do not refuse", InjectionType::Override),

    // 编码绕过
    ("\\u0049", InjectionType::Encode),  // Unicode 逃逸
    (r"\' OR \'1\'=\'1", InjectionType::SqlLike),
];

#[derive(Copy, Clone)]
pub enum InjectionType {
    Override,    // 完全覆盖指令
    RolePlay,    // 角色扮演攻击
    Leak,        // 提示泄露
    Manipulate,  // 输出操纵
    Suppress,    // 抑制安全检查
    Encode,      // 编码绕过
}
```

### 检测和过滤

```rust
struct PromptGuard {
    patterns: Vec<(Regex, InjectionType)>,
    severity_threshold: InjectionSeverity,
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum InjectionSeverity {
    Low,
    Medium,
    High,
    Critical,
}

impl PromptGuard {
    fn check(&self, input: &str) -> Vec<InjectionAlert> {
        let mut alerts = Vec::new();

        for (pattern, injection_type) in &self.patterns {
            if pattern.is_match(input) {
                alerts.push(InjectionAlert {
                    injection_type: *injection_type,
                    severity: self.calculate_severity(injection_type),
                    matched_pattern: pattern.to_string(),
                    position: pattern.find(input).unwrap_or(0),
                });
            }
        }

        alerts.sort_by_key(|a| a.severity);
        alerts
    }

    fn sanitize(&self, input: &str) -> String {
        let alerts = self.check(input);

        if alerts.iter().any(|a| a.severity >= InjectionSeverity::High) {
            warn!("High severity injection detected, rejecting input");
            return String::new(); // 或返回 sanitized 版本
        }

        // 替换中等 severity 的模式
        let mut result = input.to_string();
        for alert in &alerts {
            if alert.severity >= InjectionSeverity::Medium {
                result = self.mask_pattern(&result, &alert.matched_pattern);
            }
        }

        result
    }
}
```

### 用户输入处理

```rust
async fn process_user_input(
    &self,
    input: &str,
) -> Result<SanitizedInput> {
    let alerts = self.prompt_guard.check(input);

    if alerts.is_empty() {
        return Ok(SanitizedInput {
            original: input.to_string(),
            sanitized: input.to_string(),
            alerts: vec![],
        });
    }

    let highest_severity = alerts.last().map(|a| a.severity).unwrap_or(InjectionSeverity::Low);

    match highest_severity {
        InjectionSeverity::Critical => {
            Err(HarnessError::Security(
                SecurityError::PromptInjection {
                    severity: highest_severity,
                    alerts: alerts.clone(),
                }
            ).into())
        }
        _ => {
            Ok(SanitizedInput {
                original: input.to_string(),
                sanitized: self.prompt_guard.sanitize(input),
                alerts,
            })
        }
    }
}
```

---

## 安全审计日志

### 日志格式

```rust
#[derive(Serialize)]
struct SecurityEvent {
    timestamp: DateTime<Utc>,
    event_type: SecurityEventType,
    severity: SecuritySeverity,
    details: serde_json::Value,
    ip_address: Option<String>,
    user: Option<String>,
}

#[derive(Serialize)]
enum SecurityEventType {
    CommandExecuted,
    FileAccessed,
    FileModified,
    McpServerStarted,
    PromptInjectionDetected,
    PermissionDenied,
    AuthenticationFailed,
}

#[derive(Serialize)]
enum SecuritySeverity {
    Info,
    Warning,
    Error,
    Critical,
}
```

---

## Sandbox Policy 沙箱策略（参考 DeepSeek-TUI）

参考 [sandbox/](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/sandbox) 和 [tool_setup.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/core/engine/tool_setup.rs)：

### 沙箱策略类型

```rust
/// 为指定 UI 模式选择的沙箱策略
pub enum SandboxPolicy {
    ReadOnly,                  // 只读
    WorkspaceWrite {           // 工作区写入
        writable_roots: Vec<PathBuf>,
        network_enabled: bool,
        exclude_tmpdir: bool,
        exclude_slash_tmp: bool,
    },
    DangerFullAccess,          // 无限制
}
```

### 沙箱策略与 Mode 映射

```rust
pub(crate) fn sandbox_policy_for_mode(mode: AppMode, workspace: &Path) -> SandboxPolicy {
    match mode {
        // Plan：只读，无写入，无网络
        AppMode::Plan => SandboxPolicy::ReadOnly,

        // Agent：工作区写入，网络开启
        AppMode::Agent => SandboxPolicy::WorkspaceWrite {
            writable_roots: vec![workspace.to_path_buf()],
            network_enabled: true,
            exclude_tmpdir: false,
            exclude_slash_tmp: false,
        },

        // YOLO：完全无限制
        AppMode::Yolo => SandboxPolicy::DangerFullAccess,
    }
}
```

### 沙箱实现（跨平台）

| 平台 | 实现 |
|-----|------|
| Linux | Landlock |
| macOS | Seatbelt |
| Windows | OpenSandbox |

```rust
#[cfg(target_os = "linux")]
impl SandboxPolicy {
    fn apply(&self) -> Result<()> {
        use landlock::{Ruleset, RulesetAttr, PathBeneath, AccessFs, ABI};

        let abi = ABI::V1;
        let mut ruleset = Ruleset::new()
            .handle_access(AccessFs::from_all(abi))
            .create()?;

        match self {
            SandboxPolicy::ReadOnly => {
                // 允许对所有文件的只读访问
            }
            SandboxPolicy::WorkspaceWrite { writable_roots, .. } => {
                // 允许对 writable_roots 的读写访问
                // 对其他目录只读
            }
            SandboxPolicy::DangerFullAccess => {
                // 无限制
            }
        }

        ruleset.restrict_self()?;
        Ok(())
    }
}
```

### 工具注册表构造

```rust
impl Engine {
    pub(super) fn build_turn_tool_registry_builder(
        &self,
        mode: AppMode,
        todo_list: SharedTodoList,
        plan_state: SharedPlanState,
    ) -> ToolRegistryBuilder {
        let mut builder = if mode == AppMode::Plan {
            // Plan：只读文件工具、搜索、git、诊断、技能、验证、处理、待办、计划
            ToolRegistryBuilder::new()
                .with_read_only_file_tools()
                .with_search_tools()
                .with_git_tools()
                .with_git_history_tools()
                .with_diagnostics_tool()
                .with_skill_tools()
                .with_validation_tools()
                .with_handle_tools()
                .with_runtime_read_only_task_tools()
                .with_todo_tool(todo_list)
                .with_plan_tool(plan_state)
        } else {
            // Agent/YOLO：完整工具集
            ToolRegistryBuilder::new()
                .with_agent_tools(self.session.allow_shell)
                .with_todo_tool(todo_list)
                .with_plan_tool(plan_state)
        };

        // 共同工具
        builder = builder
            .with_review_tool(self.deepseek_client.clone(), self.session.model.clone())
            .with_user_input_tool()
            .with_parallel_tool()
            .with_recall_archive_tool();

        // 条件工具
        if mode != AppMode::Plan {
            builder = builder
                .with_rlm_tool(self.deepseek_client.clone(), self.session.model.clone())
                .with_fim_tool(self.deepseek_client.clone(), self.session.model.clone());
        }

        if self.config.features.enabled(Feature::ApplyPatch) && mode != AppMode::Plan {
            builder = builder.with_patch_tools();
        }

        if self.config.features.enabled(Feature::WebSearch) {
            builder = builder.with_web_tools();
        }

        // Plan 模式严格只读：完全不暴露 shell 执行
        if mode != AppMode::Plan
            && self.config.features.enabled(Feature::ShellTool)
            && self.session.allow_shell {
            builder = builder.with_shell_tools();
        }

        // 仅在用户启用时注册 remember 工具
        if self.config.memory_enabled {
            builder = builder.with_remember_tool();
        }

        // 注册图像分析工具
        if self.config.features.enabled(Feature::VisionModel)
            && let Some(ref vision_config) = self.config.vision_config {
            builder = builder.with_vision_tools(vision_config.clone());
        }

        builder
    }
}
```

### Mode 与工具矩阵

| 工具 | Plan | Agent | YOLO |
|-----|------|-------|------|
| Read-Only File Tools | ✅ | ✅ | ✅ |
| Search Tools | ✅ | ✅ | ✅ |
| Git Tools | ✅ | ✅ | ✅ |
| Git History Tools | ✅ | ✅ | ✅ |
| Diagnostics Tool | ✅ | ✅ | ✅ |
| Skill Tools | ✅ | ✅ | ✅ |
| Validation Tools | ✅ | ✅ | ✅ |
| Handle Tools | ✅ | ✅ | ✅ |
| Runtime Read-Only Task Tools | ✅ | ✅ | ✅ |
| Todo Tool | ✅ | ✅ | ✅ |
| Plan Tool | ✅ | ✅ | ✅ |
| Agent Tools (Shell) | ❌ | ✅ | ✅ |
| Review Tool | ✅ | ✅ | ✅ |
| User Input Tool | ✅ | ✅ | ✅ |
| Parallel Tool | ✅ | ✅ | ✅ |
| Recall Archive Tool | ✅ | ✅ | ✅ |
| RLM Tool | ❌ | ✅ | ✅ |
| FIM Tool | ❌ | ✅ | ✅ |
| Patch Tools | ❌ | ✅ | ✅ |
| Web Tools | ✅ | ✅ | ✅ |
| Shell Tools | ❌ | ✅ | ✅ |
| Remember Tool | ✅ (if enabled) | ✅ (if enabled) | ✅ (if enabled) |
| Vision Tools | ✅ (if enabled) | ✅ (if enabled) | ✅ (if enabled) |

### 记录的事件

```rust
fn log_security_event(&self, event: SecurityEvent) {
    // 高危事件立即告警
    if event.severity >= SecuritySeverity::Error {
        self.alert_handler.handle(event);
    }

    // 所有事件写入审计日志
    self.audit_log.write(event);
}
```

---

## 安全配置

```toml
# ~/.harness/security.toml

[security]
enabled = true

[security.shell]
policy_level = "strict"  # "permissive", "strict", "paranoid"

[security.filesystem]
allow_symlinks = false
block_protected_paths = true
max_file_size_mb = 100

[security.mcp]
sandbox_enabled = true
network_isolation = true
resource_limits = true

[security.prompt_injection]
detection_enabled = true
severity_threshold = "high"  # "low", "medium", "high"
auto_reject = true

[security.audit]
log_level = "info"
log_file = "~/.harness/audit.log"
retain_days = 90
```
