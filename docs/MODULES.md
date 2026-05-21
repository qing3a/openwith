# OpenWith Harness 模块接口定义

本文档定义每个核心模块的 Rust 风格接口规格，包含 trait、struct、enum 定义和关键方法签名。

---

## 1. Context Engine (`src/context/mod.rs`)

### 核心 trait

```rust
pub trait ContextEngine: Send + Sync {
    fn build_request(
        &self,
        task: &str,
        constraints: &[&str],
        relevant_files: &[PathBuf],
    ) -> ChatRequest;

    fn summarize_history(&mut self, messages: &[Message]) -> String;

    fn add_to_static_prefix(&mut self, line: &str);

    fn get_token_budget(&self) -> u32;

    fn set_token_budget(&mut self, budget: u32);

    fn inject_code_context(&mut self, context: CodeContext);

    fn clear_session(&mut self);
}
```

### 核心数据结构

```rust
pub struct ChatRequest {
    pub static_prefix: String,
    pub dynamic_constraints: Vec<String>,
    pub task: String,
    pub code_context: Option<CodeContext>,
    pub history_summary: Option<String>,
    pub total_tokens: u32,
}

pub struct CodeContext {
    pub files: HashMap<PathBuf, FileContext>,
    pub call_graph: Vec<String>,
    pub symbols: Vec<Symbol>,
}

pub struct FileContext {
    pub path: PathBuf,
    pub content: String,
    pub syntax_tree: Option<String>,
    pub relevant_symbols: Vec<Symbol>,
    pub line_count: u32,
}

pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    pub location: Location,
    pub references: Vec<Location>,
}

pub enum SymbolKind {
    Function,
    Struct,
    Enum,
    Trait,
    Method,
    Constant,
}

pub struct Location {
    pub file: PathBuf,
    pub line: u32,
    pub column: u32,
}

pub struct Message {
    pub role: Role,
    pub content: String,
    pub timestamp: DateTime<Utc>,
    pub tool_calls: Option<Vec<ToolCallId>>,
}

pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}
```

### 实现要求

- `build_request` 必须自动计算 `total_tokens`，超过预算时触发摘要
- `summarize_history` 每 10 轮调用一次，返回压缩后的摘要
- `add_to_static_prefix` 追加到 `<static_instructions>` 区域
- 线程安全：实现 `Send + Sync`

---

## 2. Tool Executor (`src/tools/mod.rs`)

### 核心 trait

```rust
pub trait ToolExecutor: Send + Sync {
    async fn execute(&self, call: ToolCall) -> Result<ToolResult>;

    async fn execute_batch(&self, calls: Vec<ToolCall>) -> Vec<Result<ToolResult>>;

    fn list_available_tools(&self) -> Vec<ToolDescription>;

    fn register_mcp_server(&mut self, config: McpServerConfig) -> Result<()>;

    fn get_shell_policy(&self) -> ShellPolicy;
}
```

### ToolCall 枚举

```rust
pub enum ToolCall {
    ReadFile(PathBuf),
    WriteFile {
        path: PathBuf,
        content: String,
        create: bool,
    },
    EditFile {
        path: PathBuf,
        old_text: String,
        new_text: String,
    },
    RunShell {
        command: String,
        cwd: PathBuf,
        timeout_secs: Option<u64>,
    },
    Diff {
        old: String,
        new: String,
        old_label: Option<String>,
        new_label: Option<String>,
    },
    SearchCode {
        query: String,
        path: Option<PathBuf>,
        extensions: Option<Vec<String>>,
    },
    ReadLints {
        path: PathBuf,
    },
    Glob {
        pattern: String,
        cwd: PathBuf,
    },
    McpRequest {
        server: String,
        method: String,
        params: Value,
    },
}
```

### ToolResult 结构

```rust
pub struct ToolResult {
    pub call_id: String,
    pub tool_name: String,
    pub success: bool,
    pub output: Option<String>,
    pub error: Option<String>,
    pub diff: Option<DiffResult>,
    pub execution_time_ms: u64,
}

pub struct DiffResult {
    pub old_lines: u32,
    pub new_lines: u32,
    pub hunks: Vec<DiffHunk>,
    pub total_additions: u32,
    pub total_deletions: u32,
}

pub struct DiffHunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub lines: Vec<DiffLine>,
}

pub enum DiffLine {
    Context(String),
    Addition(String),
    Deletion(String),
}
```

