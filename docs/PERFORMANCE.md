# OpenWith Harness 性能指标

本文档定义 OpenWith Harness 项目的性能目标、测量方法和优化策略。

---

## 性能目标

### 启动性能

| 指标 | 目标 | 测量方法 |
|-----|------|---------|
| 二进制加载时间 | < 200ms | `time ./harness serve` |
| TUI 首次渲染 | < 300ms | 从启动到首帧 |
| 可交互时间 | < 1s | 从启动到可输入命令 |
| 增量编译 (debug) | < 5s | 单文件修改后 |

### 运行时性能

| 指标 | 目标 | 说明 |
|-----|------|-----|
| 首 token 延迟 | < 500ms | API 响应到首个字符显示 |
| 流式渲染帧率 | ≥ 30 FPS | TUI 刷新率 |
| 工具调用延迟 (本地) | < 100ms | read_file, write_file |
| 工具调用延迟 (shell) | < 1s | 简单命令如 `ls` |
| 上下文构建 | < 100ms | 10 个文件 + 100 轮历史 |
| Token 预算检查 | < 10ms | O(1) 操作 |

### 资源限制

| 资源 | 限制 | 说明 |
|-----|------|-----|
| 内存 (空闲) | < 100MB | 无对话时 |
| 内存 (32K 上下文) | < 500MB | 最大会话 |
| 磁盘 (索引) | < 1GB | tree-sitter 索引 |
| 并发 Sub-agent | ≤ 5 | 同时运行 |

---

## 性能测量

### 基准测试框架

```rust
// benches/performance.rs

use criterion::{black_box, criterion_group, Criterion};

fn context_build_benchmark(c: &mut Criterion) {
    let context = ContextEngineImpl::new();
    let files: Vec<PathBuf> = (0..10)
        .map(|i| PathBuf::from(format!("/test/file_{}.rs", i)))
        .collect();

    c.bench_function("context_build_10_files", |b| {
        b.iter(|| {
            context.build_request(
                black_box("分析这些文件"),
                black_box(&["约束1", "约束2"]),
                black_box(&files),
            )
        });
    });
}

fn token_budget_check_benchmark(c: &mut Criterion) {
    let context = ContextEngineImpl::new();

    c.bench_function("token_budget_check", |b| {
        b.iter(|| {
            context.get_stats().usage_percent < 0.8
        });
    });
}

criterion_group!(
    benches,
    context_build_benchmark,
    token_budget_check_benchmark
);
```

### 运行时指标收集

```rust
pub struct PerformanceMetrics {
    pub start_time: Instant,
    pub token_count: AtomicU32,
    pub api_latency_ms: Histogram,
    pub tool_latency_ms: Histogram,
    pub tui_frame_time_ms: Histogram,
}

impl PerformanceMetrics {
    pub fn record_api_call(&self, latency: Duration) {
        self.api_latency_ms.record(latency.as_millis() as u64);
    }

    pub fn record_tool_call(&self, tool: &str, latency: Duration) {
        self.tool_latency_ms.record(latency.as_millis() as u64);
        metrics::increment_counter!("harness_tools_total", "tool" => tool);
    }

    pub fn record_tui_frame(&self, frame_time: Duration) {
        self.tui_frame_time_ms.record(frame_time.as_millis() as u64);
    }
}

// 使用 example
metrics::gauge!("harness_memory_bytes", current_memory as f64);
metrics::histogram!("harness_api_latency_ms", api_latency.as_millis() as f64);
```

### Profiling

```rust
#[cfg(feature = "profiling")]
use pixie::Profiler;

#[cfg(feature = "profiling")]
pub fn start_profiler() {
    let prof = Profiler::new();
    prof.start();

    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(60));
            prof.dump_stats("/tmp/harness_profile.json");
        }
    });
}
```

---

## 内存优化

### 上下文压缩策略

```rust
impl ContextEngine {
    fn auto_trim(&mut self) {
        let stats = self.get_stats();

        if stats.usage_percent > 0.9 {
            self.force_summarize();
        } else if stats.usage_percent > 0.8 {
            self.trim_old_messages(5);
        }
    }

    fn trim_old_messages(&mut self, keep_recent: usize) {
        let messages = &mut self.history;
        if messages.len() > keep_recent * 2 {
            let to_remove = messages.len() - keep_recent;
            messages.drain(0..to_remove);
        }
    }
}
```

