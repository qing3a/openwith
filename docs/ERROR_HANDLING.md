# OpenWith Harness 错误处理规范

本文档定义 OpenWith Harness 项目的统一错误策略，包括错误类型、传播规则、用户可见性与日志策略、重试策略。

---

## 错误类型层次

```rust
// src/error.rs

#[derive(Debug, Error)]
pub enum HarnessError {
    #[error("Agent 错误: {0}")]
    Agent(#[from] AgentError),

    #[error("工具执行错误: {0}")]
    Tool(#[from] ToolError),

    #[error("API 错误: {0}")]
    Api(#[from] ApiError),

    #[error("上下文错误: {0}")]
    Context(#[from] ContextError),

    #[error("文件系统错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("TUI 错误: {0}")]
    Tui(#[from] TuiError),

    #[error("多 Agent 错误: {0}")]
    MultiAgent(#[from] MultiAgentError),

    #[error("配置错误: {0}")]
    Config(String),

    #[error("未知错误: {0}")]
    Unknown(String),
}
```

### 子模块错误类型

```rust
#[derive(Debug, Error)]
pub enum AgentError {
    #[error("无效状态转换: {from:?} → {to:?}")]
    InvalidStateTransition { from: AgentState, to: AgentState },

    #[error("权限不足: {operation}")]
    PermissionDenied { operation: String },

    #[error("模式不支持该操作: {mode:?} 不支持 {operation}")]
    ModeNotSupported { mode: AgentMode, operation: String },

    #[error("任务超时: {task_id}")]
    TaskTimeout { task_id: String },

    #[error("用户取消: {reason}")]
    UserCancelled { reason: String },
}

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("工具不存在: {name}")]
    ToolNotFound { name: String },

    #[error("文件未找到: {path}")]
    FileNotFound { path: PathBuf },

    #[error("文件读取失败: {path}: {source}")]
    FileReadFailed { path: PathBuf, #[source] source: std::io::Error },

    #[error("文件写入失败: {path}: {source}")]
    FileWriteFailed { path: PathBuf, #[source] source: std::io::Error },

    #[error("Shell 命令执行失败: {command}: {exit_code}")]
    ShellFailed { command: String, exit_code: i32 },

    #[error("Shell 超时: {command} ({timeout}s)")]
    ShellTimeout { command: String, timeout: u64 },

    #[error("危险命令确认取消: {command}")]
    DangerousCommandCancelled { command: String },

    #[error("MCP 服务器错误: {server}: {message}")]
    McpError { server: String, message: String },

    #[error("MCP 工具调用失败: {server}/{tool}: {message}")]
    McpToolFailed { server: String, tool: String, message: String },
}

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("网络请求失败: {source}")]
    NetworkError { #[source] source: reqwest::Error },

    #[error("API 响应解析失败: {message}")]
    ParseError { message: String },

    #[error("API 认证失败")]
    AuthenticationFailed,

    #[error("API 限流: 等待 {retry_after}s")]
    RateLimited { retry_after: u64 },

    #[error("模型不支持该功能: {model}")]
    ModelNotSupported { model: String },

    #[error("上下文超长: {tokens} tokens, 最大 {max}")]
    ContextTooLong { tokens: u32, max: u32 },

    #[error("无效响应: {reason}")]
    InvalidResponse { reason: String },
}

#[derive(Debug, Error)]
pub enum ContextError {
    #[error("Token 预算超限: {used}/{budget}")]
    BudgetExceeded { used: u32, budget: u32 },

    #[error("会话历史损坏")]
    CorruptedHistory,

    #[error("无法序列化上下文: {0}")]
    SerializationFailed(String),
}
```

---

## 错误传播规则

### 使用 `?` 操作符的场景

```rust
// ✅ 使用 ? 传播：模块内部错误向上传播
async fn execute_tool(&self, call: ToolCall) -> Result<ToolResult> {
    let output = self.read_file(&call.path)?;  // IoError → ToolError
    Ok(ToolResult::from_output(output))
}

async fn process_message(&self, msg: UserMessage) -> Result<AgentResponse> {
    let request = self.context.build_request(&msg)?;  // ContextError → HarnessError
    let response = self.api.send_request(request).await?;  // ApiError → HarnessError
    Ok(AgentResponse::from(response))
}
```

### 使用 `match` 分支处理的场景

