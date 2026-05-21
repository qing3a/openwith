# Agent Loop 状态机文档

本文档描述 Agent Loop 的状态机设计、模式切换和权限管理。

## 状态机概览

```
                      ┌─────────┐
                      │  IDLE   │
                      └───┬─────┘
                          │ 收到用户输入
                          ▼
                      ┌──────────┐
            ┌─────────│ THINKING │─────────┐
            │         └──────────┘         │
            │   API 返回文本   API 返回工具调用
            ▼                               ▼
      ┌─────────┐                    ┌─────────┐
      │ OUTPUT  │                    │   ACT   │
      └───┬─────┘                    └───┬─────┘
          │ 完成                         │ 工具结果返回
          ▼                               ▼
      IDLE ◄──────────────────────── THINKING
```

## 状态定义

### IDLE
- **含义**：空闲状态，等待用户输入
- **入口**：程序启动、任务完成、错误恢复
- **出口**：收到 `UserMessage` 转入 `THINKING`

### THINKING
- **含义**：正在推理，可能调用 API 或工具
- **入口**：IDLE 收到用户输入、ACT 收到工具结果
- **出口**：
  - API 返回文本 → OUTPUT
  - API 返回工具调用 → ACT
  - API 返回错误 → ERROR

### ACT
- **含义**：正在执行工具调用
- **入口**：API 返回 `ToolCall`
- **出口**：
  - 工具执行成功 → THINKING（继续推理）
  - 工具执行失败 → ERROR 或 THINKING（根据错误类型）

### OUTPUT
- **含义**：正在流式输出文本
- **入口**：API 返回文本片段
- **出口**：
  - 流式输出完成 → IDLE（任务结束）或 THINKING（继续推理）

### ERROR
- **含义**：发生错误
- **入口**：API 错误、工具执行失败、状态转换异常
- **出口**：
  - 自动重试 → THINKING（使用指数退避）
  - 重试耗尽 → IDLE（通知用户）

### ERROR 状态重试流程

```
                        ┌─────────────────┐
                        │   进入 ERROR     │
                        │  记录错误日志     │
                        └────────┬────────┘
                                 │
                                 ▼
                    ┌────────────────────────┐
                    │   判断错误是否可重试     │
                    └────────────┬───────────┘
                                 │
              ┌──────────────────┴──────────────────┐
              │                                     │
              ▼                                     ▼
      ┌───────────────┐                   ┌───────────────┐
      │  可重试错误    │                   │ 不可重试错误   │
      │ (网络/限流)    │                   │ (认证/权限)    │
      └───────┬───────┘                   └───────┬───────┘
              │                                     │
              ▼                                     ▼
      ┌───────────────┐                   ┌───────────────┐
      │ attempt < MAX │                   │  转换到 IDLE  │
      └───────┬───────┘                   │  通知用户     │
              │                           └───────────────┘
      ┌───────┴───────┐
      │               │
      ▼               ▼
  attempt++      attempt >= MAX
      │               │
      │               ▼
      │       ┌───────────────┐
      │       │  转换到 IDLE   │
      │       │  通知用户失败  │
      │       └───────────────┘
      ▼
┌─────────────────┐
│  计算退避延迟    │
│  delay = min(   │
│    base * 2^n,  │
│    max_delay    │
│  ) + jitter     │
└────────┬────────┘
         │
         ▼
┌─────────────────┐
│  sleep(delay)   │
│  等待退避        │
└────────┬────────┘
         │
         ▼
┌─────────────────┐
│  转换到 THINKING │
│  继续处理        │
└─────────────────┘
```

### 重试配置参数

```rust
struct RetryConfig {
    pub max_attempts: u32,        // 最大重试次数 (默认 10)
    pub base_delay_ms: u64,       // 基础延迟 (默认 500ms)
    pub max_delay_ms: u64,        // 最大延迟 (默认 30000ms)
    pub backoff_multiplier: f64,  // 退避倍数 (默认 2.0)
    pub jitter: bool,             // 是否添加随机抖动
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_attempts: 10,
            base_delay_ms: 500,
            max_delay_ms: 30_000,
            backoff_multiplier: 2.0,
            jitter: true,
        }
    }
}

impl RetryConfig {
    pub fn calculate_delay(&self, attempt: u32) -> Duration {
        let delay = self.base_delay_ms as f64
            * self.backoff_multiplier.powi(attempt as i32);
        let delay = delay.min(self.max_delay_ms as f64);

        if self.jitter {
            let jitter_range = delay * 0.1; // ±10% 抖动
            let jitter = (rand::random::<f64>() * 2.0 - 1.0) * jitter_range;
            delay += jitter;
        }

        Duration::from_millis(delay as u64)
    }
}
```

