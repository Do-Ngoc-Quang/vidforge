//! Timeline operations on top of `Store::apply_edit` (snapshot-based undo).
use crate::pipeline::{err, R};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use vidforge_core::{Asset, Clip, Store};
use vidforge_engine::{ClipKind, ExportClip, Transform};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TimelineOp {
    Add { clip: Clip },
    Update { clip: Clip },
    Delete { id: String },
}

fn meta(a: &Asset) -> Value {
    a.meta_json.as_deref().and_then(|m| serde_json::from_str(m).ok()).unwrap_or(Value::Null)
}

pub fn duration_ms(a: &Asset) -> Option<i64> {
    meta(a)["duration_ms"].as_i64()
}

pub async fn apply(store: &Store, project_id: &str, op: TimelineOp) -> R<()> {
    let mut clips = store.clips(project_id).await?;
    match op {
        TimelineOp::Add { mut clip } => {
            if clip.id.is_empty() {
                clip.id = uuid::Uuid::new_v4().to_string();
            }
            clips.push(clip);
        }
        TimelineOp::Update { clip } => {
            let Some(c) = clips.iter_mut().find(|c| c.id == clip.id) else { return err("không có clip này") };
            *c = clip;
        }
        TimelineOp::Delete { id } => clips.retain(|c| c.id != id),
    }
    store.apply_edit(project_id, clips).await?;
    Ok(())
}

/// Channel media placed around the scenes by `build`.
#[derive(Debug, Default)]
pub struct Extras {
    pub intro: Option<Asset>,
    pub outro: Option<Asset>,
    /// looped under the whole video on the music track, quiet, fading out at the end
    pub music: Option<Asset>,
}

pub const MUSIC_VOLUME: f64 = 0.15;

/// Lay scenes out end to end: latest shot on the video track, latest voice on track 1, optional
/// subtitles from the narration. Each scene lasts as long as its voice (else its shot, else 5 s).
/// Intro/outro go before/after the scenes. Clips on other tracks are kept, except the music
/// track when `extras.music` replaces it.
pub async fn build(store: &Store, project_id: &str, subtitles: bool, extras: &Extras) -> R<()> {
    let tracks = store.tracks(project_id).await?;
    let track = |idx: i64| tracks.iter().find(|t| t.idx == idx).map(|t| t.id.clone());
    let (Some(tv), Some(ta), Some(tt)) = (track(0), track(1), track(3)) else { return err("dự án thiếu track mặc định") };
    let assets = store.assets(project_id).await?;
    let latest = |scene: &str, kind: &str| assets.iter().filter(|a| a.scene_id.as_deref() == Some(scene) && a.kind == kind).max_by_key(|a| a.version);
    let mut clips: Vec<Clip> = store.clips(project_id).await?.into_iter().filter(|c| ![&tv, &ta, &tt].contains(&&c.track_id)).collect();
    let new = |track_id: &str, asset_id: Option<String>, start_ms, out_ms, transform: Option<String>| Clip {
        id: uuid::Uuid::new_v4().to_string(), track_id: track_id.into(), asset_id, start_ms, in_ms: 0, out_ms: Some(out_ms), volume: 1.0, transform_json: transform,
    };
    let mut cursor = 0;
    if let Some(a) = &extras.intro {
        let len = duration_ms(a).unwrap_or(3000);
        clips.push(new(&tv, Some(a.id.clone()), 0, len, None));
        cursor = len;
    }
    for sc in store.scenes(project_id).await? {
        let voice = latest(&sc.id, "voice");
        let video = latest(&sc.id, "video");
        let len = voice.and_then(duration_ms).or(video.and_then(duration_ms)).unwrap_or(5000);
        if let Some(v) = video {
            clips.push(new(&tv, Some(v.id.clone()), cursor, len, None));
        }
        if let Some(v) = voice {
            clips.push(new(&ta, Some(v.id.clone()), cursor, duration_ms(v).unwrap_or(len), None));
        }
        if subtitles && !sc.narration.trim().is_empty() {
            clips.push(new(&tt, None, cursor, len, Some(json!({ "text": sc.narration, "size": 42, "y": 0.85 }).to_string())));
        }
        cursor += len;
    }
    if let Some(a) = &extras.outro {
        let len = duration_ms(a).unwrap_or(3000);
        clips.push(new(&tv, Some(a.id.clone()), cursor, len, None));
        cursor += len;
    }
    if let Some(a) = &extras.music {
        let Some(tm) = track(2) else { return err("dự án thiếu track nhạc") };
        clips.retain(|c| c.track_id != tm);
        let dur = duration_ms(a).unwrap_or(0).max(1000);
        let mut start = 0;
        while start < cursor {
            let mut c = new(&tm, Some(a.id.clone()), start, dur.min(cursor - start), None);
            c.volume = MUSIC_VOLUME;
            clips.push(c);
            start += dur;
        }
        if let Some(last) = clips.iter_mut().rev().find(|c| c.track_id == tm) {
            last.transform_json = Some(json!({ "fade_out_ms": 1500 }).to_string());
        }
    }
    store.apply_edit(project_id, clips).await?;
    Ok(())
}

