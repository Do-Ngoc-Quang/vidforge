mod pipeline;
mod timeline;

use pipeline::{err, App, AppError, R};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{Emitter, Manager, State};
use vidforge_core::{workspace, Asset, Clip, Idea, Job, LibraryItem, Project, Scene, Store, Track};
use vidforge_providers::{estimate_credits, VideoMode, VideoRequest};

type S<'a> = State<'a, Arc<App>>;

#[derive(Serialize)]
struct Bundle {
    project: Project,
    checklist_items: Vec<String>,
    scenes: Vec<Scene>,
    assets: Vec<Asset>,
    tracks: Vec<Track>,
    clips: Vec<Clip>,
    jobs: Vec<Job>,
    status: timeline::Status,
}

fn on_path(bin: &str) -> bool {
    let finder = if cfg!(windows) { "where" } else { "which" };
    std::process::Command::new(finder).arg(bin).output().map(|o| o.status.success()).unwrap_or(false)
}

#[tauri::command]
fn providers_check(app: S<'_>) -> Value {
    let mode = app.providers.mode.as_str();
    let key = |k: &str| match std::env::var(k) {
        _ if mode != "live" => format!("không cần ({mode})"),
        Ok(v) if v.starts_with("demo-") => "demo".into(),
        Ok(v) if !v.is_empty() => "set".into(),
        _ => "missing".into(),
    };
    // local mode: are the tools where the config says
    let local = app.providers.local.as_ref().map(|c| {
        let found = |p: &Path| p.exists() || on_path(&p.to_string_lossy());
        json!({ "ollama_ok": found(&c.ollama_exe), "model": c.llm_model, "tts_ok": c.tts_python.exists(), "sd_ok": c.sd_exe.exists() && c.sd_model.exists(), "sd": c.sd_exe, "ollama": c.ollama_exe, "tts_python": c.tts_python })
    });
    json!({
        "mode": mode,
        "warning": app.providers.warning,
        "data_dir": app.data_dir,
        "ffmpeg": on_path(&vidforge_engine::ffmpeg_bin()),
        "ffprobe": on_path(&vidforge_engine::ffprobe_bin()),
        // only checks the binary exists; demo and local never call it
        "higgsfield_cli": on_path("higgsfield"),
        "elevenlabs_key": key("ELEVENLABS_API_KEY"),
        "anthropic_key": key("ANTHROPIC_API_KEY"),
        "local": local,
        "providers": [app.providers.llm.name(), app.providers.voice.name(), app.providers.video.name()],
    })
}

#[tauri::command]
fn workspace_list(app: S<'_>) -> Vec<workspace::WorkspaceCfg> {
    app.workspaces.read().unwrap().clone()
}

#[tauri::command]
fn workspace_template(app: S<'_>, slug: String) -> R<String> {
    Ok(app.workspace(&slug)?.template_text()?)
}

/// Save edited settings to `workspace.toml` + the prompt template. Slug, folder and template path stay.
#[tauri::command]
async fn workspace_save(app: S<'_>, cfg: workspace::WorkspaceCfg, template: String) -> R<workspace::WorkspaceCfg> {
    save_workspace(&app, cfg, &template).await
}

async fn save_workspace(app: &App, cfg: workspace::WorkspaceCfg, template: &str) -> R<workspace::WorkspaceCfg> {
    let old = app.workspace(&cfg.slug)?;
    let ws = workspace::WorkspaceCfg { dir: old.dir.clone(), script: old.script.clone(), ..cfg };
    ws.save(template)?;
    app.store.sync_workspace(&ws.slug, &ws.name).await?;
    if ws.checklist.items.len() != old.checklist.items.len() {
        app.store.resize_checklists(&ws.slug, ws.checklist.items.len()).await?;
    }
    if let Some(w) = app.workspaces.write().unwrap().iter_mut().find(|w| w.slug == ws.slug) {
        *w = ws.clone();
    }
    (app.emit)("workspaces-changed", json!(ws.slug));
    Ok(ws)
}

/// Copy a style reference image into `<workspace>/refs/` and list it in the config.
#[tauri::command]
async fn workspace_add_reference(app: S<'_>, slug: String, path: String) -> R<workspace::WorkspaceCfg> {
    let mut ws = app.workspace(&slug)?;
    let src = PathBuf::from(&path);
    let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !["png", "jpg", "jpeg", "webp"].contains(&ext.as_str()) {
        return err("ảnh tham chiếu phải là png, jpg hoặc webp");
    }
    let rel = format!("refs/{}.{ext}", &uuid::Uuid::new_v4().to_string()[..8]);
    std::fs::create_dir_all(ws.dir.join("refs"))?;
    std::fs::copy(&src, ws.dir.join(&rel))?;
    ws.style.references.push(rel);
    let template = ws.template_text()?;
    save_workspace(&app, ws, &template).await
}