### 不同错误类型的重试策略

| 错误类型 | 是否重试 | 最大次数 | 退避策略 |
|---------|---------|---------|---------|
| 网络超时 | ✅ | 10 | 指数退避 |
| 429 Rate Limit | ✅ | 10 | 使用 `retry_after` 或退避 |
| 529 Service Unavailable | ⚠️ 视情况 | 3 | 严格限制 |
| 401 Unauthorized | ❌ | 0 | 直接失败 |
| 403 Forbidden | ❌ | 0 | 直接失败 |
| 模型不支持 | ❌ | 0 | 直接失败 |
| 上下文超长 | ❌ | 0 | 直接失败 |

### 任务上下文与取消机制

借鉴 cc-haha 的设计，定义任务终止判断函数：

```rust
/**
 * 判断任务是否处于终端状态（不会再转换）
 * 用于：
 * - 防止向已死亡的 teammate 注入消息
 * - 从 AppState 中清除已完成任务
 - 孤立任务清理路径
 */
pub fn is_terminal_state(state: &AgentState) -> bool {
    matches!(state, AgentState::Idle)
}

pub fn is_terminal_task_status(status: &TaskStatus) -> bool {
    matches!(status, TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Killed)
}
```

**任务状态枚举**：
```rust
#[derive(Clone, Copy, Debug)]
pub enum TaskStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Killed,
}
```

---

## 任务上下文与取消机制

### TaskContext 结构

每个任务携带上下文，用于取消和状态管理：

```rust
pub struct TaskContext {
    pub abort_controller: AbortController,
    pub get_app_state: Arc<dyn Fn() -> AppState + Send + Sync>,
    pub set_app_state: Arc<dyn Fn(Arc<AppState>) -> Arc<AppState> + Send + Sync>,
}

impl TaskContext {
    pub fn is_aborted(&self) -> bool {
        self.abort_controller.is_aborted()
    }

    pub fn abort(&self) {
        self.abort_controller.abort();
    }
}
```

### 任务取消流程

```
用户按 Ctrl+C 或输入 /abort
         │
         ▼
┌─────────────────────────────────┐
│  设置 abort_controller.aborted   │
│  (所有 check 点会感知到)          │
└─────────────────────────────────┘
         │
         ├───► Tool Executor: 停止当前工具执行
         │
         ├───► API Handler: 取消 pending 请求
         │
         └───► Agent Loop: 转换到 IDLE 状态
                       │
                       ▼
              清理 pending 任务
              通知用户已取消
```

### 中断点检查

工具执行和 API 调用应定期检查取消信号：

```rust
async fn execute_long_running_tool(
    call: ToolCall,
    context: &TaskContext,
) -> Result<ToolResult> {
    // 定期检查中断
    let check_interval = 10; // 每 10 次循环检查一次

    for (i, chunk) in work_chunks.enumerate() {
        if i % check_interval == 0 {
            if context.is_aborted() {
                return Err(ToolError::UserCancelled.into());
            }
        }
        // 执行工作...
    }

    Ok(result)
}
```

---

## 模式定义 (Plan / Agent / YOLO)

### Plan 模式
- **用途**：仅生成计划，不执行任何操作
- **权限**：
  - ❌ 禁止执行工具
  - ❌ 禁止写文件
  - ❌ 禁止运行 Shell
  - ✅ 允许读取文件
  - ✅ 允许生成计划文本
- **最大轮次**：5 轮（防止无限循环）
- **适用场景**：
  - 用户要求"先看看要做什么"
  - 高风险操作前的规划确认

### Agent 模式（默认）
- **用途**：完整推理和执行
- **权限**：
  - ✅ 允许执行工具
  - ✅ 允许写文件
  - ✅ 允许运行 Shell
  - ⚠️ 危险命令需用户确认
- **最大轮次**：50 轮
- **适用场景**：日常开发任务

### YOLO 模式
- **用途**：自由执行，跳过确认
- **权限**：
  - ✅ 允许执行工具
  - ✅ 允许写文件
  - ✅ 允许运行 Shell
  - ❌ 不需要确认
