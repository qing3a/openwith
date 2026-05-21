# OpenWith Harness 测试策略

本文档定义 OpenWith Harness 项目的测试类型、Mock 策略、异常路径测试和 CI 集成。

---

## 测试金字塔

```
         ┌─────────────┐
         │  E2E Tests  │  ← 少量关键场景
         └──────┬──────┘
                │
         ┌──────┴──────┐
         │Integration   │  ← 模块间协作
         │   Tests      │
         └──────┬──────┘
                │
         ┌──────┴──────┐
         │  Unit Tests  │  ← 大量快速测试
         └─────────────┘
```

---

## 单元测试

### Mock 策略

#### Mock API Gateway

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    pub struct MockApiGateway {
        responses: Vec<StreamResponse>,
        call_count: Arc<Mutex<usize>>,
    }

    impl MockApiGateway {
        fn new(responses: Vec<StreamResponse>) -> Self {
            Self {
                responses,
                call_count: Arc::new(Mutex::new(0)),
            }
        }
    }

    impl ApiGateway for MockApiGateway {
        async fn send_request(&self, _request: ChatRequest) -> Result<StreamResponse> {
            let mut count = self.call_count.lock().unwrap();
            if *count >= self.responses.len() {
                return Err(anyhow!("No more mock responses"));
            }
            let response = self.responses[*count].clone();
            *count += 1;
            Ok(response)
        }
    }

    #[tokio::test]
    async fn test_agent_respects_tool_call() {
        let mock_api = MockApiGateway::new(vec![
            StreamResponse::ToolCall {
                call_id: "1".into(),
                call: ToolCall::ReadFile(PathBuf::from("/test/auth.py")),
            },
            StreamResponse::Text {
                chunk: "文件已读取".into(),
                done: true,
            },
        ]);

        let agent = AgentLoop::new(Arc::new(mock_api));
        let result = agent.process_message(UserMessage {
            content: "读取 auth.py".into(),
            timestamp: Utc::now(),
            mode: AgentMode::Agent,
        }).await;

        assert!(result.is_ok());
    }
}
```

#### Mock Tool Executor

```rust
pub struct MockToolExecutor {
    expected_calls: Vec<ToolCall>,
    results: Vec<Result<ToolResult>>,
    actual_calls: Arc<Mutex<Vec<ToolCall>>>,
}