/// Speak a sample with the given voice settings (mock in demo) and return the file path.
#[tauri::command]
async fn voice_test(app: S<'_>, slug: String, voice: workspace::Voice, text: String) -> R<String> {
    app.workspace(&slug)?;
    let out = app.data_dir.join("tmp").join(format!("voice_test_{slug}_{}.m4a", &uuid::Uuid::new_v4().to_string()[..6]));
    let file = app.providers.voice
        .synthesize(vidforge_providers::VoiceRequest { text, voice_id: voice.voice_id, model: voice.model, language: voice.language, out_path: out })
        .await?;
    Ok(file.path.display().to_string())
}

const LIBRARY_KINDS: [&str; 4] = ["intro", "outro", "music", "shot"];

#[tauri::command]
async fn library_list(app: S<'_>, workspace: String) -> R<Vec<LibraryItem>> {
    Ok(app.store.library(&workspace).await?)
}

/// Copy a file into the workspace library (`<data>/library/<slug>/`).
#[tauri::command]
async fn library_import(app: S<'_>, workspace: String, kind: String, path: String) -> R<LibraryItem> {
    app.workspace(&workspace)?;
    if !LIBRARY_KINDS.contains(&kind.as_str()) {
        return err("loại thư viện không hợp lệ");
    }
    let src = PathBuf::from(&path);
    let probe = vidforge_engine::probe(&src).await.map_err(|e| AppError(format!("không đọc được tệp: {e}")))?;
    if kind == "music" && !probe.has_audio || kind != "music" && !probe.has_video {
        return err(if kind == "music" { "tệp không có âm thanh" } else { "tệp không có hình" });
    }
    let name = src.file_name().ok_or(AppError("đường dẫn sai".into()))?.to_string_lossy().to_string();
    let dir = app.data_dir.join("library").join(&workspace);
    std::fs::create_dir_all(&dir)?;
    let dst = dir.join(format!("{}_{name}", &uuid::Uuid::new_v4().to_string()[..8]));
    std::fs::copy(&src, &dst)?;
    let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(name);
    Ok(app.store.add_library_item(&workspace, &kind, &stem, &dst.display().to_string(), Some(probe.duration_ms as i64)).await?)
}

#[tauri::command]
async fn library_delete(app: S<'_>, id: String) -> R<()> {
    let item = app.store.library_item(&id).await?;
    app.store.delete_library_item(&id).await?;
    // projects that used it hold their own copy
    let _ = std::fs::remove_file(&item.path);
    Ok(())
}

/// Copy a library item into a project as an imported asset.
#[tauri::command]
async fn library_use(app: S<'_>, project_id: String, id: String) -> R<Asset> {
    library_asset(&app, &project_id, &id).await
}

/// Project copy of a library item: reused if already imported, else imported now.
async fn library_asset(app: &App, project_id: &str, id: &str) -> R<Asset> {
    let item = app.store.library_item(id).await?;
    let existing = app.store.assets(project_id).await?.into_iter().find(|a| {
        a.meta_json.as_deref().and_then(|m| serde_json::from_str::<Value>(m).ok()).is_some_and(|m| m["library_id"] == id)
    });
    match existing {
        Some(a) => Ok(a),
        None => import_file(app, project_id, &item.path, if item.kind == "music" { "music" } else { "video" }, Some(id)).await,
    }
}

#[derive(Serialize)]
struct ProjectCard {
    #[serde(flatten)]
    project: Project,
    /// Proxy (else original) of the first scene's latest shot, used as a thumbnail.
    thumb: Option<String>,
    scenes: usize,
    voiced: usize,
    shot: usize,
    blockers: usize,
    /// credits spent on the project's generated assets (estimate, from asset meta)
    credits: f64,
}

#[tauri::command]
async fn project_list(app: S<'_>, include_archived: Option<bool>) -> R<Vec<ProjectCard>> {
    let mut out = Vec::new();
    // shortcut: status per project is a few queries each, fine for tens of projects
    for p in app.store.projects().await?.into_iter().filter(|p| include_archived.unwrap_or(false) || !p.archived) {
        let st = timeline::status(&app.store, &p.id).await?;
        let assets = app.store.assets(&p.id).await?;
        let credits: f64 = assets.iter().filter_map(|a| a.meta_json.as_deref().and_then(|m| serde_json::from_str::<Value>(m).ok()).and_then(|m| m["credits"].as_f64())).sum();
        let first = app.store.scenes(&p.id).await?.into_iter().next();
        let shot = first.and_then(|sc| assets.iter().filter(|a| a.scene_id.as_deref() == Some(&sc.id) && a.kind == "video").max_by_key(|a| a.version).cloned());
        let thumb = shot.map(|v| {
            assets.iter().find(|a| a.kind == "proxy" && a.meta_json.as_deref().is_some_and(|m| m.contains(&v.id))).map(|a| a.path.clone()).unwrap_or(v.path)
        });
        out.push(ProjectCard { thumb, scenes: st.scenes, voiced: st.voiced, shot: st.shot, blockers: st.blockers.len(), credits, project: p });
    }
    Ok(out)
}