```rust
// ✅ 使用 match：需要根据错误类型做不同处理
fn handle_tool_error(error: ToolError, call: &ToolCall) -> UserFacingError {
    match error {
        ToolError::FileNotFound { path } => {
            UserFacingError::FileNotFound(path.display().to_string())
        }
        ToolError::DangerousCommandCancelled { command } => {
            UserFacingError::CommandRejected(command)
        }
        ToolError::ShellTimeout { command, timeout } => {
            UserFacingError::CommandTimedOut { command, timeout }
        }
        _ => UserFacingError::Generic(error.to_string()),
    }
}
```

### 禁止的模式

```rust
// ❌ 禁止：unwrap() 在生产代码中
fn read_config() -> Config {
    let config = fs::read_to_string("config.toml").unwrap(); // 不要这样写
    toml::from_str(&config).unwrap()
}

// ❌ 禁止：expect() 在可能失败的路径上
fn get_api_key() -> String {
    std::env::var("API_KEY").expect("API_KEY must be set") // 不要这样写
}

// ✅ 正确：使用 ? 或 match
fn read_config() -> Result<Config> {
    let config = fs::read_to_string("config.toml")?;
    let config = toml::from_str(&config)
        .map_err(|e| HarnessError::Config(format!("TOML parse error: {}", e)))?;
    Ok(config)
}
```

---

## 用户可见 vs 日志

### 用户可见错误 (直接显示)

```rust
enum UserFacingError {
    FileNotFound(String),
    CommandFailed { command: String, exit_code: i32 },
    CommandTimedOut { command: String, timeout: u64 },
    PermissionDenied(String),
    InvalidInput(String),
    ApiKeyMissing,
    ApiError(String),
}

impl Display for UserFacingError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            UserFacingError::FileNotFound(path) => {
                write!(f, "文件未找到: {}", path)
            }
            UserFacingError::CommandFailed { command, exit_code } => {
                write!(f, "命令执行失败 (退出码 {}): {}", exit_code, command)
            }
            UserFacingError::CommandTimedOut { command, timeout } => {
                write!(f, "命令超时 ({}s): {}", timeout, command)
            }
            UserFacingError::PermissionDenied(op) => {
                write!(f, "权限不足: {}", op)
            }
            UserFacingError::InvalidInput(msg) => {
                write!(f, "无效输入: {}", msg)
            }
            UserFacingError::ApiKeyMissing => {
                write!(f, "未设置 API 密钥。请设置 OPENAI_API_KEY 或 ANTHROPIC_API_KEY 环境变量。")
            }
            UserFacingError::ApiError(msg) => {
                write!(f, "API 错误: {}", msg)
            }
        }
    }
}
```

### 仅记录日志的错误

```rust
// 这些错误只记录，不显示给用户

// 1. 内部状态不一致（可恢复）
error!("Agent 状态不一致，尝试恢复: {:?}", state);

// 2. 非关键工具调用失败
warn!("MCP 工具 {} 不可用，忽略", server);

// 3. 重试过程中的临时失败
info!("API 请求失败，{} 次尝试后成功", retry_count);

// 4. 用户不可控的外部因素
error!("notify 文件监听器断开: {}", e);
```

### 错误级别定义

| 级别 | 含义 | 用户可见 | 日志 |
|-----|------|--------|-----|
| `debug` | 调试信息 | ❌ | ✅ |
| `info` | 一般信息 | ❌ | ✅ |
| `warn` | 警告（可恢复） | ❌ | ✅ |
| `error` | 错误（需关注） | 可能 | ✅ |
| `critical` | 严重错误 | ✅ | ✅ |

---

## 重试策略

### 配置定义

```rust
#[derive(Clone)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
    pub backoff_multiplier: f64,
    pub jitter: bool,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_delay_ms: 1000,
            max_delay_ms: 10_000,
            backoff_multiplier: 2.0,
            jitter: true,
        }
    }
}

impl RetryPolicy {
    pub fn calculate_delay(&self, attempt: u32) -> Duration {
        let delay = self.base_delay_ms as f64
            * self.backoff_multiplier.powi(attempt as i32);
        let delay = delay.min(self.max_delay_ms as f64);

        let delay = if self.jitter {
            delay * rand::random::<f64>() // 添加随机抖动
        } else {
            delay
        };

        Duration::from_millis(delay as u64)
    }
}
```

