# OpenWith Harness 架构蓝图

本文档描述 OpenWith Harness 项目的模块划分、职责边界和依赖关系。

## 模块概览

```
┌─────────────────────────────────────────────────────────────────┐
│                         TUI Layer                                │
│                   (ratatui + crossterm)                          │
│              输入捕获 → 渲染 → 与 Agent Loop 通信                  │
└─────────────────────────────────────────────────────────────────┘
                                │
                                ▼
┌─────────────────────────────────────────────────────────────────┐
│                       Agent Loop                                 │
│            状态机：Plan / Agent / YOLO 三种模式                   │
│                    决策引擎 + 模式切换                             │
└─────────────────────────────────────────────────────────────────┘
            │                           │
            ▼                           ▼
┌───────────────────────┐   ┌───────────────────────────────────┐
│    Context Engine     │   │         Tool Executor              │
│  - 前缀缓存            │   │  - 内置工具 (文件/PTY/diff)         │
│  - 动态约束注入         │   │  - MCP 客户端 (子进程通信)         │
│  - 会话摘要            │   │  - 工具结果格式化                   │
│  - 项目感知            │   └───────────────────────────────────┘
│  - Token 预算管理      │
└───────────────────────┘
            │
            ▼
┌───────────────────────┐   ┌───────────────────────────────────┐
│    File Awareness     │   │          API Gateway               │
│  - notify 监听        │   │  - HTTP/SSE 通信                   │
│  - tree-sitter 索引   │   │  - 多模型路由                       │
│  - 代码关联分析        │   │  - 流式解析 (Server-Sent Events)    │
└───────────────────────┘   └───────────────────────────────────┘
            │                           │
            ▼                           ▼
┌─────────────────────────────────────────────────────────────────┐
│                    Multi-Agent Scheduler                        │
│              Sub-agent 池 + Team-agent 注册表                    │
└─────────────────────────────────────────────────────────────────┘
```

## 模块详细定义

### 1. TUI Layer (`src/tui/`)

**职责**：
- 使用 ratatui 构建终端用户界面
- 捕获键盘输入和鼠标事件
- 渲染聊天消息、代码块、进度指示器
- 与 Agent Loop 通过 channel 通信

**输入**：
- 用户键盘/鼠标事件
- Agent Loop 推送的消息和状态更新

**输出**：
- 渲染后的 TUI 界面
- 用户事件转发给 Agent Loop

**依赖**：
- ratatui, crossterm
- 与 Agent Loop 通过 `mpsc` channel 双向通信

---

### 2. Agent Loop (`src/agent/`)

**职责**：
- 实现状态机，处理 IDLE / THINKING / OUTPUT / ACT 状态转换
- 管理 Plan / Agent / YOLO 三种运行模式
- 协调 Context Engine 和 Tool Executor
- 处理流式响应，分发文本输出和工具调用

**输入**：
- TUI 层转发的用户消息
- Tool Executor 返回的工具执行结果
- Context Engine 构建的请求上下文

**输出**：
- 文本消息 → TUI 层渲染
- 工具调用 → Tool Executor 执行
- 模式切换事件 → 各模块协调

**依赖**：
- Context Engine (获取请求上下文)
- Tool Executor (执行工具调用)
- TUI Layer (输出结果)

---

### 3. Context Engine (`src/context/`)

**职责**：
- 管理静态前缀 (KV Cache 友好)
- 动态注入约束条件
- 会话历史摘要压缩 (每 10 轮触发)
- 代码关联分析 (基于 tree-sitter)
- Token 预算管理 (默认 32K 上限)

**输入**：
- 用户任务描述
- 约束条件列表
- 相关文件路径列表
- 完整会话历史

**输出**：
- `ChatRequest` 结构，用于 API Gateway
- 摘要后的会话历史

**依赖**：
- File Awareness (获取代码关联分析结果)

---

### 4. Tool Executor (`src/tools/`)

