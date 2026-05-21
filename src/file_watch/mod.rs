//! File Watch module - Phase 4
//! Implements file system awareness using notify + regex-based code indexing

use anyhow::Result;
use notify::{RecursiveMode, Watcher};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// File change event types
#[derive(Debug, Clone)]
pub enum FileEvent {
    Created(PathBuf),
    Modified(PathBuf),
    Deleted(PathBuf),
    Renamed { from: PathBuf, to: PathBuf },
}

/// Code symbol extracted from parsing
#[derive(Debug, Clone)]
pub struct CodeSymbol {
    pub name: String,
    pub kind: SymbolKind,
    pub file: PathBuf,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SymbolKind {
    Function,
    Struct,
    Enum,
    Method,
    Variable,
    Class,
    Module,
    Constant,
    Other,
}

/// File index for code symbols
#[derive(Debug, Clone)]
pub struct FileIndex {
    symbols: Arc<RwLock<Vec<CodeSymbol>>>,
    last_modified: Arc<RwLock<std::time::Instant>>,
}

impl Default for FileIndex {
    fn default() -> Self {
        Self {
            symbols: Arc::new(RwLock::new(Vec::new())),
            last_modified: Arc::new(RwLock::new(std::time::Instant::now())),
        }
    }
}

impl FileIndex {
    pub fn update(&self, symbols: Vec<CodeSymbol>) {
        *self.symbols.write() = symbols;
        *self.last_modified.write() = std::time::Instant::now();
    }

    pub fn symbols(&self) -> Vec<CodeSymbol> {
        self.symbols.read().clone()
    }

    pub fn find_symbol(&self, name: &str) -> Vec<CodeSymbol> {
        self.symbols
            .read()
            .iter()
            .filter(|s| s.name.contains(name) || name.contains(&s.name))
            .cloned()
            .collect()
    }

    pub fn find_by_kind(&self, kind: SymbolKind) -> Vec<CodeSymbol> {
        self.symbols.read().iter().filter(|s| s.kind == kind).cloned().collect()
    }

    pub fn is_stale(&self) -> bool {
        self.last_modified.read().elapsed() > Duration::from_secs(300)
    }
}

/// File watcher manager
pub struct FileWatcher {
    index: Arc<RwLock<HashMap<PathBuf, FileIndex>>>,
    event_tx: tokio::sync::mpsc::Sender<FileEvent>,
}

impl FileWatcher {
    pub fn new(event_tx: tokio::sync::mpsc::Sender<FileEvent>) -> Self {
        Self {
            index: Arc::new(RwLock::new(HashMap::new())),
            event_tx,
        }
    }

    /// Start watching a directory
    pub async fn watch_dir(&self, path: &Path) -> Result<()> {
        let index = self.index.clone();
        let event_tx = self.event_tx.clone();

        // Create async watcher
        let mut watcher = notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
            match res {
                Ok(event) => {
                    for path in event.paths {
                        let file_event = match event.kind {
                            notify::EventKind::Create(_) => FileEvent::Created(path.clone()),
                            notify::EventKind::Modify(_) => FileEvent::Modified(path.clone()),
                            notify::EventKind::Remove(_) => FileEvent::Deleted(path.clone()),
                            _ => continue,
                        };

                        // Update index on change
                        if matches!(event.kind, notify::EventKind::Create(_) | notify::EventKind::Modify(_)) {
                            if let Some(idx) = index.write().get_mut(&path) {
                                // Re-parse file for new symbols
                                let symbols = indexer::parse_file_symbols(&path);
                                idx.update(symbols);
                            }
                        }

                        // Send event
                        let tx = event_tx.clone();
                        tokio::spawn(async move {
                            let _ = tx.send(file_event).await;
                        });
                    }
                }
                Err(e) => {
                    tracing::warn!("File watch error: {}", e);
                }
            }
        })?;

        watcher.watch(path, RecursiveMode::Recursive)?;

        tracing::info!("Started watching: {}", path.display());
        Ok(())
    }

    /// Get all indexed symbols
    pub fn all_symbols(&self) -> Vec<CodeSymbol> {
        self.index
            .read()
            .values()
            .flat_map(|idx| idx.symbols())
            .collect()
    }

    /// Search symbols by name
    pub fn search_symbols(&self, query: &str) -> Vec<CodeSymbol> {
        self.index
            .read()
            .values()
            .flat_map(|idx| idx.find_symbol(query))
            .collect()
    }

    /// Find all references to a symbol
    pub fn find_references(&self, symbol_name: &str) -> Vec<CodeSymbol> {
        self.search_symbols(symbol_name)
    }

    /// Get index statistics
    pub fn stats(&self) -> (usize, usize) {
        let index = self.index.read();
        let file_count = index.len();
        let symbol_count: usize = index.values().map(|i| i.symbols().len()).sum();
        (file_count, symbol_count)
    }
}

/// Simple code indexer using regex for common patterns
mod indexer {
    use super::*;
    use regex::Regex;
    use once_cell::sync::Lazy;

