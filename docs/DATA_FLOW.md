# OpenWith Harness 数据流文档

本文档描述一次完整请求的全链路数据流动过程，从用户输入到终端输出。

## 场景：用户请求修复 auth.py 的 bug

### 完整数据流图

```
用户输入 "修复 auth.py 的 bug"
        │
        ▼
┌───────────────────┐
│     TUI Layer     │  捕获输入，显示在聊天区域
│  (ratatui 渲染)   │
└───────────────────┘
        │
        │  user_message: "修复 auth.py 的 bug"
        ▼
┌───────────────────┐
│    Agent Loop     │  状态机转换: IDLE → THINKING
│   (状态机驱动)     │  请求 Context Engine 构建请求
└───────────────────┘
        │
        │  build_request(task, constraints, relevant_files)
        ▼
┌───────────────────┐
│  Context Engine   │
│                   │  1. 拼接静态前缀 (KV Cache 友好)
│                   │  2. 追加任务描述
│                   │  3. 注入动态约束 (不改 API 签名)
│                   │  4. 调用 File Awareness 获取代码关联
│                   │  5. 检查 Token 预算，超限则摘要压缩
└───────────────────┘
        │
        │  ChatRequest { prefix, task, constraints, code_context }
        ▼
┌───────────────────┐
│   API Gateway     │  发送 HTTP POST 到模型 API
│   (reqwest)       │  解析 SSE 流式响应
└───────────────────┘
        │
        │  流式片段序列
        ├──► text_chunk → TUI Layer (实时渲染)
        ├──► tool_call → Tool Executor
        └──► error → Agent Loop (错误处理)
        │
        ▼
┌───────────────────┐
│  Tool Executor    │  解析 ToolCall 枚举
│                   │  执行对应工具 (read_file auth.py)
│                   │  返回 ToolResult
└───────────────────┘
        │
        │  ToolResult { success: true, output: file_content }
        ▼
┌───────────────────┐
│    Agent Loop     │  将工具结果注入上下文
│                   │  状态机: ACT → THINKING (继续推理)
└───────────────────┘
        │
        │  继续发送修正后的请求到 API Gateway
        │  (直到任务完成或达到最大轮次)
        ▼
┌───────────────────┐
│    Agent Loop     │  任务完成，输出总结
│                   │  状态机: THINKING → IDLE
└───────────────────┘
        │
        │  final_summary
        ▼
┌───────────────────┐
│     TUI Layer     │  显示完成消息和执行摘要
│  (ratatui 渲染)   │
└───────────────────┘
```

---

## 数据格式定义

### 1. TUI → Agent Loop

```rust
struct UserMessage {
    content: String,      // "修复 auth.py 的 bug"
    timestamp: DateTime,  // 2026-05-21T10:30:00Z
    mode: AgentMode,      // Plan / Agent / YOLO
}
```

### 2. Agent Loop → Context Engine

```rust
fn build_request(
    &self,
    task: &str,                    // "修复 auth.py 的 bug"
    constraints: &[&str],           // ["不要修改 API 签名", "保持向后兼容"]
    relevant_files: &[PathBuf],     // ["/project/auth.py", "/project/models/user.rs"]
) -> ChatRequest
```

### 3. Context Engine → API Gateway

```rust
struct ChatRequest {
    // 静态前缀 (KV Cache 命中区域)
    static_prefix: String,
    /*
    <static_instructions>
    你是一个专业的 Rust 开发者，擅长重构和 bug 修复。
    遵循最佳实践，注重代码质量和安全性。
    </static_instructions>
    */

    // 动态约束 (每次请求追加)
    constraints: Vec<String>,
    /*
    <constraints>
    - 不要修改任何函数签名
    - 保持向后兼容
    - 所有修改必须通过 cargo test
    </constraints>
    */

    // 任务描述
    task: String,

    // 代码上下文 (tree-sitter 关联分析结果)
    code_context: CodeContext,
    /*
    CodeContext {
        files: {
            "auth.py": FileContext {
                content: "...",
                syntax_tree: "...",  // 函数定义、调用关系
                symbols: ["authenticate_user", "validate_token"],
            }
        },
        call_graph: [
            "main → authenticate_user → validate_token"
        ],
    }
    */

    // Token 预算
    token_budget: u32,  // 32000
}
```