### 可重试 vs 不可重试错误

```rust
enum RetryableError {
    NetworkError,
    RateLimited { retry_after: u64 },
    Timeout,
}

impl HarnessError {
    fn is_retryable(&self) -> Option<RetryableError> {
        match self {
            HarnessError::Api(ApiError::NetworkError { .. }) => {
                Some(RetryableError::NetworkError)
            }
            HarnessError::Api(ApiError::RateLimited { retry_after }) => {
                Some(RetryableError::RateLimited { retry_after: *retry_after })
            }
            HarnessError::Tool(ToolError::ShellTimeout { .. }) => {
                Some(RetryableError::Timeout)
            }
            _ => None, // 不可重试
        }
    }
}
```

### 重试执行

```rust
async fn with_retry<F, Fut, T>(
    policy: &RetryPolicy,
    mut f: F,
) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    let mut attempt = 0;

    loop {
        match f().await {
            Ok(result) => return Ok(result),
            Err(e) => {
                let retryable = e.is_retryable();

                if retryable.is_none() || attempt >= policy.max_attempts {
                    return Err(e);
                }

                let delay = match retryable {
                    Some(RetryableError::RateLimited { retry_after }) => {
                        Duration::from_secs(retry_after)
                    }
                    _ => policy.calculate_delay(attempt),
                };

                warn!("操作失败，{}ms 后重试 (attempt {}/{}): {}",
                    delay.as_millis(), attempt + 1, policy.max_attempts, e);

                tokio::time::sleep(delay).await;
                attempt += 1;
            }
        }
    }
}
```

---

## Backoff 配置结构

借鉴 cc-haha 的设计，将退避配置分为**连接级别**和**通用级别**：

```rust
#[derive(Clone, Debug)]
pub struct BackoffConfig {
    // 连接相关超时
    pub conn_initial_ms: u64,      // 初始连接重试延迟 (默认 2000ms)
    pub conn_cap_ms: u64,          // 连接重试延迟上限 (默认 120000ms = 2分钟)
    pub conn_give_up_ms: u64,      // 连接重试放弃时限 (默认 600000ms = 10分钟)

    // 通用操作超时
    pub general_initial_ms: u64,   // 通用操作初始延迟 (默认 500ms)
    pub general_cap_ms: u64,       // 通用操作延迟上限 (默认 30000ms = 30秒)
    pub general_give_up_ms: u64,   // 通用操作放弃时限 (默认 600000ms = 10分钟)

    // 关闭行为
    pub shutdown_grace_ms: u64,    // SIGTERM→SIGKILL 宽限期 (默认 30000ms)
    pub stop_work_base_delay_ms: u64, // stopWorkWithRetry 基础延迟 (默认 1000ms)
}

impl Default for BackoffConfig {
    fn default() -> Self {
        Self {
            conn_initial_ms: 2_000,
            conn_cap_ms: 120_000,
            conn_give_up_ms: 600_000,
            general_initial_ms: 500,
            general_cap_ms: 30_000,
            general_give_up_ms: 600_000,
            shutdown_grace_ms: 30_000,
            stop_work_base_delay_ms: 1_000,
        }
    }
}
```

### 连接超时 vs 通用超时

| 场景 | 使用配置 | 说明 |
|-----|---------|------|
| 首次连接建立 | `conn_initial_ms` → `conn_cap_ms` | 网络不稳定时的连接重试 |
| API 请求超时 | `general_initial_ms` → `general_cap_ms` | 请求级别的重试 |
| 持续连接失败 | `conn_give_up_ms` | 超过此时间认为连接不可恢复 |

---

## API 错误分类处理

### 永久错误（不重试，立即关闭连接）

```rust
const PERMANENT_HTTP_CODES: &[u16] = &[401, 403, 404];

impl ApiError {
    fn is_permanent(&self) -> bool {
        match self {
            ApiError::AuthenticationFailed => true,  // 401
            ApiError::InvalidResponse { reason } if reason.contains("403") => true,
            ApiError::InvalidResponse { reason } if reason.contains("404") => true,
            _ => false,
        }
    }
}
```

**处理策略**：遇到永久错误时，传输层直接转换到 `closed` 状态，不进行任何重试。

### 限流错误（特殊处理）