**职责**：
- 执行内置工具：read_file, write_file, run_shell, diff, search_code, read_lints
- 管理 MCP 客户端生命周期 (子进程启动/通信/停止)
- 实现 shell 命令分级安全策略
- 格式化工具执行结果返回给 Agent Loop

**输入**：
- `ToolCall` 枚举 (ReadFile, WriteFile, RunShell, Diff, McpRequest...)
- MCP 服务器配置

**输出**：
- `ToolResult` 结构 (成功/失败、输出内容、diff 信息)

**依赖**：
- 子进程管理 (tokio::process)
- MCP 协议实现 (JSON-RPC over stdio)

---

### 5. File Awareness (`src/file_watch/`)

**职责**：
- 使用 notify 监听文件系统变化
- 使用 tree-sitter 解析代码，提取语法树
- 建立代码索引，支持函数/类型/调用关系查询
- 增量更新索引

**输入**：
- 项目文件路径
- 文件系统事件 (create, modify, delete)

**输出**：
- 代码关联分析结果 (函数定义位置、调用链)
- 增量索引更新事件

**依赖**：
- notify (文件系统监听)
- tree-sitter (语法解析)

---

### 6. API Gateway (`src/api/`)

**职责**：
- 封装 HTTP 请求到各大模型 API
- 实现多模型路由 (根据任务类型选择模型)
- 解析 SSE 流式响应
- 处理 API 错误和重试

**输入**：
- `ChatRequest` 结构 (来自 Context Engine)
- 模型配置

**输出**：
- 流式文本片段 → TUI 层
- 工具调用指令 → Agent Loop
- API 错误 → 错误处理

**依赖**：
- reqwest (HTTP 客户端)
- tokio (异步运行时)

#### 超时与重试配置

借鉴 cc-haha 的 BackoffConfig 设计：

```rust
#[derive(Clone, Debug)]
pub struct ApiGatewayConfig {
    // 连接建立超时
    pub connect_timeout_ms: u64,      // 默认 10000ms
    pub connect_timeout_cap_ms: u64,  // 最大 60000ms

    // 请求读写超时
    pub read_timeout_ms: u64,         // 默认 60000ms
    pub write_timeout_ms: u64,        // 默认 30000ms

    // 流式响应超时
    pub stream_timeout_ms: u64,       // 默认 300000ms (5分钟)

    // 重试配置
    pub max_retries: u32,             // 默认 10
    pub base_delay_ms: u64,           // 默认 500ms
    pub max_delay_ms: u64,            // 默认 30000ms

    // 永久错误码（不重试）
    pub permanent_error_codes: Vec<u16>, // [401, 403, 404]
}

impl Default for ApiGatewayConfig {
    fn default() -> Self {
        Self {
            connect_timeout_ms: 10_000,
            connect_timeout_cap_ms: 60_000,
            read_timeout_ms: 60_000,
            write_timeout_ms: 30_000,
            stream_timeout_ms: 300_000,
            max_retries: 10,
            base_delay_ms: 500,
            max_delay_ms: 30_000,
            permanent_error_codes: vec![401, 403, 404],
        }
    }
}
```

#### 流式响应处理

```
┌─────────────────────────────────────────────────────────────────┐
│                    SSE Transport Layer                           │
│                                                                  │
│  ┌─────────────┐  ┌──────────────┐  ┌─────────────────────────┐ │
│  │ 连接建立    │  │ 帧解析器      │  │ 保活检测                │ │
│  │            │  │              │  │                         │ │
│  │ retry loop │  │ incremental  │  │ 45s 无响应 → dead       │ │
│  │ w/ backoff │  │ parse buffer  │  │ 15s keepalive interval  │ │
│  └─────────────┘  └──────────────┘  └─────────────────────────┘ │
└─────────────────────────────────────────────────────────────────┘
                              │
                              ▼
              ┌───────────────────────────────┐
              │     Event Distributor          │
              │                                │
              │  text/event → TUI render       │
              │  tool/use → Agent Loop         │
              │  error → Error Handler         │
              └───────────────────────────────┘
```

#### 任务上下文注入

