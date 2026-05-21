use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout},
    style::{Color, Style, Stylize},
    text::{Line, Span, Text},
    widgets::{Block, Borders, List, ListItem, Paragraph},
    Terminal,
};
use std::io;
use std::time::Duration;
use tokio::time::timeout;
use crate::agent::{Agent, AppMode, UserMessage, AgentEvent};
use crate::config::AppConfig;

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

pub struct App {
    messages: Vec<ChatMessage>,
    input: String,
    scroll_offset: usize,
    mode: AppMode,
    agent_tx: tokio::sync::mpsc::Sender<UserMessage>,
    agent_rx: tokio::sync::mpsc::Receiver<AgentEvent>,
    is_processing: bool,
    config: AppConfig,
    current_view: AppView,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppView {
    Chat,
    Settings,
}

impl App {
    pub fn new(config: AppConfig) -> Self {
        let (agent_tx, agent_internal_rx) = tokio::sync::mpsc::channel(32);
        let (agent_internal_tx, agent_rx) = tokio::sync::mpsc::channel(32);

        let mut agent = Agent::new(AppMode::default(), agent_internal_tx);
        tokio::spawn(async move {
            let _ = agent.run_loop(agent_internal_rx).await;
        });

        Self {
            messages: vec![
                ChatMessage {
                    role: "assistant".to_string(),
                    content: "你好！我是 OpenWith Harness，一个 AI 原生开发环境。\n请输入你的问题... (输入 q 退出, /settings 打开设置)".to_string(),
                },
            ],
            input: String::new(),
            scroll_offset: 0,
            mode: AppMode::default(),
            agent_tx,
            agent_rx,
            is_processing: false,
            config,
            current_view: AppView::Chat,
        }
    }

    pub fn push_message(&mut self, role: &str, content: &str) {
        self.messages.push(ChatMessage {
            role: role.to_string(),
            content: content.to_string(),
        });
    }

    pub fn scroll_up(&mut self) {
        if self.scroll_offset > 0 {
            self.scroll_offset -= 1;
        }
    }

    pub fn scroll_down(&mut self) {
        if self.scroll_offset < self.messages.len().saturating_sub(1) {
            self.scroll_offset += 1;
        }
    }

    pub async fn send_message(&mut self) -> Result<()> {
        let user_input = self.input.clone();
        let mode = self.mode;

        self.push_message("user", &user_input);
        self.input.clear();
        self.is_processing = true;

        self.push_message("assistant", "思考中...");

        let user_msg = UserMessage::new(user_input, mode);
        self.agent_tx.send(user_msg).await?;

        // 等待 Agent 响应
        match timeout(Duration::from_secs(120), self.agent_rx.recv()).await {
            Ok(Some(event)) => {
                // 移除"思考中"消息
                if let Some(last) = self.messages.last() {
                    if last.content == "思考中..." {
                        self.messages.pop();
                    }
                }

                match event {
                    AgentEvent::StreamChunk(text) => {
                        self.push_message("assistant", &text);
                    }
                    AgentEvent::SessionSummarized(msg) => {
                        self.push_message("system", &msg);
                    }
                    AgentEvent::Error(err) => {
                        self.push_message("assistant", &format!("错误: {}", err));
                    }
                    _ => {}
                }
            }
            Ok(None) => {
                self.messages.pop();
                self.push_message("assistant", "连接已断开");
            }
            Err(_) => {
                self.messages.pop();
                self.push_message("assistant", "请求超时");
            }
        }

        self.is_processing = false;
        Ok(())
    }

    pub fn handle_command(&mut self, cmd: &str) -> bool {
        let cmd_lower = cmd.to_lowercase();

        if cmd_lower.starts_with("/mode ") {
            let mode_str = cmd.trim_start_matches("/mode ").trim();
            if let Some(new_mode) = AppMode::from_str(mode_str) {
                self.mode = new_mode;
                self.push_message("system", &format!("模式已切换为: {:?}", new_mode));
            } else {
                self.push_message("system", "无效的模式。可用: agent, plan, yolo");
            }
            return true;
        }

        if cmd == "/clear" {
            self.messages.clear();
            self.push_message("assistant", "对话已清空");
            return true;
        }

        if cmd == "/settings" || cmd == "/config" {
            self.current_view = AppView::Settings;
            return true;
        }

        if cmd == "/back" {
            self.current_view = AppView::Chat;
            return true;
        }

        if cmd == "/help" {
            self.push_message("system", "可用命令:\n/mode <agent|plan|yolo> - 切换模式\n/clear - 清空对话\n/settings - 打开设置\n/back - 返回聊天\n/help - 显示此帮助\nq - 退出");
            return true;
        }

        false
    }
}

pub async fn run_app(config: &AppConfig) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(config.clone());
    let res = run_event_loop(&mut terminal, &mut app).await;

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    if let Err(err) = res {
        println!("{err:?}");
    }