/// Open YouTube Studio in the default browser. Only that site, so the UI cannot launch arbitrary URLs.
#[tauri::command]
fn open_studio() -> R<()> {
    let url = "https://studio.youtube.com";
    #[cfg(windows)]
    let r = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    r.map(|_| ()).map_err(|e| AppError(format!("không mở được trình duyệt: {e}")))
}

#[tauri::command]
async fn project_archive(app: S<'_>, id: String, archived: bool) -> R<()> {
    app.store.set_archived(&id, archived).await?;
    app.project_changed(&id, "project");
    Ok(())
}

#[tauri::command]
async fn project_duplicate(app: S<'_>, id: String) -> R<Project> {
    let src = app.store.project(&id).await?;
    let p = app.store.duplicate_project(&id, &format!("{} (bản sao)", src.title)).await?;
    app.media(&p.id)?;
    app.project_changed(&p.id, "project");
    Ok(p)
}

#[tauri::command]
async fn project_publish(app: S<'_>, id: String, published: bool, url: Option<String>) -> R<()> {
    let url = url.unwrap_or_default();
    let url = url.trim();
    if published {
        if !app.store.project(&id).await?.ready {
            return err("chỉ đánh dấu đã đăng khi dự án đã sẵn sàng");
        }
        if !url.is_empty() && !url.starts_with("https://") {
            return err("liên kết phải bắt đầu bằng https://");
        }
    }
    app.store.set_published(&id, published, url).await?;
    app.project_changed(&id, "project");
    Ok(())
}

#[tauri::command]
async fn idea_list(app: S<'_>, workspace: String) -> R<Vec<Idea>> {
    Ok(app.store.ideas(&workspace).await?)
}

#[tauri::command]
async fn idea_add(app: S<'_>, workspace: String, title: String, note: String) -> R<Idea> {
    app.workspace(&workspace)?;
    if title.trim().is_empty() {
        return err("cần tiêu đề ý tưởng");
    }
    Ok(app.store.add_idea(&workspace, title.trim(), note.trim()).await?)
}

#[tauri::command]
async fn idea_delete(app: S<'_>, id: String) -> R<()> {
    Ok(app.store.delete_idea(&id).await?)
}

#[tauri::command]
async fn idea_start(app: S<'_>, id: String, workspace: String, write_script: Option<bool>) -> R<Project> {
    let ws = app.workspace(&workspace)?;
    let p = app.store.idea_to_project(&id, &ws.aspect_ratio, ws.checklist.items.len()).await?;
    app.media(&p.id)?;
    if write_script.unwrap_or(false) {
        app.enqueue(&p.id, None, "script", json!({ "topic": p.topic })).await?;
    }
    app.project_changed(&p.id, "project");
    Ok(p)
}

#[tauri::command]
async fn scene_reorder(app: S<'_>, project_id: String, ids: Vec<String>) -> R<()> {
    app.store.reorder_scenes(&project_id, &ids).await?;
    app.project_changed(&project_id, "scenes");
    Ok(())
}

#[tauri::command]
async fn scene_rewrite(app: S<'_>, scene_id: String) -> R<Job> {
    let sc = app.store.scene(&scene_id).await?;
    let p = app.store.project(&sc.project_id).await?;
    app.enqueue(&p.id, Some(&sc.id), "script", json!({ "topic": p.topic, "rewrite_scene": sc.idx })).await
}

#[tauri::command]
async fn project_create(app: S<'_>, workspace: String, title: String, topic: String, aspect_ratio: Option<String>) -> R<Project> {
    let ws = app.workspace(&workspace)?;
    if title.trim().is_empty() {
        return err("cần tên dự án");
    }
    let aspect = aspect_ratio.unwrap_or_else(|| ws.aspect_ratio.clone());
    if !["16:9", "9:16"].contains(&aspect.as_str()) {
        return err("tỷ lệ chỉ nhận 16:9 hoặc 9:16");
    }
    let p = app.store.create_project(&ws.slug, title.trim(), topic.trim(), &aspect, ws.checklist.items.len()).await?;
    app.media(&p.id)?;
    Ok(p)
}

