//! Provider traits and demo (`Mock*`) implementations. Live adapters (higgsfield_cli, elevenlabs,
//! anthropic) come later; until then every mode resolves to the mocks.
pub mod local;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Engine(#[from] vidforge_engine::Error),
    #[error("{0}")]
    Msg(String),
}
pub type Result<T> = std::result::Result<T, Error>;

pub type RemoteId = String;
pub type IdempotencyKey = String;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoMode {
    #[default]
    T2v,
    OmniReference,
    VideoEdit,
    VideoExtension,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoRequest {
    pub prompt: String,
    pub duration_s: u8,
    pub resolution: String,
    pub aspect_ratio: String,
    #[serde(default)]
    pub reference_images: Vec<PathBuf>,
    pub generate_audio: bool,
    #[serde(default)]
    pub mode: VideoMode,
    #[serde(default)]
    pub draft: bool,
}

impl VideoRequest {
    /// Checks the Seedance 2.5 limits found via the CLI (docs/TODO.md G).
    pub fn validate(&self) -> Result<()> {
        if !(4..=30).contains(&self.duration_s) {
            return Err(Error::Msg(format!("duration_s phải trong 4–30, nhận {}", self.duration_s)));
        }
        if !["480p", "720p", "1080p", "4k"].contains(&self.resolution.as_str()) {
            return Err(Error::Msg(format!("resolution không hợp lệ: {}", self.resolution)));
        }
        if !self.reference_images.is_empty() && self.mode != VideoMode::OmniReference {
            return Err(Error::Msg("ảnh tham chiếu chỉ dùng với mode omni_reference".into()));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputFile {
    pub path: PathBuf,
    pub credits: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RemoteStatus {
    Queued,
    Running(Option<f32>),
    Done(Vec<OutputFile>),
    Failed(String),
}

#[async_trait]
pub trait VideoProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn submit(&self, req: VideoRequest, key: IdempotencyKey) -> Result<RemoteId>;
    async fn poll(&self, id: &RemoteId) -> Result<RemoteStatus>;
    /// Higgsfield has no remote cancel: this only stops local tracking (the remote job keeps running and billing).
    async fn cancel(&self, id: &RemoteId) -> Result<()>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceRequest {
    pub text: String,
    pub voice_id: String,
    pub model: String,
    pub language: String,
    pub out_path: PathBuf,
}

#[async_trait]
pub trait VoiceProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn synthesize(&self, req: VoiceRequest) -> Result<OutputFile>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmRequest {
    pub system: String,
    pub prompt: String,
    pub max_tokens: u32,
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn complete(&self, req: LlmRequest) -> Result<String>;
}

/// Estimated credits for a Seedance 2.5 shot. Rates from `higgsfield generate cost` (docs/TODO.md G):
/// 1080p 5s = 80, 720p 30s = 210, draft 4s = 12. 480p and 4k are guesses.
pub fn estimate_credits(req: &VideoRequest) -> f64 {
    let per_s = if req.draft {
        3.0
    } else {
        match req.resolution.as_str() {
            "480p" => 4.0,
            "720p" => 7.0,
            "1080p" => 16.0,
            _ => 32.0,
        }
    };
    per_s * req.duration_s as f64
}

pub struct Providers {
    pub mode: String,
    pub video: std::sync::Arc<dyn VideoProvider>,
    pub voice: std::sync::Arc<dyn VoiceProvider>,
    pub llm: std::sync::Arc<dyn LlmProvider>,
    /// Set when the requested mode is not available and demo was used instead.
    pub warning: Option<String>,
    /// Paths of the local tools when running in `local` mode.
    pub local: Option<local::LocalCfg>,
}

/// Build providers from `VIDFORGE_PROVIDER_MODE`:
/// - `demo` (default): everything mocked.
/// - `local`: free local text (Ollama), voice (VieNeu) and images with a pan/zoom (Stable Diffusion via sd.cpp).
/// Paid/live adapters do not exist, so any other value falls back to demo with a warning.
pub fn from_env(work_dir: &Path) -> Providers {
    let mode = std::env::var("VIDFORGE_PROVIDER_MODE").unwrap_or_else(|_| "demo".into());
    let mock_video = || -> std::sync::Arc<dyn VideoProvider> { std::sync::Arc::new(MockVideoProvider { dir: work_dir.join("mock-remote"), seconds_per_job: 3.0 }) };
    if mode == "local" {
        let cfg = local::LocalCfg::from_env();
        match local::LocalVoice::new(&cfg, work_dir).and_then(|v| Ok((v, local::StillsVideo::new(cfg.clone(), work_dir)?))) {
            Ok((voice, video)) => {
                return Providers {
                    mode: "local".into(),
                    video: std::sync::Arc::new(video),
                    voice: std::sync::Arc::new(voice),
                    llm: std::sync::Arc::new(local::OllamaLlm::new(cfg.clone())),
                    warning: Some("Chế độ local: chữ, giọng và hình chạy trên máy, không tốn phí.".into()),
                    local: Some(cfg),
                };
            }
            Err(e) => {
                return Providers { mode: "demo".into(), video: mock_video(), voice: std::sync::Arc::new(MockVoiceProvider), llm: std::sync::Arc::new(MockLlmProvider), warning: Some(format!("Không bật được chế độ local ({e}); đang dùng demo.")), local: None };
            }
        }
    }
    let warning = (mode != "demo").then(|| format!("Chế độ '{mode}' chưa có bộ nối thật; đang dùng demo (Mock*Provider)."));
    Providers { mode: "demo".into(), video: mock_video(), voice: std::sync::Arc::new(MockVoiceProvider), llm: std::sync::Arc::new(MockLlmProvider), warning, local: None }
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()
}

fn seed(s: &str) -> u64 {
    s.bytes().fold(1469598103934665603u64, |h, b| (h ^ b as u64).wrapping_mul(1099511628211))
}

// ---------------- mocks ----------------

/// Fake Higgsfield: a "remote job" is a JSON file on disk, so it survives an app restart like a real
/// remote job. It finishes `seconds_per_job` after submit with a rendered test-pattern clip.
pub struct MockVideoProvider {
    pub dir: PathBuf,
    pub seconds_per_job: f64,
}

#[derive(Serialize, Deserialize)]
struct MockJob {
    req: VideoRequest,
    submitted_ms: u128,
}

impl MockVideoProvider {
    fn job_file(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }
}

#[async_trait]
impl VideoProvider for MockVideoProvider {
    fn name(&self) -> &str {
        "mock_video"
    }

    async fn submit(&self, req: VideoRequest, key: IdempotencyKey) -> Result<RemoteId> {
        req.validate()?;
        std::fs::create_dir_all(&self.dir)?;
        // same key -> same remote job, like --idempotency-key is expected to behave
        let id = format!("mock-{key}");
        if !self.job_file(&id).exists() {
            std::fs::write(self.job_file(&id), serde_json::to_vec(&MockJob { req, submitted_ms: now_ms() }).unwrap())?;
        }
        Ok(id)
    }

    async fn poll(&self, id: &RemoteId) -> Result<RemoteStatus> {
        let Ok(bytes) = std::fs::read(self.job_file(id)) else {
            return Err(Error::Msg(format!("job {id} không tồn tại")));
        };
        let job: MockJob = serde_json::from_slice(&bytes).map_err(|e| Error::Msg(e.to_string()))?;
        if job.req.prompt.contains("BLOCKED") {
            return Ok(RemoteStatus::Failed("Nội dung bị nhà cung cấp từ chối (mô phỏng)".into()));
        }
        let elapsed = (now_ms() - job.submitted_ms) as f64 / 1000.0;
        if elapsed < self.seconds_per_job {
            return Ok(RemoteStatus::Running(Some((elapsed / self.seconds_per_job) as f32)));
        }
        let out = self.dir.join(format!("{id}.mp4"));
        if !out.exists() {
            // shortcut: mock renders at most 640px wide to stay fast, whatever resolution was asked.
            let (w, h) = if job.req.aspect_ratio == "9:16" { (360, 640) } else { (640, 360) };
            let tmp = self.dir.join(format!("{id}.part.mp4"));
            vidforge_engine::render_test_clip(&tmp, w, h, job.req.duration_s as f64, seed(&job.req.prompt)).await?;
            std::fs::rename(&tmp, &out)?;
        }
        Ok(RemoteStatus::Done(vec![OutputFile { path: out, credits: Some(estimate_credits(&job.req)) }]))
    }

    async fn cancel(&self, _id: &RemoteId) -> Result<()> {
        Ok(()) // matches the real CLI: nothing to call remotely
    }
}

/// Fake ElevenLabs: a modulated tone as long as the text would take to read (~14 chars/s).
pub struct MockVoiceProvider;

#[async_trait]
impl VoiceProvider for MockVoiceProvider {
    fn name(&self) -> &str {
        "mock_voice"
    }

    async fn synthesize(&self, req: VoiceRequest) -> Result<OutputFile> {
        if req.text.trim().is_empty() {
            return Err(Error::Msg("lời đọc trống".into()));
        }
        let secs = (req.text.chars().count() as f64 / 14.0).clamp(2.0, 60.0);
        if let Some(d) = req.out_path.parent() {
            std::fs::create_dir_all(d)?;
        }
        vidforge_engine::render_test_voice(&req.out_path, secs, seed(&req.text)).await?;
        Ok(OutputFile { path: req.out_path, credits: None })
    }
}

/// Fake Claude: returns a script JSON built from the `<topic>…</topic>` in the prompt.
pub struct MockLlmProvider;

#[async_trait]
impl LlmProvider for MockLlmProvider {
    fn name(&self) -> &str {
        "mock_llm"
    }

    async fn complete(&self, req: LlmRequest) -> Result<String> {
        // single-scene rewrite: echo the current narration back as the one scene, like a real model would
        if let Some(n) = req.prompt.split("<narration>").nth(1).and_then(|s| s.split("</narration>").next()) {
            return Ok(serde_json::json!({ "outline": [], "scenes": [{ "narration": n.trim(), "visual_prompt": "" }] }).to_string());
        }
        let topic = req.prompt.split("<topic>").nth(1).and_then(|s| s.split("</topic>").next()).unwrap_or("chủ đề").trim().to_string();
        let beats = [
            ("Mở đầu", format!("Bạn có bao giờ tự hỏi về {topic}? Hôm nay chúng ta cùng tìm hiểu."), "establishing wide shot introducing the subject"),
            ("Bối cảnh", format!("Để hiểu {topic}, trước hết cần biết bối cảnh và những dữ kiện chính."), "historical context illustration with map elements"),
            ("Điểm chính", format!("Điểm quan trọng nhất của {topic} nằm ở cơ chế bên trong, và đây là cách nó hoạt động."), "detailed diagram animation explaining the mechanism"),
            ("Ví dụ", format!("Một ví dụ cụ thể sẽ giúp {topic} dễ hình dung hơn."), "concrete real-world example scene"),
            ("Kết luận", format!("Tóm lại, {topic} cho thấy thế giới thú vị hơn ta nghĩ. Hẹn gặp lại!"), "calm closing shot, slow camera pull back"),
        ];
        let v = serde_json::json!({
            "outline": beats.iter().map(|b| b.0).collect::<Vec<_>>(),
            "scenes": beats.iter().map(|b| serde_json::json!({"narration": b.1, "visual_prompt": format!("{}: {}", topic, b.2)})).collect::<Vec<_>>(),
        });
        Ok(format!("```json\n{v}\n```"))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptScene {
    pub narration: String,
    pub visual_prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Script {
    #[serde(default)]
    pub outline: Vec<String>,
    pub scenes: Vec<ScriptScene>,
}

/// Parse the LLM answer: the first `{` to the last `}`, so code fences or chatter around it are ignored.
pub fn parse_script(text: &str) -> Result<Script> {
    let (Some(a), Some(b)) = (text.find('{'), text.rfind('}')) else {
        return Err(Error::Msg("câu trả lời không có JSON".into()));
    };
    let s: Script = serde_json::from_str(&text[a..=b]).map_err(|e| Error::Msg(format!("JSON kịch bản sai: {e}")))?;
    if s.scenes.is_empty() {
        return Err(Error::Msg("kịch bản không có cảnh nào".into()));
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(prompt: &str) -> VideoRequest {
        VideoRequest { prompt: prompt.into(), duration_s: 4, resolution: "720p".into(), aspect_ratio: "16:9".into(), reference_images: vec![], generate_audio: false, mode: VideoMode::T2v, draft: true }
    }

    #[tokio::test]
    async fn mock_video_submit_poll_idempotent() {
        let dir = std::env::temp_dir().join("vidforge-providers-test");
        let _ = std::fs::remove_dir_all(&dir);
        let p = MockVideoProvider { dir, seconds_per_job: 0.0 };
        let a = p.submit(req("a cat"), "k1".into()).await.unwrap();
        assert_eq!(a, p.submit(req("a cat"), "k1".into()).await.unwrap());
        let RemoteStatus::Done(files) = p.poll(&a).await.unwrap() else { panic!() };
        assert_eq!(files[0].credits, Some(12.0));
        assert!(files[0].path.exists());
        let b = p.submit(req("BLOCKED"), "k2".into()).await.unwrap();
        assert!(matches!(p.poll(&b).await.unwrap(), RemoteStatus::Failed(_)));
        let mut bad = req("x");
        bad.duration_s = 3;
        assert!(p.submit(bad, "k3".into()).await.is_err());
    }

    #[tokio::test]
    async fn mock_llm_script_parses() {
        let text = MockLlmProvider.complete(LlmRequest { system: String::new(), prompt: "Chủ đề: <topic>Kim tự tháp</topic>".into(), max_tokens: 100 }).await.unwrap();
        let s = parse_script(&text).unwrap();
        assert_eq!(s.scenes.len(), 5);
        assert!(s.scenes[0].narration.contains("Kim tự tháp"));
        assert!(parse_script("không có").is_err());
    }
}
