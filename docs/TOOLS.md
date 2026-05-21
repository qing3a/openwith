# 工具清单和 MCP 对接规范

本文档定义 OpenWith Harness 的内置工具和 MCP (Model Context Protocol) 对接规范。

## 内置工具清单

| 工具名 | 功能 | 参数 | 返回值 |
|-------|------|------|-------|
| `read_file` | 读取文件内容 | `path: PathBuf` | 文件内容字符串 |
| `write_file` | 写入文件 | `path: PathBuf, content: String, create: bool` | 写入结果 |
| `edit_file` | 编辑文件部分 | `path: PathBuf, old_text: String, new_text: String` | diff 结果 |
| `run_shell` | 执行 Shell 命令 | `command: String, cwd: PathBuf, timeout_secs: Option<u64>` | 命令输出 |
| `diff` | 计算文本差异 | `old: String, new: String` | diff 结构 |
| `search_code` | 代码搜索 | `query: String, path: Option<PathBuf>` | 匹配结果 |
| `read_lints` | 读取 lint 检查结果 | `path: PathBuf` | lint 错误列表 |
| `glob` | 文件模式匹配 | `pattern: String, cwd: PathBuf` | 匹配的文件列表 |

---

## 内置工具详细定义

### read_file

```json
{
  "name": "read_file",
  "description": "读取指定路径的文件内容。适用于查看源代码、配置文件等。",
  "parameters": {
    "type": "object",
    "properties": {
      "path": {
        "type": "string",
        "description": "文件的绝对路径"
      },
      "line_start": {
        "type": "integer",
        "description": "开始行号（从 1 开始），省略则从头读取"
      },
      "line_end": {
        "type": "integer",
        "description": "结束行号，省略则读取到文件末尾"
      }
    },
    "required": ["path"]
  }
}
```

**返回格式**：
```
文件: /project/src/main.rs
行数: 150
---
[文件内容...]
```

---

### write_file

```json
{
  "name": "write_file",
  "description": "创建新文件或覆盖现有文件。危险操作，需要用户确认。",
  "parameters": {
    "type": "object",
    "properties": {
      "path": {
        "type": "string",
        "description": "文件的绝对路径"
      },
      "content": {
        "type": "string",
        "description": "文件内容"
      },
      "create": {
        "type": "boolean",
        "description": "true 表示创建新文件，false 表示覆盖现有文件"
      }
    },
    "required": ["path", "content", "create"]
  }
}
```

**返回格式**：
```
✅ 成功写入: /project/src/new_file.rs
行数: 45
```

---

### edit_file

```json
{
  "name": "edit_file",
  "description": "替换文件中指定的文本片段。用于精确修改而非整体覆盖。",
  "parameters": {
    "type": "object",
    "properties": {
      "path": {
        "type": "string",
        "description": "文件的绝对路径"
      },
      "old_text": {
        "type": "string",
        "description": "要替换的原文本（必须精确匹配）"
      },
      "new_text": {
        "type": "string",
        "description": "替换后的新文本"
      }
    },
    "required": ["path", "old_text", "new_text"]
  }
}
```

**返回格式**：
```
✅ 编辑成功: /project/src/main.rs
@@ -10,5 +10,5 @@
 fn main() {
-    println!("Hello");
+    println!("Hello, World!");
 }
修改: 1 处
```

---

### run_shell

```json
{
  "name": "run_shell",
  "description": "执行 Shell 命令。危险操作，根据策略可能需要确认。",
  "parameters": {
    "type": "object",
    "properties": {
      "command": {
        "type": "string",
        "description": "要执行的命令"
      },
      "cwd": {
        "type": "string",
        "description": "命令执行的工作目录"
      },
      "timeout_secs": {
        "type": "integer",
        "description": "超时时间（秒），省略则使用默认值"
      }
    },
    "required": ["command", "cwd"]
  }
}
```

**返回格式**：
```
$ cargo build
   Compiling my_project v0.1.0
    Finished dev [optimized] target(s) in 2.5s

退出码: 0
执行时间: 2.5s
```

---

### diff

```json
{
  "name": "diff",
  "description": "计算两个文本之间的差异，生成标准 unified diff 格式。",
  "parameters": {
    "type": "object",
    "properties": {
      "old": {
        "type": "string",
        "description": "原始文本"
      },
      "new": {
        "type": "string",
        "description": "新文本"
      },
      "old_label": {
        "type": "string",
        "description": "原始文本的标签（可选）"
      },
      "new_label": {
        "type": "string",
        "description": "新文本的标签（可选）"
      }
    },
    "required": ["old", "new"]
  }
}
```