#[tauri::command]
async fn project_open(app: S<'_>, id: String) -> R<Bundle> {
    let s = &app.store;
    let project = s.project(&id).await?;
    let checklist_items = app.workspace(&project.workspace_id).map(|w| w.checklist.items.clone()).unwrap_or_default();
    Ok(Bundle {
        checklist_items,
        scenes: s.scenes(&id).await?,
        assets: s.assets(&id).await?,
        tracks: s.tracks(&id).await?,
        clips: s.clips(&id).await?,
        jobs: s.jobs(Some(&id)).await?,
        status: timeline::status(s, &id).await?,
        project,
    })
}

#[tauri::command]
async fn project_update(app: S<'_>, project: Project) -> R<()> {
    let ws = app.workspace(&project.workspace_id)?;
    let ticks: Vec<bool> = serde_json::from_str(&project.checklist_json)?;
    if ticks.len() != ws.checklist.items.len() {
        return err("danh sách kiểm tra không khớp không gian");
    }
    if project.ready && !ticks.iter().all(|t| *t) {
        return err("phải tick hết danh sách kiểm tra trước khi đánh dấu sẵn sàng đăng");
    }
    if project.ready {
        let st = timeline::status(&app.store, &project.id).await?;
        if !st.blockers.is_empty() {
            return err(format!("chưa sẵn sàng: {}", st.blockers.join("; ")));
        }
    }
    if !["16:9", "9:16"].contains(&project.aspect_ratio.as_str()) {
        return err("tỷ lệ chỉ nhận 16:9 hoặc 9:16");
    }
    app.store.update_project(&project).await?;
    app.project_changed(&project.id, "project");
    Ok(())
}

#[tauri::command]
async fn script_generate(app: S<'_>, project_id: String) -> R<Job> {
    let p = app.store.project(&project_id).await?;
    if p.topic.trim().is_empty() {
        return err("nhập chủ đề trước");
    }
    app.enqueue(&project_id, None, "script", json!({ "topic": p.topic })).await
}

#[tauri::command]
async fn scene_add(app: S<'_>, project_id: String) -> R<Scene> {
    Ok(app.store.add_scene(&project_id).await?)
}

#[tauri::command]
async fn scene_update(app: S<'_>, id: String, narration: String, visual_prompt: String) -> R<()> {
    Ok(app.store.update_scene(&id, &narration, &visual_prompt).await?)
}

#[tauri::command]
async fn scene_delete(app: S<'_>, id: String) -> R<()> {
    Ok(app.store.delete_scene(&id).await?)
}

#[tauri::command]
async fn voice_generate(app: S<'_>, scene_id: String) -> R<Job> {
    let sc = app.store.scene(&scene_id).await?;
    if sc.narration.trim().is_empty() {
        return err(format!("cảnh {} chưa có lời đọc", sc.idx + 1));
    }
    app.enqueue(&sc.project_id, Some(&sc.id), "voice", json!({ "text": sc.narration })).await
}

/// Scenes to (re)generate: all with content, or with `only_missing` those lacking a `kind` asset
/// and not already queued or running.
async fn targets(app: &App, project_id: &str, kind: &str, only_missing: bool) -> R<Vec<Scene>> {
    let scenes = app.store.scenes(project_id).await?;
    let assets = app.store.assets(project_id).await?;
    let jobs = app.store.jobs(Some(project_id)).await?;
    let asset_kind = if kind == "video" { "video" } else { "voice" };
    Ok(scenes
        .into_iter()
        .filter(|s| !(if kind == "video" { &s.visual_prompt } else { &s.narration }).trim().is_empty())
        .filter(|s| {
            !only_missing
                || !(assets.iter().any(|a| a.scene_id.as_deref() == Some(&s.id) && a.kind == asset_kind)
                    || jobs.iter().any(|j| j.scene_id.as_deref() == Some(&s.id) && j.kind == kind && (j.status == "queued" || j.status == "running")))
        })
        .collect())
}

#[tauri::command]
async fn voice_generate_all(app: S<'_>, project_id: String, only_missing: Option<bool>) -> R<Vec<Job>> {
    let mut out = Vec::new();
    for sc in targets(&app, &project_id, "voice", only_missing.unwrap_or(false)).await? {
        out.push(app.enqueue(&project_id, Some(&sc.id), "voice", json!({ "text": sc.narration })).await?);
    }
    Ok(out)
}

