//! Job runner: picks queued jobs, runs them with a per-provider concurrency limit, and turns their
//! outputs into assets. Independent of Tauri except for the `emit` callback.
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;
use tokio::task::AbortHandle;
use vidforge_core::{media_dir, workspace::WorkspaceCfg, Job, Store};
use vidforge_providers::{parse_script, LlmRequest, Providers, RemoteStatus, VideoRequest, VoiceRequest};

/// Concurrent jobs per provider (design: default 2).
pub const PROVIDER_LIMIT: usize = 2;

#[derive(Debug)]
pub struct AppError(pub String);
impl<E: std::fmt::Display> From<E> for AppError {
    fn from(e: E) -> Self {
        AppError(e.to_string())
    }
}
impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}
pub type R<T> = Result<T, AppError>;

pub fn err<T>(msg: impl Into<String>) -> R<T> {
    Err(AppError(msg.into()))
}

pub type Emit = Box<dyn Fn(&str, Value) + Send + Sync>;

pub struct App {
    pub store: Store,
    pub data_dir: PathBuf,
    pub workspaces: std::sync::RwLock<Vec<WorkspaceCfg>>,
    pub providers: Providers,
    pub running: Mutex<HashMap<String, (String, AbortHandle)>>,
    pub notify: Notify,
    pub emit: Emit,
}

impl App {
    /// Snapshot of a workspace config (it can be edited while the app runs).
    pub fn workspace(&self, slug: &str) -> R<WorkspaceCfg> {
        self.workspaces.read().unwrap().iter().find(|w| w.slug == slug).cloned().ok_or_else(|| AppError(format!("không có không gian {slug}")))
    }

    pub fn media(&self, project_id: &str) -> R<PathBuf> {
        let d = media_dir(&self.data_dir, project_id);
        std::fs::create_dir_all(&d)?;
        Ok(d)
    }

    pub fn provider_for(&self, kind: &str) -> String {
        match kind {
            "script" => self.providers.llm.name().into(),
            "voice" => self.providers.voice.name().into(),
            "video" => self.providers.video.name().into(),
            _ => "ffmpeg".into(),
        }
    }

    pub async fn emit_job(&self, id: &str) {
        if let Ok(j) = self.store.job(id).await {
            (self.emit)("job-updated", serde_json::to_value(&j).unwrap());
        }
    }

    pub fn project_changed(&self, project_id: &str, part: &str) {
        (self.emit)("project-changed", json!({ "project_id": project_id, "part": part }));
    }

    /// Queue a job and wake the runner.
    pub async fn enqueue(&self, project_id: &str, scene_id: Option<&str>, kind: &str, request: Value) -> R<Job> {
        let j = self.store.enqueue(project_id, scene_id, kind, &self.provider_for(kind), &request.to_string()).await?;
        self.emit_job(&j.id).await;
        self.notify.notify_one();
        Ok(j)
    }

    pub async fn cancel(&self, id: &str) -> R<()> {
        let job = self.store.job(id).await?;
        let handle = self.running.lock().unwrap().remove(id);
        if let Some((_, h)) = handle {
            h.abort(); // drops the future: ffmpeg children are killed (kill_on_drop)
        }
        if job.kind == "video" {
            if let Some(r) = &job.remote_id {
                self.providers.video.cancel(r).await?;
                self.store.append_log(id, "Higgsfield không có lệnh hủy: job phía nhà cung cấp vẫn chạy và vẫn tính credit.").await?;
            }
        }
        self.store.cancel_job(id).await?;
        self.emit_job(id).await;
        self.notify.notify_one();
        Ok(())
    }
}