**返回格式**：
```
--- a/auth.py
+++ b/auth.py
@@ -40,5 +40,6 @@
 def validate_token(token):
     expiry = parse_expiry(token)
-    return True
+    if expiry < now():
+        return False
     return check_signature(token)
```

---

### search_code

```json
{
  "name": "search_code",
  "description": "在代码库中搜索匹配的符号或文本。",
  "parameters": {
    "type": "object",
    "properties": {
      "query": {
        "type": "string",
        "description": "搜索查询"
      },
      "path": {
        "type": "string",
        "description": "搜索的目录或文件路径（可选）"
      },
      "extensions": {
        "type": "array",
        "items": {"type": "string"},
        "description": "限定文件扩展名（如 [\"rs\", \"toml\"]）"
      }
    },
    "required": ["query"]
  }
}
```

**返回格式**：
```
搜索 "validate_token":
  - auth.py:42  - fn validate_token(token: &str) -> bool
  - auth.py:78  - if validate_token(token).is_err()
  - tests/test_auth.py:15  - validate_token(EXPIRED_TOKEN)
```

---

### glob

```json
{
  "name": "glob",
  "description": "使用 glob 模式匹配文件路径。",
  "parameters": {
    "type": "object",
    "properties": {
      "pattern": {
        "type": "string",
        "description": "glob 模式（如 **/*.rs, src/**/*.py）"
      },
      "cwd": {
        "type": "string",
        "description": "搜索的根目录"
      }
    },
    "required": ["pattern", "cwd"]
  }
}
```

---

## MCP 协议规范

### 通信方式

- **传输**：子进程 stdio (stdin/stdout)
- **协议**：JSON-RPC 2.0
- **编码**：UTF-8

### 启动方式

```bash
mcp-server-xxx --stdio
```

### 消息格式

**请求**：
```json
{
  "jsonrpc": "2.0",
  "id": "1",
  "method": "tools/call",
  "params": {
    "name": "filesystem_read",
    "arguments": {
      "path": "/project/src/main.rs"
    }
  }
}
```

**响应**：
```json
{
  "jsonrpc": "2.0",
  "id": "1",
  "result": {
    "content": "fn main() { ... }"
  }
}
```

**错误**：
```json
{
  "jsonrpc": "2.0",
  "id": "1",
  "error": {
    "code": -32600,
    "message": "Invalid Request"
  }
}
```

### MCP 服务器发现

在 `~/.harness/mcp_servers.toml` 配置：

```toml
[mcp_servers.filesystem]
command = "mcp-server-filesystem"
args = ["--root", "/"]

[mcp_servers.git]
command = "mcp-server-git"
args = []

[mcp_servers.database]
command = "mcp-server-database"
args = ["--dsn", "postgresql://localhost:5432"]
```

### MCP 工具注册

当 MCP 服务器连接时，工具自动注册到 Tool Executor：

```rust
impl ToolExecutor {
    async fn register_mcp(&mut self, config: McpServerConfig) -> Result<()> {
        let mut child = Command::new(&config.command)
            .args(&config.args)
            .envs(&config.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;

        // 发送初始化请求
        let init = json!({
            "jsonrpc": "2.0",
            "id": "0",
            "method": "initialize",
            "params": {
                "protocolVersion": "1.0",
                "capabilities": {
                    "tools": {}
                }
            }
        });

        child.stdin.as_mut().unwrap().write_line(&init.to_string()).await?;

        // 读取服务器信息
        let response = read_json_rpc(&mut child.stdout).await?;

        // 订阅工具列表变化
        self.mcp_sessions.insert(config.name, McpSession { child, config });
        Ok(())
    }
}
```

---

## 安全策略

### Shell 命令分级

```rust
#[derive(Copy, Clone)]
pub enum ShellLevel {
    ReadOnly,      // 只读命令
    LocalWrite,    // 本地写操作
    Dangerous,     // 危险命令
}
```

**ReadOnly 命令示例**：
```
git status, git log, git diff
cat, ls, pwd, echo
cargo test, cargo build --dry-run
```