/// Seedance request for a scene: duration follows the voice (4–30 s), prompt adds the style bible.
async fn video_request(app: &App, sc: &Scene, draft: bool, resolution: &str) -> R<VideoRequest> {
    let p = app.store.project(&sc.project_id).await?;
    let ws = app.workspace(&p.workspace_id)?;
    let secs = sc.duration_ms.map(|ms| (ms + 999) / 1000).unwrap_or(5).clamp(4, 30) as u8;
    // style reference images keep the look consistent; they need omni_reference mode
    let refs: Vec<PathBuf> = ws.style.references.iter().map(|r| ws.dir.join(r)).filter(|p| p.is_file()).collect();
    let req = VideoRequest {
        prompt: format!("{}. Style: {}. {}", sc.visual_prompt.trim(), ws.style.visual, ws.style.negative),
        duration_s: if draft { 4 } else { secs },
        resolution: resolution.into(),
        aspect_ratio: p.aspect_ratio.clone(),
        mode: if refs.is_empty() { VideoMode::T2v } else { VideoMode::OmniReference },
        reference_images: refs,
        generate_audio: false,
        draft,
    };
    req.validate()?;
    Ok(req)
}

#[tauri::command]
async fn shot_estimate(app: S<'_>, project_id: String, draft: bool, resolution: String, only_missing: Option<bool>) -> R<Value> {
    let scenes = targets(&app, &project_id, "video", only_missing.unwrap_or(false)).await?;
    let mut credits = 0.0;
    for sc in &scenes {
        let r = video_request(&app, sc, draft, &resolution).await?;
        // local images cost nothing
        if app.providers.mode != "local" {
            credits += estimate_credits(&r);
        }
    }
    let count = scenes.len();
    let no_voice = scenes.iter().filter(|s| s.duration_ms.is_none()).count();
    Ok(json!({ "count": count, "credits": credits, "no_voice": no_voice, "note": if app.providers.mode == "local" { "tạo hình trên máy bằng Stable Diffusion, miễn phí; mỗi ảnh khoảng 10 giây" } else { "ước tính theo bảng giá generate cost đã ghi trong TODO, demo không trừ credit" } }))
}

#[tauri::command]
async fn shot_generate(app: S<'_>, scene_id: String, draft: bool, resolution: String) -> R<Job> {
    let sc = app.store.scene(&scene_id).await?;
    if sc.visual_prompt.trim().is_empty() {
        return err(format!("cảnh {} chưa có mô tả hình ảnh", sc.idx + 1));
    }
    let req = video_request(&app, &sc, draft, &resolution).await?;
    app.enqueue(&sc.project_id, Some(&sc.id), "video", serde_json::to_value(req)?).await
}

#[tauri::command]
async fn shots_generate_all(app: S<'_>, project_id: String, draft: bool, resolution: String, only_missing: Option<bool>) -> R<Vec<Job>> {
    let mut out = Vec::new();
    for sc in targets(&app, &project_id, "video", only_missing.unwrap_or(false)).await? {
        let req = video_request(&app, &sc, draft, &resolution).await?;
        out.push(app.enqueue(&project_id, Some(&sc.id), "video", serde_json::to_value(req)?).await?);
    }
    Ok(out)
}

/// Copy a user file (screen recording, music) into the project and probe it.
#[tauri::command]
async fn asset_import(app: S<'_>, project_id: String, path: String, kind: String) -> R<Asset> {
    import_file(&app, &project_id, &path, &kind, None).await
}

async fn import_file(app: &App, project_id: &str, path: &str, kind: &str, library_id: Option<&str>) -> R<Asset> {
    if !["video", "music"].contains(&kind) {
        return err("chỉ nhập được video hoặc nhạc");
    }
    let src = PathBuf::from(path);
    let probe = vidforge_engine::probe(&src).await.map_err(|e| AppError(format!("không đọc được tệp: {e}")))?;
    if kind == "video" && !probe.has_video || kind == "music" && !probe.has_audio {
        return err("tệp không có luồng phù hợp");
    }
    let name = src.file_name().ok_or(AppError("đường dẫn sai".into()))?.to_string_lossy().to_string();
    let dst = app.media(project_id)?.join(format!("import_{}_{name}", &uuid::Uuid::new_v4().to_string()[..8]));
    std::fs::copy(&src, &dst)?;
    let meta = json!({ "duration_ms": probe.duration_ms, "width": probe.width, "height": probe.height, "has_video": probe.has_video, "has_audio": probe.has_audio, "original": path, "library_id": library_id });
    let a = app.store.add_asset(project_id, None, kind, &dst.display().to_string(), Some(&meta.to_string())).await?;
    if kind == "video" {
        app.enqueue(project_id, None, "proxy", json!({ "asset_id": a.id })).await?;
    }
    app.project_changed(project_id, "assets");
    Ok(a)
}

#[tauri::command]
async fn asset_waveform(app: S<'_>, asset_id: String) -> R<Vec<f32>> {
    let a = app.store.asset(&asset_id).await?;
    Ok(vidforge_engine::waveform(Path::new(&a.path), 100).await?)
}

#[tauri::command]
async fn job_list(app: S<'_>, project_id: Option<String>) -> R<Vec<Job>> {
    Ok(app.store.jobs(project_id.as_deref()).await?)
}

