# Context Engine 上下文防遗忘策略

本文档描述 Context Engine 如何管理上下文，防止关键信息在长对话中丢失。

## 五大策略

### 1. 静态前缀 (Static Prefix)

**目的**：利用 KV Cache 优化，让模型始终能快速访问不变的系统指令。

**实现**：

```rust
struct StaticPrefix {
    lines: Vec<String>,
}

impl StaticPrefix {
    fn to_string(&self) -> String {
        let mut s = "<static_instructions>\n".to_string();
        for line in &self.lines {
            s.push_str(line);
            s.push('\n');
        }
        s.push_str("</static_instructions>\n\n");
        s
    }
}
```

**内容示例**：

```
<static_instructions>
你是一个专业的 Rust 开发者，擅长重构和 bug 修复。
始终遵循以下原则：
1. 代码优先考虑安全性和可维护性
2. 使用 anyhow/thiserror 处理错误，禁止 unwrap
3. 保持函数签名不变以确保向后兼容
4. 所有修改必须通过现有测试
5. 重要决策需要向用户确认
</static_instructions>
```

**规则**：
- 第一条 user 消息必须以 `<static_instructions>` 开头
- 内容恒定，每次请求都包含，确保 KV Cache 命中
- 不计入 Token 预算统计（假设在 Cache 中）

---

### 2. 动态约束 (Dynamic Constraints)

**目的**：每次请求追加任务特定的硬性限制。

**实现**：

```rust
struct DynamicConstraints {
    default: Vec<String>,
    per_request: Vec<String>,
}

impl DynamicConstraints {
    fn to_string(&self) -> String {
        let mut s = "<constraints>\n".to_string();
        for constraint in &self.default {
            s.push_str("- ");
            s.push_str(constraint);
            s.push('\n');
        }
        for constraint in &self.per_request {
            s.push_str("- ");
            s.push_str(constraint);
            s.push('\n');
        }
        s.push_str("</constraints>\n\n");
        s
    }
}
```

**默认约束**：
```
<constraints>
- 不要修改任何公共 API 签名
- 保持向后兼容性
- 所有修改后运行 cargo test
- 危险操作需要用户确认
</constraints>
```

**每次请求追加**：
```
<constraints>
- [默认约束...]
- 不要修改 auth.py 的 validate_user 函数签名
- 只修复 token 过期检测逻辑，不要改其他逻辑
</constraints>
```

**规则**：
- 默认约束恒定存在
- per_request 约束每次请求可能不同
- Token 预算超限时，per_request 约束优先保留

---

### 3. 会话摘要 (History Summarization)

**目的**：长对话压缩历史，保留关键决策和当前目标。

**触发条件**：
- 每 10 轮对话
- Token 预算超过 80%
- 用户明确要求摘要

**压缩算法**：

```rust
fn summarize_history(messages: &[Message]) -> String {
    let mut summary = String::new();
    summary.push_str("<history_summary>\n");

    // 提取决策点
    let decisions: Vec<_> = messages
        .iter()
        .filter(|m| m.content.contains("决定"))
        .collect();

    // 提取已完成的任务
    let completed: Vec<_> = messages
        .iter()
        .filter(|m| m.tool_calls.is_some())
        .collect();

    summary.push_str("## 已完成\n");
    for task in completed {
        summary.push_str(&format!("- {}\n", extract_task_summary(task)));
    }

    summary.push_str("\n## 当前目标\n");
    summary.push_str(&messages.last().map(|m| &m.content).unwrap_or(""));

    summary.push_str("\n</history_summary>\n");
    summary
}
```

**摘要格式**：

```
<history_summary>
## 已完成
- 修复了 auth.py 的 validate_token 函数
- 添加了过期时间检查逻辑

## 当前目标
继续修复 bug：validate_token 在处理过期 token 时返回 false 而不是错误

## 关键约束
- 不修改 validate_user 函数签名
- 只改 validate_token 内部逻辑
</history_summary>
```

---

### 4. 代码关联注入 (Code Context Injection)

**目的**：只注入 tree-sitter 分析出的关联代码，而非整个文件。

**分析流程**：