```rust
impl ApiError {
    fn handle_rate_limit(&self) -> Option<Duration> {
        match self {
            ApiError::RateLimited { retry_after } => {
                Some(Duration::from_secs(*retry_after))
            }
            ApiError::ServiceUnavailable { retry_after } => {
                Some(Duration::from_secs(retry_after.unwrap_or(5)))
            }
            _ => None,
        }
    }
}
```

### 前台 vs 后台查询源的重试策略

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum QuerySource {
    Foreground,  // 用户等待结果，需要重试
    Background,   // 后台任务，可跳过重试
}

const FOREGROUND_529_RETRY_SOURCES: &[&str] = &[
    "repl_main_thread",
    "sdk",
    "agent:custom",
    "agent:default",
    "agent:builtin",
    "hook_agent",
    "hook_prompt",
];

impl QuerySource {
    pub fn should_retry_529(&self) -> bool {
        matches!(self, QuerySource::Foreground)
    }
}
```

**设计原则**：529 错误会放大网关负载（每次重试 3-10x 放大），后台任务可直接跳过，用户等待的任务才重试。

### 529 Service Unavailable 详细处理

```rust
const MAX_529_RETRIES: u32 = 3;
const FLOOR_OUTPUT_TOKENS: u32 = 3000;  // 基础输出 token 数

impl ApiError {
    fn should_retry_529(&self, source: QuerySource, attempt: u32) -> bool {
        if attempt >= MAX_529_RETRIES {
            return false;
        }

        if source == QuerySource::Background {
            return false;  // 后台任务不重试 529
        }

        match self {
            ApiError::ServiceUnavailable { .. } => true,
            _ => false,
        }
    }
}
```

**529 错误放大效应说明**：
```
用户发起请求 → 网关转发 → 模型服务 529
                          ↓
                    重试 ×3 = 3-10x 放大
                          ↓
                    可能导致级联崩溃
```

**应对策略**：
1. 严格限制 529 重试次数（最多 3 次）
2. 后台任务遇到 529 直接失败，不重试
3. 前台任务重试时使用指数退避

---

## 重试流程图

```
┌─────────────────────────────────────────────────────────────────┐
│                     API 请求发起                                  │
└─────────────────────────────────────────────────────────────────┘
                              │
                              ▼
                    ┌─────────────────┐
                    │  请求发出        │
                    └─────────────────┘
                              │
              ┌─────────────────┼─────────────────┐
              │                 │                 │
              ▼                 ▼                 ▼
        ┌──────────┐    ┌──────────┐    ┌──────────┐
        │  2xx     │    │  401/403 │    │  429/529 │
        │  成功    │    │  永久错误 │    │  限流    │
        └──────────┘    └──────────┘    └──────────┘
              │                 │                 │
              ▼                 ▼                 ▼
        返回结果         直接失败        检查 source
                       不重试              │
                              ┌────────────┼────────────┐
                              │                         │
                              ▼                         ▼
                        Background               Foreground
                        跳过重试                  等待 retry_after
                              │                    或退避
                              │                         │
                              ▼                         ▼
                        返回错误              attempt++ → 重试
                                                 │
                                    ┌────────────┴────────────┐
                                    │                         │
                                    ▼                         ▼
                              attempt >= MAX           重试成功
                                   ?                       │
                                    │                      ▼
                                    ▼                   返回结果
                              返回最终错误
```

---

## 流式响应错误处理

### SSE 连接保活

```rust
const LIVENESS_TIMEOUT_MS: u64 = 45_000; // 45秒无响应判定死亡
const KEEPALIVE_INTERVAL_MS: u64 = 15_000; // 服务端每15秒发送保活

impl StreamHandler {
    fn check_liveness(&self, last_message_time: Instant) -> Result<(), ApiError> {
        if last_message_time.elapsed() > Duration::from_millis(LIVENESS_TIMEOUT_MS) {
            return Err(ApiError::ConnectionDead);
        }
        Ok(())
    }
}
```

### 增量解析与缓冲区管理

```rust
pub struct SSEFrameParser {
    buffer: String,
}