API Gateway 在发起请求时注入任务上下文：

```rust
pub struct ApiRequest {
    pub request: ChatRequest,
    pub context: TaskContext,  // 用于取消和状态管理
    pub source: QuerySource,   // Foreground | Background
}
```

**设计要点**：
- 任务上下文贯穿整个请求生命周期
- 取消信号可打断正在进行的请求
- 前台/后台来源决定重试策略

---

### 6.1 HTTP API Daemon

除了 HTTP 客户端，API Gateway 还包含独立的 HTTP API 服务器 (daemon mode)：

```
┌─────────────────────────────────────────────────────────────────┐
│                    HTTP API Daemon                               │
│                     (axum + tower-http)                          │
│                                                                  │
│  ┌─────────────┐  ┌──────────────┐  ┌─────────────────────────┐ │
│  │ REST Routes │  │ CORS Layer   │  │ AppState (RwLock)       │ │
│  │             │  │              │  │                         │ │
│  │ GET /       │  │ allow_origin │  │ config, session_turns,  │ │
│  │ GET /status │  │ allow_methods│  │ token_usage             │ │
│  │ GET /config │  │ allow_headers│  │                         │ │
│  │ PUT /config │  │              │  │                         │ │
│  │ POST /chat  │  └──────────────┘  └─────────────────────────┘ │
│  │ GET /tools  │                                            │
│  │ POST /tools │                                            │
│  └─────────────┘                                            │
└─────────────────────────────────────────────────────────────────┘
```

**启动方式**：
```bash
harness.exe daemon --port 8080
```

**线程安全设计**：
- 使用 `parking_lot::RwLock` 保护配置
- `Arc<AtomicUsize>` 统计 session_turns 和 token_usage
- 无锁读，并发写需排队

**API Provider 支持**：
- DeepSeek (默认)
- Anthropic (Claude)
- OpenAI (GPT-4)
- OpenAI Compatible
- Ollama (Local)

---

### 7. Multi-Agent Scheduler (`src/multi_agent/`)

**职责**：
- 管理 Sub-agent 池 ( spawn / kill / timeout )
- 提供 Team-agent 注册表 (role → system_prompt)
- 协调多个 Agent 的任务分发
- 收集和聚合多 Agent 意见

**输入**：
- Sub-agent 任务描述
- Team-agent 查询请求

**输出**：
- `TaskOutput` (Sub-agent 执行结果)
- `StructuredOpinion` (Team-agent 结构化意见)

**依赖**：
- Tool Executor (Sub-agent 共享同一工具集)
- API Gateway (Sub-agent 的推理能力)

---

## 模块依赖关系图

```
TUI Layer
    │
    ▼
Agent Loop ◄──────────────────┐
    │                         │
    ├──► Context Engine ──────┤
    │        │                │
    │        ▼                │
    │   File Awareness        │
    │                         │
    ├──► Tool Executor ───────┤
    │        │                │
    │        ▼                │
    │   Multi-Agent ◄─────────┤
    │        │                │
    │        ▼                │
    └──► API Gateway ─────────┘
```

---

## 关键设计决策

1. **单向数据流**：TUI → Agent Loop → (Context/Tools) → API Gateway → Model
2. **工具调用闭环**：Agent Loop 决策 → Tool Executor 执行 → 结果注入上下文 → 继续推理
3. **Sub-agent 隔离**：每个 Sub-agent 有独立超时 (120s) 和重试 (1次) 机制
4. **MCP 即插即用**：新能力通过 MCP 子进程接入，无需修改核心代码

---

## 代码级设计模式

### 请求管道模式

参考 cc-haha 的 API 请求构建和发送：