    // Language-specific patterns
    static RUST_FN: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"fn\s+(\w+)").unwrap()
    });
    static RUST_STRUCT: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?:struct|enum|impl|trait|mod)\s+(\w+)").unwrap()
    });
    static JS_FN: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?:function|const|let|var)\s+(\w+)\s*[=\(]").unwrap()
    });

    pub fn parse_file_symbols(path: &Path) -> Vec<CodeSymbol> {
        let ext = match path.extension() {
            Some(e) => e.to_str(),
            None => return Vec::new(),
        };
        let ext = match ext {
            Some(s) => s,
            None => return Vec::new(),
        };
        let content = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };
        let file = path.to_path_buf();

        match ext {
            "rs" => parse_rust_symbols(&content, file),
            "js" | "ts" | "jsx" | "tsx" => parse_js_symbols(&content, file),
            "py" => parse_python_symbols(&content, file),
            _ => Vec::new(),
        }
    }

    fn parse_rust_symbols(content: &str, file: PathBuf) -> Vec<CodeSymbol> {
        let mut symbols = Vec::new();

        for (line_num, line) in content.lines().enumerate() {
            for cap in RUST_FN.captures_iter(line) {
                if let Some(name) = cap.get(1) {
                    symbols.push(CodeSymbol {
                        name: name.as_str().to_string(),
                        kind: SymbolKind::Function,
                        file: file.clone(),
                        line: line_num + 1,
                        col: name.start(),
                    });
                }
            }

            for cap in RUST_STRUCT.captures_iter(line) {
                if let Some(name) = cap.get(1) {
                    let kind = if line.contains("struct") {
                        SymbolKind::Struct
                    } else if line.contains("enum") {
                        SymbolKind::Enum
                    } else if line.contains("impl") {
                        SymbolKind::Method
                    } else if line.contains("trait") {
                        SymbolKind::Class
                    } else {
                        SymbolKind::Module
                    };

                    symbols.push(CodeSymbol {
                        name: name.as_str().to_string(),
                        kind,
                        file: file.clone(),
                        line: line_num + 1,
                        col: name.start(),
                    });
                }
            }
        }

        symbols
    }

    fn parse_js_symbols(content: &str, file: PathBuf) -> Vec<CodeSymbol> {
        let mut symbols = Vec::new();

        for (line_num, line) in content.lines().enumerate() {
            for cap in JS_FN.captures_iter(line) {
                if let Some(name) = cap.get(1) {
                    let kind = if line.contains("function") {
                        SymbolKind::Function
                    } else {
                        SymbolKind::Variable
                    };

                    symbols.push(CodeSymbol {
                        name: name.as_str().to_string(),
                        kind,
                        file: file.clone(),
                        line: line_num + 1,
                        col: name.start(),
                    });
                }
            }
        }

        symbols
    }

    fn parse_python_symbols(content: &str, file: PathBuf) -> Vec<CodeSymbol> {
        use regex::Regex;
        static PY_CLASS: Lazy<Regex> = Lazy::new(|| Regex::new(r"class\s+(\w+)").unwrap());
        static PY_FN: Lazy<Regex> = Lazy::new(|| Regex::new(r"def\s+(\w+)").unwrap());

        let mut symbols = Vec::new();

        for (line_num, line) in content.lines().enumerate() {
            for cap in PY_CLASS.captures_iter(line) {
                if let Some(name) = cap.get(1) {
                    symbols.push(CodeSymbol {
                        name: name.as_str().to_string(),
                        kind: SymbolKind::Class,
                        file: file.clone(),
                        line: line_num + 1,
                        col: name.start(),
                    });
                }
            }

            for cap in PY_FN.captures_iter(line) {
                if let Some(name) = cap.get(1) {
                    symbols.push(CodeSymbol {
                        name: name.as_str().to_string(),
                        kind: SymbolKind::Function,
                        file: file.clone(),
                        line: line_num + 1,
                        col: name.start(),
                    });
                }
            }
        }

        symbols
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_code_symbol_search() {
        let index = FileIndex::default();
        let symbols = vec![
            CodeSymbol {
                name: "test_fn".to_string(),
                kind: SymbolKind::Function,
                file: PathBuf::from("test.rs"),
                line: 10,
                col: 0,
            },
            CodeSymbol {
                name: "TestStruct".to_string(),
                kind: SymbolKind::Struct,
                file: PathBuf::from("test.rs"),
                line: 5,
                col: 0,
            },
        ];
        index.update(symbols);

        let found = index.find_symbol("test");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "test_fn");
    }

    #[test]
    fn test_symbol_filter_by_kind() {
        let index = FileIndex::default();
        let symbols = vec![
            CodeSymbol {
                name: "foo".to_string(),
                kind: SymbolKind::Function,
                file: PathBuf::from("main.rs"),
                line: 1,
                col: 0,
            },
            CodeSymbol {
                name: "Foo".to_string(),
                kind: SymbolKind::Struct,
                file: PathBuf::from("main.rs"),
                line: 2,
                col: 0,
            },
        ];
        index.update(symbols);

        let functions = index.find_by_kind(SymbolKind::Function);
        assert_eq!(functions.len(), 1);
        assert_eq!(functions[0].name, "foo");
    }
}