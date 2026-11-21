//! Free, local providers: Ollama for text, a VieNeu-TTS Python worker for voice.
//! Nothing here calls a paid or remote service; the only network use is `127.0.0.1`.
use super::*;
use serde_json::{json, Value};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

const TTS_SCRIPT: &str = include_str!("../../../tools/local_tts.py");

/// Where the local tools live. Every path can be overridden by an env var.
#[derive(Debug, Clone)]
pub struct LocalCfg {
    pub ollama_exe: PathBuf,
    pub ollama_models: Option<PathBuf>,
    pub ollama_url: String,
    pub llm_model: String,
    pub tts_python: PathBuf,
    pub sd_exe: PathBuf,
    pub sd_model: PathBuf,
    pub sd_url: String,
}

impl LocalCfg {
    /// `VIDFORGE_LAB` is the folder made by the setup in docs/local-agent.md (default `C:\vidforge-lab`).
    /// shortcut: Windows-only default layout, move to an in-app settings screen when a second machine needs it.
    pub fn from_env() -> Self {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let lab = PathBuf::from(env("VIDFORGE_LAB").unwrap_or_else(|| r"C:\vidforge-lab".into()));
        let lab_exe = lab.join("ollama").join("ollama.exe");
        let models = lab.join("ollama").join("models");
        Self {
            ollama_exe: env("VIDFORGE_OLLAMA_EXE").map(PathBuf::from).unwrap_or(if lab_exe.exists() { lab_exe } else { "ollama".into() }),
            ollama_models: env("VIDFORGE_OLLAMA_MODELS").map(PathBuf::from).or(models.exists().then_some(models)),
            ollama_url: env("VIDFORGE_OLLAMA_URL").unwrap_or_else(|| "http://127.0.0.1:11434".into()),
            llm_model: env("VIDFORGE_LLM_MODEL").unwrap_or_else(|| "qwen3:8b".into()),
            sd_exe: env("VIDFORGE_SD_EXE").map(PathBuf::from).unwrap_or_else(|| lab.join("sd").join("vulkan").join("sd-server.exe")),
            sd_model: env("VIDFORGE_SD_MODEL").map(PathBuf::from).unwrap_or_else(|| lab.join("sd").join("sd_turbo.safetensors")),
            sd_url: env("VIDFORGE_SD_URL").unwrap_or_else(|| "http://127.0.0.1:17860".into()),
            tts_python: env("VIDFORGE_TTS_PYTHON").map(PathBuf::from).unwrap_or_else(|| lab.join("tts").join("venv").join("Scripts").join("python.exe")),
        }
    }
}

/// Text generation through a local Ollama server, started on demand.
pub struct OllamaLlm {
    cfg: LocalCfg,
    http: reqwest::Client,
    server: Mutex<Option<Child>>,
}

impl OllamaLlm {
    pub fn new(cfg: LocalCfg) -> Self {
        Self { cfg, http: reqwest::Client::builder().timeout(Duration::from_secs(1200)).build().expect("http client"), server: Mutex::new(None) }
    }

    async fn up(&self) -> bool {
        self.http.get(format!("{}/api/version", self.cfg.ollama_url)).timeout(Duration::from_secs(2)).send().await.is_ok_and(|r| r.status().is_success())
    }

    /// Starts `ollama serve` unless one already answers.
    async fn ensure(&self) -> Result<()> {
        if self.up().await {
            return Ok(());
        }
        let mut guard = self.server.lock().await;
        if guard.is_none() {
            let mut cmd = Command::new(&self.cfg.ollama_exe);
            cmd.arg("serve").stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
            if let Some(m) = &self.cfg.ollama_models {
                cmd.env("OLLAMA_MODELS", m);
            }
            *guard = Some(cmd.spawn().map_err(|e| Error::Msg(format!("không chạy được Ollama ({}): {e}", self.cfg.ollama_exe.display())))?);
        }
        for _ in 0..60 {
            if self.up().await {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Err(Error::Msg("Ollama không phản hồi sau 30 giây".into()))
    }
}

/// JSON schema of a script. Ollama constrains the output to it, so the model cannot rename or drop keys
/// (plain `"format": "json"` let a scene come back with `"0"` instead of `narration`).
fn script_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "outline": { "type": "array", "items": { "type": "string" } },
            "scenes": { "type": "array", "items": {
                "type": "object",
                "properties": { "narration": { "type": "string" }, "visual_prompt": { "type": "string" } },
                "required": ["narration", "visual_prompt"],
            } },
        },
        "required": ["outline", "scenes"],
    })
}

