### `docs/DEPENDENCIES.md`

```markdown
# 依赖清单与选型理由

本文档列出 OpenWith Harness 项目所有核心依赖及其选型理由，供开发者理解技术决策背景，避免未来替换时引入不兼容风险。

---

## 一、运行时依赖（Cargo.toml [dependencies]）

### 1.1 TUI 框架
- **crate**: `ratatui` (>=0.26)
- **用途**: 终端用户界面渲染，包括布局管理、组件（列表、段落、输入框）、颜色和样式。
- **选型理由**:
  - 纯 Rust 实现，无系统依赖，与 OpenWith Harness "单体二进制" 哲学一致。
  - 支持 Crossterm、Termion 多种后端，跨平台一致性最好。
  - 社区活跃，文档完善，生态（如 `tui-textarea`）丰富。
  - 提供 `Frame` 缓冲区渲染，可精细控制流式输出、避免闪烁。
- **备选方案**: `tui` (已归档)，`cursive` (非即时模式，不适合流式)。

### 1.2 终端后端
- **crate**: `crossterm` (>=0.27)
- **用途**: 处理键盘输入、鼠标事件、终端尺寸、颜色、光标控制等底层终端操作。
- **选型理由**:
  - 纯 Rust，跨平台（Linux/macOS/Windows 10+）。
  - 与 `ratatui` 深度集成，是官方推荐后端。
  - 非阻塞事件轮询，适合异步架构。
- **备选方案**: `termion` (仅 Unix)，`windows-console` (仅 Windows)。

### 1.3 异步运行时
- **crate**: `tokio` (>=1.35, features = ["full"])
- **用途**: 异步 I/O、多线程任务调度、定时器、信号处理。
- **选型理由**:
  - Rust 异步生态事实标准，几乎所有网络、文件、进程库都基于 Tokio。
  - 多线程 work-stealing 调度，CPU 密集任务（tree-sitter 解析）与 I/O 任务（HTTP、PTY）可并行。
  - 丰富的工具链：`tokio::select!`、`tokio::sync` 通道、`JoinSet` 管理子任务。
- **备选方案**: `async-std` (生态弱)，`smol` (轻量但生态更小)。

### 1.4 HTTP 客户端
- **crate**: `reqwest` (>=0.12, features = ["json", "stream", "rustls-tls"])
- **用途**: 调用云端 LLM API，支持 HTTPS、流式响应（SSE）。
- **选型理由**:
  - 基于 Tokio，异步原生，API 设计符合 Rust 习惯。
  - 内置 JSON 序列化（与 `serde` 集成）和流式 `Response::bytes_stream()`，SSE 解析方便。
  - 使用 `rustls` 替代原生 TLS，保持纯 Rust 无系统依赖。
- **备选方案**: `hyper` (底层，需更多胶水代码)，`isahc` (同步为主)。

### 1.5 JSON 序列化/反序列化
- **crate**: `serde` (>=1.0) + `serde_json` (>=1.0)
- **用途**: 所有数据结构的序列化（配置、工具调用、API 请求/响应）。
- **选型理由**:
  - Rust 序列化标准，生态所有网络、配置、数据库库都基于此。
  - `serde_json` 支持流解析 (`StreamDeserializer`) 用于处理 SSE 事件。
- **备选方案**: `simd-json` (性能更高但 API 不稳定)，`json` (非 serde 生态)。

### 1.6 错误处理
- **crate**: `anyhow` (>=1.0) + `thiserror` (>=2.0)
- **用途**: `thiserror` 用于定义模块级错误枚举，`anyhow` 用于应用级错误传播。
- **选型理由**:
  - `thiserror` 零成本派生宏，编译时生成 `Display` + `Error` 实现。
  - `anyhow` 提供带上下文的错误链和 `?` 运算符便捷转换，避免到处 `match`。
  - 组合使用：库用 `thiserror`，二进制用 `anyhow`，符合 Rust 惯例。
- **备选方案**: `eyre` (功能类似，但社区偏好 `anyhow`)。

### 1.7 日志记录
- **crate**: `tracing` (>=0.1) + `tracing-subscriber` (>=0.3)
- **用途**: 结构化日志、异步 span 追踪、日志文件输出。
- **选型理由**:
  - 异步友好，支持 `tracing::instrument` 自动为函数创建 span，适合 Tokio 并发环境。
  - 可同时输出到 stderr（ERROR）、文件（滚动日志）和内部环形缓冲（用于 TUI 面板）。
  - 过滤机制灵活，按模块、级别动态调整。
- **备选方案**: `log` + `env_logger` (同步，无 span)，不适合异步。

### 1.8 代码语法解析
- **crate**: `tree-sitter` (>=0.22) + `tree-sitter-python` 等语言包
- **用途**: 增量解析源代码生成具体语法树，支持语义查询。
- **选型理由**:
  - 增量解析，错误容错，大型文件修改后仅重新解析受影响部分。
  - 查询引擎类 CSS 选择器，跨文件符号导航、语义 Diff 依赖它。
  - Rust 绑定官方维护，构建脚本可自动编译 C 源码静态链接。
  - 支持多种语言，按需嵌入语言 `.so` 或静态编译进二进制。
- **备选方案**: `syntect` (仅语法高亮，无 AST)，`rust-analyzer` 的解析器 (过于复杂，与 IDE 耦合)。

### 1.9 文件系统监听
- **crate**: `notify` (>=6.0)
- **用途**: 跨平台文件系统事件监听（文件创建、修改、删除、重命名）。
- **选型理由**:
  - 抽象了 Linux `inotify`、macOS `FSEvents`、Windows `ReadDirectoryChanges`。
  - 异步支持（`notify::PollWatcher` 或 `RecommendedWatcher`），不阻塞 Tokio 事件循环。
  - 提供 `EventKind` 精确区分修改类型（内容变更 vs 元数据变更），减少误触发。
- **备选方案**: `hotwatch` (封装 `notify`，但较简单)，直接调用 OS API (不可移植)。

### 1.10 伪终端（PTY）
- **crate**: `portable-pty` (>=0.8)
- **用途**: 创建和管理伪终端，用于运行 Shell 命令并与子进程交互。
- **选型理由**:
  - 跨平台（Unix `forkpty` + Windows ConPTY），隐藏平台差异。
  - 返回标准 `std::io` 流，可与 Tokio 的 `AsyncRead`/`AsyncWrite` 适配。
  - 比直接用 `std::process::Command` 更适合需要实时交互、ANSI 转义处理的场景。
- **备选方案**: `ptyprocess` (同步)，`async-pty` (封装 `portable-pty`，可选)。

### 1.11 命令行参数解析
- **crate**: `clap` (>=4.0, features = ["derive"])
- **用途**: 定义 CLI 参数、子命令（`serve`, `daemon`），生成帮助信息。
- **选型理由**:
  - 派生宏 API 最符合 Rust 习惯，减少样板代码。
  - 自动生成彩色帮助、shell 补全脚本。
- **备选方案**: `argh` (轻量，功能少)，`lexopt` (极简，无派生)。

### 1.12 配置管理
- **crate**: `toml` (>=0.8) + `directories` (>=5.0)
- **用途**: 读取 TOML 格式配置文件（`~/.harness/config.toml`），`directories` 提供跨平台项目目录（Unix XDG, Windows AppData）。
- **选型理由**:
  - TOML 人类友好，Rust 生态标准配置格式。
  - `directories` 库遵循各平台规范，避免硬编码路径。
- **备选方案**: `serde-yaml` (YAML 更冗长)，`confy` (封装简化但灵活性受限)。

### 1.13 加密/哈希（缓存键用）
- **crate**: `blake3` (>=1.5)
- **用途**: 计算请求前缀哈希，用于 API 缓存键生成和对话指纹。
- **选型理由**:
  - 极快（SIMD 加速），输出固定 32 字节。
  - 适合高频调用，不涉及安全加密。
- **备选方案**: `sha2` (慢)，`xxhash-rust` (非加密，64/128 位，需更大碰撞概率注意)。

### 1.14 子进程管理（MCP）
- **crate**: `tokio::process` (标准库) + `which` (>=6.0)
- **用途**: `which` 用于在 PATH 中查找 MCP 服务器可执行文件。
- **选型理由**:
  - Tokio 的 `Command` 是异步的，适合管理长期运行的 MCP 子进程。
  - `which` 跨平台搜索可执行文件，简化 MCP 配置（用户只需指定命令名）。
- **备选方案**: 自己遍历 `PATH`。

---

## 二、开发依赖（Cargo.toml [dev-dependencies]）

### 2.1 快照测试
- **crate**: `insta` (>=1.40)
- **用途**: TUI 渲染快照测试、数据结构序列化快照。
- **选型理由**:
  - 与 `cargo test` 集成，支持内联快照更新（`cargo insta review`）。
  - 适合测试 TUI 的输出文本布局（将 `Frame` 内容转为字符串断言）。
- **备选方案**: `trycmd` (测试 CLI 二进制输入输出，互补)。

### 2.2 CLI 集成测试
- **crate**: `trycmd` (>=0.15)
- **用途**: 测试 `harness` 二进制的完整交互：输入命令，断言输出和退出码。
- **选型理由**:
  - 无需写 Rust 测试代码，用 `.md` 或 `.trycmd` 文件定义测试用例。
  - 模拟真实终端环境，适合验收场景。
- **备选方案**: `assert_cmd` (需写 Rust 代码)。

### 2.3 模拟外部服务
- **crate**: `wiremock` (>=0.6)
- **用途**: 模拟 LLM API 服务器，返回预定义响应，用于集成测试中切断网络依赖。
- **选型理由**:
  - 异步，基于 Tokio，与项目技术栈一致。
  - 可编程匹配请求并返回流式响应（模拟 SSE）。
- **备选方案**: `mockito` (同步为主)。

### 2.4 随机数据生成
- **crate**: `fake` (>=2.9)
- **用途**: 生成随机测试数据（文件内容、项目结构）。
- **选型理由**:
  - 方便创建大型虚拟项目进行 tree-sitter 性能测试。
- **备选方案**: 手写 fixtures。

---

## 三、构建依赖（Cargo.toml [build-dependencies]）

### 3.1 C 编译集成
- **crate**: `cc` (>=1.0)
- **用途**: 编译 tree-sitter 的 C 源文件（语言解析器）并静态链接。
- **选型理由**:
  - Rust 官方推荐，集成 `build.rs`，自动处理平台差异。
- **备选方案**: 无（tree-sitter 核心是 C，必须编译）。

### 3.2 资源嵌入（可选）
- **crate**: `rust-embed` (>=8.0)
- **用途**: 若需将 Web UI 静态文件嵌入二进制，使用此库。目前仅为预留。
- **选型理由**:
  - 在编译时将文件嵌入常量，运行时无需外部文件。
- **备选方案**: `include_dir`。

---

## 四、依赖版本管理原则

- **稳定优先**：所有运行时依赖使用稳定版（1.0+ 或社区成熟度高的版本）。避免依赖 alpha/beta 版。
- **最小化**：每个领域只引入一个库，禁止功能重叠的依赖（如同时用 `reqwest` 和 `hyper`）。
- **审核更新**：执行 `cargo update` 前检查 changelog，确保不引入破化性变更。
- **审计**：使用 `cargo-deny` 检查许可证兼容性和安全漏洞。

---

> 本文档应在每次增减依赖时同步更新，保持与 `Cargo.toml` 一致。它是技术选型的决策记录，不是自动生成的文档。
```