    Ok(())
}

async fn run_event_loop(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, app: &mut App) -> Result<()> {
    loop {
        terminal.draw(|f| ui(f, app))?;

        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Press {
                match key.code {
                    KeyCode::Char('q') => return Ok(()),
                    KeyCode::Char('s') if app.current_view == AppView::Settings => {
                        // Save settings
                        match app.config.save_default() { Err(e) => {
                            app.messages.push(ChatMessage {
                                role: "system".to_string(),
                                content: format!("保存失败: {}", e),
                            });
                        } _ => {
                            app.messages.push(ChatMessage {
                                role: "system".to_string(),
                                content: "配置已保存".to_string(),
                            });
                        }}
                        app.current_view = AppView::Chat;
                    }
                    KeyCode::Char('e') if app.current_view == AppView::Settings => {
                        // Switch between provider selection mode
                        // For simplicity, cycle through providers
                        use crate::config::ApiProvider;
                        let providers = [ApiProvider::DeepSeek, ApiProvider::Anthropic, ApiProvider::OpenAI, ApiProvider::Ollama];
                        let current = app.config.provider;
                        let next_idx = providers.iter().position(|&p| p == current).unwrap_or(0) + 1;
                        app.config.provider = providers[next_idx % providers.len()];
                    }
                    KeyCode::Char(c) if app.current_view == AppView::Chat => {
                        app.input.push(c);
                    }
                    KeyCode::Backspace => {
                        app.input.pop();
                    }
                    KeyCode::Enter => {
                        let user_input = app.input.trim().to_string();
                        if user_input.is_empty() {
                            continue;
                        }

                        // Check for view switch commands
                        if user_input == "/settings" || user_input == "/config" {
                            app.current_view = AppView::Settings;
                            app.input.clear();
                            continue;
                        }

                        if user_input == "/back" {
                            app.current_view = AppView::Chat;
                            app.input.clear();
                            continue;
                        }

                        // Check commands
                        if user_input.starts_with('/') {
                            if app.handle_command(&user_input) {
                                app.input.clear();
                                continue;
                            }
                        }

                        if app.is_processing {
                            continue;
                        }

                        app.input.clear();
                        app.send_message().await?;
                    }
                    KeyCode::Up => app.scroll_up(),
                    KeyCode::Down => app.scroll_down(),
                    KeyCode::Esc => {
                        if app.current_view == AppView::Settings {
                            app.current_view = AppView::Chat;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

fn ui(f: &mut ratatui::Frame, app: &App) {
    match app.current_view {
        AppView::Settings => render_settings_ui(f, app),
        AppView::Chat => render_chat_ui(f, app),
    }
}

fn render_settings_ui(f: &mut ratatui::Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(2)
        .constraints([
            Constraint::Length(3),  // Header
            Constraint::Length(3),  // Provider
            Constraint::Length(3),  // Model
            Constraint::Length(3),  // API Key
            Constraint::Min(1),    // Features
            Constraint::Length(3),  // Help/Status
        ])
        .split(f.size());

    let provider_name = app.config.provider.display_name();
    let model = &app.config.provider_config.model;
    let api_key_display = app.config.provider_config.api_key
        .as_ref()
        .map(|k| if k.is_empty() { "(未设置)".to_string() } else { "****".to_string() + &k.chars().last().map(|c| c.to_string()).unwrap_or_default() })
        .unwrap_or_else(|| "(未设置)".to_string());

    let header = Paragraph::new("=== OpenWith Harness 设置 ===")
        .style(Style::default().fg(Color::Cyan).bold())
        .block(Block::default().borders(Borders::ALL).title("设置"));

    let provider_text = format!("[E] Provider: {} (按 E 切换)", provider_name);
    let provider_para = Paragraph::new(provider_text)
        .style(Style::default().fg(Color::Yellow))
        .block(Block::default().borders(Borders::ALL).title("API Provider"));

    let model_text = format!("Model: {}", model);
    let model_para = Paragraph::new(model_text)
        .style(Style::default().fg(Color::White))
        .block(Block::default().borders(Borders::ALL).title("Model"));

    let api_key_text = format!("API Key: {}", api_key_display);
    let api_key_para = Paragraph::new(api_key_text)
        .style(Style::default().fg(Color::White))
        .block(Block::default().borders(Borders::ALL).title("API Key (环境变量或配置文件)"));

    let features_text = format!(
        "Features:\n  Streaming: {}\n  MCP: {}\n  File Watch: {}\n  Multi-Agent: {}",
        if app.config.features.enable_streaming { "✓" } else { "✗" },
        if app.config.features.enable_mcp { "✓" } else { "✗" },
        if app.config.features.enable_file_watch { "✓" } else { "✗" },
        if app.config.features.enable_multi_agent { "✓" } else { "✗" },
    );
    let features_para = Paragraph::new(features_text)
        .style(Style::default().fg(Color::White))
        .block(Block::default().borders(Borders::ALL).title("功能开关"));

    let help_text = "[S] 保存并退出  [Esc] 取消  [E] 切换 Provider";
    let help_para = Paragraph::new(help_text)
        .style(Style::default().fg(Color::Green))
        .block(Block::default().borders(Borders::ALL).title("快捷键"));

    f.render_widget(header, chunks[0]);
    f.render_widget(provider_para, chunks[1]);
    f.render_widget(model_para, chunks[2]);
    f.render_widget(api_key_para, chunks[3]);
    f.render_widget(features_para, chunks[4]);
    f.render_widget(help_para, chunks[5]);
}

fn render_chat_ui(f: &mut ratatui::Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(2)
        .constraints([Constraint::Min(1), Constraint::Length(3)].as_ref())
        .split(f.size());

    let messages: Vec<ListItem> = app
        .messages
        .iter()
        .skip(app.scroll_offset)
        .map(|msg| {
            let role_style = match msg.role.as_str() {
                "user" => Style::default().fg(Color::Blue).bold(),
                "assistant" => Style::default().fg(Color::Green).bold(),
                "system" => Style::default().fg(Color::Yellow).italic(),
                _ => Style::default().fg(Color::Gray),
            };

            let role_span = Span::styled(
                format!("[{}] ", msg.role.to_uppercase()),
                role_style,
            );

            let content_lines: Vec<Line> = msg
                .content
                .lines()
                .enumerate()
                .map(|(i, line)| {
                    if i == 0 {
                        Line::from(vec![role_span.clone(), Span::raw(line)])
                    } else {
                        Line::from(vec![Span::raw("          "), Span::raw(line)])
                    }
                })
                .collect();

            ListItem::new(Text::from(content_lines))
        })
        .collect();

    let mode_indicator = format!(" [{}] ", app.mode.to_string().to_uppercase());
    let provider_indicator = format!(" [{}] ", app.config.provider);
    let title = format!("OpenWith Harness - Chat{}{}{}",
        if app.is_processing { " (处理中...)" } else { "" },
        provider_indicator,
        mode_indicator
    );

    let messages_widget = List::new(messages)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(title)
                .title_style(Style::default().fg(Color::Cyan)),
        )
        .style(Style::default().fg(Color::White));

    f.render_widget(messages_widget, chunks[0]);

    let input_hint = if app.is_processing {
        "(处理中...) "
    } else {
        ""
    };

    let input_widget = Paragraph::new(format!("{}{}", input_hint, app.input.as_str()))
        .style(Style::default().fg(Color::Yellow))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!("输入 (Enter 发送, q 退出, /help 帮助) {}", mode_indicator)),
        );

    f.render_widget(input_widget, chunks[1]);

    let cursor_x = chunks[1].x + 1 + app.input.len() as u16 + input_hint.len() as u16;
    let cursor_y = chunks[1].y + 1;
    f.set_cursor(cursor_x.min(chunks[1].right() - 1), cursor_y);
}