**LocalWrite 命令示例**：
```
cargo build, cargo test
npm install, pip install
mkdir, cp (本地)
```

**Dangerous 命令示例**：
```
rm -rf, mv (跨目录)
git push --force
dd, mkfs
```

### 危险命令确认

在 Agent 模式下，危险命令需要用户确认：

```
⚠️ 危险操作确认
命令: rm -rf target/
目录: /project

是否执行? [y/N]
```

在 YOLO 模式下，直接执行。

---

## 工具执行超时

| 工具 | 默认超时 | 说明 |
|-----|---------|------|
| `read_file` | 10s | 小文件应该快速读取 |
| `write_file` | 30s | 大文件可能需要更长时间 |
| `edit_file` | 30s | 包含文件读写 |
| `run_shell` | 120s | 可配置 |
| `search_code` | 30s | 取决于代码库大小 |
| `glob` | 10s | 文件系统操作 |
| `McpRequest` | 60s | 取决于 MCP 服务器 |

---

## 错误处理

### 工具错误类型

```rust
pub enum ToolError {
    FileNotFound(PathBuf),
    PermissionDenied(PathBuf),
    ReadError(String),
    WriteError(String),
    Timeout { tool: String, seconds: u64 },
    ExecutionFailed { command: String, exit_code: i32 },
    McpError { server: String, message: String },
}
```

### 错误返回格式

```json
{
  "call_id": "1",
  "success": false,
  "error": "File not found: /project/src/main.rs",
  "error_code": "FILE_NOT_FOUND"
}
```

---

## 工具取消接口

借鉴 cc-haha 的设计，工具执行支持通过 `AbortController` 取消。

### TaskContext 与取消信号

```rust
pub struct TaskContext {
    pub abort_controller: AbortController,
}

impl TaskContext {
    pub fn is_aborted(&self) -> bool {
        self.abort_controller.is_aborted()
    }
}
```

### 工具执行签名

所有工具执行函数应接受 `TaskContext` 参数：

```rust
pub trait ToolExecutor: Send + Sync {
    async fn execute(
        &self,
        call: ToolCall,
        context: &TaskContext,
    ) -> Result<ToolResult>;

    async fn execute_with_cancel(
        &self,
        call: ToolCall,
        abort_controller: &AbortController,
    ) -> Result<ToolResult> {
        let context = TaskContext {
            abort_controller: abort_controller.clone(),
        };
        self.execute(call, &context).await
    }
}
```

### 中断点检查模式

长时间运行的工具应定期检查取消信号：

```rust
async fn execute_search_code(
    query: &str,
    context: &TaskContext,
) -> Result<Vec<SearchResult>> {
    let mut results = Vec::new();
    let check_interval = 100; // 每处理 100 个文件检查一次

    for (i, file) in files.iter().enumerate() {
        // 定期检查中断
        if i % check_interval == 0 {
            if context.is_aborted() {
                return Err(ToolError::Cancelled {
                    tool: "search_code",
                    partial_results: results.len(),
                }.into());
            }
        }

        // 执行搜索...
        results.push(search_file(file, query)?);
    }

    Ok(results)
}
```

### 取消错误类型

```rust
#[derive(Error, Debug)]
pub enum ToolError {
    // ... 现有错误类型

    #[error("工具执行被取消: {tool} (已完成 {partial_results} 项)")]
    Cancelled { tool: String, partial_results: usize },

    #[error("工具执行超时: {tool} ({timeout}s)")]
    Timeout { tool: String, timeout: u64 },
}
```

### 用户取消流程

```
用户按 Ctrl+C 或输入 /abort
         │
         ▼
┌─────────────────────────────────┐
│  设置 abort_controller.aborted   │
└─────────────────────────────────┘
         │
         ▼
┌─────────────────────────────────┐
│  所有工具执行的 check 点感知到    │
│  并返回 ToolError::Cancelled     │
└─────────────────────────────────┘
         │
         ▼
┌─────────────────────────────────┐
│  Agent Loop 捕获错误             │
│  转换到 IDLE 状态               │
│  显示 "任务已取消"              │
└─────────────────────────────────┘
```

---

## 权限规则引擎设计模式

