# 一、LLM 核心底层 & 推理架构术语（API→KV Cache→Agent体系）
## 1. LLM API
大模型对外调用接口，分三类：
- **基础推理API**：输入prompt→返回文本（Completion/Chat Completion）
- **流式API（Stream）**：逐字返回，降低延迟，Agent/对话必备
- **结构化输出API**：JSON Mode、Function Call，直接返回可解析参数
核心作用：把模型能力封装成可编程调用的黑盒，是Agent、工具调用的入口。

## 2. KV Cache（KV缓存，推理性能核心）
- LLM推理时，每轮token会计算**Key/Value向量**，存到显存
- 后续对话/多轮推理**复用历史KV，不用重复计算上下文**
- 直接决定：长上下文速度、显存占用、并发数
- 优化方向：PagedAttention、KV量化、滑动窗口KV、驱逐过期Memory
> 简单理解：**记住上文的缓存，上下文越长越依赖KV Cache**

## 3. Reasoning 推理
大模型逻辑思考能力：
- 隐式推理：直接输出答案（直觉型）
- 显式推理：CoT思维链、Self‑Consistency、Step‑by‑Step
- 推理本质：在上下文里做**多步状态推演、因果关联、逻辑校验**

## 4. Planning 规划
对复杂任务**拆解步骤、制定执行顺序**，属于高级Reasoning：
- 简单：任务分步骤
- 复杂：任务树、回溯规划、动态重规划
代表范式：Plan‑and‑Solve、ReAct、AutoGPT规划模块

## 5. Tool Use 工具调用
LLM本身无实时数据、无计算、无外部操作能力，调用外部工具弥补：
- 工具类型：搜索、代码解释器、数据库、API、文件读写、浏览器
- 实现：Function Calling / Tool Call → 模型输出工具参数 → 程序执行 → 结果回灌上下文

## 6. Agent Loop 智能体循环（Agent最核心机制）
标准闭环：
**观察(Observation) → 思考(Reasoning) → 行动(Action/Tool) → 记忆更新 → 再次观察**
经典循环：ReAct、Reflexion、LangGraph 循环调度

## 7. Memory 记忆系统
解决LLM上下文窗口有限、短期遗忘问题，分三层：
1. **短时记忆**：当前对话上下文（Context Window+KV Cache）
2. **中时记忆**：向量库RAG、会话历史摘要
3. **长时记忆**：用户偏好、历史任务、技能库、经验复盘
配套：记忆检索、记忆压缩、记忆遗忘、记忆蒸馏

## 8. Skills 技能
Agent可复用的**模块化小能力**：如数据解析、格式转换、报表生成、联网搜索模板，可被主Agent直接调用，避免重复写Prompt。

## 9. MCP（Model Context Protocol 模型上下文协议）
通用标准协议：统一LLM与外部工具、文件、数据库、服务的上下文交互格式，
作用：**一套标准对接所有数据源/工具**，不用为每个模型单独写适配层，是Agent生态标准化基础。

## 10. Subagent 子智能体
主Agent把复杂子任务**委派给小型专用Agent**执行：
- 分工：搜索子Agent、编码子Agent、规划子Agent、校验子Agent
- 优势：职责单一、更容易控制、降低主模型复杂度

## 11. Multi‑Agent 多智能体系统
多个独立Agent协作：分工、辩论、评审、执行、复盘
常见架构：
- 分工协作：规划Agent+执行Agent+校验Agent
- 辩论对抗：多Agent互相纠错
- 管理层级：Manager Agent调度Subagent

---

# 二、三大工程体系：Prompt / Context / Harness Engineering
## 1. Prompt Engineering 提示词工程（表层交互层）
**直接调教模型怎么说话、怎么思考**
核心技术：
- 角色设定、指令约束、Few‑Shot/CoT、格式约束、思维链、负提示
- 结构化Prompt、角色分离、边界约束
- 侧重：**单次输入→输出的行为控制**

## 2. Context Engineering 上下文工程（中层上下文管理）
比Prompt更深：**管理送入模型的上下文质量、长度、结构、时序**
包含：
- 上下文裁剪、摘要压缩、RAG检索召回、记忆注入
- KV Cache上下文窗口调度、历史去重、信息优先级排序
- 多轮对话上下文路由、工具返回结果过滤
一句话：**决定模型“看到什么信息”**，是Agent性能瓶颈

## 3. Harness Engineering 调度/基座工程（底层运行架构层）
> Harness = 运行Agent的整套调度框架
负责：**模型调用编排、循环控制、工具链路、记忆引擎、多Agent调度、容错、监控、链路追踪**
包含：
- Agent Loop 状态机、LangGraph/自定义工作流
- 模型路由、负载均衡、失败重试、格式解析容错
- MCP协议对接、Subagent委派机制、任务超时控制
- 日志、评估、迭代流水线
一句话：
- Prompt：教模型怎么想
- Context：给模型看什么
- Harness：**控制模型什么时候想、调用什么工具、怎么循环执行**

---

# 三、整体层级关系（极简架构）
1. **底层：LLM API + KV Cache** → 推理基础
2. **中层：Context Engineering + Memory + MCP** → 信息供给
3. **上层：Reasoning + Planning + Tool Use + Skills** → 能力逻辑
4. **顶层：Agent Loop + Subagent + Multi‑Agent** → 执行架构
5. **外层三层工程：Prompt → Context → Harness 从上到下控制全链路**

需要我给你整理一份**可直接上手的Agent完整架构流程图（Mermaid）+ 极简实战代码结构**吗？