/// On startup: resume what can be resumed without paying twice.
pub async fn recover(app: &App) -> R<()> {
    for j in app.store.interrupted().await? {
        match (j.kind.as_str(), &j.remote_id) {
            ("video", Some(r)) => {
                app.store.append_log(&j.id, &format!("Mở lại ứng dụng: hỏi lại trạng thái {r}, không gửi mới.")).await?;
                app.store.requeue(&j.id).await?;
            }
            ("proxy" | "export", _) => app.store.requeue(&j.id).await?, // local, free to redo
            _ => {
                app.store
                    .finish_job(&j.id, "failed", None, Some("Bị ngắt khi tắt ứng dụng và chưa có remote_id; không tự gửi lại để tránh trừ credit hai lần. Bấm thử lại nếu muốn chạy lại."))
                    .await?
            }
        }
    }
    Ok(())
}

pub async fn run_loop(app: Arc<App>) {
    loop {
        if let Err(e) = dispatch(&app).await {
            eprintln!("dispatch: {}", e.0);
        }
        tokio::select! {
            _ = app.notify.notified() => {}
            _ = tokio::time::sleep(std::time::Duration::from_secs(2)) => {}
        }
    }
}

async fn dispatch(app: &Arc<App>) -> R<()> {
    for job in app.store.queued().await? {
        let busy = app.running.lock().unwrap().values().filter(|(p, _)| *p == job.provider).count();
        if busy >= PROVIDER_LIMIT || !app.store.start_job(&job.id).await? {
            continue;
        }
        let a = app.clone();
        let id = job.id.clone();
        let provider = job.provider.clone();
        // hold the lock across spawn so the task cannot remove its entry before it is inserted
        let mut running = app.running.lock().unwrap();
        let h = tokio::spawn(async move {
            a.emit_job(&job.id).await;
            let res = execute(&a, &job).await;
            let (status, result, error) = match res {
                Ok(v) => ("succeeded", Some(v.to_string()), None),
                Err(e) => ("failed", None, Some(e.0)),
            };
            let _ = a.store.finish_job(&job.id, status, result.as_deref(), error.as_deref()).await;
            a.running.lock().unwrap().remove(&job.id);
            a.emit_job(&job.id).await;
            a.project_changed(&job.project_id, &job.kind);
            a.notify.notify_one();
        });
        running.insert(id, (provider, h.abort_handle()));
    }
    Ok(())
}

/// Progress callback for sync ffmpeg code: writes at most every 2%.
fn progress_fn(app: &Arc<App>, job: &Job) -> impl FnMut(f64) + use<> {
    let (a, id, pid, kind) = (app.clone(), job.id.clone(), job.project_id.clone(), job.kind.clone());
    let mut last = -1.0;
    move |p| {
        if p - last < 0.02 && p < 1.0 {
            return;
        }
        last = p;
        let (a, id, pid, kind) = (a.clone(), id.clone(), pid.clone(), kind.clone());
        tokio::spawn(async move {
            let _ = a.store.set_progress(&id, Some(p)).await;
            a.emit_job(&id).await;
            if kind == "export" {
                (a.emit)("export-progress", json!({ "project_id": pid, "progress": p }));
            }
        });
    }
}

fn meta(probe: &vidforge_engine::Probe, extra: Value) -> String {
    let mut v = serde_json::to_value(probe).unwrap();
    if let (Some(o), Value::Object(e)) = (v.as_object_mut(), extra) {
        o.extend(e);
    }
    v.to_string()
}

