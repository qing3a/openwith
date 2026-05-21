# Multi-Agent 调度规则

本文档描述 Sub-agent 和 Team-agent 的调度策略、生命周期管理和协作模式。

## Sub-agent vs Team-agent

| 特性 | Sub-agent | Team-agent |
|-----|-----------|------------|
| **用途** | 并行执行独立子任务 | 专家审查和意见聚合 |
| **生命周期** | 任务级 (spawn → 完成/超时) | 会话级 (注册 → 持续存在) |
| **数量** | 多个并行 | 每个角色一个实例 |
| **通信** | 任务输入 → 任务输出 | 查询 → 结构化意见 |

---

## Sub-agent 管理

### 生命周期

```
   spawn(task, files, constraints)
          │
          ▼
    ┌───────────┐
    │  RUNNING  │◄─────── (工具执行中)
    └─────┬─────┘
          │ 超时/完成/错误
          ▼
    ┌───────────┐
    │ COMPLETED │ ────► TaskOutput { result, tools_used, ... }
    └───────────┘

    ┌───────────┐
    │  FAILED   │ ────► Error { message, retryable }
    └───────────┘

    ┌───────────┐
    │ TIMED_OUT │ ────► TaskOutput { partial_result, ... }
    └───────────┘
```

### spawn 接口

```rust
pub trait SubAgentPool {
    fn spawn(
        &self,
        task: &str,
        files: &[PathBuf],
        constraints: &[&str],
        timeout_secs: u64,
    ) -> Result<TaskHandle>;
}
```

**参数说明**：
- `task`: 子任务描述
- `files`: 相关的文件列表（用于 Context Engine 构建上下文）
- `constraints`: 任务约束
- `timeout_secs`: 超时时间（默认 120 秒）

**返回值**：
- `TaskHandle`: 用于查询状态和获取结果

### 示例

```rust
let pool: SubAgentPool = ...;

// spawn 一个子任务
let handle = pool.spawn(
    "优化 auth.py 中的 validate_token 函数性能",
    &["/project/auth.py"],
    &["保持函数签名不变", "性能提升至少 20%"],
    120,  // 120 秒超时
)?;

println!("Sub-agent started: {}", handle.id);

// 等待完成
match handle.await {
    Ok(output) => {
        println!("完成，使用的工具: {:?}", output.tools_used);
        println!("结果:\n{}", output.result);
    }
    Err(TaskError::TimedOut) => {
        println!("任务超时，返回部分结果");
    }
    Err(TaskError::Failed(e)) => {
        println!("任务失败: {}", e);
    }
}
```

### 超时和重试

```rust
struct SubAgentConfig {
    pub default_timeout_secs: u64,      // 120
    pub max_retries: u32,               // 1
    pub retry_delay_ms: u64,            // 1000
}

impl SubAgentConfig {
    fn retry_strategy(&self, attempt: u32) -> Duration {
        Duration::from_millis(self.retry_delay_ms * 2_u64.pow(attempt))
    }
}
```

### 并发控制

```rust
struct SubAgentPool {
    max_concurrent: usize,  // 最大并发数
    running: HashMap<TaskHandle, JoinHandle<TaskOutput>>,
}

impl SubAgentPool {
    async fn spawn(&self, task: Task) -> Result<TaskHandle> {
        if self.running.len() >= self.max_concurrent {
            // 等待一个任务完成
            let completed = self.wait_for_slot().await?;
            self.running.remove(&completed);
        }

        let handle = TaskHandle::new();
        let jh = tokio::spawn(run_sub_agent(task));
        self.running.insert(handle.clone(), jh);
        Ok(handle)
    }
}
```

---

## Team-agent 注册表

### 概念

Team-agent 是持续存在的专家角色，可以随时查询。每个角色在注册表中只有一个实例。

### 注册接口

```rust
pub trait TeamAgentRegistry {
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
```

### 注册示例

```rust
let mut registry: TeamAgentRegistry = ...;

// 注册代码审查员
let reviewer_id = registry.register(
    "code_reviewer",
    "你是一个资深的 Rust 代码审查员。
    专注于：
    1. 内存安全
    2. 错误处理
    3. API 设计
    4. 性能问题",
    None,  // 使用默认模型
)?;

// 注册安全专家
let security_id = registry.register(
    "security_expert",
    "你是一个安全专家。
    专注于：
    1. 输入验证
    2. 认证授权
    3. 数据加密
    4. 漏洞检测",
    Some(ModelId::AnthropicSonnet),
)?;
```

### 查询接口

```rust
struct StructuredOpinion {
    pub agent_id: AgentId,
    pub opinion: String,           // 意见文本
    pub confidence: f32,           // 0.0 - 1.0
    pub reasoning: String,        // 推理过程
    pub evidence: Vec<String>,    // 支持证据
    pub concerns: Vec<String>,    // 担忧点
    pub suggestions: Vec<String>,  // 建议
}
```

### 查询示例

