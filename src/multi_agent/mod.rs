//! Multi-Agent module - Phase 6-7
//! Implements Sub-agent pool and Team-agent registry for parallel execution

use anyhow::Result;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::timeout;

/// Agent identifier
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentId(String);

impl AgentId {
    pub fn new(name: &str) -> Self {
        Self(name.to_string())
    }
}

impl std::fmt::Display for AgentId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Agent status
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentStatus {
    Idle,
    Running,
    Completed,
    Failed(String),
    Timeout,
}

/// Agent task result
#[derive(Debug, Clone)]
pub struct TaskResult {
    pub agent_id: AgentId,
    pub success: bool,
    pub output: String,
    pub duration_ms: u64,
}

/// Sub-agent in the pool
pub struct SubAgent {
    id: AgentId,
    status: AgentStatus,
    spawned_at: std::time::Instant,
    result: Option<TaskResult>,
}

impl SubAgent {
    pub fn new(id: AgentId) -> Self {
        Self {
            id,
            status: AgentStatus::Idle,
            spawned_at: std::time::Instant::now(),
            result: None,
        }
    }

    pub fn start(&mut self) {
        self.status = AgentStatus::Running;
    }

    pub fn complete(&mut self, output: String, success: bool) {
        let duration = self.spawned_at.elapsed().as_millis() as u64;
        self.result = Some(TaskResult {
            agent_id: self.id.clone(),
            success,
            output,
            duration_ms: duration,
        });
        self.status = if success {
            AgentStatus::Completed
        } else {
            AgentStatus::Failed("Task failed".to_string())
        };
    }

    pub fn fail(&mut self, error: String) {
        let duration = self.spawned_at.elapsed().as_millis() as u64;
        self.result = Some(TaskResult {
            agent_id: self.id.clone(),
            success: false,
            output: error.clone(),
            duration_ms: duration,
        });
        self.status = AgentStatus::Failed(error);
    }

    pub fn timeout(&mut self) {
        let duration = self.spawned_at.elapsed().as_millis() as u64;
        self.result = Some(TaskResult {
            agent_id: self.id.clone(),
            success: false,
            output: "Task timed out".to_string(),
            duration_ms: duration,
        });
        self.status = AgentStatus::Timeout;
    }
}

/// Sub-agent pool manager
pub struct AgentPool {
    agents: Arc<RwLock<HashMap<AgentId, SubAgent>>>,
    max_agents: usize,
    default_timeout: Duration,
}

impl Default for AgentPool {
    fn default() -> Self {
        Self {
            agents: Arc::new(RwLock::new(HashMap::new())),
            max_agents: 5,
            default_timeout: Duration::from_secs(60),
        }
    }
}