- **最大轮次**：100 轮
- **适用场景**：
  - 明确的简单任务
  - 批量自动化操作

---

## 模式切换

```rust
enum ModeSwitch {
    ToPlan,
    ToAgent,
    ToYolo,
}
```

### 切换规则

| 当前模式 | 切换条件 | 目标模式 | 权限变更 |
|---------|---------|---------|---------|
| Plan | 用户确认计划 | Agent | 解锁工具执行 |
| Agent | 用户输入 `!yolo` | Yolo | 跳过确认 |
| Yolo | 遇到危险命令 | Agent | 恢复确认要求 |
| Any | 用户输入 `!plan` | Plan | 锁定工具执行 |

### 切换时的上下文保留

模式切换时，Context Engine 的状态（包括会话历史、摘要）必须保留：

```rust
struct AgentContext {
    state: AgentState,
    mode: AgentMode,
    history: Vec<Message>,
    history_summary: Option<String>,
    current_task: Option<String>,
    constraints: Vec<String>,
}
```

---

## 权限检查

每个工具调用前必须检查权限：

```rust
fn check_permission(mode: AgentMode, tool: &ToolCall) -> Result<()> {
    let permissions = mode.permissions();

    match tool {
        ToolCall::ReadFile(_) => Ok(()),

        ToolCall::WriteFile(_) | ToolCall::EditFile(_) => {
            if permissions.can_write_files {
                Ok(())
            } else {
                Err(Error::PermissionDenied("write_files".into()))
            }
        }

        ToolCall::RunShell { command, .. } => {
            if !permissions.can_run_shell {
                return Err(Error::PermissionDenied("run_shell".into()));
            }

            if is_dangerous(command) && permissions.dangerous_commands_require_confirmation {
                return Err(Error::NeedsConfirmation(command.clone()));
            }

            Ok(())
        }

        ToolCall::McpRequest { .. } => {
            if permissions.can_execute_tools {
                Ok(())
            } else {
                Err(Error::PermissionDenied("mcp".into()))
            }
        }

        _ => Ok(()),
    }
}
```

---

## 超时和重试

### 状态超时

| 状态 | 超时时间 | 行为 |
|-----|---------|------|
| THINKING | 60s | 视为无响应，尝试恢复 |
| ACT | 120s (可配置) | 强制终止工具调用 |
| OUTPUT | 无限制 | 等待流式完成 |

### 重试策略

```rust
struct RetryPolicy {
    max_attempts: u32,
    base_delay_ms: u64,
    max_delay_ms: u64,
    backoff_multiplier: f64,
}

impl RetryPolicy {
    fn calculate_delay(&self, attempt: u32) -> Duration {
        let delay = self.base_delay_ms * (self.backoff_multiplier.powi(attempt as i32));
        Duration::from_millis(delay.min(self.max_delay_ms))
    }
}
```

默认重试配置：
- 最大尝试次数：3
- 基础延迟：1000ms
- 最大延迟：10000ms
- 退避倍数：2.0

---

## 状态持久化

为支持断点恢复，状态机状态可以序列化：

```rust
#[derive(Serialize, Deserialize)]
struct PersistedState {
    agent_state: AgentState,
    agent_mode: AgentMode,
    pending_tool_calls: Vec<ToolCallId>,
    conversation_history: Vec<Message>,
    last_api_request_id: Option<String>,
}
```

持久化时机：
- 每次状态转换前
- 工具调用发起时
- 定期保存（每 30 秒）

---

## 调试接口

### 状态检查命令

```
/state          - 显示当前状态和模式
/history        - 显示会话历史
/summary        - 显示当前摘要
/pending        - 显示待处理的工具调用
```

### 强制切换

```
/mode plan      - 切换到 Plan 模式
/mode agent     - 切换到 Agent 模式
/mode yolo      - 切换到 YOLO 模式
/abort          - 中止当前任务
```

---

## 代码级设计模式

### 状态机实现

参考 Task.ts 和 state machine 的设计：

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentState {
    Idle,
    Thinking,
    Act,
    Output,
    Error,
}

pub struct StateMachine {
    current: AgentState,
    mode: AgentMode,
    context: AgentContext,
    error_handler: Box<dyn ErrorHandler>,
}