```rust
// 请求构建器模式
struct ApiRequestBuilder {
    model: String,
    messages: Vec<Message>,
    max_tokens: u32,
    system_prompt: Option<String>,
}

impl ApiRequestBuilder {
    fn new(model: &str) -> Self {
        Self {
            model: model.to_string(),
            messages: Vec::new(),
            max_tokens: 4096,
            system_prompt: None,
        }
    }

    fn with_system_prompt(mut self, prompt: &str) -> Self {
        self.system_prompt = Some(prompt.to_string());
        self
    }

    fn add_message(mut self, role: &str, content: &str) -> Self {
        self.messages.push(Message {
            role: role.to_string(),
            content: content.to_string(),
        });
        self
    }

    fn with_max_tokens(mut self, tokens: u32) -> Self {
        self.max_tokens = tokens;
        self
    }

    fn build(self) -> ChatRequest {
        ChatRequest {
            model: self.model,
            messages: self.messages,
            max_tokens: self.max_tokens,
            system: self.system_prompt,
            stream: true,
            ..Default::default()
        }
    }
}

// 使用示例
let request = ApiRequestBuilder::new("claude-3-5-sonnet")
    .with_system_prompt(&system_prompt)
    .add_message("user", &user_input)
    .with_max_tokens(4096)
    .build();
```

### 多模型路由模式

```rust
enum ModelTier {
    Fast,      // 快速响应任务
    Standard,  // 标准任务
    Powerful,  // 复杂推理任务
}

struct ModelRouter {
    routes: HashMap<ModelTier, &'static str>,
}

impl ModelRouter {
    fn select(&self, task: &TaskType) -> &'static str {
        match task {
            TaskType::SimpleRead | TaskType::Glob => self.routes[&ModelTier::Fast],
            TaskType::CodeGeneration | TaskType::Refactor => self.routes[&ModelTier::Standard],
            TaskType::ComplexReasoning | TaskType::Architectural => self.routes[&ModelTier::Powerful],
        }
    }
}

// 默认路由配置
impl Default for ModelRouter {
    fn default() -> Self {
        Self {
            routes: [
                (ModelTier::Fast, "claude-3-5-haiku"),
                (ModelTier::Standard, "claude-3-5-sonnet"),
                (ModelTier::Powerful, "claude-3-5-opus"),
            ].into_iter().collect(),
        }
    }
}
```

### 连接池与超时管理

```rust
struct ConnectionPool {
    client: reqwest::Client,
    max_connections: u32,
    connect_timeout: Duration,
    read_timeout: Duration,
}

impl ConnectionPool {
    fn new() -> Result<Self> {
        let client = reqwest::Client::builder()
            .pool_max_idle_per_host(16)
            .pool_max_idle_total(64)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(60))
            .write_timeout(Duration::from_secs(30))
            .build()?;

        Ok(Self {
            client,
            max_connections: 64,
            connect_timeout: Duration::from_secs(10),
            read_timeout: Duration::from_secs(60),
        })
    }

    async fn execute(&self, request: ChatRequest) -> Result<ChatResponse> {
        self.client
            .post("https://api.anthropic.com/v1/messages")
            .json(&request)
            .send()
            .await?
            .json()
            .await
            .map_err(ApiError::from)
    }
}
```

### 并发控制模式

```rust
struct ConcurrencyController {
    semaphore: Semaphore,
    active_requests: AtomicU32,
}

impl ConcurrencyController {
    async fn execute<T>(&self, operation: impl Future<Output = T>) -> T {
        let permit = self.semaphore.acquire().await.unwrap();
        self.active_requests.fetch_add(1, Ordering::SeqCst);

        let result = operation.await;

        self.active_requests.fetch_sub(1, Ordering::SeqCst);
        drop(permit);

        result
    }

    fn get_active_count(&self) -> u32 {
        self.active_requests.load(Ordering::SeqCst)
    }
}

// 全局限流器
lazy_static::lazy_static! {
    static ref API_CONCURRENCY_CONTROLLER = ConcurrencyController::new(10);
}
```

### 请求上下文注入

