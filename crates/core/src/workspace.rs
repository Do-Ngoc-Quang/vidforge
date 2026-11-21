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
        Ok(fill(&tpl, topic, &self.style))
    }

    pub fn template_text(&self) -> Result<String> {
        Ok(std::fs::read_to_string(self.dir.join(&self.script.template))?)
    }

    /// Write `workspace.toml` and the prompt template back to `dir`.
    /// shortcut: rewriting the toml drops its comments; fine while the app is the only editor.
    pub fn save(&self, template: &str) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(Error::Msg("cần tên không gian".into()));
        }
        if !["16:9", "9:16"].contains(&self.aspect_ratio.as_str()) {
            return Err(Error::Msg("tỷ lệ chỉ nhận 16:9 hoặc 9:16".into()));
        }
        if self.checklist.items.iter().any(|i| i.trim().is_empty()) {
            return Err(Error::Msg("mục kiểm tra không được trống".into()));
        }
        if !template.contains("{{topic}}") {
            return Err(Error::Msg("mẫu prompt phải chứa {{topic}}".into()));
        }
        let mut v = toml::Table::try_from(self).map_err(|e| Error::Msg(e.to_string()))?;
        v.remove("dir");
        std::fs::write(self.dir.join("workspace.toml"), toml::to_string_pretty(&v).map_err(|e| Error::Msg(e.to_string()))?)?;
        std::fs::write(self.dir.join(&self.script.template), template)?;
        Ok(())
    }
}

/// Fill `{{topic}}`, `{{style}}`, `{{negative}}` in a prompt template.
pub fn fill(tpl: &str, topic: &str, style: &Style) -> String {
    tpl.replace("{{topic}}", topic).replace("{{style}}", &style.visual).replace("{{negative}}", &style.negative)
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

    #[test]
    fn save_round_trips() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../workspaces");
        let mut w = super::load_all(&src).unwrap().remove(0);
        let tmp = std::env::temp_dir().join("vidforge-ws-save").join(&w.slug);
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("prompts")).unwrap();
        w.dir = tmp.clone();
        w.checklist.items.push("Mục mới".into());
        assert!(w.save("không có chủ đề").is_err());
        w.save("<topic>{{topic}}</topic>").unwrap();
        let back = super::load_all(tmp.parent().unwrap()).unwrap().remove(0);
        assert_eq!(back.checklist.items, w.checklist.items);
        assert_eq!(back.script_prompt("X").unwrap(), "<topic>X</topic>");
    }
}