impl StateMachine {
    pub fn new(mode: AgentMode) -> Self {
        Self {
            current: AgentState::Idle,
            mode,
            context: AgentContext::new(),
            error_handler: Box::new(DefaultErrorHandler),
        }
    }

    pub fn transition(&mut self, event: StateEvent) -> Result<()> {
        let next_state = self.calculate_next_state(event)?;

        if self.is_valid_transition(self.current, next_state) {
            self.on_exit(self.current)?;
            self.current = next_state;
            self.on_enter(self.current)?;
            Ok(())
        } else {
            Err(Error::InvalidStateTransition {
                from: self.current,
                to: next_state,
            })
        }
    }

    fn calculate_next_state(&self, event: StateEvent) -> Result<AgentState> {
        match (self.current, event) {
            // IDLE 状态
            (Idle, UserMessage(_)) => Ok(Thinking),

            // THINKING 状态
            (Thinking, ApiResponse { result: Text(_), .. }) => Ok(Output),
            (Thinking, ApiResponse { result: ToolCalls(_), .. }) => Ok(Act),
            (Thinking, ApiError(e)) => self.handle_error(e),

            // ACT 状态
            (Act, ToolResult(Ok(_))) => Ok(Thinking),
            (Act, ToolResult(Err(e))) => self.handle_tool_error(e),

            // OUTPUT 状态
            (Output, StreamComplete) => Ok(Idle),
            (Output, ContinueThinking) => Ok(Thinking),

            // ERROR 状态
            (Error, RetrySuccess) => Ok(Thinking),
            (Error, RetryFailed) => Ok(Idle),

            // 任意状态
            (s, Abort) if s != Idle => {
                self.context.abort();
                Ok(Idle)
            }

            _ => Err(Error::UnexpectedEvent { state: self.current, event }),
        }
    }

    fn is_valid_transition(&self, from: AgentState, to: AgentState) -> bool {
        matches!(
            (from, to),
            (Idle, Thinking)
                | (Thinking, Output | Act | Error | Idle)
                | (Act, Thinking | Error | Idle)
                | (Output, Idle | Thinking)
                | (Error, Idle | Thinking)
        )
    }
}
```

### 状态事件枚举

```rust
#[derive(Debug, Clone)]
pub enum StateEvent {
    UserMessage(String),
    ApiResponse {
        result: ApiResult,
        request_id: String,
    },
    ToolResult(Result<ToolOutput, ToolError>),
    StreamComplete,
    ContinueThinking,
    ApiError(ApiError),
    RetrySuccess,
    RetryFailed,
    Abort,
    Timeout,
}

pub enum ApiResult {
    Text(String),
    ToolCalls(Vec<ToolCall>),
    Done,
}
```

### 状态转换钩子

```rust
trait StateHooks {
    fn on_enter(&mut self, state: AgentState) -> Result<()>;
    fn on_exit(&mut self, state: AgentState) -> Result<()>;
}

struct LoggingHooks;

impl StateHooks for LoggingHooks {
    fn on_enter(&mut self, state: AgentState) -> Result<()> {
        info!(state = ?state, "Entering state");
        Ok(())
    }

    fn on_exit(&mut self, state: AgentState) -> Result<()> {
        debug!(state = ?state, "Exiting state");
        Ok(())
    }
}
```

### 错误处理策略

```rust
#[derive(Clone, Copy)]
pub enum ErrorStrategy {
    RetryWithBackoff,
    RetryImmediately,
    FallbackModel,
    FailFast,
    Propagate,
}

pub struct ErrorHandlerConfig {
    pub strategy: ErrorStrategy,
    pub max_attempts: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
}