impl SSEFrameParser {
    pub fn parse_frames(&mut self, input: &str) -> (Vec<SSEFrame>, &str) {
        let mut frames = Vec::new();
        let mut pos = 0;

        while let Some(idx) = self.buffer[pos..].find("\n\n") {
            let raw_frame = self.buffer[pos..pos + idx].trim();
            if !raw_frame.is_empty() {
                frames.push(self.parse_single_frame(raw_frame));
            }
            pos += idx + 2;
        }

        (frames, &self.buffer[pos..])
    }
}
```

---

### 分模块重试配置

```rust
struct ModuleRetryConfig {
    pub api: RetryPolicy,
    pub tools: RetryPolicy,
    pub mcp: RetryPolicy,
}

impl Default for ModuleRetryConfig {
    fn default() -> Self {
        Self {
            api: RetryPolicy {
                max_attempts: 3,
                base_delay_ms: 1000,
                max_delay_ms: 30_000,
                ..Default::default()
            },
            tools: RetryPolicy {
                max_attempts: 1, // 工具不重试
                ..Default::default()
            },
            mcp: RetryPolicy {
                max_attempts: 2,
                base_delay_ms: 500,
                ..Default::default()
            },
        }
    }
}
```

---

## 日志记录

### 日志格式

```rust
#[derive(Clone)]
pub struct LogConfig {
    pub level: LevelFilter,
    pub format: LogFormat,
    pub output: LogOutput,
}

pub enum LogFormat {
    Json,
    Pretty,
}

pub enum LogOutput {
    Stdout,
    Stderr,
    File(PathBuf),
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            level: LevelFilter::Info,
            format: LogFormat::Pretty,
            output: LogOutput::Stderr,
        }
    }
}
```

### 结构化日志

```rust
info!(
    target: "harness::agent",
    state = ?state,
    mode = ?mode,
    "Agent state transition"
);

error!(
    target: "harness::api",
    attempt = attempt,
    max_attempts = 3,
    error = %err,
    "API request failed"
);

debug!(
    target: "harness::tools",
    tool = %tool_name,
    duration_ms = elapsed.as_millis(),
    "Tool execution completed"
);
```

### 日志保留

| 环境 | 级别 | 保留时间 |
|-----|------|---------|
| 开发 | Debug | 仅内存 |
| 测试 | Info | 仅内存 |
| 生产 | Info | 7 天 |
| 生产 (错误) | Error | 30 天 |

---

## 代码级设计模式（参考 cc-haha 实现）

### SSETransport 状态机

参考 [SSETransport.ts](file:///C:/Users/Administrator/Desktop/cc-haha-main/src/cli/transports/SSETransport.ts) 的完整实现：

```rust
type TransportState =
    | 'idle'       // 初始状态，等待连接
    | 'connected'  // 已连接
    | 'reconnecting'  // 正在重连
    | 'closing'    // 正在关闭
    | 'closed';   // 已关闭

// 关键设计点：
// 1. 只有 'idle' 或 'reconnecting' 状态才能调用 connect()
// 2. 连接成功后将状态设为 'connected' 并重置重试计数
// 3. 永久错误码 (401/403/404) 直接转换到 'closed'，不重试
// 4. 其他错误触发 handleConnectionError() 进入重连流程
```

### SSETransport 重连算法

```rust
const RECONNECT_BASE_DELAY_MS: u64 = 1_000;
const RECONNECT_MAX_DELAY_MS: u64 = 30_000;
const RECONNECT_GIVE_UP_MS: u64 = 600_000;  // 10分钟

impl SSETransport {
    fn handle_connection_error(&mut self) {
        // 1. 检查时间预算
        let elapsed = now - self.reconnect_start_time.unwrap_or(now);
        if elapsed > RECONNECT_GIVE_UP_MS {
            self.state = TransportState::Closed;
            self.on_close_callback();
            return;
        }

        // 2. 指数退避 + jitter
        let attempts = self.reconnect_attempts;
        let base_delay = RECONNECT_BASE_DELAY_MS * 2u64.pow(attempts - 1);
        let delay = base_delay.min(RECONNECT_MAX_DELAY_MS);
        let jitter = delay * 0.25 * random::<f64>() * 2.0 - 1.0;  // ±25%
        let final_delay = delay + jitter;

        // 3. 刷新认证头
        if let Some(refresh) = self.refresh_headers {
            self.headers.extend(refresh());
        }

        self.state = TransportState::Reconnecting;
        self.reconnect_attempts += 1;
        set_timeout(final_delay, || self.connect());
    }
}
```

### SSETransport 保活检测

```rust
const LIVENESS_TIMEOUT_MS: u64 = 45_000;  // 3倍保活间隔

