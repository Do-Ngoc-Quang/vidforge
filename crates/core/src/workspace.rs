//! `workspaces/<slug>/workspace.toml` loader.
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Style {
    pub visual: String,
    #[serde(default)]
    pub negative: String,
    #[serde(default)]
    pub references: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Voice {
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub voice_id: String,
    pub language: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Script {
    pub template: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Checklist {
    pub items: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceCfg {
    pub slug: String,
    pub name: String,
    pub aspect_ratio: String,
    pub style: Style,
    pub voice: Voice,
    pub script: Script,
    pub checklist: Checklist,
    #[serde(skip_deserializing)]
    pub dir: PathBuf,
}

impl WorkspaceCfg {
    /// Script prompt: the workspace template with `{{topic}}`, `{{style}}`, `{{negative}}` filled in.
    pub fn script_prompt(&self, topic: &str) -> Result<String> {
        let tpl = std::fs::read_to_string(self.dir.join(&self.script.template))?;
        Ok(tpl.replace("{{topic}}", topic).replace("{{style}}", &self.style.visual).replace("{{negative}}", &self.style.negative))
    }
}

/// Load every `*/workspace.toml` under `dir`, sorted by slug.
pub fn load_all(dir: &Path) -> Result<Vec<WorkspaceCfg>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let ws_dir = entry?.path();
        let file = ws_dir.join("workspace.toml");
        if file.is_file() {
            let mut cfg: WorkspaceCfg = toml::from_str(&std::fs::read_to_string(&file)?)?;
            if cfg.slug.is_empty() {
                return Err(Error::Msg(format!("{} thiếu slug", file.display())));
            }
            cfg.dir = ws_dir;
            out.push(cfg);
        }
    }
    out.sort_by(|a, b| a.slug.cmp(&b.slug));
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn loads_repo_workspaces() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../workspaces");
        let all = super::load_all(&dir).unwrap();
        assert_eq!(all.len(), 5);
        for w in &all {
            assert!(!w.checklist.items.is_empty());
            let p = w.script_prompt("Kim tự tháp").unwrap();
            assert!(p.contains("<topic>Kim tự tháp</topic>"), "{}", w.slug);
        }
    }
}