### Shell 安全策略

```rust
#[derive Clone)]
pub struct ShellPolicy {
    pub level: ShellLevel,
    pub allowed_commands: Vec<String>,
    pub denied_commands: Vec<String>,
    pub require_confirmation: bool,
}

pub enum ShellLevel {
    ReadOnly,      // git, cat, ls 等只读命令
    LocalWrite,    // 允许修改本地文件
    Dangerous,     // rm, mv 等危险命令，需确认
}
```

### MCP 服务器配置

```rust
pub struct McpServerConfig {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
}

pub struct ToolDescription {
    pub name: String,
    pub description: String,
    pub parameters: JSONSchema,
    pub returns: JSONSchema,
    pub source: ToolSource,
}

pub enum ToolSource {
    BuiltIn,
    Mcp { server: String },
}
```

---

## 3. Agent Loop (`src/agent/mod.rs`)

### 核心 trait

```rust
pub trait AgentLoop: Send + Sync {
    fn process_message(&self, msg: UserMessage) -> Result<()>;
    fn get_state(&self) -> AgentState;
    fn set_mode(&mut self, mode: AgentMode) -> Result<()>;
    fn get_mode(&self) -> AgentMode;
    fn abort(&self) -> Result<()>;
}
```

### 状态机定义

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Idle,
    Thinking,
    Acting,
    Output,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentMode {
    Plan,   // 规划模式，只生成计划不执行
    Agent,  // 标准模式，完整推理+执行
    Yolo,   // 自由模式，跳过确认直接执行
}
```

### 状态转换图

```
┌────────┐  用户输入   ┌───────────┐  决定输出文本  ┌────────┐
│  IDLE  │ ─────────► │  THINKING │ ────────────► │ OUTPUT │
└────────┘            └───────────┘               └────────┘
     ▲                     │                            │
     │                     │ 决定调用工具                │
     │                     ▼                            │
     │                ┌────────┐                       │
     │                │  ACT   │                       │
     │                └───┬────┘                       │
     │                    │ 工具结果返回                │
     │                    ▼                            │
     │               THINKING ◄────────────────────────┘
     │                     │  完成
     │                     ▼
     └───────────────────────────────────────────────── IDLE
```

### Plan/Agent/YOLO 模式权限

```rust
pub struct ModePermissions {
    pub can_execute_tools: bool,
    pub can_write_files: bool,
    pub can_run_shell: bool,
    pub dangerous_commands_require_confirmation: bool,
    pub max_turns_per_task: u32,
}

impl AgentMode {
    pub fn permissions(&self) -> ModePermissions {
        match self {
            AgentMode::Plan => ModePermissions {
                can_execute_tools: false,
                can_write_files: false,
                can_run_shell: false,
                dangerous_commands_require_confirmation: true,
                max_turns_per_task: 5,
            },
            AgentMode::Agent => ModePermissions {
                can_execute_tools: true,
                can_write_files: true,
                can_run_shell: true,
                dangerous_commands_require_confirmation: true,
                max_turns_per_task: 50,
            },
            AgentMode::Yolo => ModePermissions {
                can_execute_tools: true,
                can_write_files: true,
                can_run_shell: true,
                dangerous_commands_require_confirmation: false,
                max_turns_per_task: 100,
            },
        }
    }
}
```

---

## 4. API Gateway (`src/api/mod.rs`)

### 核心 trait

```rust
pub trait ApiGateway: Send + Sync {
    async fn send_request(&self, request: ChatRequest) -> Result<StreamResponse>;
    fn list_models(&self) -> Vec<ModelInfo>;
    fn select_model(&mut self, criteria: ModelCriteria) -> Result<ModelId>;
}
```

### HTTP API Daemon 实现

除了 HTTP 客户端功能，API Gateway 还包含 HTTP API Daemon (`src/api/daemon.rs`)：

```rust
// src/api/daemon.rs