### 流式处理

```rust
async fn stream_to_tui(
    response: StreamResponse,
    tx: mpsc::Sender<TuiEvent>,
) -> Result<()> {
    match response {
        StreamResponse::Text { chunk, done } => {
            tx.send(TuiEvent::TextChunk(chunk.clone())).await?;

            if done {
                tx.send(TuiEvent::MessageComplete).await?;
            }
        }
        StreamResponse::ToolCall { call, call_id } => {
            tx.send(TuiEvent::ToolCallStart { call_id, tool: call.name() }).await?;
        }
        StreamResponse::Error { code, message } => {
            tx.send(TuiEvent::Error { code, message }).await?;
        }
    }
    Ok(())
}
```

### 避免内存泄漏

```rust
// ✅ 使用 Arc 共享不可变数据
struct SharedContext {
    static_prefix: Arc<String>,
    config: Arc<Config>,
}

// ✅ 限制历史长度
const MAX_HISTORY_MESSAGES: usize = 1000;

// ✅ 及时释放大对象
fn process_large_file(path: &Path) -> Result<String> {
    let content = fs::read_to_string(path)?;
    let result = analyze_content(&content);
    drop(content); // 显式释放
    Ok(result)
}
```

---

## 并发优化

### 非阻塞文件监听

```rust
async fn watch_files(paths: Vec<PathBuf>) -> Result<Receiver<FileEvent>> {
    let (tx, rx) = mpsc::channel(1000);

    let watcher = notify::recommended_watcher(move |res| {
        if let Ok(event) = res {
            let _ = tx.blocking_send(event.into());
        }
    })?;

    for path in paths {
        watcher.watch(&path, RecursiveMode::Recursive)?;
    }

    Ok(rx)
}

// 使用
let events = watch_files(paths).await?;
tokio::pin!(events);

loop {
    tokio::select! {
        event = events.recv() => {
            let event = event?;
            indexer.handle_event(event);
        }
        _ = tokio::time::sleep(Duration::from_millis(100)) => {
            // 定期重新加载
        }
    }
}
```

### 并发工具执行

```rust
async fn execute_tools_concurrent(
    &self,
    calls: Vec<ToolCall>,
) -> Vec<ToolResult> {
    let futures = calls.into_iter().map(|call| {
        self.execute(call)
    });

    let results = futures::future::join_all(futures).await;

    results
        .into_iter()
        .map(|r| r.expect("Tool execution failed"))
        .collect()
}
```

### API 请求与索引并行

```rust
async fn build_context_parallel(
    &self,
    task: &str,
    files: &[PathBuf],
) -> Result<ChatRequest> {
    let (code_context, summaries) = tokio::join!(
        self.file_awareness.analyze_files(files),
        self.summarize_history(),
    );

    let request = self.build_request(
        task,
        &code_context,
        &summaries,
    );

    Ok(request)
}
```

---

## 成本追踪与观测性

借鉴 cc-haha 的 cost-tracker 设计，Harness 应实现完整的成本和性能追踪。

### 成本追踪接口

