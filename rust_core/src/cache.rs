use crate::model::{Node, SourcesConfig};
use std::fs;
use std::path::{Path, PathBuf};

pub struct CacheStore {
    pub dir: PathBuf,
}

impl CacheStore {
    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self {
            dir: dir.as_ref().to_path_buf(),
        }
    }

    pub fn ensure_dir(&self) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| format!("create_dir_all failed: {e}"))
    }

    fn write_atomic(&self, filename: &str, contents: &str) -> Result<(), String> {
        self.ensure_dir()?;
        let final_path = self.dir.join(filename);
        let tmp_path = self.dir.join(format!("{filename}.tmp"));
        fs::write(&tmp_path, contents.as_bytes())
            .map_err(|e| format!("write {filename}.tmp failed: {e}"))?;
        if final_path.exists() {
            let _ = fs::remove_file(&final_path);
        }
        fs::rename(&tmp_path, &final_path)
            .map_err(|e| format!("rename {filename} failed: {e}"))
    }

    pub fn load_nodes(&self) -> Vec<Node> {
        let p = self.dir.join("nodes_cache.json");
        fs::read_to_string(p)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<Node>>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_nodes(&self, nodes: &[Node]) -> Result<(), String> {
        let json =
            serde_json::to_string(nodes).map_err(|e| format!("serialize nodes failed: {e}"))?;
        self.write_atomic("nodes_cache.json", &json)
    }

    pub fn load_sources(&self) -> SourcesConfig {
        let p = self.dir.join("sources.json");
        fs::read_to_string(p)
            .ok()
            .and_then(|s| serde_json::from_str::<SourcesConfig>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_sources(&self, cfg: &SourcesConfig) -> Result<(), String> {
        let json = serde_json::to_string_pretty(cfg)
            .map_err(|e| format!("serialize sources failed: {e}"))?;
        self.write_atomic("sources.json", &json)
    }
}