async fn execute(app: &Arc<App>, job: &Job) -> R<Value> {
    let store = &app.store;
    let pid = job.project_id.as_str();
    let req: Value = serde_json::from_str(&job.request_json)?;
    match job.kind.as_str() {
        "script" => {
            let mut p = store.project(pid).await?;
            let ws = app.workspace(&p.workspace_id)?;
            let mut prompt = ws.script_prompt(&p.topic)?;
            // the local image model cannot draw text, charts or diagrams (it scribbles letters): ask for concrete objects instead
            if app.providers.mode == "local" {
                prompt.push_str("

Lưu ý: hình do mô hình ảnh nhỏ vẽ nên không viết được chữ. Mỗi visual_prompt PHẢI viết bằng TIẾNG ANH (không dùng tiếng Việt) và mô tả MỘT cảnh vật thể cụ thể, ẩn dụ trực quan, ví dụ: \"a tree growing from a stack of gold coins\", \"an hourglass with coins falling inside\", \"a person standing before a calm horizon at sunrise\". Tuyệt đối không biểu đồ, bảng, sơ đồ, biển báo, chữ hay số.");
            }
            let target = match job.scene_id.as_deref() {
                Some(id) => Some(store.scene(id).await?),
                None => None,
            };
            if let Some(sc) = &target {
                prompt.push_str(&format!(
                    "

Chỉ viết lại cảnh {} (giữ ý, viết hay hơn). Lời đọc hiện tại: <narration>{}</narration>. Trả về JSON có đúng 1 cảnh trong \"scenes\".",
                    sc.idx + 1, sc.narration
                ));
            }
            // small local models sometimes break the JSON shape: ask again up to 3 times
            let mut tries = 0;
            let script = loop {
                tries += 1;
                let text = app.providers.llm.complete(LlmRequest { system: "Bạn là biên kịch video. Chỉ trả về JSON.".into(), prompt: prompt.clone(), max_tokens: 4000 }).await?;
                store.append_log(&job.id, &text).await?;
                let local = app.providers.mode == "local";
                // the image model reads English only: Vietnamese visual prompts are rejected so the script is asked again
                let parsed = parse_script(&text).and_then(|s| {
                    if local && s.scenes.iter().any(|c| c.visual_prompt.chars().any(|ch| ch.is_alphabetic() && !ch.is_ascii())) {
                        Err(vidforge_providers::Error::Msg("visual_prompt phải bằng tiếng Anh".into()))
                    } else {
                        Ok(s)
                    }
                });
                match parsed {
                    Ok(s) => break s,
                    Err(e) if tries < 3 => store.append_log(&job.id, &format!("lần {tries} sai ({e}), thử lại")).await?,
                    Err(e) => return Err(e.into()),
                }
            };
            if let Some(sc) = target {
                let new = &script.scenes[0];
                let prompt = if new.visual_prompt.trim().is_empty() { &sc.visual_prompt } else { &new.visual_prompt };
                store.update_scene(&sc.id, &new.narration, prompt).await?;
                return Ok(json!({ "scene": sc.id }));
            }
            let scenes: Vec<(String, String)> = script.scenes.iter().map(|s| (s.narration.clone(), s.visual_prompt.clone())).collect();
            store.replace_scenes(pid, &scenes).await?;
            p.outline = script.outline.join("\n");
            store.update_project(&p).await?;
            Ok(json!({ "scenes": scenes.len() }))
        }
        "voice" => {
            let scene = store.scene(job.scene_id.as_deref().ok_or(AppError("thiếu cảnh".into()))?).await?;
            let p = store.project(pid).await?;
            let ws = app.workspace(&p.workspace_id)?;
            let v = store.next_version(pid, Some(&scene.id), "voice").await?;
            let out = app.media(pid)?.join(format!("voice_{:02}_v{v}.m4a", scene.idx + 1));
            let file = app.providers.voice
                .synthesize(VoiceRequest { text: scene.narration.clone(), voice_id: ws.voice.voice_id.clone(), model: ws.voice.model.clone(), language: ws.voice.language.clone(), out_path: out })
                .await?;
            let probe = vidforge_engine::probe(&file.path).await?;
            let a = store.add_asset(pid, Some(&scene.id), "voice", &file.path.display().to_string(), Some(&meta(&probe, json!({ "credits": file.credits })))).await?;
            store.set_scene_duration(&scene.id, probe.duration_ms).await?;
            Ok(json!({ "asset_id": a.id, "duration_ms": probe.duration_ms }))
        }
        "video" => {
            let vreq: VideoRequest = serde_json::from_value(req)?;
            let video = &app.providers.video;
            let remote = match &job.remote_id {
                Some(r) => r.clone(),
                None => {
                    let r = video.submit(vreq.clone(), job.idempotency_key.clone()).await?;
                    store.set_remote_id(&job.id, &r).await?; // saved right away so a crash never resubmits
                    store.append_log(&job.id, &format!("submit -> {r}")).await?;
                    r
                }
            };
            let files = loop {
                match video.poll(&remote).await? {
                    RemoteStatus::Queued => {}
                    RemoteStatus::Running(p) => {
                        store.set_progress(&job.id, p.map(|v| v as f64)).await?;
                        app.emit_job(&job.id).await;
                    }
                    RemoteStatus::Done(files) => break files,
                    // content blocks and other provider failures are final: no automatic retry
                    RemoteStatus::Failed(m) => return err(m),
                }
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            };
            let f = files.first().ok_or(AppError("nhà cung cấp không trả tệp".into()))?;
            let scene = store.scene(job.scene_id.as_deref().ok_or(AppError("thiếu cảnh".into()))?).await?;
            let v = store.next_version(pid, Some(&scene.id), "video").await?;
            let dst = app.media(pid)?.join(format!("shot{:02}_v{v}.mp4", scene.idx + 1));
            std::fs::copy(&f.path, &dst)?;
            let probe = vidforge_engine::probe(&dst).await?;
            let extra = json!({ "credits": f.credits, "prompt": vreq.prompt, "draft": vreq.draft, "resolution": vreq.resolution, "remote_id": remote });
            let a = store.add_asset(pid, Some(&scene.id), "video", &dst.display().to_string(), Some(&meta(&probe, extra))).await?;
            app.enqueue(pid, Some(&scene.id), "proxy", json!({ "asset_id": a.id })).await?;
            Ok(json!({ "asset_id": a.id, "credits": f.credits }))
        }
        "proxy" => {
            let src = store.asset(req["asset_id"].as_str().unwrap_or_default()).await?;
            let src_path = PathBuf::from(&src.path);
            let probe = vidforge_engine::probe(&src_path).await?;
            let stem = src_path.file_stem().unwrap_or_default().to_string_lossy().to_string();
            let dst = app.media(pid)?.join(format!("proxy_{stem}_{}.mp4", &src.id[..8]));
            vidforge_engine::make_proxy(&src_path, &dst, probe.duration_ms, progress_fn(app, job)).await?;
            let pp = vidforge_engine::probe(&dst).await?;
            let a = store.add_asset(pid, src.scene_id.as_deref(), "proxy", &dst.display().to_string(), Some(&meta(&pp, json!({ "source": src.id })))).await?;
            Ok(json!({ "asset_id": a.id }))
        }
        "export" => {
            let preview = req["preview"].as_bool().unwrap_or(false);
            let p = store.project(pid).await?;
            let clips = crate::timeline::export_clips(store, pid).await?;
            let hash = crate::timeline::clips_hash(&store.clips(pid).await?);
            if clips.is_empty() {
                return err("timeline trống: dựng timeline trước khi xuất");
            }
            let dir = app.data_dir.join(pid).join("exports");
            std::fs::create_dir_all(&dir)?;
            let v = store.next_version(pid, None, "export").await?;
            let out = dir.join(format!("{}_v{v}.mp4", if preview { "preview" } else { "export" }));
            let work = app.data_dir.join(pid).join("work").join(&job.id);
            vidforge_engine::export(&clips, &p.aspect_ratio, &out, &work, preview, progress_fn(app, job)).await?;
            let _ = std::fs::remove_dir_all(&work);
            let probe = vidforge_engine::probe(&out).await?;
            let a = store.add_asset(pid, None, "export", &out.display().to_string(), Some(&meta(&probe, json!({ "preview": preview, "clips_hash": hash })))).await?;
            (app.emit)("export-progress", json!({ "project_id": pid, "progress": 1.0 }));
            Ok(json!({ "asset_id": a.id, "path": out }))
        }
        k => err(format!("loại tác vụ lạ: {k}")),
    }
}