```rust
#[derive(Clone, Default)]
pub struct CostTracker {
    total_cost_usd: Arc<AtomicF64>,
    total_input_tokens: Arc<AtomicU64>,
    total_output_tokens: Arc<AtomicU64>,
    total_cache_read_tokens: Arc<AtomicU64>,
    total_cache_creation_tokens: Arc<AtomicU64>,
    total_api_duration_ms: Arc<AtomicU64>,
    total_tool_duration_ms: Arc<AtomicU64>,
    model_usage: Arc<Mutex<HashMap<String, ModelUsage>>>,
}

#[derive(Clone, Debug)]
pub struct ModelUsage {
    pub model_name: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_creation_tokens: u64,
    pub cost_usd: f64,
    pub duration_ms: u64,
}

impl CostTracker {
    pub fn record_api_call(&self, usage: &ModelUsage) {
        self.total_input_tokens.fetch_add(usage.input_tokens, Relaxed);
        self.total_output_tokens.fetch_add(usage.output_tokens, Relaxed);
        self.total_cost_usd.fetch_add(usage.cost_usd, Relaxed);

        let mut model_usage = self.model_usage.lock().unwrap();
        model_usage
            .entry(usage.model_name.clone())
            .and_modify(|u| {
                u.input_tokens += usage.input_tokens;
                u.output_tokens += usage.output_tokens;
            })
            .or_insert_with(|| usage.clone());
    }

    pub fn get_session_snapshot(&self) -> SessionSnapshot {
        SessionSnapshot {
            total_cost_usd: self.total_cost_usd.load(Relaxed),
            total_input_tokens: self.total_input_tokens.load(Relaxed),
            total_output_tokens: self.total_output_tokens.load(Relaxed),
            total_cache_read_tokens: self.total_cache_read_tokens.load(Relaxed),
            total_cache_creation_tokens: self.total_cache_creation_tokens.load(Relaxed),
            total_api_duration_ms: self.total_api_duration_ms.load(Relaxed),
        }
    }
}
```

### 会话快照

```rust
#[derive(Clone, Debug)]
pub struct SessionSnapshot {
    pub total_cost_usd: f64,
    pub cost_display: String,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_cache_read_tokens: u64,
    pub total_cache_creation_tokens: u64,
    pub total_api_duration_ms: u64,
    pub total_duration_ms: u64,
    pub total_lines_added: u64,
    pub total_lines_removed: u64,
}

impl SessionSnapshot {
    pub fn format(&self) -> String {
        format!(
            "Cost: ${:.4} | Input: {} tokens | Output: {} tokens | Duration: {}ms",
            self.total_cost_usd,
            self.total_input_tokens,
            self.total_output_tokens,
            self.total_duration_ms,
        )
    }
}
```

### 工具使用统计

```rust
#[derive(Clone, Default)]
pub struct ToolUsageStats {
    reads: u64,
    writes: u64,
    commands: u64,
    mcps: u64,
}

impl ToolUsageStats {
    pub fn record_tool(&mut self, category: ToolCategory) {
        match category {
            ToolCategory::Read => self.reads += 1,
            ToolCategory::Write => self.writes += 1,
            ToolCategory::Command => self.commands += 1,
            ToolCategory::Mcp => self.mcps += 1,
        }
    }

    pub fn summary(&self) -> String {
        format!(
            "Reads: {}, Writes: {}, Commands: {}, MCPs: {}",
            self.reads, self.writes, self.commands, self.mcps
        )
    }
}
```

### FPS 追踪（用于 TUI 性能监控）

```rust
pub struct FpsMetrics {
    pub fps: f64,
    pub frame_time_ms: f64,
    pub dropped_frames: u32,
}

pub struct FpsTracker {
    frame_times: RingBuffer<u64, 60>,  // 最近 60 帧
    last_frame_time: Instant,
}

impl FpsTracker {
    pub fn record_frame(&mut self) {
        let now = Instant::now();
        let elapsed = now - self.last_frame_time;
        self.frame_times.push(elapsed.as_millis() as u64);
        self.last_frame_time = now;
    }

    pub fn get_metrics(&self) -> FpsMetrics {
        let avg_frame_time = self.frame_times.iter().sum::<u64>() as f64
            / self.frame_times.len() as f64;
        let fps = 1000.0 / avg_frame_time;

        FpsMetrics {
            fps,
            frame_time_ms: avg_frame_time,
            dropped_frames: 0,  // 需要 vsync 信息
        }
    }
}
```

### 指标导出格式

```rust
// 导出到 metrics 系统 (如 Prometheus)
impl CostTracker {
    pub fn export_metrics(&self) -> Vec<Metric> {
        let snapshot = self.get_session_snapshot();
        vec![
            Metric::new("harness_cost_usd", snapshot.total_cost_usd),
            Metric::new("harness_input_tokens", snapshot.total_input_tokens as f64),
            Metric::new("harness_output_tokens", snapshot.total_output_tokens as f64),
            Metric::new("harness_api_duration_ms", snapshot.total_api_duration_ms as f64),
        ]
    }
}
```

### Token 预算缓存