impl ErrorHandler {
    fn handle(&self, error: &ApiError, context: &RetryContext) -> ErrorAction {
        match error {
            ApiError::NetworkError(_) if context.attempts < self.config.max_attempts => {
                ErrorAction::RetryWithBackoff {
                    delay_ms: self.calculate_backoff(context.attempts),
                }
            }

            ApiError::RateLimited { retry_after } => {
                ErrorAction::RetryAfter(Duration::from_secs(*retry_after))
            }

            ApiError::ServiceUnavailable(_) => {
                if context.attempts < self.config.max_attempts {
                    ErrorAction::RetryWithBackoff {
                        delay_ms: self.calculate_backoff(context.attempts),
                    }
                } else {
                    ErrorAction::FallbackModel
                }
            }

            ApiError::AuthenticationFailed(_) => ErrorAction::FailFast,

            _ => ErrorAction::Propagate,
        }
    }
}
```

### Agent Loop 主循环

```rust
pub async fn run_agent_loop(
    initial_mode: AgentMode,
    input: impl Stream<Item = UserInput>,
) -> Result<()> {
    let mut machine = StateMachine::new(initial_mode);
    machine.transition(StateEvent::UserMessage("start".into()))?;

    let mut input = input.fuse();
    let mut api_stream = ApiStream::new();

    loop {
        tokio::select! {
            // 用户输入
            Some(input) = input.next() => {
                match input {
                    UserInput::Message(text) => {
                        machine.transition(StateEvent::UserMessage(text))?;
                    }
                    UserInput::Abort => {
                        machine.transition(StateEvent::Abort)?;
                    }
                }
            }

            // API 流式响应
            Some(response) = api_stream.next() => {
                match response? {
                    ApiResponse::Text(text) => {
                        machine.transition(StateEvent::ApiResponse {
                            result: ApiResult::Text(text),
                            request_id: api_stream.current_request_id(),
                        })?;
                    }
                    ApiResponse::ToolCall(call) => {
                        machine.transition(StateEvent::ApiResponse {
                            result: ApiResult::ToolCalls(vec![call]),
                            request_id: api_stream.current_request_id(),
                        })?;
                    }
                    ApiResponse::Done => {
                        machine.transition(StateEvent::StreamComplete)?;
                    }
                }
            }

            // 工具执行结果
            Some(result) = machine.pending_tool_result() => {
                machine.transition(StateEvent::ToolResult(result))?;
            }

            // 超时
            _ = tokio::time::sleep(Duration::from_secs(60)) => {
                if machine.is_idle() {
                    continue;
                }
                warn!("State machine timeout, triggering abort");
                machine.transition(StateEvent::Abort)?;
            }

            // 状态机到达终止状态
            () = machine.wait_for_terminal() => {
                break;
            }
        }
    }

    Ok(())
}
```

### 任务取消的完整实现

```rust
pub struct TaskContext {
    abort_controller: Arc<AbortController>,
    cancellation_token: CancellationToken,
}

impl TaskContext {
    pub fn new() -> Self {
        Self {
            abort_controller: Arc::new(AbortController::new()),
            cancellation_token: CancellationToken::new(),
        }
    }

    pub fn is_aborted(&self) -> bool {
        self.abort_controller.is_aborted()
            || self.cancellation_token.is_cancelled()
    }

    pub fn abort(&self) {
        self.abort_controller.abort();
        self.cancellation_token.cancel();
    }
}