impl MockToolExecutor {
    pub fn new(results: Vec<Result<ToolResult>>) -> Self {
        Self {
            expected_calls: Vec::new(),
            results,
            actual_calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn expect(&mut self, call: ToolCall) -> &mut Self {
        self.expected_calls.push(call);
        self
    }
}

impl ToolExecutor for MockToolExecutor {
    async fn execute(&self, call: ToolCall) -> Result<ToolResult> {
        self.actual_calls.lock().unwrap().push(call.clone());
        let idx = self.actual_calls.lock().unwrap().len() - 1;
        self.results[idx].clone()
    }
}
```

#### Mock File Awareness

```rust
pub struct MockFileAwareness {
    symbols: HashMap<String, Vec<Location>>,
    call_graphs: HashMap<String, CallGraph>,
}

impl MockFileAwareness {
    fn new() -> Self {
        Self {
            symbols: HashMap::new(),
            call_graphs: HashMap::new(),
        }
    }

    fn with_symbol(mut self, name: &str, locations: Vec<Location>) -> Self {
        self.symbols.insert(name.to_string(), locations);
        self
    }
}

impl FileAwareness for MockFileAwareness {
    fn search_symbols(&self, query: &str) -> Vec<SearchResult> {
        self.symbols
            .get(query)
            .map(|locs| {
                locs.iter()
                    .map(|l| SearchResult {
                        symbol: query.to_string(),
                        location: l.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn get_call_graph(&self, function: &str) -> CallGraph {
        self.call_graphs.get(function).cloned().unwrap_or_default()
    }
}
```

### 单元测试覆盖目标

| 模块 | 覆盖率目标 | 关键测试用例 |
|-----|----------|------------|
| `context` | 90% | Token 预算裁剪、摘要触发、历史压缩 |
| `agent` | 85% | 状态转换、模式切换、权限检查 |
| `tools` | 90% | 所有内置工具执行、MCP 调用 |
| `api` | 80% | 流式解析、错误处理、重试 |
| `file_watch` | 85% | 索引构建、增量更新、查询 |

---

## 集成测试

### TUI 组件测试

```rust
#[tokio::test]
async fn test_tui_renders_messages() {
    let mut tui = TestTui::new();

    tui.send_message(UserMessage {
        content: "Hello".into(),
        timestamp: Utc::now(),
        mode: AgentMode::Agent,
    }).await;

    let frame = tui.render();
    assert!(frame.contains("Hello"));
}

#[tokio::test]
async fn test_tui_tool_call_display() {
    let mut tui = TestTui::new();

    tui.emit_event(AgentEvent::ToolExecuting {
        call_id: "1".into(),
        tool: "read_file".into(),
    });

    let frame = tui.render();
    assert!(frame.contains("🔧 read_file"));
    assert!(frame.contains("/test/auth.py"));
}
```

### 完整对话流程测试

```rust
#[tokio::test]
async fn test_read_file_flow() {
    let temp_dir = TempDir::new().unwrap();
    let test_file = temp_dir.path().join("test.txt");
    fs::write(&test_file, "Hello, Harness!").unwrap();

    let mock_api = MockApiGateway::new(vec![
        StreamResponse::ToolCall {
            call_id: "1".into(),
            call: ToolCall::ReadFile(test_file.clone()),
        },
        StreamResponse::Text {
            chunk: "文件内容: Hello, Harness!".into(),
            done: true,
        },
    ]);

    let mock_tools = MockToolExecutor::new(vec![
        Ok(ToolResult {
            call_id: "1".into(),
            tool_name: "read_file".into(),
            success: true,
            output: Some("Hello, Harness!".into()),
            error: None,
            diff: None,
            execution_time_ms: 10,
        }),
    ]);

    let agent = TestAgentBuilder::new()
        .api_gateway(mock_api)
        .tool_executor(mock_tools)
        .build();

    let response = agent.process_message(UserMessage {
        content: "读取 test.txt".into(),
        timestamp: Utc::now(),
        mode: AgentMode::Agent,
    }).await.unwrap();

    assert!(response.text.contains("Hello, Harness!"));
}
```

### 异常路径测试

```rust
#[tokio::test]
async fn test_api_timeout_recovery() {
    let mock_api = MockApiGateway::new(vec![
        Err(anyhow!("Connection timeout")),
        Ok(StreamResponse::Text { chunk: "重试成功".into(), done: true }),
    ]);

    let agent = TestAgentBuilder::new()
        .api_gateway(mock_api)
        .retry_policy(RetryPolicy {
            max_attempts: 1,
            base_delay_ms: 100,
            ..Default::default()
        })
        .build();

    let result = agent.process_message(UserMessage {
        content: "测试".into(),
        timestamp: Utc::now(),
        mode: AgentMode::Agent,
    }).await;

    assert!(result.is_ok());
}

#[tokio::test]
async fn test_tool_failure_handling() {
    let mock_api = MockApiGateway::new(vec![
        StreamResponse::ToolCall {
            call_id: "1".into(),
            call: ToolCall::ReadFile(PathBuf::from("/nonexistent/file.txt")),
        },
    ]);

    let mock_tools = MockToolExecutor::new(vec![
        Err(anyhow!("File not found").into()),
    ]);

    let agent = TestAgentBuilder::new()
        .api_gateway(mock_api)
        .tool_executor(mock_tools)
        .build();

    let result = agent.process_message(UserMessage {
        content: "读取不存在的文件".into(),
        timestamp: Utc::now(),
        mode: AgentMode::Agent,
    }).await;

    assert!(result.is_ok());
    assert!(result.unwrap().text.contains("错误"));
}
```

---

## TUI 快照测试

### 使用 trycmd

```rust
// tests/cmd/serve.good
$ cargo run -- serve
Welcome to Harness!
Type /help for available commands.

>

$ /help
Available commands:
  /mode [plan|agent|yolo] - Switch agent mode
  /state                  - Show current state
  /exit                   - Exit Harness

>

$ /mode plan
Mode changed to: Plan

>

$ /exit
Goodbye!
```

```rust
// tests/cli.rs
#[test]
fn test_serve_command() {
    trycmd::TestCases::new()
        .case("tests/cmd/serve.good")
        .run("cargo run -- serve");
}
```

### 异常输出快照

```rust
// tests/cmd/error_handling.good
$ cargo run -- serve
Welcome to Harness!

$ /invalid_command
Unknown command: /invalid_command
Type /help for available commands.
```

---

## 性能测试

```rust
#[tokio::test]
#[ignore] // 性能测试，默认跳过
async fn test_context_build_performance() {
    let context = ContextEngineImpl::new();
    let files: Vec<_> = (0..100)
        .map(|i| PathBuf::from(format!("/test/file_{}.rs", i)))
        .collect();

    let start = Instant::now();
    let _request = context.build_request(
        "分析这些文件",
        &["约束1", "约束2"],
        &files,
    );
    let elapsed = start.elapsed();

    assert!(elapsed < Duration::from_millis(100),
        "Context build took {}ms, expected < 100ms", elapsed.as_millis());
}
```

---

## 持续集成

### GitHub Actions

```yaml
# .github/workflows/ci.yml
name: CI

on:
  push:
    branches: [main]
  pull_request:
    branches: [main]

jobs:
  test:
    strategy:
      matrix:
        os: [ubuntu-latest, macos-latest, windows-latest]
    runs-on: ${{ matrix.os }}

    steps:
      - uses: actions/checkout@v4

      - name: Install Rust
        uses: dtolnay/rust-action@stable
        with:
          components: rustfmt, clippy

      - name: Cache cargo
        uses: Swatinem/rust-cache@v2

      - name: Check formatting
        run: cargo fmt --check

      - name: Clippy
        run: cargo clippy -- -D warnings

      - name: Run unit tests
        run: cargo test --lib

      - name: Run integration tests
        run: cargo test --test integration

      - name: Run TUI tests
        run: cargo test --test cli

  coverage:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-action@stable
      - name: Install cargo-llvm-cov
        run: cargo install cargo-llvm-cov
      - name: Generate coverage
        run: cargo llvm-cov --lcov --output-path lcov.info
      - uses: codecov/codecov-action@v3
        with:
          files: lcov.info
```

### 测试通过标准

| 检查项 | 要求 |
|-------|------|
| `cargo test` | 100% 通过 |
| `cargo clippy` | 0 warnings |
| `cargo fmt --check` | 0 diffs |
| 覆盖率 | 核心模块 > 80% |

---

## 测试辅助工具

### TempDir 管理

```rust
use tempfile::TempDir;

#[test]
fn test_file_operations() {
    let temp_dir = TempDir::new().unwrap();
    let file_path = temp_dir.path().join("test.txt");

    fs::write(&file_path, "content").unwrap();
    assert!(file_path.exists());

    drop(temp_dir);
    assert!(!file_path.exists()); // 自动清理
}
```

### Test Harness Builder

```rust
pub struct TestHarness {
    api: Option<Box<dyn ApiGateway>>,
    tools: Option<Box<dyn ToolExecutor>>,
    context: Option<Box<dyn ContextEngine>>,
    agent_mode: AgentMode,
}

impl TestHarness {
    pub fn new() -> Self {
        Self {
            api: None,
            tools: None,
            context: None,
            agent_mode: AgentMode::Agent,
        }
    }

    pub fn with_api(mut self, api: Box<dyn ApiGateway>) -> Self {
        self.api = Some(api);
        self
    }

    pub fn build(&self) -> TestAgent {
        TestAgent {
            api: self.api.as_ref().map(|b| b.as_ref()).unwrap(),
            tools: self.tools.as_ref().map(|b| b.as_ref()).unwrap(),
            context: self.context.as_ref().map(|b| b.as_ref()).unwrap(),
        }
    }
}
```
