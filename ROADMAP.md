# Harness 开发路线图

本文档定义 Harness 项目的分阶段开发计划，每个阶段结束后应更新对应文档。

---

## 阶段 0：项目骨架 (Week 1-2)

### 目标
建立项目基础结构，实现最小可运行版本。

### 交付物
- [x] Cargo.toml 配置完成
- [x] 项目目录结构创建
- [x] 基础模块占位符 (src/tui/, src/agent/, etc.)
- [x] 基础 CLI 参数解析 (serve/daemon)
- [x] 空的 TUI 窗口渲染

### 验收标准
```bash
cargo build --release  # 成功编译
cargo run -- serve     # 启动 TUI
```

### 依赖
- ratatui, crossterm, tokio, anyhow

---

## 阶段 1：TUI 启动 + API 网关 + 基础对话 (Week 3-4)

### 目标
实现可交互的 TUI，能够发送消息到 API 并显示响应。

### 交付物
- [x] TUI 层：聊天窗口、输入框、滚动
- [x] TUI ↔ Agent Loop 通信通道
- [x] API Gateway：HTTP POST 请求封装
- [x] 流式响应解析 (SSE)
- [x] 基础对话循环

### 验收标准
```
User: 你好
Agent: 你好！我是 Harness...
```

### 依赖
- reqwest (已添加)

### 关键接口
```rust
// TUI → Agent Loop
type TuiToAgent = mpsc::Sender<UserMessage>;

// Agent Loop → API Gateway
type AgentToApi = mpsc::Sender<ChatRequest>;

// API Gateway → Agent Loop (流式)
type ApiToAgent = mpsc::Receiver<StreamEvent>;
```

---

## 阶段 2：Agent Loop 状态机 + 工具执行器 + 流式渲染 (Week 5-6)

### 目标
实现完整的状态机，内置工具执行器。

### 交付物
- [x] 状态机实现 (IDLE/THINKING/ACT/OUTPUT/ERROR)
- [x] Plan/Agent/YOLO 模式切换
- [x] 权限检查逻辑
- [x] 内置工具：read_file, write_file, run_shell
- [x] 工具结果流式渲染

### 验收标准
```
User: 读取 Cargo.toml
Agent: [调用 read_file 工具]
     文件: Cargo.toml
     ...
     ✅ 完成
```

### 关键实现
```rust
pub enum AgentState {
    Idle,
    Thinking,
    Acting,
    Output,
    Error,
}

pub enum ToolCall {
    ReadFile(PathBuf),
    WriteFile { path: PathBuf, content: String, create: bool },
    RunShell { command: String, cwd: PathBuf, timeout_secs: Option<u64> },
}
```

---

## 阶段 3：Context Engine (Week 7-8)

### 目标
实现上下文管理，防遗忘策略。

### 交付物
- [x] 静态前缀管理
- [x] 动态约束注入
- [x] 会话摘要压缩
- [x] Token 预算管理
- [x] 代码上下文关联

### 验收标准
```
- 连续 10 轮对话后触发摘要
- Token 超过 32K 自动压缩
- 上下文包含 tree-sitter 分析结果
```

---

## 阶段 4：文件感知层 (Week 9-10)

### 目标
实现代码索引和文件监听。

### 交付物
- [x] notify 文件系统监听
- [x] tree-sitter 语法解析
- [x] 代码符号索引
- [x] 调用关系图构建
- [x] 相关代码检索

### 验收标准
```
User: 找到 validate_token 函数的所有调用
Agent: - auth.py:42
     - auth.py:78
     - tests/test_auth.py:15
```

---

## 阶段 5：MCP 客户端 (Week 11-12)

### 目标
实现 MCP 协议支持，可接入外部工具服务器。

### 交付物
- [x] MCP 客户端 (JSON-RPC over stdio)
- [x] MCP 服务器配置加载
- [x] 动态工具注册
- [x] MCP 工具执行

### 验收标准
```
配置 ~/.harness/mcp_servers.toml
启动后 MCP 工具自动注册
```

---

## 阶段 6：Sub-agent 池 (Week 13-14)

### 目标
实现多任务并行执行。

### 交付物
- [x] Sub-agent spawn/kill
- [x] 超时和重试机制
- [x] 并发控制
- [x] 任务状态跟踪

### 验收标准
```
spawn 多个子任务并行执行
超时后自动终止
结果聚合返回
```

---

## 阶段 7：Team-agent 审查员 (Week 15-16)

### 目标
实现专家角色注册和查询。

### 交付物
- [x] Team-agent 注册表
- [x] 结构化意见查询
- [x] 多专家意见聚合
- [x] 审查结果展示