// 共享应用状态 (线程安全)
pub struct AppState {
    pub config: Arc<parking_lot::RwLock<AppConfig>>,
    pub session_turns: Arc<std::sync::atomic::AtomicUsize>,
    pub token_usage: Arc<std::sync::atomic::AtomicUsize>,
}

// REST 端点定义
GET  /           → health check
GET  /status     → system status (version, provider, model, connected, session_turns, token_usage)
GET  /config     → get configuration
PUT  /config     → update configuration
POST /chat       → send chat message
GET  /tools      → list available tools
POST /tools/execute → execute a tool (read_file, write_file, run_shell)

// API 响应包装器
pub struct ApiResponse<T> {
    pub success: bool,
    pub data: Option<T>,
    pub error: Option<String>,
}

// 启动 API 服务器
pub async fn start(port: u16, config: AppConfig) -> Result<()> {
    let state = AppState::new(config);
    let app = Router::new()
        .route("/", get(health))
        .route("/status", get(get_status))
        .route("/config", get(get_config))
        .route("/config", put(update_config))
        .route("/chat", post(chat))
        .route("/tools", get(list_tools))
        .route("/tools/execute", post(execute_tool))
        .layer(cors())
        .with_state(state);

    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
}
```

### 流式响应

```rust
pub enum StreamResponse {
    Text { chunk: String, done: bool },
    ToolCall { call: ToolCall, call_id: String },
    Error { code: String, message: String },
    Done { summary: String },
}

pub struct ChatRequest {
    pub model: ModelId,
    pub messages: Vec<api::Message>,
    pub tools: Option<Vec<ToolDescription>>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
}
```

### 模型路由

```rust
pub struct ModelCriteria {
    pub task_type: TaskType,
    pub preferred_size: Option<ModelSize>,
    pub budget_constraint: Option<u32>,
}

pub enum TaskType {
    CodeGeneration,
    CodeReview,
    BugFix,
    Refactor,
    Planning,
    General,
}

pub struct ModelInfo {
    pub id: ModelId,
    pub name: String,
    pub provider: Provider,
    pub context_window: u32,
    pub supports_tools: bool,
    pub supports_vision: bool,
    pub cost_per_1k_tokens: f32,
}

pub enum Provider {
    OpenAI,
    Anthropic,
    Google,
    Local,
    Custom(String),
}
```

---

## 5. File Awareness (`src/file_watch/mod.rs`)

### 核心 trait

```rust
pub trait FileAwareness: Send + Sync {
    fn index_file(&self, path: &Path) -> Result<()>;
    fn remove_file(&self, path: &Path) -> Result<()>;
    fn get_references(&self, symbol: &str) -> Vec<Location>;
    fn get_call_graph(&self, function: &str) -> CallGraph;
    fn search_symbols(&self, query: &str) -> Vec<SearchResult>;
    fn get_file_symbols(&self, path: &Path) -> Vec<Symbol>;
}
```

### 监听器 trait

```rust
pub trait FileWatcher: Send + Sync {
    fn watch(&self, path: &Path, recursive: bool) -> Result<()>;
    fn unwatch(&self, path: &Path) -> Result<()>;
    fn event_stream(&self) -> Receiver<FileEvent>;
}

pub enum FileEvent {
    Created(PathBuf),
    Modified(PathBuf),
    Deleted(PathBuf),
    Renamed { old: PathBuf, new: PathBuf },
}
```

---

## 6. Multi-Agent Scheduler (`src/multi_agent/mod.rs`)

### Sub-agent 管理

```rust
pub trait SubAgentPool: Send + Sync {
    fn spawn(
        &self,
        task: &str,
        files: &[PathBuf],
        constraints: &[&str],
        timeout_secs: u64,
    ) -> Result<TaskHandle>;

    fn kill(&self, handle: &TaskHandle) -> Result<()>;

    fn get_status(&self, handle: &TaskHandle) -> TaskStatus;
}

pub struct TaskHandle {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
}

pub enum TaskStatus {
    Running,
    Completed(TaskOutput),
    Failed(String),
    TimedOut,
    Cancelled,
}