#[tauri::command]
async fn job_cancel(app: S<'_>, id: String) -> R<()> {
    app.cancel(&id).await
}

#[tauri::command]
async fn job_retry(app: S<'_>, id: String) -> R<()> {
    app.store.retry_job(&id).await?;
    app.emit_job(&id).await;
    app.notify.notify_one();
    Ok(())
}

/// Library item ids to place around the scenes; `None`/empty = leave out.
#[derive(serde::Deserialize, Default)]
struct BuildExtras {
    intro: Option<String>,
    outro: Option<String>,
    music: Option<String>,
}

#[tauri::command]
async fn timeline_build(app: S<'_>, project_id: String, subtitles: bool, extras: Option<BuildExtras>) -> R<()> {
    let p = app.store.project(&project_id).await?;
    // no choice given: the newest intro, outro and music of the workspace library
    let extras = match extras {
        Some(e) => e,
        None => {
            let lib = app.store.library(&p.workspace_id).await?;
            let newest = |k: &str| lib.iter().find(|i| i.kind == k).map(|i| i.id.clone());
            BuildExtras { intro: newest("intro"), outro: newest("outro"), music: newest("music") }
        }
    };
    let mut ex = timeline::Extras::default();
    for (id, slot) in [(extras.intro, &mut ex.intro), (extras.outro, &mut ex.outro), (extras.music, &mut ex.music)] {
        if let Some(id) = id.filter(|i| !i.is_empty()) {
            *slot = Some(library_asset(&app, &project_id, &id).await?);
        }
    }
    timeline::build(&app.store, &project_id, subtitles, &ex).await?;
    app.project_changed(&project_id, "timeline");
    Ok(())
}

#[tauri::command]
async fn timeline_sync(app: S<'_>, project_id: String) -> R<usize> {
    let n = timeline::sync(&app.store, &project_id).await?;
    app.project_changed(&project_id, "timeline");
    Ok(n)
}

#[tauri::command]
async fn job_clear(app: S<'_>, project_id: String) -> R<u64> {
    let n = app.store.clear_succeeded_jobs(&project_id).await?;
    app.project_changed(&project_id, "jobs");
    Ok(n)
}

#[tauri::command]
async fn job_clear_failed(app: S<'_>, project_id: String) -> R<u64> {
    let n = app.store.clear_failed_jobs(&project_id).await?;
    app.project_changed(&project_id, "jobs");
    Ok(n)
}

#[tauri::command]
async fn timeline_apply(app: S<'_>, project_id: String, op: timeline::TimelineOp) -> R<()> {
    timeline::apply(&app.store, &project_id, op).await?;
    app.project_changed(&project_id, "timeline");
    Ok(())
}

#[tauri::command]
async fn timeline_undo(app: S<'_>, project_id: String) -> R<bool> {
    let done = app.store.undo_redo(&project_id, false).await?;
    app.project_changed(&project_id, "timeline");
    Ok(done)
}

#[tauri::command]
async fn timeline_redo(app: S<'_>, project_id: String) -> R<bool> {
    let done = app.store.undo_redo(&project_id, true).await?;
    app.project_changed(&project_id, "timeline");
    Ok(done)
}

#[tauri::command]
async fn export_start(app: S<'_>, project_id: String, preview: bool) -> R<Job> {
    app.enqueue(&project_id, None, "export", json!({ "preview": preview })).await
}