### 4. API Gateway → 流式响应

```rust
enum StreamEvent {
    // 文本片段
    TextChunk {
        content: String,
        done: bool,
    },

    // 工具调用请求
    ToolCall {
        id: String,           // 调用 ID
        name: String,         // "read_file"
        arguments: Value,     // {"path": "auth.py"}
    },

    // 错误
    Error {
        code: String,
        message: String,
    },
}
```

### 5. Agent Loop → Tool Executor

```rust
enum ToolCall {
    ReadFile(PathBuf),
    WriteFile { path: PathBuf, content: String },
    RunShell { command: String, cwd: PathBuf },
    Diff { old: String, new: String },
    SearchCode { query: String, path: PathBuf },
    ReadLints { path: PathBuf },
    McpRequest { server: String, method: String, params: Value },
}
```

### 6. Tool Executor → Agent Loop

```rust
struct ToolResult {
    call_id: String,           // 对应 ToolCall 的 id
    success: bool,
    output: Option<String>,    // 工具输出内容
    error: Option<String>,     // 错误信息
    diff: Option<DiffResult>,  // 如果是写文件操作
}

struct DiffResult {
    old_lines: u32,
    new_lines: u32,
    hunks: Vec<DiffHunk>,
}
```

---

## 多轮对话示例

### 第 1 轮：分析问题

```
User: 修复 auth.py 的 bug

Context Engine:
  - 读取 auth.py 内容
  - tree-sitter 分析发现 authenticate_user 调用 validate_token
  - 约束：不改 API 签名

API Response (text):
  "我来分析 auth.py 的问题。首先读取文件内容..."

API Response (tool_call):
  ToolCall::ReadFile("auth.py")

Tool Result:
  ToolResult { output: "fn authenticate_user(...) { ... validate_token(...) ... }" }

Agent Loop:
  → 注入文件内容到上下文
  → 继续 THINKING
```

### 第 2 轮：定位 bug

```
API Response (text):
  "我发现了问题：validate_token 在第 42 行没有正确处理过期 token。"

API Response (tool_call):
  ToolCall::Diff {
    old: "...",
    new: "..."
  }

Agent Loop:
  → 执行 Diff 工具
  → 显示 diff 给用户确认
```

### 第 3 轮：修复完成

```
API Response (text):
  "已修复。修改内容：
  1. 在 validate_token 中添加过期时间检查
  2. 返回 Err(AuthError::TokenExpired) 而不是默认的 false

  运行测试验证..."
```

---

## 错误处理流程

```
API Error
    │
    ▼
┌───────────────────┐
│    Agent Loop     │  记录错误上下文
│                   │  决定重试或降级
└───────────────────┘
        │
        ├──► 重试 (指数退避)
        │        │
        │        ▼
        │    API Gateway (重试请求)
        │
        └──► 降级 (切换模型 / 简化请求)
                 │
                 ▼
             Context Engine (压缩上下文)
                 │
                 ▼
             API Gateway (简化请求)
```

---

## 并发工具调用

当模型生成多个独立的工具调用时：

```rust
// API Response 包含多个 tool_call
ToolCalls [
    ToolCall::ReadFile("auth.py"),
    ToolCall::ReadFile("models/user.rs"),
    ToolCall::SearchCode("validate_token", path),
]

Agent Loop:
    → 并发发送到 Tool Executor (tokio::join!)
    → 收集所有 ToolResult
    → 合并结果注入上下文
    → 继续推理
```
