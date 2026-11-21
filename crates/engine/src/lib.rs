//! FFmpeg wrapper: ffprobe, proxy, waveform, timeline export. No Tauri dependency.
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("ffmpeg: {0}")]
    Ffmpeg(String),
}
pub type Result<T> = std::result::Result<T, Error>;

// shortcut: uses ffmpeg/ffprobe from PATH (or VIDFORGE_FFMPEG / VIDFORGE_FFPROBE), bundle as a Tauri sidecar before shipping.
pub fn ffmpeg_bin() -> String {
    std::env::var("VIDFORGE_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}
pub fn ffprobe_bin() -> String {
    std::env::var("VIDFORGE_FFPROBE").unwrap_or_else(|_| "ffprobe".into())
}

fn cmd(bin: &str) -> Command {
    let mut c = Command::new(bin);
    c.kill_on_drop(true).stdin(Stdio::null());
    #[cfg(windows)]
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Probe {
    pub duration_ms: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub has_video: bool,
    pub has_audio: bool,
}

pub async fn probe(path: &Path) -> Result<Probe> {
    let out = cmd(&ffprobe_bin())
        .args(["-v", "error", "-print_format", "json", "-show_streams", "-show_format"])
        .arg(path)
        .output()
        .await?;
    if !out.status.success() {
        return Err(Error::Ffmpeg(String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| Error::Ffmpeg(e.to_string()))?;
    let secs = v["format"]["duration"].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
    let mut p = Probe { duration_ms: (secs * 1000.0).round() as i64, ..Default::default() };
    for s in v["streams"].as_array().into_iter().flatten() {
        match s["codec_type"].as_str() {
            // an attached cover image is not a video track
            Some("video") if s["disposition"]["attached_pic"].as_i64() != Some(1) => {
                p.has_video = true;
                p.width = s["width"].as_i64();
                p.height = s["height"].as_i64();
            }
            Some("audio") => p.has_audio = true,
            _ => {}
        }
    }
    Ok(p)
}

/// Run ffmpeg with `-progress pipe:1`; `on_progress` gets 0..1 when `total_ms` > 0.
/// Dropping the future kills ffmpeg (kill_on_drop), which is how jobs are canceled.
pub async fn run_ffmpeg(args: &[String], cwd: Option<&Path>, total_ms: i64, mut on_progress: impl FnMut(f64)) -> Result<()> {
    let mut c = cmd(&ffmpeg_bin());
    c.args(["-hide_banner", "-nostats", "-y", "-progress", "pipe:1"]).args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    let mut child = c.spawn()?;
    let mut stderr = child.stderr.take().unwrap();
    let err_task = tokio::spawn(async move {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s).await;
        s
    });
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    while let Some(line) = lines.next_line().await? {
        if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()) {
            if total_ms > 0 {
                on_progress((us / 1000.0 / total_ms as f64).clamp(0.0, 1.0));
            }
        }
    }
    let status = child.wait().await?;
    let stderr = err_task.await.unwrap_or_default();
    if !status.success() {
        let tail: Vec<&str> = stderr.lines().rev().take(8).collect();
        return Err(Error::Ffmpeg(tail.into_iter().rev().collect::<Vec<_>>().join("\n")));
    }
    Ok(())
}

fn s(v: &str) -> String {
    v.to_string()
}

/// H.264/AAC proxy, 540 px high, one keyframe per second for smooth seeking.
pub async fn make_proxy(src: &Path, dst: &Path, total_ms: i64, on_progress: impl FnMut(f64)) -> Result<()> {
    let args = vec![
        s("-i"), src.display().to_string(),
        s("-vf"), s("scale=-2:540"),
        s("-c:v"), s("libx264"), s("-preset"), s("veryfast"), s("-crf"), s("28"),
        s("-force_key_frames"), s("expr:gte(t,n_forced*1)"), s("-pix_fmt"), s("yuv420p"),
        s("-c:a"), s("aac"), s("-b:a"), s("96k"), s("-movflags"), s("+faststart"),
        dst.display().to_string(),
    ];
    run_ffmpeg(&args, None, total_ms, on_progress).await
}

/// Peak amplitude (0..1) per bucket of `bucket_ms`, for drawing waveforms.
pub async fn waveform(path: &Path, bucket_ms: u32) -> Result<Vec<f32>> {
    const RATE: u32 = 8000;
    let out = cmd(&ffmpeg_bin())
        .args(["-v", "error", "-i"]).arg(path)
        .args(["-ac", "1", "-ar", &RATE.to_string(), "-f", "s16le", "-"])
        .output()
        .await?;
    if !out.status.success() {
        return Err(Error::Ffmpeg(String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    let per = (RATE * bucket_ms / 1000).max(1) as usize * 2;
    Ok(out.stdout.chunks(per).map(|c| {
        c.chunks_exact(2).map(|b| (i16::from_le_bytes([b[0], b[1]]) as i32).unsigned_abs()).max().unwrap_or(0) as f32 / 32768.0
    }).collect())
}

// ---------------- export ----------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipKind {
    Video,
    Audio,
    Text,
}

/// Per-clip settings stored in `clips.transform_json`. All fields optional.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Transform {
    /// "contain" (letterbox, default) or "cover" (fill and crop; uses zoom/x/y).
    pub fit: Option<String>,
    pub zoom: Option<f64>,
    /// Crop position 0..1 in cover mode (0.5 = center).
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub brightness: Option<f64>,
    pub contrast: Option<f64>,
    pub saturation: Option<f64>,
    pub fade_in_ms: Option<i64>,
    pub fade_out_ms: Option<i64>,
    /// Text clips.
    pub text: Option<String>,
    pub size: Option<i64>,
    pub color: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ExportClip {
    pub kind: ClipKind,
    pub path: Option<PathBuf>,
    pub has_audio: bool,
    pub start_ms: i64,
    pub in_ms: i64,
    /// Length on the timeline (out - in).
    pub len_ms: i64,
    pub volume: f64,
    pub t: Transform,
}

pub struct ExportPlan {
    pub args: Vec<String>,
    pub total_ms: i64,
}

fn sec(ms: i64) -> String {
    format!("{:.3}", ms as f64 / 1000.0)
}

fn even(v: f64) -> i64 {
    ((v / 2.0).round() as i64 * 2).max(2)
}

/// Translate clips into an ffmpeg command. Writes `filter.txt` and text files into `workdir`;
/// ffmpeg must run with `cwd = workdir` (fonts and texts are referenced by relative path to avoid escaping).
pub fn plan_export(clips: &[ExportClip], width: i64, height: i64, out: &Path, workdir: &Path, preview: bool) -> Result<ExportPlan> {
    std::fs::create_dir_all(workdir)?;
    let (w, h) = (width, height);
    let total_ms = clips.iter().map(|c| c.start_ms + c.len_ms).max().unwrap_or(0).max(1000);
    let mut inputs: Vec<String> = Vec::new();
    let mut f = String::new();
    let mut input_of = |p: &Path| {
        inputs.push(p.display().to_string());
        inputs.len() - 1
    };

    // Video: one segment after another on the single video track, gaps filled with black.
    // shortcut: overlapping video clips are pushed after the previous one, no transitions yet.
    let mut vids: Vec<&ExportClip> = clips.iter().filter(|c| c.kind == ClipKind::Video && c.path.is_some() && c.len_ms > 0).collect();
    vids.sort_by_key(|c| c.start_ms);
    let mut segs = Vec::new();
    let mut cursor = 0;
    let black = |f: &mut String, n: usize, ms: i64| {
        let _ = writeln!(f, "color=c=black:s={w}x{h}:r=30:d={},format=yuv420p,setsar=1[g{n}];", sec(ms));
        format!("[g{n}]")
    };
    let mut audio_srcs: Vec<(usize, &ExportClip, i64)> = Vec::new(); // (input, clip, timeline start)
    for c in &vids {
        let start = c.start_ms.max(cursor);
        if start > cursor {
            segs.push(black(&mut f, segs.len(), start - cursor));
        }
        let i = input_of(c.path.as_ref().unwrap());
        let geom = if c.t.fit.as_deref() == Some("cover") {
            let z = c.t.zoom.unwrap_or(1.0).max(1.0);
            let (x, y) = (c.t.x.unwrap_or(0.5).clamp(0.0, 1.0), c.t.y.unwrap_or(0.5).clamp(0.0, 1.0));
            format!("scale={}:{}:force_original_aspect_ratio=increase,crop={w}:{h}:(iw-{w})*{x}:(ih-{h})*{y}", even(w as f64 * z), even(h as f64 * z))
        } else {
            format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2")
        };
        let (b, ct, sa) = (c.t.brightness.unwrap_or(0.0), c.t.contrast.unwrap_or(1.0), c.t.saturation.unwrap_or(1.0));
        let eq = if (b, ct, sa) != (0.0, 1.0, 1.0) { format!(",eq=brightness={b}:contrast={ct}:saturation={sa}") } else { String::new() };
        let n = segs.len();
        // tpad holds the last frame when the source is shorter than the clip (e.g. a long voice line).
        let _ = writeln!(
            f,
            "[{i}:v]trim=start={}:duration={},setpts=PTS-STARTPTS,fps=30,{geom}{eq},tpad=stop_mode=clone:stop_duration={},trim=duration={},format=yuv420p,setsar=1[s{n}];",
            sec(c.in_ms), sec(c.len_ms), sec(c.len_ms), sec(c.len_ms)
        );
        segs.push(format!("[s{n}]"));
        if c.has_audio {
            audio_srcs.push((i, c, start));
        }
        cursor = start + c.len_ms;
    }
    let video_end = cursor.max(total_ms);
    if video_end > cursor {
        segs.push(black(&mut f, segs.len(), video_end - cursor));
    }
    let _ = writeln!(f, "{}concat=n={}:v=1:a=0[vcat];", segs.concat(), segs.len());
    let total_ms = video_end;

    // Text overlays via drawtext, text read from files so nothing needs escaping.
    let font = find_font().and_then(|src| std::fs::copy(&src, workdir.join("font.ttf")).ok().map(|_| ()));
    let mut last = s("[vcat]");
    for (n, c) in clips.iter().filter(|c| c.kind == ClipKind::Text && c.len_ms > 0).enumerate() {
        let Some(text) = c.t.text.as_deref().filter(|t| !t.trim().is_empty()) else { continue };
        std::fs::write(workdir.join(format!("t{n}.txt")), text)?;
        let size = c.t.size.unwrap_or(48) * h / 1080;
        let y = c.t.y.unwrap_or(0.85).clamp(0.0, 1.0);
        let color = c.t.color.as_deref().unwrap_or("white").replace(|ch: char| !ch.is_ascii_alphanumeric() && ch != '#', "");
        let fontfile = if font.is_some() { "fontfile=font.ttf:" } else { "" };
        let _ = writeln!(
            f,
            "{last}drawtext={fontfile}textfile=t{n}.txt:expansion=none:fontcolor={color}:fontsize={size}:borderw=3:bordercolor=black:x=(w-text_w)/2:y=h*{y}-text_h/2:enable='between(t,{},{})'[vt{n}];",
            sec(c.start_ms), sec(c.start_ms + c.len_ms)
        );
        last = format!("[vt{n}]");
    }
    let _ = writeln!(f, "{last}null[vout];");

    // Audio: every audio clip plus the sound of video clips, delayed to its start and mixed.
    let mut amix = Vec::new();
    for c in clips.iter().filter(|c| c.kind == ClipKind::Audio && c.path.is_some() && c.has_audio && c.len_ms > 0) {
        let i = input_of(c.path.as_ref().unwrap());
        audio_srcs.push((i, c, c.start_ms));
    }
    for (n, (i, c, start)) in audio_srcs.iter().enumerate() {
        let mut chain = format!("[{i}:a]atrim=start={}:duration={},asetpts=PTS-STARTPTS,aresample=48000,aformat=channel_layouts=stereo,volume={}", sec(c.in_ms), sec(c.len_ms), c.volume);
        if let Some(fi) = c.t.fade_in_ms.filter(|v| *v > 0) {
            let _ = write!(chain, ",afade=t=in:d={}", sec(fi));
        }
        if let Some(fo) = c.t.fade_out_ms.filter(|v| *v > 0) {
            let _ = write!(chain, ",afade=t=out:st={}:d={}", sec((c.len_ms - fo).max(0)), sec(fo));
        }
        let _ = writeln!(f, "{chain},adelay=delays={start}:all=1[a{n}];");
        amix.push(format!("[a{n}]"));
    }
    if amix.is_empty() {
        let _ = writeln!(f, "anullsrc=r=48000:cl=stereo,atrim=duration={}[aout]", sec(total_ms));
    } else {
        let _ = writeln!(f, "{}amix=inputs={}:normalize=0:duration=longest,apad=whole_dur={},atrim=duration={}[aout]", amix.concat(), amix.len(), sec(total_ms), sec(total_ms));
    }
    std::fs::write(workdir.join("filter.txt"), &f)?;

    let mut args = Vec::new();
    for p in inputs {
        args.extend([s("-i"), p]);
    }
    args.extend([s("-/filter_complex"), s("filter.txt"), s("-map"), s("[vout]"), s("-map"), s("[aout]")]);
    args.extend([s("-c:v"), s("libx264"), s("-preset"), s(if preview { "ultrafast" } else { "medium" }), s("-crf"), s(if preview { "30" } else { "20" })]);
    args.extend([s("-pix_fmt"), s("yuv420p"), s("-c:a"), s("aac"), s("-b:a"), s("192k"), s("-movflags"), s("+faststart"), s("-t"), sec(total_ms), out.display().to_string()]);
    Ok(ExportPlan { args, total_ms })
}

fn find_font() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("VIDFORGE_FONT") {
        return Some(PathBuf::from(p));
    }
    ["C:/Windows/Fonts/arial.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"]
        .iter().map(PathBuf::from).find(|p| p.is_file())
}

/// Output size for an aspect ratio, 1080p (or 540p for previews).
pub fn frame_size(aspect_ratio: &str, preview: bool) -> (i64, i64) {
    let (w, h) = if aspect_ratio == "9:16" { (1080, 1920) } else { (1920, 1080) };
    if preview { (w / 2, h / 2) } else { (w, h) }
}

pub async fn export(clips: &[ExportClip], aspect_ratio: &str, out: &Path, workdir: &Path, preview: bool, on_progress: impl FnMut(f64)) -> Result<()> {
    let (w, h) = frame_size(aspect_ratio, preview);
    let plan = plan_export(clips, w, h, out, workdir, preview)?;
    run_ffmpeg(&plan.args, Some(workdir), plan.total_ms, on_progress).await
}

/// Render a placeholder clip (test pattern, hue from `seed`). Used by mock providers.
pub async fn render_test_clip(out: &Path, width: i64, height: i64, duration_s: f64, seed: u64) -> Result<()> {
    let hue = seed % 360;
    let args = vec![
        s("-f"), s("lavfi"), s("-i"), format!("testsrc2=s={width}x{height}:r=24:d={duration_s},hue=h={hue}"),
        s("-c:v"), s("libx264"), s("-preset"), s("ultrafast"), s("-pix_fmt"), s("yuv420p"), out.display().to_string(),
    ];
    run_ffmpeg(&args, None, 0, |_| {}).await
}

/// Render placeholder "speech": a modulated tone of `duration_s`. Used by the mock voice provider.
pub async fn render_test_voice(out: &Path, duration_s: f64, seed: u64) -> Result<()> {
    let f = 160 + seed % 80;
    let args = vec![
        s("-f"), s("lavfi"), s("-i"), format!("aevalsrc='0.15*sin(2*PI*{f}*t)*abs(sin(2*PI*2.5*t))':s=44100:d={duration_s}"),
        s("-c:a"), s("aac"), s("-b:a"), s("96k"), out.display().to_string(),
    ];
    run_ffmpeg(&args, None, 0, |_| {}).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join("vidforge-engine-test").join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[tokio::test]
    async fn render_probe_proxy_export() {
        let d = tmp("e2e");
        let (v, a) = (d.join("v.mp4"), d.join("a.m4a"));
        render_test_clip(&v, 640, 360, 2.0, 7).await.unwrap();
        render_test_voice(&a, 3.0, 1).await.unwrap();
        let pv = probe(&v).await.unwrap();
        assert!(pv.has_video && !pv.has_audio && (1900..2100).contains(&pv.duration_ms), "{pv:?}");
        assert!(probe(&a).await.unwrap().has_audio);

        let proxy = d.join("p.mp4");
        let mut last = 0.0;
        make_proxy(&v, &proxy, pv.duration_ms, |p| last = p).await.unwrap();
        assert_eq!(probe(&proxy).await.unwrap().height, Some(540));

        let peaks = waveform(&a, 100).await.unwrap();
        assert!(peaks.len() >= 29 && peaks.iter().any(|p| *p > 0.05));

        let clip = |kind, path: Option<&PathBuf>, has_audio, start_ms, len_ms, t| ExportClip { kind, path: path.cloned(), has_audio, start_ms, in_ms: 0, len_ms, volume: 1.0, t };
        let clips = vec![
            clip(ClipKind::Video, Some(&v), false, 0, 3000, Transform::default()), // longer than source -> tpad
            clip(ClipKind::Video, Some(&v), false, 4000, 1500, Transform { fit: Some("cover".into()), zoom: Some(1.3), brightness: Some(0.1), ..Default::default() }),
            clip(ClipKind::Audio, Some(&a), true, 500, 3000, Transform { fade_in_ms: Some(300), fade_out_ms: Some(300), ..Default::default() }),
            clip(ClipKind::Text, None, false, 0, 2000, Transform { text: Some("Xin chào: 'Việt Nam' 100%".into()), ..Default::default() }),
        ];
        let out = d.join("out.mp4");
        let mut progress = 0.0;
        export(&clips, "9:16", &out, &d.join("work"), true, |p| progress = p).await.unwrap();
        let po = probe(&out).await.unwrap();
        assert_eq!((po.width, po.height), (Some(540), Some(960)));
        assert!(po.has_audio && (5400..5700).contains(&po.duration_ms), "{po:?}");
        assert!(progress > 0.5);
        let _ = last;
    }
}