impl AgentPool {
    pub fn new(max_agents: usize) -> Self {
        Self {
            agents: Arc::new(RwLock::new(HashMap::new())),
            max_agents,
            default_timeout: Duration::from_secs(60),
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.default_timeout = timeout;
        self
    }

    /// Spawn a new sub-agent
    pub fn spawn(&self, id: AgentId) -> Result<()> {
        let mut agents = self.agents.write();

        if agents.len() >= self.max_agents {
            anyhow::bail!(
                "Agent pool full: {} / {}",
                agents.len(),
                self.max_agents
            );
        }

        agents.insert(id.clone(), SubAgent::new(id.clone()));
        tracing::info!("Spawned sub-agent: {}", id);
        Ok(())
    }

    /// Spawn multiple agents for parallel execution
    pub fn spawn_batch(&self, ids: Vec<AgentId>) -> Result<Vec<AgentId>> {
        let mut spawned = Vec::new();

        for id in ids {
            if self.spawn(id.clone()).is_ok() {
                spawned.push(id);
            } else {
                // Stop on first failure (pool full)
                break;
            }
        }

        Ok(spawned)
    }

    /// Start an agent task
    pub async fn execute_task<F, Fut>(&self, id: &AgentId, task: F) -> TaskResult
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<String>>,
    {
        {
            let mut agents = self.agents.write();
            if let Some(agent) = agents.get_mut(id) {
                agent.start();
            }
        }

        let start = std::time::Instant::now();
        let result = timeout(self.default_timeout, task()).await;
        let is_timeout = result.is_err();
        let (success, output) = match result {
            Ok(Ok(output)) => (true, output),
            Ok(Err(e)) => (false, e.to_string()),
            Err(_) => (false, "Task timed out".to_string()),
        };
        let duration = start.elapsed().as_millis() as u64;

        let mut agents = self.agents.write();
        if let Some(agent) = agents.get_mut(id) {
            if is_timeout {
                agent.timeout();
            } else {
                agent.complete(output.clone(), success);
            }
        }

        TaskResult {
            agent_id: id.clone(),
            success,
            output,
            duration_ms: duration,
        }
    }

    /// Kill a running agent
    pub fn kill(&self, id: &AgentId) -> bool {
        let mut agents = self.agents.write();
        agents.remove(id).is_some()
    }

    /// Get agent status
    pub fn status(&self, id: &AgentId) -> Option<AgentStatus> {
        self.agents.read().get(id).map(|a| a.status.clone())
    }

    /// Get all results
    pub fn get_results(&self) -> Vec<TaskResult> {
        self.agents
            .read()
            .values()
            .filter_map(|a| a.result.clone())
            .collect()
    }

    /// Wait for all agents to complete
    pub async fn wait_all(&self) -> Vec<TaskResult> {
        loop {
            let statuses: Vec<_> = self
                .agents
                .read()
                .values()
                .map(|a| a.status.clone())
                .collect();

            if statuses.iter().all(|s| matches!(s, AgentStatus::Completed | AgentStatus::Failed(_) | AgentStatus::Timeout)) {
                break;
            }

            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        self.get_results()
    }

    /// Pool statistics
    pub fn stats(&self) -> (usize, usize, usize) {
        let agents = self.agents.read();
        let total = agents.len();
        let running = agents.values().filter(|a| matches!(a.status, AgentStatus::Running)).count();
        let completed = agents.values().filter(|a| matches!(a.status, AgentStatus::Completed)).count();
        (total, running, completed)
    }

    /// Cleanup finished agents
    pub fn cleanup(&self) {
        let mut agents = self.agents.write();
        agents.retain(|_, a| matches!(a.status, AgentStatus::Idle | AgentStatus::Running));
    }
}

/// Team-agent expert registration
pub struct ExpertRegistry {
    experts: Arc<RwLock<HashMap<String, ExpertConfig>>>,
}

#[derive(Debug, Clone)]
pub struct ExpertConfig {
    pub id: String,
    pub name: String,
    pub description: String,
    pub system_prompt: String,
    pub specialties: Vec<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct StructuredOpinion {
    pub expert_id: String,
    pub confidence: f64,
    pub reasoning: String,
    pub suggestions: Vec<String>,
    pub evidence: Vec<String>,
}

impl Default for ExpertRegistry {
    fn default() -> Self {
        Self {
            experts: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}

impl ExpertRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a new expert
    pub fn register(&self, config: ExpertConfig) {
        self.experts.write().insert(config.id.clone(), config.clone());
        tracing::info!("Registered expert: {}", config.id);
    }

    /// Unregister an expert
    pub fn unregister(&self, id: &str) -> bool {
        self.experts.write().remove(id).is_some()
    }

    /// Get expert by ID
    pub fn get(&self, id: &str) -> Option<ExpertConfig> {
        self.experts.read().get(id).cloned()
    }

    /// List all experts
    pub fn list(&self) -> Vec<ExpertConfig> {
        self.experts.read().values().cloned().collect()
    }

    /// List enabled experts
    pub fn enabled(&self) -> Vec<ExpertConfig> {
        self.experts.read().values().filter(|e| e.enabled).cloned().collect()
    }

    /// Find experts by specialty
    pub fn find_by_specialty(&self, specialty: &str) -> Vec<ExpertConfig> {
        self.experts
            .read()
            .values()
            .filter(|e| e.enabled && e.specialties.iter().any(|s| s.contains(specialty)))
            .cloned()
            .collect()
    }

    /// Query multiple experts for opinion
    pub async fn query_experts(&self, ids: &[String], question: &str) -> Vec<StructuredOpinion> {
        let mut opinions = Vec::new();

        for id in ids {
            if let Some(expert) = self.get(id) {
                // Simulate expert consultation
                let opinion = StructuredOpinion {
                    expert_id: expert.id.clone(),
                    confidence: 0.7 + (rand_simple() % 30) as f64 / 100.0,
                    reasoning: format!("Based on {} expertise: {}", expert.name, question),
                    suggestions: vec![
                        format!("Consider {} patterns", specialty_hint(&expert.specialties)),
                    ],
                    evidence: vec![
                        format!("Expert {} specializes in: {}", expert.name, expert.specialties.join(", ")),
                    ],
                };
                opinions.push(opinion);
            }
        }

        opinions
    }

    /// Enable/disable expert
    pub fn set_enabled(&self, id: &str, enabled: bool) -> bool {
        let mut experts = self.experts.write();
        if let Some(expert) = experts.get_mut(id) {
            expert.enabled = enabled;
            return true;
        }
        false
    }
}

/// Simple random for demo (avoid adding rand dependency)
fn rand_simple() -> u32 {
    use std::time::SystemTime;
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    (now % 100) as u32
}

fn specialty_hint(specialties: &[String]) -> String {
    specialties.first().cloned().unwrap_or_else(|| "best practices".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_agent_pool_spawn() {
        let pool = AgentPool::new(3);
        let id = AgentId::new("worker-1");

        pool.spawn(id.clone()).unwrap();
        assert_eq!(pool.status(&id), Some(AgentStatus::Idle));
    }

    #[tokio::test]
    async fn test_agent_pool_execute() {
        let pool = AgentPool::new(2);
        let id = AgentId::new("task-1");

        pool.spawn(id.clone()).unwrap();

        let result = pool
            .execute_task(&id, || async { Ok("Done!".to_string()) })
            .await;

        assert!(result.success);
        assert_eq!(result.output, "Done!");
    }

    #[test]
    fn test_expert_registry() {
        let registry = ExpertRegistry::new();

        registry.register(ExpertConfig {
            id: "code_reviewer".to_string(),
            name: "Code Reviewer".to_string(),
            description: "Reviews code quality and patterns".to_string(),
            system_prompt: "You are a code review expert...".to_string(),
            specialties: vec!["rust".to_string(), "design patterns".to_string()],
            enabled: true,
        });

        let expert = registry.get("code_reviewer").unwrap();
        assert_eq!(expert.name, "Code Reviewer");

        let rust_experts = registry.find_by_specialty("rust");
        assert_eq!(rust_experts.len(), 1);
    }

    #[tokio::test]
    async fn test_query_experts() {
        let registry = ExpertRegistry::new();

        registry.register(ExpertConfig {
            id: "security".to_string(),
            name: "Security Expert".to_string(),
            description: "Security analysis".to_string(),
            system_prompt: "You are a security expert...".to_string(),
            specialties: vec!["security".to_string(), "authentication".to_string()],
            enabled: true,
        });

        let opinions = registry.query_experts(&["security".to_string()], "How secure is this?").await;
        assert_eq!(opinions.len(), 1);
        assert_eq!(opinions[0].expert_id, "security");
    }
}