/// Request body for `/api/generate`: schema-constrained JSON output, no "thinking" tokens (they cost minutes on CPU).
fn ollama_body(model: &str, req: &LlmRequest) -> Value {
    json!({
        "model": model, "system": req.system, "prompt": req.prompt, "stream": false, "think": false, "format": script_schema(),
        "options": { "num_ctx": 6144, "num_predict": req.max_tokens, "temperature": 0.7 },
    })
}

#[async_trait]
impl LlmProvider for OllamaLlm {
    fn name(&self) -> &str {
        "ollama"
    }

    async fn complete(&self, req: LlmRequest) -> Result<String> {
        self.ensure().await?;
        let r = self.http.post(format!("{}/api/generate", self.cfg.ollama_url)).json(&ollama_body(&self.cfg.llm_model, &req)).send().await.map_err(|e| Error::Msg(format!("Ollama: {e}")))?;
        let status = r.status();
        let v: Value = r.json().await.map_err(|e| Error::Msg(format!("Ollama trả về không đọc được: {e}")))?;
        if !status.is_success() {
            let hint = if v["error"].as_str().is_some_and(|e| e.contains("not found")) { format!(" (chạy: ollama pull {})", self.cfg.llm_model) } else { String::new() };
            return Err(Error::Msg(format!("Ollama lỗi: {}{hint}", v["error"].as_str().unwrap_or("không rõ"))));
        }
        match v["response"].as_str().filter(|s| !s.trim().is_empty()) {
            Some(s) => Ok(s.to_string()),
            None => Err(Error::Msg("Ollama trả về rỗng".into())),
        }
    }
}

struct Worker {
    _child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
}

/// Vietnamese speech from a long-lived VieNeu-TTS Python process (model loads once, then ~0.5x real time on CPU).
pub struct LocalVoice {
    python: PathBuf,
    script: PathBuf,
    worker: Mutex<Option<Worker>>,
}

impl LocalVoice {
    /// The worker script is embedded in the binary and written next to the data, so it works outside the repo.
    pub fn new(cfg: &LocalCfg, work_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(work_dir)?;
        let script = work_dir.join("local_tts.py");
        std::fs::write(&script, TTS_SCRIPT)?;
        Ok(Self { python: cfg.tts_python.clone(), script, worker: Mutex::new(None) })
    }

    async fn start(&self) -> Result<Worker> {
        let mut child = Command::new(&self.python)
            .arg(&self.script)
            .env("PYTHONIOENCODING", "utf-8")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| Error::Msg(format!("không chạy được Python giọng đọc ({}): {e}", self.python.display())))?;
        let stdin = child.stdin.take().expect("piped");
        let mut out = BufReader::new(child.stdout.take().expect("piped"));
        // first start may download the model: allow a long wait
        let line = read_line(&mut out, Duration::from_secs(900)).await?;
        let v: Value = serde_json::from_str(&line).map_err(|_| Error::Msg("worker giọng đọc trả lời lạ".into()))?;
        if v["ready"] != true {
            return Err(Error::Msg(v["error"].as_str().unwrap_or("worker giọng đọc không sẵn sàng").to_string()));
        }
        Ok(Worker { _child: child, stdin, out })
    }
}

async fn read_line(out: &mut BufReader<ChildStdout>, t: Duration) -> Result<String> {
    let mut line = String::new();
    match tokio::time::timeout(t, out.read_line(&mut line)).await {
        Err(_) => Err(Error::Msg("giọng đọc quá thời gian chờ".into())),
        Ok(Err(e)) => Err(e.into()),
        Ok(Ok(0)) => Err(Error::Msg("worker giọng đọc đã dừng".into())),
        Ok(Ok(_)) => Ok(line),
    }
}

#[async_trait]
impl VoiceProvider for LocalVoice {
    fn name(&self) -> &str {
        "vieneu"
    }