impl SSETransport {
    fn reset_liveness_timer(&mut self) {
        self.clear_liveness_timer();
        self.liveness_timer = set_timeout(LIVENESS_TIMEOUT_MS, self.on_liveness_timeout);
    }

    fn on_liveness_timeout(&mut self) {
        // 45秒无任何消息（包括保活注释），判定连接死亡
        self.abort_controller.abort();
        self.handle_connection_error();
    }
}
```

### 去重机制

```rust
impl SSETransport {
    fn handle_sse_frame(&mut self, frame: SSEFrame) {
        if let Some(id) = frame.id {
            let seq_num = parse_int(id, 10);
            if !self.seen_sequence_nums.contains(seq_num) {
                self.seen_sequence_nums.insert(seq_num);
                self.last_sequence_num = seq_num;

                // 防止 Set 无限增长
                if self.seen_sequence_nums.len() > 1000 {
                    let threshold = self.last_sequence_num - 200;
                    self.seen_sequence_nums.retain(|&s| s >= threshold);
                }
            }
        }
    }
}
```

### withRetry 重试循环

参考 [withRetry.ts](file:///C:/Users/Administrator/Desktop/cc-haha-main/src/services/api/withRetry.ts)：

```rust
async fn* with_retry<T>(
    get_client: impl Fn() -> Future<Output = Result<Anthropic>>,
    operation: impl Fn(Anthropic, u32, RetryContext) -> Future<Output = Result<T>>,
    options: RetryOptions,
) -> AsyncGenerator<Error, T> {
    let max_retries = options.max_retries.unwrap_or(10);
    let mut consecutive_529_errors = options.initial_consecutive_529_errors.unwrap_or(0);
    let mut client = None;

    for attempt in 1..=max_retries + 1 {
        // 1. 检查信号
        if options.signal.aborted() {
            return Err(ApiError::UserAbort);
        }

        // 2. 获取或刷新客户端
        client = match &client {
            Some(c) if !needs_refresh => Some(c.clone()),
            _ => Some(get_client().await?),
        };

        match operation(client, attempt, retry_context).await {
            Ok(result) => return Ok(result),
            Err(e) => {
                // 3. 处理特定错误
                if is_529_error(&e) && source == QuerySource::Background {
                    return Err(e);  // 后台任务不重试 529
                }

                consecutive_529_errors += 1;
                if consecutive_529_errors >= 3 && options.fallback_model.is_some() {
                    return Err(FallbackTriggeredError(original, fallback));
                }

                // 4. 检查是否应重试
                if attempt > max_retries && !is_persistent_mode() {
                    return Err(CannotRetryError(e, retry_context));
                }

                // 5. 退避等待
                let delay = calculate_backoff_delay(attempt);
                sleep(delay).await;
            }
        }
    }
}
```

### 前台/后台查询源分类

```rust
const FOREGROUND_529_RETRY_SOURCES: &[&str] = &[
    "repl_main_thread",
    "sdk",
    "agent:custom",
    "agent:default",
    "agent:builtin",
    "compact",
    "hook_agent",
    "hook_prompt",
    "verification_agent",
    "auto_mode",
];

fn should_retry_529(source: &QuerySource) -> bool {
    FOREGROUND_529_RETRY_SOURCES.contains(&source.as_str())
        || source.is_undefined()  // 保守：未定义按前台处理
}
```

### 持久重试模式（无限制重试）

```rust
const PERSISTENT_MAX_BACKOFF_MS: u64 = 5 * 60 * 1000;  // 5分钟
const PERSISTENT_RESET_CAP_MS: u64 = 6 * 60 * 60 * 1000;  // 6小时
const HEARTBEAT_INTERVAL_MS: u64 = 30_000;

fn is_persistent_retry_enabled() -> bool {
    env::var("HARNESS_UNATTENDED_RETRY").is_ok()
}