```rust
#[derive(Clone)]
pub struct RequestContext {
    pub session_id: String,
    pub user_id: String,
    pub task_id: Option<String>,
    pub query_source: String,
    pub created_at: DateTime<Utc>,
}

impl RequestContext {
    fn inject_to_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("X-Session-ID", self.session_id.parse().unwrap());
        headers.insert("X-Query-Source", self.query_source.parse().unwrap());
        if let Some(ref task_id) = self.task_id {
            headers.insert("X-Task-ID", task_id.parse().unwrap());
        }
        headers
    }
}

// 使用
let context = RequestContext {
    session_id: session.id.clone(),
    user_id: user.id.clone(),
    task_id: Some(task.id.clone()),
    query_source: "repl_main_thread".to_string(),
    created_at: Utc::now(),
};

let request = api_client.build_request()
    .context(context.clone())
    .execute()
    .await?;
```

### 心跳保活模式

```rust
struct HeartbeatManager {
    interval: Duration,
    last_beat: AtomicU64,
    task: Option<JoinHandle<()>>,
}

impl HeartbeatManager {
    fn start<F>(&mut self, sender: mpsc::Sender<()>)
    where
        F: Fn() + Send + 'static,
    {
        let interval = self.interval;
        self.task = Some(tokio::spawn(async move {
            let mut ticker = tokio::time::interval(interval);
            loop {
                ticker.tick().await;
                if sender.send(()).await.is_err() {
                    break; // 接收端已关闭
                }
            }
        }));
    }

    fn record_beat(&self) {
        self.last_beat.store(Utc::now().timestamp() as u64, Ordering::SeqCst);
    }

    fn is_alive(&self) -> bool {
        let elapsed = Utc::now().timestamp() as u64 - self.last_beat.load(Ordering::SeqCst);
        elapsed < 60 // 60秒无心跳认为死亡
    }
}
```

### 资源清理模式 (RAII)

```rust
struct ScopedResource<T> {
    resource: Option<T>,
    cleanup: Box<dyn FnOnce(&mut T)>,
}

impl<T> ScopedResource<T> {
    fn new(resource: T, cleanup: impl FnOnce(&mut T) + 'static) -> Self {
        Self {
            resource: Some(resource),
            cleanup: Box::new(cleanup),
        }
    }
}

impl<T> Drop for ScopedResource<T> {
    fn drop(&mut self) {
        if let Some(ref mut resource) = self.resource {
            (self.cleanup)(resource);
        }
    }
}

// 使用
async fn with_temp_file<F, R>(path: &Path, f: F) -> Result<R>
where
    F: FnOnce(PathBuf) -> Result<R>,
{
    let temp_path = std::env::temp_dir().join(uuid::Uuid::new_v4());

    let _guard = ScopedResource::new(&temp_path, |p| {
        let _ = fs::remove_file(p);
    });

    // 创建临时文件
    fs::write(&temp_path, b"")?;

    f(temp_path)
}
```

---

## CapacityController 容量感知控制器（参考 DeepSeek-TUI）

DeepSeek-TUI 的 [capacity.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/core/capacity.rs) 实现了一个容量感知控制器，在上下文压力过大时自动干预：

### 设计背景

DeepSeek V4 的检索降级从 256K token 开始：
- 8K: 0.90
- 64K: 0.87
- 128K: 0.85
- 256K: 0.76
- 512K: 0.66
- 1M: 0.59

有损压缩会产生 "Frankenstein" 上下文（半原文、半改写），模型无法区分。

### 容量控制器配置