pub struct TaskOutput {
    pub handle: TaskHandle,
    pub result: String,
    pub tools_used: Vec<String>,
    pub execution_time_ms: u64,
}
```

### Team-agent 注册表

```rust
pub trait TeamAgentRegistry: Send + Sync {
    fn register(
        &mut self,
        role: &str,
        system_prompt: &str,
        model: Option<ModelId>,
    ) -> Result<AgentId>;

    fn query(&self, id: AgentId, question: &str) -> Result<StructuredOpinion>;

    fn list_agents(&self) -> Vec<AgentInfo>;

    fn remove(&mut self, id: AgentId) -> Result<()>;
}

pub struct AgentId(Uuid);

pub struct AgentInfo {
    pub id: AgentId,
    pub role: String,
    pub model: ModelId,
    pub status: AgentStatus,
}

pub struct StructuredOpinion {
    pub agent_id: AgentId,
    pub opinion: String,
    pub confidence: f32,
    pub reasoning: String,
    pub evidence: Vec<String>,
}
```

---

## 7. TUI Layer (`src/tui/mod.rs`)

### 核心 trait

```rust
pub trait TuiRenderer: Send + Sync {
    fn render(&self, frame: &mut Frame);
    fn dispatch(&mut self, event: TuiEvent) -> Result<()>;
}

pub enum TuiEvent {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize(u16, u16),
}

pub trait TuiInput: Send + Sync {
    fn event_stream(&self) -> Receiver<TuiEvent>;
    fn send_message(&self, msg: UserMessage) -> Result<()>;
}
```

### 消息展示

```rust
pub struct ChatMessage {
    pub id: Uuid,
    pub role: Role,
    pub content: String,
    pub timestamp: DateTime<Utc>,
    pub status: MessageStatus,
    pub tool_calls: Option<Vec<ToolCallId>>,
}

pub enum MessageStatus {
    Pending,
    Streaming,
    Complete,
    Error(String),
}
```

### TUI 设置页 (AppView)

TUI 支持两种视图状态：

```rust
// src/tui/renderer.rs

#[derive(Debug, Clone, PartialEq)]
pub enum AppView {
    Chat,      // 聊天视图 (默认)
    Settings,  // 设置视图
}

// App 结构包含当前视图状态
pub struct App {
    messages: Vec<ChatMessage>,
    input: String,
    scroll_offset: usize,
    mode: AppMode,
    agent_tx: tokio::sync::mpsc::Sender<UserMessage>,
    agent_rx: tokio::sync::mpsc::Receiver<AgentEvent>,
    is_processing: bool,
    config: AppConfig,
    current_view: AppView,  // 当前视图
}
```

**设置页快捷键**：
- `E` - 循环切换 API Provider (DeepSeek → Anthropic → OpenAI → Ollama)
- `S` - 保存配置并返回聊天视图
- `Esc` - 取消并返回聊天视图

**命令切换**：
- `/settings` 或 `/config` - 进入设置页
- `/back` - 返回聊天视图

---

## 模块间通信协议

### Channel 类型定义

```rust
use tokio::sync::mpsc;

// Agent Loop ↔ TUI
type TuiToAgent = mpsc::Sender<UserMessage>;
type AgentToTui = mpsc::Sender<AgentEvent>;

// Agent Loop ↔ Context Engine
type AgentToContext = crossbeam_channel::Sender<ContextRequest>;
type ContextToAgent = crossbeam_channel::Receiver<ChatRequest>;

// Agent Loop ↔ Tool Executor
type AgentToTools = mpsc::Sender<ToolCall>;
type ToolsToAgent = mpsc::Sender<ToolResult>;

// Agent Loop ↔ API Gateway
type AgentToApi = mpsc::Sender<ChatRequest>;
type ApiToAgent = mpsc::Receiver<StreamResponse>;
```

### 事件类型

```rust
pub enum AgentEvent {
    StateChanged(AgentState),
    ModeChanged(AgentMode),
    Message(ChatMessage),
    ToolExecuting { call_id: String, tool: String },
    ToolCompleted { call_id: String, result: ToolResult },
    Error(String),
    TaskCompleted(String),
}
```
