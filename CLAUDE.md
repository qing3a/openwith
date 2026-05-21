# Harness AI 行为约束

本文档定义 AI 编码助手在生成代码时必须遵守的规则。适用于 Claude Code、Cursor 或任何 AI 编码助手。

---

## 核心纪律

### 语言和工具链

- **Rust Edition**: 2021
- **Async Runtime**: tokio
- **Error Handling**: anyhow (通用错误) + thiserror (自定义错误类型)
- **禁止 unwrap()**: 所有可能失败的操作必须正确处理错误
- **禁止 expect()**: 仅在测试或确定不会失败时使用

### 模块组织

```
src/
├── main.rs              # 入口点，CLI 参数解析
├── tui/
│   ├── mod.rs           # TUI 层导出
│   ├── renderer.rs      # 渲染逻辑
│   ├── input.rs         # 输入处理
│   └── components/      # UI 组件
├── agent/
│   ├── mod.rs           # Agent Loop 导出
│   ├── state_machine.rs # 状态机
│   ├── mode.rs          # Plan/Agent/YOLO
│   └── permissions.rs   # 权限检查
├── context/
│   ├── mod.rs           # Context Engine 导出
│   ├── prefix.rs        # 静态前缀
│   ├── constraints.rs   # 动态约束
│   ├── summarizer.rs    # 会话摘要
│   └── budget.rs        # Token 预算
├── tools/
│   ├── mod.rs           # Tool Executor 导出
│   ├── built_in.rs      # 内置工具
│   ├── mcp.rs           # MCP 客户端
│   └── security.rs      # Shell 安全策略
├── file_watch/
│   ├── mod.rs           # File Awareness 导出
│   ├── watcher.rs       # notify 监听
│   └── indexer.rs       # tree-sitter 索引
├── api/
│   ├── mod.rs           # API Gateway 导出
│   ├── client.rs        # HTTP 客户端
│   ├── streaming.rs     # SSE 流式解析
│   └── router.rs        # 多模型路由
└── multi_agent/
    ├── mod.rs           # Multi-Agent 导出
    ├── pool.rs          # Sub-agent 池
    └── registry.rs      # Team-agent 注册表
```

### 依赖管理

- **TUI 依赖**: 只用 ratatui 和 crossterm
- **代码解析**: tree-sitter 语法文件编译时嵌入，不依赖外部二进制
- **HTTP 请求**: 统一通过 API Gateway 模块，不允许直接使用 reqwest
- **异步运行时**: 统一使用 tokio

---

## 代码风格规范

### 命名约定

```rust
// Struct 和 Enum 用 CamelCase
struct ChatRequest { ... }
enum ToolCall { ... }

// 函数和变量用 snake_case
fn build_request() { ... }
let token_budget = 32_768;

// 常量用 SCREAMING_SNAKE_CASE
const MAX_TOKEN_BUDGET: u32 = 32_768;

// 模块用 snake_case
mod context_engine;

// Trait 用 CamelCase
trait ContextEngine { ... }
```

### 错误处理

```rust
// ✅ 正确：使用 ? 操作符
fn read_file(path: &Path) -> Result<String> {
    let content = fs::read_to_string(path)?;
    Ok(content)
}

// ❌ 错误：使用 unwrap
fn read_file(path: &Path) -> String {
    fs::read_to_string(path).unwrap()  // 不要这样写
}

// ✅ 正确：使用 thiserror 定义自定义错误
#[derive(Debug, Error)]
pub enum AgentError {
    #[error("工具执行失败: {0}")]
    ToolFailed(String),

    #[error("权限不足: {operation}")]
    PermissionDenied { operation: String },

    #[error("API 请求失败: {source}")]
    ApiRequestFailed { #[from] source: reqwest::Error },
}

// ❌ 错误：使用 panic
fn execute_tool(call: ToolCall) -> ToolResult {
    if call.is_dangerous() {
        panic!("危险操作");  // 不要这样写
    }
}
```