```rust
let opinion = registry.query(reviewer_id, "
请审查以下代码修改：

```rust
fn authenticate_user(token: &str) -> Result<User> {
    let user = validate_token(token)?;
    Ok(user)
}
```

重点关注：
1. 错误处理是否完善
2. 是否有潜在的安全问题
")?;

println!("审查意见 (置信度: {}):", opinion.confidence);
println!("{}\n", opinion.opinion);
println!("建议: {:?}", opinion.suggestions);
```

---

## 协作模式

### 模式 1: 并行 Sub-agent

适用于将大任务分解为独立子任务：

```rust
async fn parallel_refactor(files: Vec<PathBuf>) -> Result<RefactorReport> {
    let pool: SubAgentPool = ...;

    // 并行 spawn 多个子任务
    let handles = futures::future::join_all(
        files.iter().map(|file| {
            pool.spawn(
                &format!("重构文件 {}", file.display()),
                &[file.clone()],
                &["保持 API 兼容", "运行测试"],
                60,
            )
        })
    ).await;

    // 收集结果
    let mut report = RefactorReport::default();
    for handle in handles {
        let output = handle.await?;
        report.merge(output);
    }

    Ok(report)
}
```

### 模式 2: Team-agent 审查

适用于关键决策前的多方评审：

```rust
async fn review_pr(changes: &Diff) -> Result<ReviewResult> {
    let registry: TeamAgentRegistry = ...;

    // 并行查询多个专家
    let (security, performance, maintainability) = tokio::join!(
        registry.query(security_expert_id, &changes.summary),
        registry.query(performance_expert_id, &changes.summary),
        registry.query(maintainability_expert_id, &changes.summary),
    );

    // 聚合意见
    let result = ReviewResult {
        security,
        performance,
        maintainability,
        overall_score: calculate_overall_score(&[&security, &performance, &maintainability]),
        approved: /* 所有专家置信度 > 0.7 */,
    };

    Ok(result)
}
```

### 模式 3: Sub-agent + Team-agent 混合

适用于复杂任务的多阶段执行：

```rust
async fn complex_task(task: &str) -> Result<TaskOutput> {
    let pool: SubAgentPool = ...;
    let registry: TeamAgentRegistry = ...;

    // 阶段 1: Sub-agent 生成方案
    let plan_handle = pool.spawn(
        "分析任务并生成实施方案",
        &[],
        &["输出结构化方案"],
        60,
    )?;

    let plan = plan_handle.await?.result;

    // 阶段 2: Team-agent 评审方案
    let opinion = registry.query(
        architect_id,
        &format!("评审以下实施方案:\n{}", plan)
    )?;

    // 阶段 3: 根据评审调整并执行
    if opinion.confidence > 0.8 {
        // 高置信度，直接执行
        let exec_handle = pool.spawn(
            &format!("执行方案:\n{}", plan.adjusted_for(&opinion)),
            &plan.affected_files,
            &plan.constraints,
            300,
        )?;
        exec_handle.await
    } else {
        // 低置信度，请求用户确认
        Err(Error::NeedsUserConfirmation(opinion))
    }
}
```

---

## 输出规则

### 主 Agent vs Sub-agent

**核心规则**：只有主 Agent 能写 TUI

```rust
enum OutputDestination {
    Tui,           // 主 Agent 专用
    Internal,      // Sub-agent 内部使用
    Aggregated,    // 聚合后由主 Agent 展示
}

struct SubAgentOutput {
    pub destination: OutputDestination,
    pub content: String,
    pub level: OutputLevel,
}

enum OutputLevel {
    Debug,     // 仅调试用，不展示给用户
    Info,      // 一般信息
    Warning,   // 警告
    Result,    // 最终结果
}
```

### Sub-agent 输出格式化

Sub-agent 的输出在展示给用户前，必须由主 Agent 格式化：

```rust
fn format_subagent_output(output: SubAgentOutput) -> String {
    match output.level {
        OutputLevel::Debug => String::new(),  // 不展示
        OutputLevel::Info => format!("[{}] {}", output.agent_role, output.content),
        OutputLevel::Warning => format!("⚠️ [{}] {}", output.agent_role, output.content),
        OutputLevel::Result => format!("✅ 结果:\n{}", output.content),
    }
}
```

---

## 资源限制

```rust
struct MultiAgentConfig {
    pub max_sub_agents: usize,          // 最大 Sub-agent 数量: 10
    pub max_team_agents: usize,         // 最大 Team-agent 数量: 5
    pub default_timeout_secs: u64,      // 默认超时: 120
    pub max_concurrent: usize,          // 最大并发: 5
    pub memory_limit_per_agent_mb: u64, // 每个 agent 内存限制: 512MB
}
```

---

## 调试和监控

### 状态查询

```
/agents list              - 列出所有 Sub-agent 和 Team-agent
/agents status <handle>   - 查看特定 Sub-agent 状态
/agents kill <handle>     - 终止 Sub-agent
/agents log <handle>     - 查看 Sub-agent 日志
```

### 指标收集

```rust
struct AgentMetrics {
    pub sub_agent_spawns: u64,
    pub sub_agent_timeouts: u64,
    pub sub_agent_failures: u64,
    pub team_agent_queries: u64,
    pub average_response_time_ms: u64,
}
```
