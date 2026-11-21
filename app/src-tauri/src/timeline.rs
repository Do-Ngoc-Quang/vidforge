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

/// Lay scenes out end to end: latest shot on the video track, latest voice on track 1, optional
/// subtitles from the narration. Each scene lasts as long as its voice (else its shot, else 5 s).
/// Clips on other tracks (music, imports) are kept.
pub async fn build(store: &Store, project_id: &str, subtitles: bool) -> R<()> {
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
