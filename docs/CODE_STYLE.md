```markdown
# 代码风格规范 (Code Style)

## 1. Rust 版本
- 使用 **Rust 2021 edition**，最低支持 Rust 1.75.0。

## 2. 模块组织
- 每个核心模块一个文件，放入 `src/` 根目录。
- 辅助工具和数据结构放入 `src/utils/` 和 `src/types.rs`。
- 单文件不超过 500 行，超出则拆分子模块。
- 模块声明集中在 `main.rs`：`mod agent_loop; mod context_engine; …`

## 3. 命名约定
- **模块/文件名**：`snake_case`（例：`context_engine.rs`）。
- **类型/Trait**：`PascalCase`（例：`ContextEngine`, `ToolExecutor`）。
- **函数/方法**：`snake_case`（例：`build_request`）。
- **常量/静态量**：`SCREAMING_SNAKE_CASE`（例：`MAX_TOKENS`）。
- **私有字段**：不加前缀，直接使用 `field_name`。

## 4. 依赖声明 (`Cargo.toml`)
- 每条依赖必须附带单行注释说明用途。
- 禁止使用 `*` 版本号，全部精确到次版本（例：`ratatui = "0.28"`）。
- 避免引入不必要的大型框架。

## 5. 注释规范
- **每个 `pub` 项必须有文档注释 (`///`)**，说明：
  - 功能
  - 参数含义（如有）
  - 至少一个使用示例 (`# Examples`)
- 模块开头添加 `//!` 模块级文档，简述模块职责。
- 内部复杂逻辑用 `//` 解释“为什么”，而非“做什么”。

## 6. 错误处理模板
- 禁止直接 `unwrap()` / `expect()`，除非在测试或不可恢复的初始化中。
- 函数返回 `anyhow::Result<T>`（通用）或自定义 `thiserror` 枚举（模块级）。
- 所有错误必须包含清晰的上下文信息，使用 `.context()` 或 `.with_context()`。
```rust
pub fn load_config(path: &Path) -> anyhow::Result<Config> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("无法读取配置文件: {}", path.display()))?;
    toml::from_str(&content).context("解析 TOML 失败")
}
```

## 7. 格式化与 Lint
- 使用 `cargo fmt` 标准格式，不做定制化调整。
- 使用 `cargo clippy` 并开启所有警告组 (`#![warn(clippy::all, clippy::pedantic)]`)。
- 禁止全局 `allow`，只在必要时局部抑制具体规则。

## 8. 异步与并发
- 统一使用 `tokio` 异步运行时，`#[tokio::main]`。
- IO 密集操作全异步，CPU 密集操作使用 `tokio::task::spawn_blocking` 避免阻塞事件循环。
- 共享状态优先使用 `Arc<RwLock<T>>` 或消息通道。

## 9. 测试约定
- 单元测试放在同文件底部 `#[cfg(test)] mod tests`。
- 集成测试放入 `tests/` 目录，每个测试文件对应一个端到端场景。
- 测试函数名用描述性名称，如 `test_context_engine_handles_empty_files`。

## 10. 禁止模式 (Anti-patterns)
- ❌ 全局可变静态变量。
- ❌ 裸指针操作 (除非与 C 交互，且需安全封装)。
- ❌ 阻塞 IO 在异步上下文中未使用 `spawn_blocking`。
- ❌ 手动实现标准库已提供的功能（如重写 `Clone`/`Debug`）。
- ❌ 在 `Drop` 实现中执行复杂逻辑或可能 panic 的操作。
```