    async fn synthesize(&self, req: VoiceRequest) -> Result<OutputFile> {
        if req.text.trim().is_empty() {
            return Err(Error::Msg("lời đọc trống".into()));
        }
        if let Some(d) = req.out_path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let wav = req.out_path.with_extension("tmp.wav");
        let mut guard = self.worker.lock().await;
        if guard.is_none() {
            *guard = Some(self.start().await?);
        }
        let w = guard.as_mut().expect("started");
        let msg = json!({ "text": req.text, "voice": req.voice_id, "out": wav }).to_string() + "\n";
        let reply = async {
            w.stdin.write_all(msg.as_bytes()).await?;
            w.stdin.flush().await?;
            read_line(&mut w.out, Duration::from_secs(600)).await
        }
        .await;
        let line = match reply {
            Ok(l) => l,
            Err(e) => {
                *guard = None; // dead or stuck: next request starts a fresh worker
                return Err(e);
            }
        };
        drop(guard);
        let v: Value = serde_json::from_str(&line).map_err(|_| Error::Msg("worker giọng đọc trả lời lạ".into()))?;
        if v["ok"] != true {
            return Err(Error::Msg(format!("VieNeu lỗi: {}", v["error"].as_str().unwrap_or("không rõ"))));
        }
        // the app stores AAC: convert the wav by the target extension
        let args = vec!["-y".into(), "-i".into(), wav.display().to_string(), "-c:a".into(), "aac".into(), "-b:a".into(), "128k".into(), req.out_path.display().to_string()];
        let st = Command::new(vidforge_engine::ffmpeg_bin()).args(&args).stdout(Stdio::null()).stderr(Stdio::null()).status().await?;
        let _ = std::fs::remove_file(&wav);
        if !st.success() {
            return Err(Error::Msg("ffmpeg không chuyển được giọng sang AAC".into()));
        }
        Ok(OutputFile { path: req.out_path, credits: None })
    }
}

// ---------------- images ----------------

#[derive(Clone)]
enum Job {
    Running(f32),
    Done(PathBuf),
    Failed(String),
}

struct StillsInner {
    cfg: LocalCfg,
    http: reqwest::Client,
    dir: PathBuf,
    server: Mutex<Option<Child>>,
    /// one image at a time: the model fills most of the RAM
    one_at_a_time: Mutex<()>,
    // shortcut: jobs live in memory, a restart loses running ones (poll then reports Failed); persist like MockVideoProvider if that hurts
    jobs: std::sync::Mutex<std::collections::HashMap<String, Job>>,
}

/// "Video" without a video model: one image from a local Stable Diffusion server (sd.cpp, Vulkan on the iGPU)
/// turned into a clip with a slow zoom or pan. Free and offline; the look is an illustrated slideshow, not generated motion.
#[derive(Clone)]
pub struct StillsVideo(std::sync::Arc<StillsInner>);

impl StillsVideo {
    pub fn new(cfg: LocalCfg, work_dir: &Path) -> Result<Self> {
        let dir = work_dir.join("local-video");
        std::fs::create_dir_all(&dir)?;
        Ok(Self(std::sync::Arc::new(StillsInner {
            cfg,
            http: reqwest::Client::builder().timeout(Duration::from_secs(900)).build().expect("http client"),
            dir,
            server: Mutex::new(None),
            one_at_a_time: Mutex::new(()),
            jobs: Default::default(),
        })))
    }
}

/// Prompt for the image model, which only reads English and has no negative guidance. The app appends
/// "Style: <Vietnamese style>. No text, no subtitles…" to every prompt, so sentences that start with "No " are dropped
/// (the model draws text when it reads the word) and so are sentences with Vietnamese letters (they produce gibberish).
fn image_prompt(p: &str) -> String {
    let keep = |part: &&str| !part.trim_start().to_lowercase().starts_with("no ") && !part.chars().any(|c| c.is_alphabetic() && !c.is_ascii());
    p.split(". ").filter(keep).collect::<Vec<_>>().join(". ").trim_end_matches('.').to_string()
}

/// Image size the model handles well (multiples of 8, ~0.2 megapixel), by aspect ratio.
fn image_size(aspect: &str) -> &'static str {
    match aspect {
        "16:9" => "640x360",
        "9:16" => "384x704",
        _ => "512x512",
    }
}

/// Output frame size for a resolution label and aspect ratio (even numbers for H.264).
fn frame_size(resolution: &str, aspect: &str) -> (u32, u32) {
    let short = match resolution {
        "480p" => 480,
        "1080p" => 1080,
        "4k" => 2160,
        _ => 720,
    };
    let long = short * 16 / 9 / 2 * 2;
    if aspect == "9:16" { (short, long) } else if aspect == "16:9" { (long, short) } else { (short, short) }
}