```rust
#[derive(Debug, Clone, PartialEq)]
pub struct CapacityControllerConfig {
    pub enabled: bool,

    /// 低风险阈值（容量百分比）
    pub low_risk_max: f64,

    /// 中风险阈值（容量百分比）
    pub medium_risk_max: f64,

    /// 严重风险最小缓冲
    pub severe_min_slack: f64,

    /// 严重违规比例
    pub severe_violation_ratio: f64,

    /// 刷新冷却 turn 数
    pub refresh_cooldown_turns: u64,

    /// 重新规划冷却 turn 数
    pub replan_cooldown_turns: u64,

    /// 每 turn 最大 replay 数
    pub max_replay_per_turn: usize,

    /// Guardrail 前的最小 turn 数
    pub min_turns_before_guardrail: u64,

    /// 评估窗口大小
    pub profile_window: usize,

    /// 模型先验概率
    pub model_priors: HashMap<String, f64>,

    /// 默认 fallback 值
    pub fallback_default: f64,
}

impl Default for CapacityControllerConfig {
    fn default() -> Self {
        let mut model_priors = HashMap::new();
        model_priors.insert("deepseek_v3_2_chat".to_string(), 3.9);
        model_priors.insert("deepseek_v3_2_reasoner".to_string(), 4.1);
        model_priors.insert("deepseek_v4_pro".to_string(), 3.5);
        model_priors.insert("deepseek_v4_flash".to_string(), 4.2);

        Self {
            enabled: false,
            low_risk_max: 0.50,
            medium_risk_max: 0.62,
            severe_min_slack: -0.25,
            severe_violation_ratio: 0.40,
            refresh_cooldown_turns: 6,
            replan_cooldown_turns: 5,
            max_replay_per_turn: 1,
            min_turns_before_guardrail: 4,
            profile_window: 8,
            model_priors,
            fallback_default: 3.8,
        }
    }
}
```

### 风险等级与决策

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    Severe,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardrailAction {
    Allow,
    TargetedContextRefresh,
    VerifyAndReplan,
}

pub struct CapacityDecision {
    pub action: GuardrailAction,
    pub risk_level: RiskLevel,
    pub message: Option<String>,
}

impl CapacityController {
    pub fn decide(&self, turn: u64, observation: &CapacityObservation) -> CapacityDecision {
        if !self.config.enabled {
            return CapacityDecision::allow();
        }

        if turn < self.config.min_turns_before_guardrail {
            return CapacityDecision::allow();
        }

        let risk = self.assess_risk(observation);

        match risk {
            RiskLevel::Low => CapacityDecision::allow(),
            RiskLevel::Medium => CapacityDecision::allow(),
            RiskLevel::Severe => CapacityDecision::targeted_context_refresh(),
            RiskLevel::Critical => CapacityDecision::verify_and_replan(),
        }
    }
}
```

### Checkpoint 机制

```rust
impl Engine {
    pub(super) async fn run_capacity_pre_request_checkpoint(
        &mut self,
        turn: &TurnContext,
        client: Option<&DeepSeekClient>,
        mode: AppMode,
    ) -> bool {
        let snapshot = self.capacity_controller.observe_pre_turn(
            self.capacity_observation(turn)
        );

        let decision = self.capacity_controller.decide(
            self.turn_counter,
            snapshot.as_ref(),
        );

        self.emit_capacity_decision(turn, snapshot.as_ref(), &decision).await;

        if decision.action != GuardrailAction::TargetedContextRefresh {
            return false;
        }

        self.apply_targeted_context_refresh(turn, client, mode, snapshot.as_ref())
            .await
    }

    pub(super) async fn run_capacity_post_tool_checkpoint(
        &mut self,
        turn: &TurnContext,
    ) -> CapacityDecision {
        let snapshot = self.capacity_controller.observe_post_tool(
            self.capacity_observation(turn)
        );

        let decision = self.capacity_controller.decide(
            self.turn_counter,
            snapshot.as_ref(),
        );

        if decision.action != GuardrailAction::Allow {
            self.emit_capacity_decision(turn, snapshot.as_ref(), &decision).await;
        }

        decision
    }
}
```

### 决策流程

```
Turn 开始
    │
    ▼
┌─────────────────────────────────────┐
│  Pre-Request Checkpoint             │
│  observe_pre_turn() → decide()      │
└─────────────────────────────────────┘
    │
    ▼
┌─────────────────────────────────────┐
│  risk_level == Severe ?             │
└─────────────────────────────────────┘
      │
    Yes │ No
      │   │
      ▼   │