### 异步代码

```rust
// ✅ 正确：使用 async/await + tokio
async fn execute(&self, call: ToolCall) -> Result<ToolResult> {
    let output = tokio::process::Command::new(&call.program)
        .args(&call.args)
        .output()
        .await?;
    Ok(ToolResult::from(output))
}

// ❌ 错误：在非异步上下文中使用 .await
fn execute(&self, call: ToolCall) -> ToolResult {
    let output = tokio::process::Command::new(&call.program)
        .args(&call.args)
        .output()
        .await;  // 错误：不能在同步函数中 await
}
```

### 线程安全

```rust
// ✅ 正确：实现 Send + Sync
pub struct ContextEngineImpl { ... }

impl ContextEngine for ContextEngineImpl {
    // ...
}

// 确保线程安全
unsafe impl Send for ContextEngineImpl {}
unsafe impl Sync for ContextEngineImpl {}

// ❌ 错误：使用 Mutex 包裹非 Send 类型
struct BadExample {
    data: Mutex<Vec<NonSend>>,  // 错误
}
```

---

## 测试要求

### 单元测试

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_token_budget_calculation() {
        let budget = TokenBudget::default();
        assert_eq!(budget.total, 32_768);
    }

    #[test]
    fn test_tool_permission_check() {
        let mode = AgentMode::Plan;
        let result = check_permission(mode, &ToolCall::WriteFile { ... });
        assert!(result.is_err());
    }
}
```

### 集成测试

```rust
// tests/integration_test.rs
#[tokio::test]
async fn test_tui_to_agent_communication() {
    let (tx, mut rx) = mpsc::channel(100);

    tx.send(UserMessage {
        content: "你好".to_string(),
        timestamp: Utc::now(),
        mode: AgentMode::Agent,
    }).await;

    let msg = rx.recv().await.unwrap();
    assert_eq!(msg.content, "你好");
}
```

### CLI 测试 (trycmd)

```rust
// tests/cli.rs
#[test]
fn test_serve_command() {
    trycmd::TestCases::new()
        .case("tests/cmd/serve.good")
        .run("cargo run -- serve");
}
```

---

## 提交信息规范

使用 Conventional Commits：

```
<type>(<scope>): <description>

[optional body]

[optional footer]
```

**Type 类型**:
- `feat`: 新功能
- `fix`: Bug 修复
- `docs`: 文档更新
- `refactor`: 重构
- `test`: 测试
- `chore`: 构建/工具

**示例**:
```
feat(agent): 实现 Plan/Agent/YOLO 模式切换

- 添加 AgentMode 枚举
- 实现权限检查逻辑
- 添加模式切换命令

Closes #12
```

---

## 性能要求

- **启动时间**: < 1 秒 (release build)
- **内存占用**: < 100MB (空闲状态)
- **Token 处理**: 32K 上下文内无明显延迟
- **工具调用**: < 100ms (本地文件操作)

---

## 安全要求

1. **禁止硬编码密钥**: 所有 API 密钥通过环境变量或配置文件
2. **Shell 命令分级**: 危险命令必须用户确认
3. **路径验证**: 所有文件路径必须验证合法性
4. **MCP 隔离**: MCP 子进程有独立的安全沙箱

---

## 文档要求

每次新增模块必须：
1. 在 `docs/MODULES.md` 中添加接口定义
2. 在对应模块的 `mod.rs` 中添加文档注释
3. 导出类型必须在父级模块可见

每次状态变更必须：
1. 更新 `docs/AGENT_LOOP.md` 状态图
2. 添加相应的测试用例

---

## 配置管理设计模式

参考 cc-haha 的配置管理设计 (`src/utils/config.ts`)：

### 配置来源优先级

```rust
// 配置来源（优先级从高到低）
enum ConfigSource {
    CliArg,      // 命令行参数 (最高)
    EnvVar,      // 环境变量
    LocalConfig, // 本地 .harness.toml
    GlobalConfig, // ~/.harness/config.toml
    Defaults,     // 代码默认值 (最低)
}