```rust
fn analyze_code_context(
    task: &str,
    files: &[PathBuf],
) -> CodeContext {
    let mut context = CodeContext::default();

    for file in files {
        // 1. 解析语法树
        let tree = tree_sitter.parse_file(file);

        // 2. 提取相关函数/类型
        let relevant = tree.extract_relevant(task);

        // 3. 查找调用关系
        let call_graph = tree.extract_call_graph(relevant);

        // 4. 查找引用关系
        let references = tree.find_references(relevant);

        context.add_file(file, relevant, call_graph, references);
    }

    context
}
```

**注入格式**：

````
<file_context path="auth.py">
<symbol name="validate_token" kind="function" line="42">
fn validate_token(token: &str) -> bool {
    // ... 实现省略 ...
}
</symbol>

<call_graph>
validate_token called by:
  - authenticate_user (line 15)
  - refresh_token (line 78)
</call_graph>

<references>
Symbol 'TokenError' defined at:
  - auth.py:10
  - error.rs:25
</references>
</file_context>
````

**规则**：
- 只注入与任务相关的符号
- 优先注入函数签名和调用关系
- 完整函数体仅在需要修改时注入

---

### 5. Token 预算管理 (Token Budget)

**目的**：防止上下文溢出，保持模型响应质量。

**预算配置**：

```rust
struct TokenBudget {
    total: u32,
    static_prefix_cost: u32,      // 假设 500
    constraints_cost: u32,        // 假设 200
    history_summary_cost: u32,    // 假设 800
    code_context_cost: u32,       // 动态
    remaining_for_messages: u32,  // 动态计算
}
```

**预算计算**：

```rust
fn calculate_request_tokens(
    request: &ChatRequest,
    budget: &TokenBudget,
) -> u32 {
    let prefix_tokens = estimate_tokens(&request.static_prefix);
    let constraint_tokens = estimate_tokens(&request.constraints);
    let summary_tokens = request.history_summary
        .as_ref()
        .map(|s| estimate_tokens(s))
        .unwrap_or(0);
    let code_tokens = estimate_tokens(&request.code_context);
    let message_tokens = estimate_tokens(&request.messages);

    prefix_tokens + constraint_tokens + summary_tokens + code_tokens + message_tokens
}
```

**自动裁剪策略**：

| 超出预算 | 裁剪顺序 |
|---------|---------|
| 1-10% | 裁剪历史消息（保留最近 5 轮） |
| 10-20% | 触发摘要压缩 |
| 20-30% | 裁剪代码上下文（只保留符号签名） |
| >30% | 裁剪约束（只保留高优先级） |

**默认配置**：

```rust
impl Default for TokenBudget {
    fn default() -> Self {
        Self {
            total: 32_768,                    // 32K
            static_prefix_cost: 500,
            constraints_cost: 200,
            history_summary_cost: 800,
            code_context_cost: 0,              // 动态
            remaining_for_messages: 31_068,    // 动态计算
        }
    }
}
```

---

## Context Engine API

```rust
pub trait ContextEngine {
    // 构建请求
    fn build_request(
        &self,
        task: &str,
        constraints: &[&str],
        relevant_files: &[PathBuf],
    ) -> ChatRequest;

    // 添加静态前缀行
    fn add_static_line(&mut self, line: &str);

    // 清除会话
    fn clear_session(&mut self);

    // 手动触发摘要
    fn force_summarize(&mut self) -> String;

    // 设置预算
    fn set_budget(&mut self, budget: u32);

    // 获取当前统计
    fn get_stats(&self) -> ContextStats;
}

pub struct ContextStats {
    pub total_tokens: u32,
    pub budget: u32,
    pub usage_percent: f32,
    pub message_count: usize,
    pub history_summarized: bool,
}
```

---

## 优化建议

1. **KV Cache 友好**：静态前缀放在第一条消息开头，确保模型能缓存

2. **增量更新**：文件修改时，只更新 delta 而非整个代码上下文

3. **智能裁剪**：根据任务类型决定裁剪策略
   - Bug 修复：优先保留相关函数
   - 重构：优先保留接口定义
   - 规划：优先保留项目结构

4. **摘要质量**：摘要应保留"为什么这样做"而非"做了什么"