/// zoompan filter for a clip of `frames` frames; `variant` picks zoom in, zoom out, pan right or pan left.
fn motion_filter(variant: u64, w: u32, h: u32, frames: u32) -> String {
    let n = frames.max(2);
    let (z, x, y) = match variant % 4 {
        0 => (format!("1+0.2*on/{n}"), "iw/2-iw/zoom/2".to_string(), "ih/2-ih/zoom/2".to_string()),
        1 => (format!("1.2-0.2*on/{n}"), "iw/2-iw/zoom/2".to_string(), "ih/2-ih/zoom/2".to_string()),
        2 => ("1.2".to_string(), format!("(iw-iw/zoom)*on/{n}"), "ih/2-ih/zoom/2".to_string()),
        _ => ("1.2".to_string(), format!("(iw-iw/zoom)*(1-on/{n})"), "ih/2-ih/zoom/2".to_string()),
    };
    // upscale first: zoompan rounds the crop to whole pixels, which shimmers on a small source
    format!("scale={}:{},zoompan=z='{z}':x='{x}':y='{y}':d={frames}:s={w}x{h}:fps=25,format=yuv420p", w * 2, h * 2)
}

impl StillsInner {
    async fn up(&self) -> bool {
        self.http.get(format!("{}/v1/models", self.cfg.sd_url)).timeout(Duration::from_secs(2)).send().await.is_ok_and(|r| r.status().is_success())
    }

    async fn ensure(&self) -> Result<()> {
        if self.up().await {
            return Ok(());
        }
        let mut guard = self.server.lock().await;
        if guard.is_none() {
            let port = self.cfg.sd_url.rsplit(':').next().unwrap_or("17860").trim_end_matches('/').to_string();
            let child = Command::new(&self.cfg.sd_exe)
                .arg("-m").arg(&self.cfg.sd_model)
                .args(["--listen-port", &port, "--steps", "4", "--cfg-scale", "1.0", "--sampling-method", "euler_a"])
                .stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true)
                .spawn()
                .map_err(|e| Error::Msg(format!("không chạy được sd-server ({}): {e}", self.cfg.sd_exe.display())))?;
            *guard = Some(child);
        }
        // loading a 2-5 GB model from disk takes a while on the first request
        for _ in 0..180 {
            if self.up().await {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        Err(Error::Msg("sd-server không sẵn sàng sau 3 phút".into()))
    }

    fn set(&self, id: &str, j: Job) {
        self.jobs.lock().unwrap().insert(id.to_string(), j);
    }

    async fn render(&self, id: &str, req: &VideoRequest) -> Result<PathBuf> {
        let prompt = image_prompt(&req.prompt);
        if prompt.is_empty() {
            return Err(Error::Msg("mô tả hình ảnh phải viết bằng tiếng Anh (mô hình ảnh không đọc được tiếng Việt)".into()));
        }
        self.ensure().await?;
        let png = {
            let _one = self.one_at_a_time.lock().await;
            let body = json!({ "prompt": prompt, "size": image_size(&req.aspect_ratio), "n": 1, "response_format": "b64_json", "output_format": "png" });
            let r = self.http.post(format!("{}/v1/images/generations", self.cfg.sd_url)).json(&body).send().await.map_err(|e| Error::Msg(format!("sd-server: {e}")))?;
            let status = r.status();
            let v: Value = r.json().await.map_err(|e| Error::Msg(format!("sd-server trả về không đọc được: {e}")))?;
            let b64 = v["data"][0]["b64_json"].as_str().ok_or_else(|| Error::Msg(format!("sd-server không trả ảnh ({status}): {}", v["error"])))?;
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64).map_err(|e| Error::Msg(format!("ảnh hỏng: {e}")))?
        };
        self.set(id, Job::Running(0.8));
        let img = self.dir.join(format!("{id}.png"));
        let out = self.dir.join(format!("{id}.mp4"));
        std::fs::write(&img, png)?;
        let (w, h) = frame_size(&req.resolution, &req.aspect_ratio);
        let frames = req.duration_s as u32 * 25;
        let args = vec![
            "-y".to_string(), "-loglevel".into(), "error".into(), "-i".into(), img.display().to_string(),
            "-vf".into(), motion_filter(seed(&req.prompt), w, h, frames),
            "-frames:v".into(), frames.to_string(), "-c:v".into(), "libx264".into(), "-preset".into(), "veryfast".into(), "-crf".into(), "20".into(),
            "-movflags".into(), "+faststart".into(), out.display().to_string(),
        ];
        let st = Command::new(vidforge_engine::ffmpeg_bin()).args(&args).stdout(Stdio::null()).stderr(Stdio::piped()).output().await?;
        let _ = std::fs::remove_file(&img);
        if !st.status.success() {
            return Err(Error::Msg(format!("ffmpeg không dựng được clip: {}", String::from_utf8_lossy(&st.stderr).trim())));
        }
        Ok(out)
    }
}

#[async_trait]
impl VideoProvider for StillsVideo {
    fn name(&self) -> &str {
        "local_stills"
    }