```rust
use std::sync::atomic::{AtomicU32, Ordering};

struct CachedTokenCount {
    content_hash: u64,
    token_count: AtomicU32,
}

impl CachedTokenCount {
    fn get(&self, content: &str) -> u32 {
        let hash = hash_string(content);
        if hash == self.content_hash {
            self.token_count.load(Ordering::Relaxed)
        } else {
            let count = estimate_tokens(content);
            self.content_hash = hash;
            self.token_count.store(count, Ordering::Relaxed);
            count
        }
    }
}
```

### 静态前缀缓存

```rust
struct StaticPrefixCache {
    prefix: String,
    token_count: u32,
    cached_at: Instant,
}

impl StaticPrefixCache {
    fn new(prefix: &str) -> Self {
        Self {
            prefix: prefix.to_string(),
            token_count: estimate_tokens(prefix),
            cached_at: Instant::now(),
        }
    }

    fn should_refresh(&self) -> bool {
        self.cached_at.elapsed() > Duration::from_secs(3600)
    }
}
```

---

## 性能监控

### Dashboard 指标

```rust
use metrics::{describe_gauge, describe_histogram, describe_counter};

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn init_metrics() {
    describe_gauge!(
        "harness_memory_bytes",
        "Current memory usage in bytes"
    );
    describe_histogram!(
        "harness_api_latency_ms",
        "API request latency in milliseconds"
    );
    describe_histogram!(
        "harness_tool_latency_ms",
        "Tool execution latency in milliseconds"
    );
    describe_counter!(
        "harness_messages_total",
        "Total messages processed"
    );
    describe_gauge!(
        "harness_context_tokens",
        "Current context token count"
    );
}
```

### 健康检查

```rust
#[derive(serde::Serialize)]
pub struct HealthStatus {
    pub version: String,
    pub uptime_seconds: u64,
    pub memory_mb: f64,
    pub active_agents: usize,
    pub error_rate_5m: f64,
}

impl HealthStatus {
    pub fn current() -> Self {
        Self {
            version: VERSION.to_string(),
            uptime_seconds: START_TIME.elapsed().as_secs(),
            memory_mb: current_memory_mb(),
            active_agents: active_agent_count(),
            error_rate_5m: calculate_error_rate(),
        }
    }

    pub fn is_healthy(&self) -> bool {
        self.error_rate_5m < 0.05 && self.memory_mb < 500.0
    }
}
```

---

## 后台任务成本追踪（参考 DeepSeek-TUI）

DeepSeek-TUI 使用进程级 side-channel 追踪后台 LLM 调用成本：

### 问题背景

后台 LLM 调用（压缩摘要、seam 压缩、cycle  briefings）以前会丢失 token 使用量：
- Dashboard 只看到父 turn 的 tokens
- 长会话中触发压缩或 cycle-restart 时，实际成本被低估

### 解决方案：Side-Channel 模式

```rust
use std::sync::{Mutex, OnceLock};

use crate::models::Usage;
use crate::pricing::CostEstimate;

static PENDING: OnceLock<Mutex<CostEstimate>> = OnceLock::new();

fn cell() -> &'static Mutex<CostEstimate> {
    PENDING.get_or_init(|| Mutex::new(CostEstimate::default()))
}

/// 后台任务调用方报告 LLM 使用量
pub fn report(model: &str, usage: &Usage) {
    let Some(cost) = calculate_turn_cost_estimate_from_usage(model, usage) else {
        return;
    };

    if !cost.is_positive() {
        return;
    }

    if let Ok(mut pending) = cell().lock() {
        pending.usd += cost.usd;
        pending.cny += cost.cny;
    }
}

/// 抽取待处理成本。返回累积金额并重置池为 0。
pub fn drain() -> CostEstimate {
    let Ok(mut pending) = cell().lock() else {
        return CostEstimate::default();
    };

    std::mem::take(&mut *pending)
}
```

### 为什么用 Side-Channel 而不是回调

原因：后台调用方（`compaction.rs`, `seam_manager.rs`, `cycle_manager.rs`）是引擎内部代码，没有直接持有 `App` 或引擎事件通道句柄。