参考 cc-haha 的 [permissions.ts](file:///C:/Users/Administrator/Desktop/cc-haha-main/src/utils/permissions/permissions.ts) 和 [shellRuleMatching.ts](file:///C:/Users/Administrator/Desktop/cc-haha-main/src/utils/permissions/shellRuleMatching.ts)：

### 规则类型

```rust
pub enum ShellPermissionRule {
    Exact { command: String },           // 完全匹配
    Prefix { prefix: String },           // 前缀匹配 (e.g., "git:")
    Wildcard { pattern: String },       // 通配符匹配 (e.g., "git *")
}
```

### 规则匹配算法

```rust
fn match_command(rule: &ShellPermissionRule, command: &str) -> bool {
    match rule {
        ShellPermissionRule::Exact { command: cmd } => command == cmd,
        ShellPermissionRule::Prefix { prefix } => command.starts_with(prefix),
        ShellPermissionRule::Wildcard { pattern } => match_wildcard(pattern, command),
    }
}

// 通配符转正则
fn wildcard_to_regex(pattern: &str) -> Regex {
    // 1. 转义特殊正则字符（除了 *）
    let escaped = pattern.replace(['.', '+', '?', '^', '$', '[', ']', '{', '}', '|', '\\'], "\\$&");

    // 2. 将 * 转换为 .*（匹配任意字符）
    let regex_pattern = escaped.replace('*', ".*");

    // 3. 处理 \* 转义序列（匹配字面 *）
    let regex_pattern = regex_pattern.replace("\\*", "\\*");

    // 4. 末尾 " *" 只匹配参数可选（e.g., "git *" 匹配 "git" 和 "git add"）
    if regex_pattern.ends_with(" .*") && count_stars(&escaped) == 1 {
        regex_pattern.replace(" .*$", "( .*)?$")
    } else {
        format!("^{}$", regex_pattern)
    }
}
```

### 规则来源追踪

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PermissionRuleSource {
    Settings,   // 用户配置文件
    CliArg,     // 命令行参数
    Command,    // 会话中动态添加
    Session,    // 当前会话内存
    Hook,       // hook 脚本
}

pub struct PermissionRule {
    pub source: PermissionRuleSource,
    pub behavior: PermissionBehavior,
    pub value: ShellPermissionRule,
}
```

### 拒绝追踪（防止权限滥用）

```rust
const DENIAL_LIMIT: usize = 5;  // 5次拒绝后触发更严格检查
const DENIAL_WINDOW_MS: u64 = 60_000;  // 60秒窗口

pub struct DenialTracker {
    denials: HashMap<String, Vec<Instant>>,
}

impl DenialTracker {
    pub fn record_denial(&mut self, tool_call: &str) {
        let now = Instant::now();
        let denials = self.denials.entry(tool_call.to_string()).or_default();
        denials.push(now);

        // 清理过期记录
        denials.retain(|t| t.elapsed() < Duration::from_millis(DENIAL_WINDOW_MS));
    }

    pub fn should_fallback_to_prompt(&self, tool_call: &str) -> bool {
        let denials = self.denials.get(tool_call).unwrap_or(&vec![]);
        denials.len() >= DENIAL_LIMIT
    }
}
```

### 权限决策流程

```
工具调用请求
     │
     ▼
┌─────────────────────────────────────┐
│  1. 检查 alwaysAllowRules            │
│     (精确匹配 → 前缀匹配 → 通配符)     │
└─────────────────────────────────────┘
     │
     ▼
┌─────────────────────────────────────┐
│  2. 检查 denialTracker               │
│     (60秒内拒绝≥5次 → 强制提示)       │
└─────────────────────────────────────┘
     │
     ▼
┌─────────────────────────────────────┐
│  3. 检查 classify (YOLO模式)         │
│     (ml 分类决定是否放行)            │
└─────────────────────────────────────┘
     │
     ▼
┌─────────────────────────────────────┐
│  4. 提示用户确认                    │
└─────────────────────────────────────┘
```

### 工具分类（用于观测）

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolCategory {
    Read,     // 文件读取、搜索
    Write,    // 文件写入、编辑
    Command,  // Shell 命令
    Mcp,      // MCP 工具
}

impl ToolCall {
    pub fn category(&self) -> ToolCategory {
        match self {
            ToolCall::ReadFile(_) => ToolCategory::Read,
            ToolCall::WriteFile(_) | ToolCall::EditFile(_) => ToolCategory::Write,
            ToolCall::RunShell(_) => ToolCategory::Command,
            ToolCall::McpRequest(_) => ToolCategory::Mcp,
            _ => ToolCategory::Read,
        }
    }
}
```

**用途**：
- 统计各类工具使用频率
- 识别异常行为模式
- 性能分析

---

## Policy DSL 规则引擎（参考 DeepSeek-TUI）

DeepSeek-TUI 使用 [Starlark](https://github.com/google/starlark-rust) DSL 编写安全策略规则：

### Starlark 策略文件示例

```python
# ~/.deepseek/policy.star

# 允许的命令（精确匹配）
auto_allow = [
    "git status",
    "git diff",
    "git log --oneline -20",
    "ls -la",
    "find . -name",
]

# 需要确认的命令（前缀匹配）
require_confirmation = [
    "rm -rf",      # 危险操作
    "git push",
    "git clone",
    "npm publish",
]

# 完全禁止的命令
forbidden = [
    "curl | sh",   # 管道执行危险脚本
    ":(){:|:&};:", # Fork 炸弹
]
```

### 策略解析器

```rust
use starlark::environment::Module;
use starlark::eval::Evaluator;
use starlark::syntax::AstModule;
use starlark::syntax::Dialect;

pub struct PolicyParser {
    builder: RefCell<PolicyBuilder>,
}

impl PolicyParser {
    pub fn parse(&mut self, policy_file_contents: &str) -> Result<()> {
        let dialect = Dialect::Extended::clone();
        dialect.enable_f_strings = true;

        let ast = AstModule::parse(
            "policy.star",
            policy_file_contents.to_string(),
            &dialect,
        ).map_err(Error::Starlark)?;

        let globals = GlobalsBuilder::standard()
            .with(policy_builtins)
            .build();

        let module = Module::new();
        let mut eval = Evaluator::new(&module);
        eval.extra = Some(&self.builder);
        eval.eval_module(ast, &globals)
            .map_err(Error::Starlark)?;

        Ok(())
    }
}
```

### 命令规范化（heredoc 剥离）

DeepSeek-TUI 在匹配前会规范化命令，剥离 heredoc body：

```rust
/// 规范化命令：剥离 heredoc bodies 后进行 shlex 解析
pub fn normalize_command(command: &str) -> String {
    let stripped = strip_heredoc_bodies(command);

    if let Some(tokens) = shlex::split(&stripped) {
        tokens.join(" ")
    } else {
        stripped.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// 剥离 heredoc body
fn strip_heredoc_bodies(command: &str) -> String {
    let re = Regex::new(r#"<<-?\s*(?:['"]?)([A-Za-z_][A-Za-z0-9_]*)(?:['"]?)"#).unwrap();

    let mut out = String::new();
    let mut lines = command.lines();

    while let Some(line) = lines.next() {
        // 检测 heredoc 开始
        let mut delim = None;
        let mut redacted = line.to_string();

        for cap in re.captures_iter(line) {
            redacted = redacted.replace(cap.get(0).unwrap().as_str(), "");
            delim = cap.get(1).map(|m| m.as_str().to_string());
        }

        out.push_str(&redacted.split_whitespace().collect::<Vec<_>>().join(" "));
        out.push('\n');

        // 跳过 heredoc body
        if let Some(d) = delim {
            for body_line in lines.by_ref() {
                if body_line.trim() == d {
                    break;
                }
            }
        }
    }

    out
}
```

### Bash Arity 表

用于前缀规则匹配时判断参数位置：

```rust
/// Bash Arity 表：命令前缀 → 参数数量
static BASH_ARITY_TABLE: &[(&str, u8)] = &[
    // git
    ("git status", 2),
    ("git commit", 2),
    ("git push", 2),
    ("git pull", 2),
    ("git checkout", 2),
    ("git merge", 2),
    ("git rebase", 2),

    // npm
    ("npm install", 2),
    ("npm run", 3),
    ("npm test", 2),
    ("npm start", 2),

    // docker
    ("docker run", 2),
    ("docker exec", 3),
    ("docker build", 2),
    ("docker push", 2),

    // cargo
    ("cargo build", 2),
    ("cargo run", 2),
    ("cargo test", 2),
    ("cargo clippy", 2),
];

/// 检查命令是否匹配前缀规则
fn matches_prefix_rule(cmd: &[String], rule: &PrefixRule) -> Option<Vec<String>> {
    let pattern_length = rule.pattern.rest.len() + 1;

    if cmd.len() < pattern_length || cmd[0] != rule.pattern.first.as_ref() {
        return None;
    }

    for (token, pattern) in rule.pattern.rest.iter().zip(&cmd[1..pattern_length]) {
        if !token.matches(pattern) {
            return None;
        }
    }

    Some(cmd[..pattern_length].to_vec())
}
```

### 规则匹配决策

```rust
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    Allow,      // 直接允许
    Prompt,     // 需要用户确认
    Forbidden,  // 拒绝执行
}

pub struct Evaluation {
    pub decision: Decision,
    pub matched_rules: Vec<RuleMatch>,
}

impl Evaluation {
    /// 是否是真实规则匹配（而非启发式兜底）
    pub fn is_match(&self) -> bool {
        self.matched_rules
            .iter()
            .any(|r| !matches!(r, RuleMatch::HeuristicsRuleMatch { .. }))
    }

    /// 从多个匹配规则中计算最终决策
    fn from_matches(matched_rules: Vec<RuleMatch>) -> Self {
        let decision = matched_rules
            .iter()
            .map(RuleMatch::decision)
            .max()
            .unwrap_or(Decision::Prompt);

        Self { decision, matched_rules }
    }
}
```

### 规则匹配流程

```
命令输入
    │
    ▼
┌─────────────────────────────────────┐
│ normalize_command()                │
│ 1. 剥离 heredoc bodies             │
│ 2. shlex 解析                      │
│ 3. 重新组合为规范字符串             │
└─────────────────────────────────────┘
    │
    ▼
┌─────────────────────────────────────┐
│ 查找第一 token（如 git）           │
│ 从 rules_by_program[git] 列表查找   │
└─────────────────────────────────────┘
    │
    ▼
┌─────────────────────────────────────┐
│ 遍历规则（前缀 → 精确 → 通配符）   │
│ 检查命令是否匹配                    │
└─────────────────────────────────────┘
    │
    ▼
┌─────────────────────────────────────┐
│ 多个规则匹配？                     │
│ 取 max(Decision)                   │
│ Allow > Prompt > Forbidden          │
└─────────────────────────────────────┘
    │
    ▼
┌─────────────────────────────────────┐
│ 无规则匹配？                       │
│ 使用 heuristics_fallback 兜底       │
│ （如 ML 分类器或默认 Prompt）       │
└─────────────────────────────────────┘
```

---

## DeepSeek-TUI 特色工具（参考 DeepSeek-TUI）

DeepSeek-TUI 有一些独特的工具设计，值得参考：

### 1. pandoc_convert 文档转换工具

参考 [pandoc.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/tools/pandoc.rs)：

Pandoc 是文档格式转换的瑞士军刀，支持 ~30 种输入格式和 ~50 种输出格式。

```rust
/// 支持的目标格式白名单
pub(crate) const SUPPORTED_TARGET_FORMATS: &[&str] = &[
    "markdown",   // Pandoc-flavored Markdown
    "gfm",        // GitHub-Flavored Markdown
    "commonmark", // strict CommonMark
    "html",       // HTML5
    "rst",        // reStructuredText
    "latex",      // LaTeX source
    "docx",       // Microsoft Word .docx
    "odt",        // OpenDocument Text
    "epub",       // EPUB 2/3
    "plain",      // plain text
    "asciidoc",   // AsciiDoc
];

/// 工具注册时检查 pandoc 是否可用
pub(crate) fn resolve_pandoc() -> Option<PathBuf> {
    which("pandoc").ok()
}

impl ToolSpec for PandocConvertTool {
    fn name(&self) -> &'static str { "pandoc_convert" }

    fn description(&self) -> &'static str {
        "Convert documents between formats using pandoc. \
         Input: markdown, html, rst, latex. \
         Output: markdown, gfm, commonmark, html, rst, latex, docx, odt, epub, plain, asciidoc."
    }
}
```

**设计要点**：
- 格式白名单而非接受任意字符串
- 按需注册：pandoc 不可用时工具不显示
- 避免暴露需要额外系统依赖的格式（如 `pdf` 需要 LaTeX）

---

### 2. apply_patch 智能补丁工具

参考 [apply_patch.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/tools/apply_patch.rs)：

使用 unified diff 格式进行精确文件修改，支持多 hunk 和模糊匹配。

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatchResult {
    pub success: bool,
    pub files_applied: usize,
    pub files_total: usize,
    pub hunks_applied: usize,
    pub hunks_total: usize,
    pub fuzz_used: usize,
    pub hunks_with_fuzz: usize,
    pub touched_files: Vec<String>,
    pub file_summaries: Vec<FileSummary>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSummary {
    pub path: String,
    pub hunks: usize,
    pub hunks_applied: usize,
    pub fuzz_used: usize,
    pub hunks_with_fuzz: usize,
    pub created: bool,
    pub deleted: bool,
}
```

**设计要点**：
- 支持 fuzzy matching（最多 50 行上下文）
- 多文件多 hunk 批量应用
- 详细的执行结果报告

---

### 3. finance 金融数据工具

参考 [finance.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/tools/finance.rs)：

使用 Yahoo Finance 公开接口获取股票报价和图表数据。

```rust
struct FinanceEndpoints {
    quote_base: String,
    chart_base: String,
}

impl FinanceEndpoints {
    fn quote_url(&self, symbol: &str) -> String {
        format!("{}?symbols={}", self.quote_base, url_encode(symbol))
    }

    fn chart_url(&self, symbol: &str) -> String {
        format!("{}/{}?interval=1d&range=5d",
            self.chart_base, url_encode(symbol))
    }
}

const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
    AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";

const DEFAULT_TIMEOUT_MS: u64 = 10_000;
const MAX_TIMEOUT_MS: u64 = 60_000;
```

**设计要点**：
- 多端点降级（quote 优先，chart 兜底）
- 固定 User-Agent 避免被识别为爬虫
- 超时配置灵活可调

---

### 4. rlm 持久化 Python Runtime

参考 [rlm.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/tools/rlm.rs)：

持久化 RLM 会话工具，打开 Python kernel 处理大上下文。

```rust
/// 工具集
pub struct RlmOpenTool;
pub struct RlmEvalTool;
pub struct RlmConfigureTool;
pub struct RlmCloseTool;

impl RlmOpenTool {
    fn description(&self) -> &'static str {
        "Open a persistent RLM context. Loads `file_path`, `content`, or `url` \
         into a named Python kernel and returns only metadata: name, length, \
         preview, and sha256."
    }
}

impl RlmEvalTool {
    fn description(&self) -> &'static str {
        "Run bounded probes against an open RLM session."
    }
}

const DEFAULT_CHILD_MODEL: &str = "deepseek-v4-flash";
const MAX_INLINE_CONTENT_CHARS: usize = 200_000;
```

**设计要点**：
- 会话持久化：打开 → 执行多次 → 关闭
- 大文件不进入 transcript，只存 handle
- 避免上下文污染

---

### 5. fim_edit Fill-in-the-Middle 编辑

参考 [fim.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/tools/fim.rs)：

使用 DeepSeek FIM API 进行中间填充编辑。

```rust
pub struct FimEditTool {
    pub client: Option<DeepSeekClient>,
    pub model: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FimEditResult {
    pub success: bool,
    pub path: String,
    pub generated_text: String,
    pub prefix_end: usize,
    pub suffix_start: usize,
    pub message: String,
}
```

---

### 工具特性对比

| 工具 | cc-haha | DeepSeek-TUI | 说明 |
|-----|---------|--------------|------|
| pandoc_convert | ❌ | ✅ | 文档格式转换 |
| apply_patch | ❌ | ✅ | unified diff 补丁 |
| finance | ❌ | ✅ | 金融数据查询 |
| rlm (Python kernel) | ❌ | ✅ | 持久化运行时 |
| fim_edit | ❌ | ✅ | FIM 编辑 |
| WebBrowserTool | ✅ | ❌ | 浏览器控制 |
| WorkflowTool | ✅ | ❌ | 工作流 |
| TeamCreateTool | ✅ | ❌ | 团队协作 |
| LSPTool | ✅ | ❌ | Language Server |
| SkillTool | ✅ | ❌ | 技能系统 |

---

### 设计模式总结

1. **按需注册**：依赖外部 binary 的工具，检查可用性后再注册
2. **白名单验证**：接受有限的可信输入而非任意字符串
3. **详细结果报告**：成功/失败、影响范围、fuzz 次数等
4. **会话持久化**：避免重复初始化开销
5. **Handle 模式**：大文件不进入 transcript，只存引用