// 所有 async 操作都应该接受 CancellationToken
async fn api_request(
    request: ChatRequest,
    token: CancellationToken,
) -> Result<ChatResponse> {
    let response = tokio::time::timeout(
        Duration::from_secs(120),
        async {
            loop {
                let result = send_request(&request).await;
                match result {
                    Ok(resp) => return Ok(resp),
                    Err(e) if e.is_retryable() && !token.is_cancelled() => {
                        sleep(Duration::from_secs(1)).await;
                        continue;
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    ).await?;

    token.check_cancelled()?;
    response
}
```

### 轮次限制保护

```rust
struct TurnGuard {
    max_turns: u32,
    current_turns: u32,
}

impl TurnGuard {
    fn new(max_turns: u32) -> Self {
        Self {
            max_turns,
            current_turns: 0,
        }
    }

    fn record_turn(&mut self) -> Result<()> {
        self.current_turns += 1;
        if self.current_turns >= self.max_turns {
            return Err(Error::MaxTurnsExceeded {
                max: self.max_turns,
            });
        }
        Ok(())
    }

    fn get_remaining(&self) -> u32 {
        self.max_turns - self.current_turns
    }
}

// 不同模式的轮次限制
impl AgentMode {
    fn max_turns(&self) -> u32 {
        match self {
            AgentMode::Plan => 5,
            AgentMode::Agent => 50,
            AgentMode::Yolo => 100,
        }
    }
}
```

---

## LoopGuard 防重复执行机制

参考 DeepSeek-TUI 的 [loop_guard.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/core/engine/loop_guard.rs)：

### 防止重复工具调用

DeepSeek-TUI 发现模型有时候会重复执行相同的工具调用（特别是失败后重试时）。LoopGuard 通过 hash 工具名和参数来检测重复：

```rust
const IDENTICAL_CALL_BLOCK_THRESHOLD: u32 = 3;
const FAILURE_WARN_THRESHOLD: u32 = 3;
const FAILURE_HALT_THRESHOLD: u32 = 8;

#[derive(Debug, Default)]
pub struct LoopGuard {
    call_counts: HashMap<(String, u64), u32>,      // 相同调用计数
    failure_counts: HashMap<String, u32>,            // 失败计数
}

impl LoopGuard {
    /// 记录一次工具调用尝试
    pub fn record_attempt(&mut self, tool: &str, args: &Value) -> AttemptDecision {
        let key = (tool.to_string(), hash_args(args));
        let count = self.call_counts.entry(key).or_insert(0);
        *count = count.saturating_add(1);

        if *count >= IDENTICAL_CALL_BLOCK_THRESHOLD {
            return AttemptDecision::Block(format!(
                "Blocked: this exact call (`{tool}` with these arguments) has already run {count} times this turn. Stop retrying it unchanged. Either change the arguments or pick a different tool."
            ));
        }
        AttemptDecision::Proceed
    }

    /// 记录工具执行结果
    pub fn record_outcome(&mut self, tool: &str, ok: bool) -> OutcomeDecision {
        let failures = self.failure_counts.entry(tool.to_string()).or_insert(0);

        if ok {
            *failures = 0;
            return OutcomeDecision::Continue;
        }

        *failures = failures.saturating_add(1);

        if *failures >= FAILURE_HALT_THRESHOLD {
            return OutcomeDecision::Halt(format!(
                "Stop retrying `{tool}` - it has failed {failures} consecutive times. Choose a different approach."
            ));
        }

        if *failures == FAILURE_WARN_THRESHOLD {
            return OutcomeDecision::Warn(format!(
                "Tool `{tool}` has failed {failures} consecutive times this turn."
            ));
        }

        OutcomeDecision::Continue
    }
}

/// 对工具参数进行确定性 hash
fn hash_args(args: &Value) -> u64 {
    let mut canonical = String::new();
    write_canonical_json(args, &mut canonical);
    let mut hasher = DefaultHasher::new();
    canonical.hash(&mut hasher);
    hasher.finish()
}

/// 写入规范化 JSON（保证相同参数产生相同 hash）
fn write_canonical_json(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(v) => out.push_str(if *v { "true" } else { "false" }),
        Value::Number(v) => out.push_str(&v.to_string()),
        Value::String(v) => out.push_str(&serde_json::to_string(v).unwrap()),
        Value::Array(values) => {
            out.push('[');
            for (idx, item) in values.iter().enumerate() {
                if idx > 0 { out.push(','); }
                write_canonical_json(item, out);
            }
            out.push(']');
        }
        Value::Object(values) => {
            out.push('{');
            let mut entries: Vec<_> = values.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));  // 按 key 排序保证确定性
            for (idx, (key, item)) in entries.into_iter().enumerate() {
                if idx > 0 { out.push(','); }
                out.push_str(&serde_json::to_string(key).unwrap());
                out.push(':');
                write_canonical_json(item, out);
            }
            out.push('}');
        }
    }
}
```

### LoopGuard 决策类型

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttemptDecision {
    Proceed,                    // 允许执行
    Block(String),             // 阻止执行
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutcomeDecision {
    Continue,                  // 继续
    Warn(String),              // 警告但继续
    Halt(String),             // 停止
}
```

### 在 Agent Loop 中使用

```rust
impl AgentLoop {
    async fn execute_tool(&mut self, call: ToolCall) -> Result<ToolResult> {
        let args_json = serde_json::to_value(&call.args)?;

        // 1. 检查是否重复调用
        match self.loop_guard.record_attempt(&call.name, &args_json) {
            AttemptDecision::Block(msg) => {
                return Err(ToolError::Blocked(msg).into());
            }
            AttemptDecision::Proceed => {}
        }

        // 2. 执行工具
        let result = self.tool_executor.execute(call).await;

        // 3. 记录结果
        let ok = result.is_ok();
        match self.loop_guard.record_outcome(tool_name, ok) {
            OutcomeDecision::Halt(msg) => {
                self.emit_warning(msg);
            }
            OutcomeDecision::Warn(msg) => {
                self.emit_warning(msg);
            }
            OutcomeDecision::Continue => {}
        }

        result
    }
}
```

### 决策流程图

```
工具调用发起
      │
      ▼
┌─────────────────────────────────┐
│  LoopGuard.record_attempt()     │
│  hash(工具名 + 参数)            │
└─────────────────────────────────┘
      │
      ▼
┌─────────────────────────────────┐
│  调用次数 >= 3 ?                │
│  (IDENTICAL_CALL_BLOCK_THRESHOLD)│
└─────────────────────────────────┘
      │
    Yes │ No
      │   │
      ▼   │
┌──────────────┐                  │
│ BLOCK        │                  │
│ 返回错误     │                  │
└──────────────┘                  │
                                ▼
                    ┌─────────────────────────────────┐
                    │  实际执行工具                    │
                    └─────────────────────────────────┘
                                │
                                ▼
                    ┌─────────────────────────────────┐
                    │  LoopGuard.record_outcome()     │
                    │  连续失败计数                    │
                    └─────────────────────────────────┘
                                │
                                ▼
                    ┌─────────────────────────────────┐
                    │  失败次数 >= 8 ?                 │
                    │  (FAILURE_HALT_THRESHOLD)        │
                    └─────────────────────────────────┘
                      │                  │
                    Yes                  No
                      │                  │
                      ▼                  ▼
              ┌──────────────┐    ┌─────────────────────┐
              │ HALT         │    │ 失败次数 == 3 ?      │
              │ 停止重试     │    └─────────────────────┘
              └──────────────┘            │Yes
                                          ▼
                                    ┌──────────────┐
                                    │ WARN         │
                                    │ 警告但继续   │
                                    └──────────────┘
```

---

## Cycle Manager Checkpoint-Restart（参考 DeepSeek-TUI）

参考 [cycle_manager.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/cycle_manager.rs)：

### 问题背景

DeepSeek V4 的检索降级从 256K token 开始：
- 8K: 0.90
- 64K: 0.87
- 128K: 0.85
- 256K: 0.76
- 512K: 0.66
- 1M: 0.59

有损压缩会产生 "Frankenstein" 上下文（半原文、半改写），模型无法区分。

### 解决方案：Checkpoint-Restart

给每个 cycle 一个 **同质化的全新上下文**：
- 原始 system prompt
- 结构化工作状态（清单 / 策略 / 工作集 / 子 agent 快照）
- 模型精选的自由形式 briefing（最多 ~3K tokens）
- 之前的 cycle 存档到 JSONL 以便未来 `recall_archive` 工具检索

### Cycle 配置

```rust
/// 默认 token 阈值，触发 cycle 边界
pub const DEFAULT_CYCLE_THRESHOLD_TOKENS: usize = 768_000;

/// 默认 briefing token 上限
pub const DEFAULT_BRIEFING_MAX_TOKENS: usize = 3_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCycleConfig {
    pub threshold_tokens: usize,
    pub briefing_max_tokens: usize,
}

impl Default for ModelCycleConfig {
    fn default() -> Self {
        Self {
            threshold_tokens: DEFAULT_CYCLE_THRESHOLD_TOKENS,
            briefing_max_tokens: DEFAULT_BRIEFING_MAX_TOKENS,
        }
    }
}
```

### Carry-Forward 层次

| 层次 | 来源 | 描述 |
|-----|------|------|
| Auto-Preserved | 确定性，无 agent 判决 | system prompt、SharedTodoList、SharedPlanState、working set paths、open sub-agent snapshots、mode / workspace / cwd、user's last unsent message |
| Free-form Briefing | 模型精选，包装为 `<carry_forward>` | decisions made + why, constraints discovered, hypotheses being tested, approaches that failed, open questions |

**注意**：工具输出字节、文件内容、逐轮摘要 **显式不包含在 briefing 中** —— 它们在存档中或可从磁盘恢复。

### Cycle 触发条件

```rust
impl CycleManager {
    pub fn should_advance_cycle(
        &self,
        current_input_tokens: usize,
        config: &ModelCycleConfig,
        mode: AppMode,
    ) -> bool {
        // 1. Token 阈值（768K 默认）
        if current_input_tokens >= config.threshold_tokens {
            return true;
        }

        // 2. Phase guard：仅在干净 turn 边界调用
        //    （无进行中工具、无流式处理、无确认模态）
        false
    }
}
```

### 决策流程

```
Turn 结束
    │
    ▼
┌─────────────────────────────────────┐
│  should_advance_cycle() ?          │
│  - current tokens >= threshold ?   │
│  - clean turn boundary ?          │
└─────────────────────────────────────┘
    │
    Yes │ No
      │   │
      ▼   │
┌──────────────────┐                 │
│ Archive Cycle    │                 │
│ 到 JSONL        │                 │
└──────────────────┘                 │
                              ▼
                    ┌─────────────────────────────────┐
                    │  Generate Carry-Forward Briefing  │
                    │  (model-curated, max 3K tokens)    │
                    └─────────────────────────────────┘
                              │
                              ▼
                    ┌─────────────────────────────────┐
                    │  Start New Cycle                │
                    │  - fresh context                │
                    │  - preserved state + briefing   │
                    └─────────────────────────────────┘
                              │
                        Turn 继续
```

---

## Streaming 流式处理（参考 DeepSeek-TUI）

参考 [streaming.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/core/engine/streaming.rs)：

### 流式处理配置

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ContentBlockKind {
    Text,
    Thinking,
    ToolUse,
}

#[derive(Debug, Clone)]
pub(super) struct ToolUseState {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) input: serde_json::Value,
    pub(super) caller: Option<ToolCaller>,
    pub(super) input_buffer: String,
}