┌──────────────────┐                 │
│ TargetedContext  │                 │
│ Refresh          │                 │
└──────────────────┘                 │
                              ▼
                    ┌─────────────────────────────────┐
                    │  发送 API 请求                   │
                    └─────────────────────────────────┘
                              │
                              ▼
                    ┌─────────────────────────────────┐
                    │  Post-Tool Checkpoint           │
                    └─────────────────────────────────┘
                              │
                              ▼
                    ┌─────────────────────────────────┐
                    │  action == VerifyAndReplan ?    │
                    └─────────────────────────────────┘
                              │
                            Yes │ No
                              │   │
                              ▼   │
                    ┌──────────────────┐             │
                    │ VerifyAndReplan  │             │
                    └──────────────────┘             │
                                                Turn 结束
```

### 与 Compaction 的关系

| 机制 | 触发条件 | 行为 | 用户感知 |
|-----|---------|------|---------|
| CapacityController | 容量风险评估 | 自动干预 | 可能打断工作流 |
| Compaction | Token 阈值 | 上下文重写 | 需要用户确认 |
| Cycle Manager | 768K token | 切换 cycle | 完全透明 |

**注意**：v0.8.11+ 默认关闭 CapacityController，改为信任模型的 1M 上下文处理能力。

---

## i18n 国际化（参考 DeepSeek-TUI）

参考 [localization.rs](file:///C:/Users/Administrator/Desktop/DeepSeek-TUI-main/crates/tui/src/localization.rs)：

### 范围

仅用于 **UI chrome 国际化**，不更改：
- 模型提示
- 模型输出语言
- 提供方行为
- 媒体有效负载语义

### 支持的语言

| 语言 | Locale 枚举 | Tag | Display Name |
|-----|-------------|-----|--------------|
| English | Locale::En | en | English |
| Japanese | Locale::Ja | ja | Japanese (日本語) |
| Simplified Chinese | Locale::ZhHans | zh-Hans | Simplified Chinese (简体中文) |
| Traditional Chinese | Locale::ZhHant | zh-Hant | Traditional Chinese (繁體中文) |
| Brazilian Portuguese | Locale::PtBr | pt-Br | Brazilian Portuguese (Português do Brasil) |
| Latin American Spanish | Locale::Es419 | es-419 | Latin American Spanish (Español latinoamericano) |

### Locale 枚举

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Locale {
    En,
    Ja,
    ZhHans,
    ZhHant,
    PtBr,
    Es419,
}

impl Locale {
    pub fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ja => "ja",
            Self::ZhHans => "zh-Hans",
            Self::ZhHant => "zh-Hant",
            Self::PtBr => "pt-Br",
            Self::Es419 => "es-419",
        }
    }

    pub fn translation_target_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Ja => "Japanese (日本語)",
            Self::ZhHans => "Simplified Chinese (简体中文)",
            Self::ZhHant => "Traditional Chinese (繁體中文)",
            Self::PtBr => "Brazilian Portuguese (Português do Brasil)",
            Self::Es419 => "Latin American Spanish (Español latinoamericano)",
        }
    }
}
```

### 其他类型

```rust
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextDirection {
    Ltr,
    Rtl,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocaleCoverage {
    English,
    V076Core,
    PlannedQa,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocaleSpec {
    pub tag: &'static str,
    pub display_name: &'static str,
    pub script: &'static str,
    pub direction: TextDirection,
    pub fallback: &'static str,
    pub coverage: LocaleCoverage,
}
```

### LocaleSpec 示例

```rust
impl Locale {
    #[allow(dead_code)]
    pub fn spec(self) -> LocaleSpec {
        match self {
            Self::En => LocaleSpec {
                tag: "en",
                display_name: "English",
                script: "Latin",
                direction: TextDirection::Ltr,
                fallback: "en",
                coverage: LocaleCoverage::English,
            },
            Self::ZhHans => LocaleSpec {
                tag: "zh-Hans",
                display_name: "Simplified Chinese (简体中文)",
                script: "Han",
                direction: TextDirection::Ltr,
                fallback: "zh-Hans",
                coverage: LocaleCoverage::V076Core,
            },
            // ... 其他语言
        }
    }
}
```