Side-Channel 保持变更面积极小：
- 每个调用点只需新增一行 `report`
- 未来后台调用方（summarizers, retrieval helpers）自动计入

### 在 TUI 渲染循环中使用

```rust
impl App {
    fn render_footer(&mut self, frame: &mut Frame) {
        // 每个 frame 抽取后台成本
        let subagent_cost = cost_status::drain();
        if subagent_cost.is_positive() {
            self.accrue_subagent_cost_estimate(subagent_cost);
        }

        // 显示总成本
        let total = self.total_cost_estimate();
        let footer = format!(
            "Session cost: ${:.4} | Tokens: {}",
            total.usd, self.total_tokens
        );
        frame.render_widget(Paragraph::new(footer), footer_area);
    }
}
```

### 重试状态 UI（参考 retry_status.rs）

类似地，重试状态也有全局 UI 表面：

```rust
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct RetryBanner {
    pub attempt: u32,           // 1-indexed
    pub deadline: Instant,      // 下次请求的墙上时钟
    pub reason: String,         // "rate limited", "server error", ...
}

#[derive(Debug, Clone, Default)]
pub enum RetryState {
    #[default]
    Idle,                       // 无重试，隐藏 banner
    Active(RetryBanner),        // 正在重试，显示倒计时
    Failed {                    // 重试耗尽，显示失败行
        reason: String,
        since: Instant,
    },
}

impl RetryState {
    /// 墙上时钟剩余秒数，或 None
    pub fn seconds_remaining(&self) -> Option<u64> {
        match self {
            Self::Active(banner) => Some(
                banner.deadline.saturating_duration_since(Instant::now()).as_secs()
            ),
            _ => None,
        }
    }
}

// 全局读取快照
pub fn snapshot() -> RetryState {
    cell().lock().map(|s| s.clone()).unwrap_or(RetryState::Idle)
}

// 标记进行中的重试
pub fn start(attempt: u32, delay: Duration, reason: impl Into<String>) {
    let banner = RetryBanner {
        attempt,
        deadline: Instant::now() + delay,
        reason: reason.into(),
    };
    if let Ok(mut s) = cell().lock() {
        *s = RetryState::Active(banner);
    }
}

pub fn succeeded() {
    if let Ok(mut s) = cell().lock() {
        *s = RetryState::Idle;
    }
}

pub fn failed(reason: impl Into<String>) {
    if let Ok(mut s) = cell().lock() {
        *s = RetryState::Failed {
            reason: reason.into(),
            since: Instant::now(),
        };
    }
}
```

### 前台/后台区分

关键设计原则：
- **前台重试**：用户正在等待的请求，重试 banner 可见
- **后台重试**：子 agent 的重试，**故意不可见**，应该静默处理

```rust
impl ToolExecutor {
    async fn execute_with_retry(&mut self, tool: ToolCall) -> Result<ToolResult> {
        let is_background = self.is_background_tool(&tool);

        loop {
            match self.execute_once(tool).await {
                Ok(result) => {
                    if !is_background {
                        retry_status::succeeded();
                    }
                    return Ok(result);
                }
                Err(e) if e.is_retryable() && self.retry_count < MAX_RETRIES => {
                    self.retry_count += 1;

                    if !is_background {
                        retry_status::start(self.retry_count, e.retry_delay(), e.message());
                    }

                    sleep(e.retry_delay()).await;
                }
                Err(e) => {
                    if !is_background {
                        retry_status::failed(e.message());
                    }
                    return Err(e);
                }
            }
        }
    }
}
```

---

## 性能回归检测

```yaml
# .github/workflows/performance.yml
name: Performance

on:
  pull_request:
    branches: [main]

jobs:
  benchmark:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-action@stable
      - name: Run benchmarks
        run: |
          cargo bench -- --noplot --samples 10 > benchmark_results.txt
      - name: Compare with main
        run: |
          # 使用 cargo-benchcmp 比较
          git checkout main
          cargo bench -- --noplot --samples 10 > baseline_results.txt
          cargo benchcmp baseline_results.txt benchmark_results.txt
      - name: Fail on regression
        run: |
          # 检查延迟是否增加 > 10%
          if grep -q "regression" benchmark_results.txt; then
            exit 1
          fi
```