/// Timeline -> engine clips, using original assets (not proxies).
pub async fn export_clips(store: &Store, project_id: &str) -> R<Vec<ExportClip>> {
    let kinds: HashMap<String, String> = store.tracks(project_id).await?.into_iter().map(|t| (t.id, t.kind)).collect();
    let assets: HashMap<String, Asset> = store.assets(project_id).await?.into_iter().map(|a| (a.id.clone(), a)).collect();
    let mut out = Vec::new();
    for c in store.clips(project_id).await? {
        let kind = match kinds.get(&c.track_id).map(String::as_str) {
            Some("video") => ClipKind::Video,
            Some("audio") => ClipKind::Audio,
            _ => ClipKind::Text,
        };
        let asset = c.asset_id.as_ref().and_then(|id| assets.get(id));
        let end = c.out_ms.or(asset.and_then(duration_ms)).unwrap_or(0);
        out.push(ExportClip {
            kind,
            path: asset.map(|a| PathBuf::from(&a.path)),
            has_audio: asset.map(|a| meta(a)["has_audio"].as_bool().unwrap_or(false)).unwrap_or(false),
            start_ms: c.start_ms,
            in_ms: c.in_ms,
            len_ms: end - c.in_ms,
            volume: c.volume,
            t: c.transform_json.as_deref().and_then(|t| serde_json::from_str::<Transform>(t).ok()).unwrap_or_default(),
        });
    }
    Ok(out)
}

/// Hash of the timeline, stored with each export to tell whether it still matches.
/// FNV-1a over the JSON: must stay identical across builds (std's DefaultHasher does not promise that).
pub fn clips_hash(clips: &[Clip]) -> String {
    let h = serde_json::to_string(clips).unwrap().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{h:016x}")
}

#[test]
fn clips_hash_is_stable() {
    assert_eq!(clips_hash(&[]), "09612b07b5ecb5a5"); // FNV-1a of "[]"; changing it marks every export as stale
}

fn clip_end(c: &Clip, assets: &HashMap<String, Asset>) -> i64 {
    let out = c.out_ms.or(c.asset_id.as_ref().and_then(|id| assets.get(id)).and_then(duration_ms)).unwrap_or(c.in_ms + 5000);
    c.start_ms + out - c.in_ms
}

/// Scenes whose `kind` asset exists but none of that scene's `kind` assets is on the timeline.
fn off_timeline<'a>(scenes: &'a [vidforge_core::Scene], assets: &HashMap<String, Asset>, clips: &[Clip], kind: &str) -> Vec<&'a vidforge_core::Scene> {
    scenes
        .iter()
        .filter(|sc| assets.values().any(|a| a.scene_id.as_deref() == Some(&sc.id) && a.kind == kind))
        .filter(|sc| !clips.iter().any(|c| c.asset_id.as_ref().and_then(|id| assets.get(id)).is_some_and(|a| a.scene_id.as_deref() == Some(&sc.id) && a.kind == kind)))
        .collect()
}

/// Add the latest voice/shot of scenes that are missing from the timeline, without touching
/// existing clips. A missing clip goes where the scene's other clip starts, else at the track end.
pub async fn sync(store: &Store, project_id: &str) -> R<usize> {
    let tracks = store.tracks(project_id).await?;
    let track = |idx: i64| tracks.iter().find(|t| t.idx == idx).map(|t| t.id.clone());
    let (Some(tv), Some(ta)) = (track(0), track(1)) else { return err("dự án thiếu track mặc định") };
    let assets: HashMap<String, Asset> = store.assets(project_id).await?.into_iter().map(|a| (a.id.clone(), a)).collect();
    let scenes = store.scenes(project_id).await?;
    let mut clips = store.clips(project_id).await?;
    let before = clips.len();
    for (kind, track_id) in [("video", &tv), ("voice", &ta)] {
        for sc in off_timeline(&scenes, &assets, &clips.clone(), kind) {
            let latest = assets.values().filter(|a| a.scene_id.as_deref() == Some(&sc.id) && a.kind == kind).max_by_key(|a| a.version).unwrap();
            let anchor = clips.iter().find(|c| c.asset_id.as_ref().and_then(|id| assets.get(id)).is_some_and(|a| a.scene_id.as_deref() == Some(&sc.id))).map(|c| c.start_ms);
            let start = anchor.unwrap_or_else(|| clips.iter().filter(|c| &c.track_id == track_id).map(|c| clip_end(c, &assets)).max().unwrap_or(0));
            let len = if kind == "video" { sc.duration_ms.or(duration_ms(latest)).unwrap_or(5000) } else { duration_ms(latest).unwrap_or(5000) };
            clips.push(Clip { id: uuid::Uuid::new_v4().to_string(), track_id: track_id.clone(), asset_id: Some(latest.id.clone()), start_ms: start, in_ms: 0, out_ms: Some(len), volume: 1.0, transform_json: None });
        }
    }
    let added = clips.len() - before;
    if added > 0 {
        store.apply_edit(project_id, clips).await?;
    }
    Ok(added)
}