/// `VIDFORGE_WORKSPACES_DIR`, else the first `workspaces/` folder above the working dir or the exe.
fn find_workspaces() -> Option<PathBuf> {
    if let Ok(d) = std::env::var("VIDFORGE_WORKSPACES_DIR") {
        return Some(PathBuf::from(d));
    }
    let starts = [std::env::current_dir().ok(), std::env::current_exe().ok()];
    starts.into_iter().flatten().flat_map(|p| p.ancestors().map(Path::to_path_buf).collect::<Vec<_>>()).map(|p| p.join("workspaces")).find(|p| p.is_dir())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(tauri_plugin_log::Builder::default().level(log::LevelFilter::Info).build())?;
            }
            // absolute VIDFORGE_DATA_DIR wins; a relative one would land inside src-tauri and retrigger dev rebuilds
            let data_dir = std::env::var("VIDFORGE_DATA_DIR").ok().map(PathBuf::from).filter(|p| p.is_absolute())
                .unwrap_or(app.path().app_data_dir()?.join("projects"));
            std::fs::create_dir_all(&data_dir)?;
            app.asset_protocol_scope().allow_directory(&data_dir, true)?;
            let ws_dir = find_workspaces().ok_or("không tìm thấy thư mục workspaces/ (đặt VIDFORGE_WORKSPACES_DIR)")?;
            app.asset_protocol_scope().allow_directory(&ws_dir, true)?; // style reference images
            let workspaces = workspace::load_all(&ws_dir)?;
            let handle = app.handle().clone();
            let state = tauri::async_runtime::block_on(async {
                let store = Store::open(&data_dir.join("vidforge.db")).await?;
                for w in &workspaces {
                    store.sync_workspace(&w.slug, &w.name).await?;
                }
                let app = Arc::new(App {
                    store,
                    providers: vidforge_providers::from_env(&data_dir),
                    data_dir,
                    workspaces: workspaces.into(),
                    running: Default::default(),
                    notify: Default::default(),
                    emit: Box::new(move |ev, payload| {
                        let _ = handle.emit(ev, payload);
                    }),
                });
                pipeline::recover(&app).await.map_err(|e| e.0)?;
                Ok::<_, Box<dyn std::error::Error>>(app)
            })?;
            tauri::async_runtime::spawn(pipeline::run_loop(state.clone()));
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            providers_check, workspace_list, project_list, project_create, project_open, project_update,
            project_archive, open_studio, project_duplicate, project_publish, idea_list, idea_add, idea_delete, idea_start, workspace_template, workspace_save,
            workspace_add_reference, voice_test, library_list, library_import, library_delete, library_use, scene_reorder, scene_rewrite,
            script_generate, scene_add, scene_update, scene_delete, voice_generate, voice_generate_all,
            shot_estimate, shot_generate, shots_generate_all, asset_import, asset_waveform,
            job_list, job_cancel, job_retry, job_clear, job_clear_failed, timeline_build, timeline_sync, timeline_apply, timeline_undo, timeline_redo, export_start,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    //! End-to-end through the runner with mock providers and real ffmpeg.
    use super::*;
    use std::time::Duration;

    async fn wait(app: &App, id: &str) -> Job {
        for _ in 0..300 {
            let j = app.store.job(id).await.unwrap();
            if !["queued", "running"].contains(&j.status.as_str()) {
                return j;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("job {id} timed out");
    }

    /// Wait until no job is pending, including jobs queued by other jobs (video -> proxy).
    async fn wait_all(app: &App) {
        loop {
            let jobs = app.store.jobs(None).await.unwrap();
            if jobs.iter().all(|j| !["queued", "running"].contains(&j.status.as_str())) {
                for j in jobs {
                    assert_eq!(j.status, "succeeded", "{} {:?}", j.kind, j.error);
                }
                return;
            }
            for j in jobs {
                wait(app, &j.id).await;
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn topic_to_export() {
        let data_dir = std::env::temp_dir().join("vidforge-app-test");
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(&data_dir).unwrap();
        let workspaces = workspace::load_all(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../workspaces")).unwrap();
        let store = Store::open(&data_dir.join("t.db")).await.unwrap();
        for w in &workspaces {
            store.sync_workspace(&w.slug, &w.name).await.unwrap();
        }
        let mut providers = vidforge_providers::from_env(&data_dir);
        providers.video = Arc::new(vidforge_providers::MockVideoProvider { dir: data_dir.join("mock-remote"), seconds_per_job: 0.5 });
        let app = Arc::new(App { store, providers, data_dir, workspaces: workspaces.into(), running: Default::default(), notify: Default::default(), emit: Box::new(|_, _| {}) });
        tokio::spawn(pipeline::run_loop(app.clone()));

        let p = app.store.create_project("science-history", "Kim tự tháp", "Kim tự tháp Giza", "9:16", 3).await.unwrap();
        let j = app.enqueue(&p.id, None, "script", json!({})).await.unwrap();
        wait_all(&app).await;
        let scenes = app.store.scenes(&p.id).await.unwrap();
        assert_eq!(scenes.len(), 5);
        app.store.update_scene(&scenes[3].id, "sửa tay", "x").await.unwrap();
        app.enqueue(&p.id, Some(&scenes[1].id), "script", json!({})).await.unwrap();
        wait_all(&app).await;
        let after = app.store.scenes(&p.id).await.unwrap();
        assert_eq!((after.len(), after[3].narration.as_str()), (5, "sửa tay"));
        assert_eq!((&after[1].narration, &after[1].visual_prompt), (&scenes[1].narration, &scenes[1].visual_prompt)); // mock echoes the scene
        app.store.update_scene(&scenes[3].id, &scenes[3].narration, &scenes[3].visual_prompt).await.unwrap();
        let _ = j;

        for sc in scenes.iter().take(2) {
            app.enqueue(&p.id, Some(&sc.id), "voice", json!({})).await.unwrap();
        }
        wait_all(&app).await;
        for sc in app.store.scenes(&p.id).await.unwrap().iter().take(2) {
            assert!(sc.duration_ms.unwrap() >= 2000);
            let req = video_request(&app, sc, false, "720p").await.unwrap();
            app.enqueue(&p.id, Some(&sc.id), "video", serde_json::to_value(req).unwrap()).await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        wait_all(&app).await; // also waits for the proxy jobs queued by video jobs
        let assets = app.store.assets(&p.id).await.unwrap();
        assert_eq!(assets.iter().filter(|a| a.kind == "proxy").count(), 2);

        timeline::build(&app.store, &p.id, true, &Default::default()).await.unwrap();
        let clips = app.store.clips(&p.id).await.unwrap();
        assert_eq!(clips.len(), 2 + 2 + 5); // 2 shots, 2 voices, 5 subtitles
        let j = app.enqueue(&p.id, None, "export", json!({ "preview": true })).await.unwrap();
        let j = wait(&app, &j.id).await;
        assert_eq!(j.status, "succeeded", "{:?}", j.error);
        let out = app.store.assets(&p.id).await.unwrap().into_iter().find(|a| a.kind == "export").unwrap();
        let probe = vidforge_engine::probe(Path::new(&out.path)).await.unwrap();
        assert_eq!(probe.height, Some(960));

        // a voice made after the build is reported, and sync adds only that clip
        let st = timeline::status(&app.store, &p.id).await.unwrap();
        assert_eq!((st.voiced, st.shot, st.voice_off_timeline, st.export_current), (2, 2, 0, false));
        app.enqueue(&p.id, Some(&scenes[2].id), "voice", json!({})).await.unwrap();
        wait_all(&app).await;
        assert_eq!(timeline::status(&app.store, &p.id).await.unwrap().voice_off_timeline, 1);
        assert_eq!(timeline::sync(&app.store, &p.id).await.unwrap(), 1);
        assert_eq!(app.store.clips(&p.id).await.unwrap().len(), 10);
        assert_eq!(timeline::status(&app.store, &p.id).await.unwrap().voice_off_timeline, 0);
        // a full export of the current timeline clears the export blocker
        let j = app.enqueue(&p.id, None, "export", json!({ "preview": false })).await.unwrap();
        assert_eq!(wait(&app, &j.id).await.status, "succeeded");
        let st = timeline::status(&app.store, &p.id).await.unwrap();
        assert!(st.export_current && !st.blockers.iter().any(|b| b.contains("xuất")), "{:?}", st.blockers);
        app.store.undo_redo(&p.id, false).await.unwrap();
        assert!(!timeline::status(&app.store, &p.id).await.unwrap().export_current);

        // blocked content fails without retry; cancel stops a running job
        let mut req = video_request(&app, &scenes[2], true, "480p").await.unwrap();
        req.prompt = "BLOCKED".into();
        let b = app.enqueue(&p.id, Some(&scenes[2].id), "video", serde_json::to_value(&req).unwrap()).await.unwrap();
        assert_eq!(wait(&app, &b.id).await.status, "failed");
        req.prompt = "slow".into();
        let c = app.enqueue(&p.id, Some(&scenes[2].id), "video", serde_json::to_value(&req).unwrap()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        app.cancel(&c.id).await.unwrap();
        tokio::time::sleep(Duration::from_millis(800)).await;
        assert_eq!(app.store.job(&c.id).await.unwrap().status, "canceled");
    }

    #[tokio::test]
    async fn recover_does_not_resubmit() {
        let store = Store::memory().await.unwrap();
        store.sync_workspace("w", "W").await.unwrap();
        let p = store.create_project("w", "T", "", "16:9", 0).await.unwrap();
        let with_remote = store.enqueue(&p.id, None, "video", "mock_video", "{}").await.unwrap();
        let without = store.enqueue(&p.id, None, "video", "mock_video", "{}").await.unwrap();
        let export = store.enqueue(&p.id, None, "export", "ffmpeg", "{}").await.unwrap();
        for j in [&with_remote, &without, &export] {
            store.start_job(&j.id).await.unwrap();
        }
        store.set_remote_id(&with_remote.id, "mock-x").await.unwrap();
        let dir = std::env::temp_dir();
        let app = App { store, providers: vidforge_providers::from_env(&dir), data_dir: dir, workspaces: Default::default(), running: Default::default(), notify: Default::default(), emit: Box::new(|_, _| {}) };
        pipeline::recover(&app).await.unwrap();
        let st = |id: String| { let s = &app.store; async move { s.job(&id).await.unwrap() } };
        let a = st(with_remote.id.clone()).await;
        assert_eq!((a.status.as_str(), a.remote_id.as_deref(), a.idempotency_key == with_remote.idempotency_key), ("queued", Some("mock-x"), true));
        assert_eq!(st(without.id.clone()).await.status, "failed");
        assert_eq!(st(export.id.clone()).await.status, "queued");
    }
}