/// 等待单个流块的默认最大时间（静默超时）
pub(super) const DEFAULT_STREAM_CHUNK_TIMEOUT_SECS: u64 = 300;
pub(super) const MIN_STREAM_CHUNK_TIMEOUT_SECS: u64 = 1;
pub(super) const MAX_STREAM_CHUNK_TIMEOUT_SECS: u64 = 3600;
pub(super) const STREAM_IDLE_TIMEOUT_ENV: &str = "DEEPSEEK_STREAM_IDLE_TIMEOUT_SECS";

/// 文本/思考内容的最大总字节数
pub(super) const STREAM_MAX_CONTENT_BYTES: usize = 10 * 1024 * 1024;

/// 完整流墙钟时长的安全兜底（30 分钟）
pub(super) const STREAM_MAX_DURATION_SECS: u64 = 1800;

/// 连续可恢复流错误的硬帽
pub(super) const MAX_STREAM_ERRORS_BEFORE_FAIL: u32 = 5;

/// 透明流级重试的上限（仅在任何内容接收到之前）
pub(super) const MAX_TRANSPARENT_STREAM_RETRIES: u32 = 2;
```

### 静默超时函数

```rust
pub(super) fn stream_chunk_timeout_secs() -> u64 {
    stream_chunk_timeout_secs_from_env(std::env::var(STREAM_IDLE_TIMEOUT_ENV).ok().as_deref())
}