fn handle_persistent_retry(error: &ApiError, attempt: u64) -> Result<(), ApiError> {
    if !is_persistent_retry_enabled() {
        return Err(error);
    }

    if is_transient_capacity_error(error) {
        // 无限制重试，但有最大退避限制
        let backoff = min(
            PERSISTENT_MAX_BACKOFF_MS,
            BASE_DELAY_MS * 2u64.pow(attempt.min(10)),
        );

        // 定期发送 keep-alive 防止连接空闲
        if attempt % 10 == 0 {
            send_heartbeat();
        }

        sleep(backoff).await;
        return Ok(());  // 继续重试
    }

    Err(error)
}
```

### 错误传播模式

```rust
#[derive(Debug, Error)]
pub enum HarnessError {
    #[error("API 请求失败: {source}")]
    ApiRequestFailed { #[from] source: reqwest::Error },

    #[error("工具执行失败: {tool} - {message}")]
    ToolFailed { tool: String, message: String },

    #[error("用户中止")]
    UserAbort,
}

// 错误是否应向用户展示
impl HarnessError {
    pub fn is_user_visible(&self) -> bool {
        match self {
            HarnessError::ToolFailed { .. } => true,
            HarnessError::UserAbort => true,
            HarnessError::ApiRequestFailed { .. } => false,  // 内部错误
            _ => false,
        }
    }

    pub fn should_log(&self) -> bool {
        match self {
            HarnessError::UserAbort => false,  // 用户主动取消，不记录
            _ => true,
        }
    }
}
```

---

## 统一错误封装设计（参考 DeepSeek-TUI）

参考 [error_taxonomy.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/error_taxonomy.rs)：

### 错误分类体系

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCategory {
    Network,         // 网络错误
    Authentication,  // 认证失败
    Authorization,   // 授权失败
    RateLimit,      // 限流
    Timeout,        // 超时
    InvalidInput,   // 无效输入
    Parse,          // 解析错误
    Tool,           // 工具错误
    State,          // 状态错误
    Internal,       // 内部错误
}

/// 错误严重级别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorSeverity {
    Info,      // 信息
    Warning,   // 警告
    Error,     // 错误
    Critical,  // 严重
}
```

### 统一错误信封

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorEnvelope {
    pub category: ErrorCategory,
    pub severity: ErrorSeverity,
    pub recoverable: bool,     // 是否可恢复
    pub code: String,         // 错误码
    pub message: String,       // 用户可见消息
}

impl ErrorEnvelope {
    /// 可恢复的内部错误（临时性问题）
    pub fn transient(message: impl Into<String>) -> Self {
        Self::new(
            ErrorCategory::Internal,
            ErrorSeverity::Warning,
            true,
            "transient",
            message,
        )
    }

    /// 不可恢复的内部错误（致命错误）
    pub fn fatal(message: impl Into<String>) -> Self {
        Self::new(
            ErrorCategory::Internal,
            ErrorSeverity::Error,
            false,
            "fatal",
            message,
        )
    }

    /// 认证失败（致命，阻塞会话）
    pub fn fatal_auth(message: impl Into<String>) -> Self {
        Self::new(
            ErrorCategory::Authentication,
            ErrorSeverity::Critical,
            false,
            "auth_fatal",
            message,
        )
    }

    /// 上下文溢出（无效输入，可通过 /compact 恢复）
    pub fn context_overflow(message: impl Into<String>) -> Self {
        Self::new(
            ErrorCategory::InvalidInput,
            ErrorSeverity::Error,
            true,
            "context_overflow",
            message,
        )
    }

    /// 临时网络错误
    pub fn network_recoverable(message: impl Into<String>) -> Self {
        Self::new(
            ErrorCategory::Network,
            ErrorSeverity::Warning,
            true,
            "network_recoverable",
            message,
        )
    }
}
```

### 错误分类辅助函数

```rust
impl ErrorEnvelope {
    /// 根据错误类别判断是否应该重试
    pub fn is_retryable(&self) -> bool {
        if !self.recoverable {
            return false;
        }

        match self.category {
            ErrorCategory::Network | ErrorCategory::Timeout | ErrorCategory::RateLimit => true,
            ErrorCategory::InvalidInput if self.code == "context_overflow" => true,
            _ => false,
        }
    }

    /// 是否应该升级处理（连续失败时）
    pub fn should_escalate(&self, consecutive_count: u32) -> bool {
        if consecutive_count < 2 {
            return false;
        }

        // 临时错误（网络/限流/超时）不升级
        match self.category {
            ErrorCategory::Network | ErrorCategory::RateLimit | ErrorCategory::Timeout => {
                return false;
            }
            _ => {}
        }

        true
    }
}
```