### 验收标准
```
register("code_reviewer", system_prompt, None)
query(reviewer_id, "审查这段代码")
→ StructuredOpinion { confidence, reasoning, suggestions }
```

---

## 阶段 8：模式切换 (Week 17-18)

### 目标
完善 Plan/Agent/YOLO 模式及其权限系统。

### 交付物
- [x] 模式切换命令
- [x] 权限验证
- [x] 危险命令确认
- [x] 模式持久化

### 验收标准
```
/mode plan   → 锁定工具执行
/mode yolo   → 跳过所有确认
/mode agent  → 恢复正常
```

---

## 阶段 9：Windows 兼容性 + 打包发布 (Week 19-20)

### 目标
确保跨平台可用性，发布二进制。

### 交付物
- [x] Windows 路径处理
- [x] Windows Shell 命令适配
- [x] 跨平台测试
- [x] Release 构建脚本
- [x] 安装程序 (可选)

### 验收标准
```
cargo build --release --target x86_64-pc-windows-msvc
./target/release/harness.exe serve
```

---

## 阶段 10：HTTP API Daemon + TUI 设置页 (Week 21-22)

### 目标
实现 HTTP REST API 服务器和 TUI 设置界面，支持多 API Provider 配置。

### 交付物
- [x] HTTP API Daemon (axum)
- [x] REST 端点：/health, /status, /config, /chat, /tools
- [x] TUI 设置页 (AppView::Settings)
- [x] Provider 切换 (DeepSeek, Anthropic, OpenAI, Ollama)
- [x] 配置持久化 (TOML)
- [x] 环境变量优先级支持

### 验收标准
```
# 启动 API 服务器
harness.exe daemon --port 8080

# REST API 调用
curl http://localhost:8080/status
curl http://localhost:8080/config
curl -X PUT http://localhost:8080/config -d '{"provider":"anthropic"}'
curl -X POST http://localhost:8080/chat -d '{"messages":[{"role":"user","content":"hello"}]}'

# TUI 设置页
harness.exe serve
按 /settings 进入设置
按 E 切换 Provider
按 S 保存配置
```

### 关键实现
```rust
// API Daemon routes
GET  /           → health check
GET  /status     → system status
GET  /config     → get configuration
PUT  /config     → update configuration
POST /chat       → send chat message
GET  /tools      → list available tools
POST /tools/execute → execute a tool

// AppState with RwLock for thread-safe config
pub struct AppState {
    pub config: Arc<parking_lot::RwLock<AppConfig>>,
    pub session_turns: Arc<AtomicUsize>,
    pub token_usage: Arc<AtomicUsize>,
}

// ApiProvider enum
pub enum ApiProvider {
    DeepSeek,
    Anthropic,
    OpenAI,
    OpenAICompatible,
    Ollama,
}
```

---

## 开发顺序图

```
阶段 0 ───► 阶段 1 ───► 阶段 2 ───► 阶段 3 ───► 阶段 4
  │           │           │           │           │
  └───────────┴───────────┴───────────┴───────────┘
                        │
                        ▼
              阶段 5 ───► 阶段 6 ───► 阶段 7 ───► 阶段 8 ───► 阶段 9 ───► 阶段 10
```

---

## 文档维护

每个阶段结束时，必须更新：

| 阶段 | 需更新文档 |
|-----|----------|
| 阶段 0 | README.md |
| 阶段 1 | MODULES.md (API Gateway 部分) |
| 阶段 2 | MODULES.md (Agent Loop 部分), AGENT_LOOP.md |
| 阶段 3 | MODULES.md (Context Engine 部分), CONTEXT_ENGINE.md |
| 阶段 4 | MODULES.md (File Awareness 部分) |
| 阶段 5 | MODULES.md (Tool Executor 部分), TOOLS.md |
| 阶段 6 | MODULES.md (Multi-Agent 部分), MULTI_AGENT.md |
| 阶段 7 | MULTI_AGENT.md |
| 阶段 8 | AGENT_LOOP.md |
| 阶段 9 | README.md (构建说明) |

---

## 测试策略

| 阶段 | 测试类型 |
|-----|---------|
| 阶段 0-2 | 集成测试 (trycmd) |
| 阶段 3-4 | 单元测试 + 集成测试 |
| 阶段 5-9 | 端到端测试 + 集成测试 |

---

## 依赖版本锁定

在阶段 0 确定并锁定所有依赖版本：

```toml
[dependencies]
tokio = { version = "1", features = ["full"] }
ratatui = "0.26"
reqwest = { version = "0.12", features = ["json", "stream"] }
anyhow = "1"
thiserror = "1"
tree-sitter = "0.20"
notify = "6"
```
