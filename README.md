# Harness

Harness 是一个用 Rust 构建的 AI 原生开发环境，通过 TUI 与开发者交互，集成了代码感知、多模型路由和多代理协作能力。

## 技术栈

- **语言**：Rust (2021 edition)
- **异步运行时**：tokio
- **TUI 框架**：ratatui + crossterm
- **代码解析**：tree-sitter (语法文件编译时嵌入)
- **文件系统监听**：notify
- **HTTP 客户端**：reqwest
- **错误处理**：anyhow + thiserror

## 运行方式

```bash
# CLI/TUI 模式
cargo run -- serve

# 后台 Agent 模式
cargo run -- daemon

# 构建发布版本
cargo build --release
```

## 目标平台

Linux, macOS, Windows

## 核心原则

1. **单体二进制，零运行时依赖**：所有依赖静态链接，交付单一可执行文件
2. **MCP 子进程扩展**：所有外部能力通过 MCP (Model Context Protocol) 子进程接入，核心保持精简
3. **主 Agent 唯一交互点**：用户交互只通过主 Agent，禁止子 Agent 直接写 TUI
4. **结构化文档驱动**：所有架构决策和接口定义以 Markdown 文档形式固化

## 项目结构

```
harness/
├── src/
│   ├── main.rs           # 入口点，CLI 参数解析
│   ├── tui/              # TUI 层，ratatui 渲染
│   ├── agent/            # Agent Loop，状态机实现
│   ├── context/          # Context Engine，上下文管理
│   ├── tools/            # Tool Executor，内置工具 + MCP 客户端
│   ├── file_watch/       # 文件感知，notify + tree-sitter 索引
│   ├── api/              # API Gateway，HTTP/SSE，多模型路由
│   └── multi_agent/      # Multi-Agent Scheduler
├── docs/                 # 架构文档
├── Cargo.toml
└── README.md
```

## 快速开始

```bash
# 克隆项目
git clone https://github.com/your-org/harness.git
cd harness

# 安装依赖
cargo fetch

# 运行开发版本
cargo run -- serve

# 运行测试
cargo test

# 运行集成测试
cargo test --test integration
```