impl ConfigSource {
    fn priority(&self) -> u8 {
        match self {
            CliArg => 100,
            EnvVar => 80,
            LocalConfig => 60,
            GlobalConfig => 40,
            Defaults => 20,
        }
    }
}
```

### 配置合并策略

```rust
#[derive(Clone)]
pub struct AppConfig {
    pub model: String,
    pub max_tokens: u32,
    pub timeout_ms: u64,
    pub retry_policy: RetryPolicy,
}

impl AppConfig {
    pub fn merge(explicit: Option<AppConfig>, defaults: AppConfig) -> AppConfig {
        match explicit {
            Some(e) => Self {
                // 显式配置覆盖默认值
                model: e.model.or(defaults.model),
                max_tokens: e.max_tokens.or(defaults.max_tokens),
                timeout_ms: e.timeout_ms.or(defaults.timeout_ms),
                retry_policy: defaults.retry_policy, // 始终使用默认
            },
            None => defaults,
        }
    }
}
```

### 环境变量解析

```rust
fn parse_env_config() -> Result<Option<AppConfig>> {
    // 检查必需的环境变量
    let api_key = env::var("HARNESS_API_KEY")
        .or(env::var("ANTHROPIC_API_KEY"))
        .ok();

    if api_key.is_none() {
        return Ok(None); // 配置不足，返回 None 让调用方使用默认值
    }

    Ok(Some(AppConfig {
        api_key,
        model: env::var("HARNESS_MODEL").ok(),
        max_tokens: env::var("HARNESS_MAX_TOKENS")
            .ok()
            .and_then(|s| s.parse().ok()),
        timeout_ms: env::var("HARNESS_TIMEOUT_MS")
            .ok()
            .and_then(|s| s.parse().ok()),
        ..Default::default()
    }))
}
```

### 配置文件热加载

```rust
struct ConfigWatcher {
    path: PathBuf,
    last_modified: SystemTime,
}

impl ConfigWatcher {
    fn check_for_reload(&mut self) -> Result<Option<AppConfig>> {
        let metadata = fs::metadata(&self.path)?;

        if metadata.modified()? > self.last_modified {
            self.last_modified = metadata.modified()?;
            return Some(self.reload()?);
        }

        Ok(None)
    }

    fn reload(&self) -> Result<AppConfig> {
        let content = fs::read_to_string(&self.path)?;
        toml::from_str(&content).map_err(Error::from)
    }
}

// 使用
let mut watcher = ConfigWatcher::new("./harness.toml")?;
loop {
    tokio::time::sleep(Duration::from_secs(30)).await;
    if let Some(new_config) = watcher.check_for_reload()? {
        info!("Config reloaded");
        apply_config(new_config);
    }
}
```

### Feature Flag 配置

```rust
struct FeatureFlags {
    enable_streaming: bool,
    enable_mcp: bool,
    enable_cost_tracking: bool,
}

impl FeatureFlags {
    fn from_env() -> Self {
        Self {
            enable_streaming: env::var("HARNESS_ENABLE_STREAMING")
                .map(|v| v != "false")
                .unwrap_or(true),
            enable_mcp: env::var("HARNESS_ENABLE_MCP")
                .map(|v| v == "true")
                .unwrap_or(false),
            enable_cost_tracking: env::var("HARNESS_ENABLE_COST_TRACKING")
                .map(|v| v == "true")
                .unwrap_or(true),
        }
    }
}
```

### 配置验证

```rust
impl AppConfig {
    fn validate(&self) -> Result<()> {
        if self.max_tokens > 200_000 {
            return Err(Error::Config("max_tokens exceeds limit".into()));
        }

        if self.timeout_ms < 1000 {
            return Err(Error::Config("timeout_ms must be at least 1000".into()));
        }

        if self.model.is_empty() {
            return Err(Error::Config("model cannot be empty".into()));
        }

        Ok(())
    }
}
```