#[derive(Debug, Default, serde::Serialize)]
pub struct Status {
    pub scenes: usize,
    pub voiced: usize,
    pub shot: usize,
    pub voice_off_timeline: usize,
    pub video_off_timeline: usize,
    pub timeline_clips: usize,
    /// A 1080p export matches the current timeline.
    pub export_current: bool,
    pub has_export: bool,
    /// What blocks "ready to publish", besides the manual checklist.
    pub blockers: Vec<String>,
}

pub async fn status(store: &Store, project_id: &str) -> R<Status> {
    let scenes = store.scenes(project_id).await?;
    let assets: HashMap<String, Asset> = store.assets(project_id).await?.into_iter().map(|a| (a.id.clone(), a)).collect();
    let clips = store.clips(project_id).await?;
    let has = |sc: &vidforge_core::Scene, kind: &str| assets.values().any(|a| a.scene_id.as_deref() == Some(&sc.id) && a.kind == kind);
    let hash = clips_hash(&clips);
    let finals: Vec<&Asset> = assets.values().filter(|a| a.kind == "export" && !meta(a)["preview"].as_bool().unwrap_or(false)).collect();
    let mut s = Status {
        scenes: scenes.len(),
        voiced: scenes.iter().filter(|sc| has(sc, "voice")).count(),
        shot: scenes.iter().filter(|sc| has(sc, "video")).count(),
        voice_off_timeline: off_timeline(&scenes, &assets, &clips, "voice").len(),
        video_off_timeline: off_timeline(&scenes, &assets, &clips, "video").len(),
        timeline_clips: clips.len(),
        has_export: !finals.is_empty(),
        export_current: !clips.is_empty() && finals.iter().any(|a| meta(a)["clips_hash"].as_str() == Some(&hash)),
        blockers: vec![],
    };
    let b = &mut s.blockers;
    if s.scenes == 0 {
        b.push("Chưa có kịch bản".into());
    }
    if s.voiced < s.scenes {
        b.push(format!("{} cảnh chưa có giọng", s.scenes - s.voiced));
    }
    if s.shot < s.scenes {
        b.push(format!("{} cảnh chưa có shot", s.scenes - s.shot));
    }
    if s.timeline_clips == 0 {
        b.push("Timeline trống".into());
    } else if s.voice_off_timeline + s.video_off_timeline > 0 {
        b.push(format!("Timeline thiếu {} giọng, {} shot đã sinh", s.voice_off_timeline, s.video_off_timeline));
    }
    if !s.export_current {
        b.push(if s.has_export { "Bản xuất 1080p cũ hơn timeline hiện tại".into() } else { "Chưa xuất bản 1080p".into() });
    }
    Ok(s)
}

#[tokio::test]
async fn build_places_intro_outro_and_loops_music() {
    let store = Store::memory().await.unwrap();
    store.sync_workspace("w", "W").await.unwrap();
    let p = store.create_project("w", "T", "", "16:9", 0).await.unwrap();
    store.replace_scenes(&p.id, &[("lời".into(), "hình".into())]).await.unwrap();
    let sc = &store.scenes(&p.id).await.unwrap()[0];
    let ms = |d: i64| Some(json!({ "duration_ms": d }).to_string());
    store.add_asset(&p.id, Some(&sc.id), "voice", "v.m4a", ms(5000).as_deref()).await.unwrap();
    let intro = store.add_asset(&p.id, None, "video", "i.mp4", ms(3000).as_deref()).await.unwrap();
    let outro = store.add_asset(&p.id, None, "video", "o.mp4", ms(2000).as_deref()).await.unwrap();
    let music = store.add_asset(&p.id, None, "music", "m.m4a", ms(4000).as_deref()).await.unwrap();
    let ex = Extras { intro: Some(intro.clone()), outro: Some(outro.clone()), music: Some(music.clone()) };
    build(&store, &p.id, false, &ex).await.unwrap();
    build(&store, &p.id, false, &ex).await.unwrap(); // rebuild must not stack music
    let clips = store.clips(&p.id).await.unwrap();
    let at = |id: &str| clips.iter().filter(|c| c.asset_id.as_deref() == Some(id)).map(|c| (c.start_ms, c.out_ms.unwrap())).collect::<Vec<_>>();
    assert_eq!(at(&intro.id), vec![(0, 3000)]);
    assert_eq!(at(&outro.id), vec![(8000, 2000)]);
    assert_eq!(at(&music.id), vec![(0, 4000), (4000, 4000), (8000, 2000)]);
    let voice = clips.iter().find(|c| c.track_id != clips[0].track_id && c.start_ms == 3000);
    assert!(voice.is_some(), "scene starts after the intro");
    assert!(clips.iter().filter(|c| c.asset_id.as_deref() == Some(&music.id)).last().unwrap().transform_json.is_some());
}