fn stream_chunk_timeout_secs_from_env(value: Option<&str>) -> u64 {
    value
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(DEFAULT_STREAM_CHUNK_TIMEOUT_SECS)
        .clamp(MIN_STREAM_CHUNK_TIMEOUT_SECS, MAX_STREAM_CHUNK_TIMEOUT_SECS)
}
```

### 透明重试决策

```rust
pub(super) fn should_transparently_retry_stream(
    any_content_received: bool,
    transparent_attempts: u32,
    cancelled: bool,
) -> bool {
    !any_content_received && transparent_attempts < MAX_TRANSPARENT_STREAM_RETRIES && !cancelled
}
```

### 工具调用标记

```rust
pub(crate) const TOOL_CALL_START_MARKERS: [&str; 5] = [
    "[TOOL_CALL]",
    "<deepseek:tool_call",
    "<tool_call",
    "<invoke ",
    "<function_calls>",
];

pub(crate) const TOOL_CALL_END_MARKERS: [&str; 5] = [
    "[/TOOL_CALL]",
    "</deepseek:tool_call>",
    "</tool_call",
    "</invoke>",
    "</function_calls>",
];
```

### 超时层次

| 超时类型 | 值 | 触发条件 |
|---------|----|---------|
| 静默超时 | 300 秒 (5 分钟) | 无 SSE 块接收，重置于每个块 |
| 内容上限 | 10 MB | 文本/思考内容字节数 |
| 墙钟兜底 | 1800 秒 (30 分钟) | 完整流时长 |
| 连续错误 | 5 | 可恢复流错误次数 |
| 透明重试 | 2 | 无内容接收前重试 |