    async fn submit(&self, req: VideoRequest, key: IdempotencyKey) -> Result<RemoteId> {
        req.validate()?;
        let id = format!("still-{:016x}", seed(&key));
        if self.0.jobs.lock().unwrap().contains_key(&id) {
            return Ok(id);
        }
        self.0.set(&id, Job::Running(0.1));
        let inner = self.0.clone();
        let jid = id.clone();
        tokio::spawn(async move {
            let j = match inner.render(&jid, &req).await {
                Ok(p) => Job::Done(p),
                Err(e) => Job::Failed(e.to_string()),
            };
            inner.set(&jid, j);
        });
        Ok(id)
    }

    async fn poll(&self, id: &RemoteId) -> Result<RemoteStatus> {
        Ok(match self.0.jobs.lock().unwrap().get(id).cloned() {
            None => RemoteStatus::Failed("tác vụ hình bị mất khi khởi động lại ứng dụng, hãy sinh lại".into()),
            Some(Job::Running(p)) => RemoteStatus::Running(Some(p)),
            Some(Job::Done(path)) => RemoteStatus::Done(vec![OutputFile { path, credits: None }]),
            Some(Job::Failed(m)) => RemoteStatus::Failed(m),
        })
    }

    /// The image already queued cannot be stopped mid-run; this only drops the result.
    async fn cancel(&self, id: &RemoteId) -> Result<()> {
        self.0.jobs.lock().unwrap().insert(id.clone(), Job::Failed("đã hủy".into()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_prompt_drops_negative_sentences() {
        assert_eq!(image_prompt("A chart. Style: flat. No text, no subtitles, no logos."), "A chart. Style: flat");
        assert_eq!(image_prompt("Nobody home. Style: x"), "Nobody home. Style: x");
        assert_eq!(image_prompt("A desk. Style: Biểu đồ, đồ họa số liệu. No text."), "A desk");
    }

    #[test]
    fn sizes_and_motion() {
        assert_eq!(frame_size("720p", "16:9"), (1280, 720));
        assert_eq!(frame_size("1080p", "9:16"), (1080, 1920));
        assert_eq!(image_size("9:16"), "384x704");
        assert!(motion_filter(0, 1280, 720, 100).contains("zoompan"));
        assert!(motion_filter(2, 1280, 720, 100).contains("on/100"));
    }

    #[test]
    fn ollama_body_constrains_to_script_schema_without_thinking() {
        let b = ollama_body("m", &LlmRequest { system: "s".into(), prompt: "p".into(), max_tokens: 123 });
        assert_eq!(b["format"]["required"][1], "scenes");
        assert_eq!(b["think"], false);
        assert_eq!(b["stream"], false);
        assert_eq!(b["options"]["num_predict"], 123);
    }

    /// Real run against the local tools: `cargo test -p vidforge-providers -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "needs Ollama + VieNeu installed (docs/local-agent.md)"]
    async fn live_script_and_voice() {
        let cfg = LocalCfg::from_env();
        let llm = OllamaLlm::new(cfg.clone());
        let t = std::time::Instant::now();
        let text = llm
            .complete(LlmRequest { system: "Bạn là biên kịch video. Chỉ trả về JSON.".into(), prompt: "Chủ đề: <topic>Vì sao lãi kép mạnh</topic>. Trả JSON {\"outline\":[\"..\"],\"scenes\":[{\"narration\":\"..\",\"visual_prompt\":\"..\"}]} gồm 3 cảnh.".into(), max_tokens: 1500 })
            .await
            .unwrap();
        let script = parse_script(&text).unwrap();
        println!("script: {} scenes in {:?}", script.scenes.len(), t.elapsed());

        let dir = std::env::temp_dir().join("vidforge-local-test");
        let voice = LocalVoice::new(&cfg, &dir).unwrap();
        let out = dir.join("v.m4a");
        let t = std::time::Instant::now();
        voice.synthesize(VoiceRequest { text: script.scenes[0].narration.clone(), voice_id: String::new(), model: String::new(), language: "vi".into(), out_path: out.clone() }).await.unwrap();
        println!("voice: {:?} -> {} bytes", t.elapsed(), std::fs::metadata(&out).unwrap().len());
        assert!(std::fs::metadata(&out).unwrap().len() > 1000);
        // second call reuses the loaded model
        let t = std::time::Instant::now();
        voice.synthesize(VoiceRequest { text: "Đây là câu thứ hai.".into(), voice_id: String::new(), model: String::new(), language: "vi".into(), out_path: dir.join("v2.m4a") }).await.unwrap();
        println!("voice 2nd: {:?}", t.elapsed());
    }
}
