import { ask } from '@tauri-apps/plugin-dialog'
import { useEffect, useMemo, useRef, useState } from 'react'
import StaleBanner from './StaleBanner'
import { call, clipEnd, fileUrl, fmt, meta, previewPath, transform, type Asset, type Bundle, type Clip, type LibraryItem, type TimelineOp, type Track, type Transform } from './api'

type Run = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>
const TRACK_NAME: Record<number, string> = { 0: 'Hình', 1: 'Giọng', 2: 'Nhạc / hiệu ứng', 3: 'Chữ' }
const accepts = (t: Track, a: Asset) => (t.kind === 'video' ? a.kind === 'video' : t.kind === 'audio' ? a.kind === 'voice' || a.kind === 'music' || (a.kind === 'video' && meta(a).has_audio) : false)

export default function Timeline({ b, run }: { b: Bundle; run: Run }) {
  const pid = b.project.id
  const [zoom, setZoom] = useState(60) // px per second
  const [t, setT] = useState(0)
  const [playing, setPlaying] = useState(false)
  const [sel, setSel] = useState<string | null>(null)
  const [subtitles, setSubtitles] = useState(true)
  // channel media from the workspace library; default: newest of each kind
  const [library, setLibrary] = useState<LibraryItem[]>([])
  const [extras, setExtras] = useState<Record<'intro' | 'outro' | 'music', string>>({ intro: '', outro: '', music: '' })
  useEffect(() => {
    call<LibraryItem[]>('library_list', { workspace: b.project.workspace_id }).then((lib) => {
      setLibrary(lib)
      const newest = (k: string) => lib.find((i) => i.kind === k)?.id ?? ''
      setExtras({ intro: newest('intro'), outro: newest('outro'), music: newest('music') })
    }).catch(() => setLibrary([]))
  }, [b.project.workspace_id])
  const [drag, setDrag] = useState<{ id: string; x0: number; start0: number; dx: number } | null>(null)
  const tRef = useRef(0)
  tRef.current = t

  const assetOf = (c?: Clip | null) => b.assets.find((a) => a.id === c?.asset_id)
  const total = Math.max(5000, ...b.clips.map((c) => clipEnd(c, b.assets)))
  const apply = (op: TimelineOp) => run('timeline_apply', { projectId: pid, op })
  const at = (track: Track, ms: number) => b.clips.find((c) => c.track_id === track.id && c.start_ms <= ms && ms < clipEnd(c, b.assets))

  // playback clock
  useEffect(() => {
    if (!playing) return
    let raf = 0
    const t0 = performance.now()
    const base = tRef.current >= total ? 0 : tRef.current
    const tick = () => {
      const nt = base + performance.now() - t0
      if (nt >= total) {
        setPlaying(false)
        setT(total)
        return
      }
      setT(nt)
      raf = requestAnimationFrame(tick)
    }
    raf = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(raf)
  }, [playing, total])

  // Ctrl+Z / Ctrl+Y, space to play
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement).closest('input, textarea, select')) return
      if (e.ctrlKey && e.key.toLowerCase() === 'z') run(e.shiftKey ? 'timeline_redo' : 'timeline_undo', { projectId: pid })
      else if (e.ctrlKey && e.key.toLowerCase() === 'y') run('timeline_redo', { projectId: pid })
      else if (e.key === ' ') {
        e.preventDefault()
        setPlaying((p) => !p)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [pid, run])

  // drag to move a clip along its track
  useEffect(() => {
    if (!drag) return
    const move = (e: MouseEvent) => setDrag((d) => d && { ...d, dx: e.clientX - d.x0 })
    const up = () => {
      const c = b.clips.find((c) => c.id === drag.id)
      const start = Math.max(0, Math.round((drag.start0 + (drag.dx / zoom) * 1000) / 100) * 100)
      if (c && start !== c.start_ms) apply({ type: 'update', clip: { ...c, start_ms: start } })
      setDrag(null)
    }
    window.addEventListener('mousemove', move)
    window.addEventListener('mouseup', up)
    return () => {
      window.removeEventListener('mousemove', move)
      window.removeEventListener('mouseup', up)
    }
  })

  const videoTrack = b.tracks.find((tr) => tr.kind === 'video')
  const textTrack = b.tracks.find((tr) => tr.kind === 'text')
  const vClip = videoTrack && at(videoTrack, t)
  const texts = textTrack ? b.clips.filter((c) => c.track_id === textTrack.id && c.start_ms <= t && t < clipEnd(c, b.assets)) : []
  const selected = b.clips.find((c) => c.id === sel) ?? null
  const portrait = b.project.aspect_ratio === '9:16'

  return (
    <div className="timeline-tab">
      <StaleBanner b={b} run={run} />
      <div className="tl-top">
        <div className={`player ${portrait ? 'portrait' : ''}`}>
          {vClip && <SyncMedia kind="video" clip={vClip} asset={assetOf(vClip)} assets={b.assets} t={t} playing={playing} tr={transform(vClip)} />}
          {texts.map((c) => {
            const tr = transform(c)
            return <div key={c.id} className="overlay-text" style={{ top: `${(tr.y ?? 0.85) * 100}%`, fontSize: `${((tr.size ?? 48) / 1080) * 100}cqh`, color: tr.color ?? 'white' }}>{tr.text}</div>
          })}
          {b.tracks.filter((tr) => tr.kind === 'audio').map((tr) => {
            const c = at(tr, t)
            return c ? <SyncMedia key={tr.id} kind="audio" clip={c} asset={assetOf(c)} assets={b.assets} t={t} playing={playing} tr={transform(c)} /> : null
          })}
        </div>
        <div className="inspector">
          {selected ? <Inspector key={selected.id + JSON.stringify(selected)} c={selected} b={b} apply={apply} onDelete={() => { apply({ type: 'delete', id: selected.id }); setSel(null) }} /> : <p className="muted">Chọn một clip để chỉnh cắt, âm lượng, khung hình, màu, chữ.</p>}
        </div>
      </div>
      <div className="row toolbar">
        <button onClick={() => setPlaying(!playing)}>{playing ? '⏸ Dừng' : '▶ Phát'}</button>
        <span className="mono">{fmt(t)} / {fmt(total)}</span>
        <button
          className="primary"
          onClick={async () => (!b.clips.length || (await ask('Dựng lại sẽ thay các track hình, giọng, chữ (hoàn tác được). Tiếp tục?'))) && run('timeline_build', { projectId: pid, subtitles, extras })}
        >
          Dựng từ cảnh
        </button>
        <label className="inline"><input type="checkbox" checked={subtitles} onChange={(e) => setSubtitles(e.target.checked)} /> phụ đề từ lời đọc</label>
        {(['intro', 'outro', 'music'] as const).filter((k) => library.some((i) => i.kind === k)).map((k) => (
          <select key={k} value={extras[k]} onChange={(e) => setExtras({ ...extras, [k]: e.target.value })} aria-label={`${k} khi dựng`} title="Từ thư viện không gian, gắn khi bấm Dựng từ cảnh">
            <option value="">{{ intro: 'Không intro', outro: 'Không outro', music: 'Không nhạc' }[k]}</option>
            {library.filter((i) => i.kind === k).map((i) => <option key={i.id} value={i.id}>{{ intro: 'Intro', outro: 'Outro', music: 'Nhạc' }[k]}: {i.name}</option>)}
          </select>
        ))}
        <button onClick={() => run('timeline_undo', { projectId: pid })} title="Ctrl+Z">↶ Hoàn tác</button>
        <button onClick={() => run('timeline_redo', { projectId: pid })} title="Ctrl+Y">↷ Làm lại</button>
        <AddClip b={b} t={t} apply={apply} />
        <span className="grow" />
        <label className="inline">Thu phóng <input type="range" min={10} max={200} value={zoom} onChange={(e) => setZoom(+e.target.value)} /></label>
      </div>
      <div className="tracks">
        <div className="ruler" style={{ width: (total / 1000) * zoom + 120 }} onMouseDown={(e) => setT(Math.max(0, ((e.clientX - e.currentTarget.getBoundingClientRect().left - 110) / zoom) * 1000))}>
          {Array.from({ length: Math.ceil(total / 1000) + 1 }, (_, s) => s).filter((s) => s % (zoom < 30 ? 10 : zoom < 80 ? 5 : 1) === 0).map((s) => (
            <span key={s} style={{ left: 110 + s * zoom }}>{fmt(s * 1000)}</span>
          ))}
        </div>
        {b.tracks.map((tr) => (
          <div key={tr.id} className={`track ${tr.kind}`} style={{ width: (total / 1000) * zoom + 120 }}>
            <div className="track-label">{TRACK_NAME[tr.idx] ?? tr.kind}</div>
            {b.clips.filter((c) => c.track_id === tr.id).map((c) => {
              const a = assetOf(c)
              const start = drag?.id === c.id ? Math.max(0, drag.start0 + (drag.dx / zoom) * 1000) : c.start_ms
              const len = clipEnd(c, b.assets) - c.start_ms
              const label = tr.kind === 'text' ? transform(c).text : a ? `${a.path.split(/[\\/]/).pop()}` : '?'
              return (
                <div
                  key={c.id}
                  className={`clip ${sel === c.id ? 'sel' : ''}`}
                  style={{ left: 110 + (start / 1000) * zoom, width: Math.max(4, (len / 1000) * zoom) }}
                  title={label ?? ''}
                  onMouseDown={(e) => {
                    e.stopPropagation()
                    setSel(c.id)
                    setDrag({ id: c.id, x0: e.clientX, start0: c.start_ms, dx: 0 })
                  }}
                >
                  {tr.kind === 'audio' && a && <Waveform asset={a} c={c} />}
                  <span className="clip-label">{label}</span>
                </div>
              )
            })}
          </div>
        ))}
        <div className="playhead" style={{ left: 110 + (t / 1000) * zoom }} />
      </div>
    </div>
  )
}

/** Plays the clip under the playhead from its proxy, keeping it in sync with the timeline clock. */
function SyncMedia({ kind, clip, asset, assets, t, playing, tr }: { kind: 'video' | 'audio'; clip: Clip; asset?: Asset; assets: Asset[]; t: number; playing: boolean; tr: Transform }) {
  const ref = useRef<HTMLVideoElement & HTMLAudioElement>(null)
  const url = asset ? fileUrl(kind === 'video' ? previewPath(assets, asset) : asset.path) : ''
  const shown = useRef('')
  useEffect(() => {
    const el = ref.current
    if (!el || !url) return
    const want = (clip.in_ms + t - clip.start_ms) / 1000
    if (shown.current !== url) {
      shown.current = url
      el.src = url
    }
    if (Math.abs(el.currentTime - want) > 0.3) el.currentTime = want
    el.volume = Math.min(1, Math.max(0, clip.volume))
    if (kind === 'video') el.muted = !meta(asset).has_audio
    if (playing && el.paused) el.play().catch(() => {})
    if (!playing && !el.paused) el.pause()
  })
  if (kind === 'audio') return <audio ref={ref} />
  const cover = tr.fit === 'cover'
  const style = {
    objectFit: cover ? ('cover' as const) : ('contain' as const),
    objectPosition: `${(tr.x ?? 0.5) * 100}% ${(tr.y ?? 0.5) * 100}%`,
    transform: cover ? `scale(${tr.zoom ?? 1})` : undefined,
    filter: `brightness(${1 + (tr.brightness ?? 0)}) contrast(${tr.contrast ?? 1}) saturate(${tr.saturation ?? 1})`,
  }
  return <video ref={ref} style={style} />
}

const peaksCache = new Map<string, Promise<number[]>>()

function Waveform({ asset, c }: { asset: Asset; c: Clip }) {
  const [peaks, setPeaks] = useState<number[]>([])
  useEffect(() => {
    if (!peaksCache.has(asset.id)) peaksCache.set(asset.id, call<number[]>('asset_waveform', { assetId: asset.id }).catch(() => []))
    peaksCache.get(asset.id)!.then(setPeaks)
  }, [asset.id])
  const slice = useMemo(() => peaks.slice(Math.floor(c.in_ms / 100), c.out_ms != null ? Math.ceil(c.out_ms / 100) : undefined), [peaks, c.in_ms, c.out_ms])
  if (!slice.length) return null
  return (
    <svg className="wave" viewBox={`0 0 ${slice.length} 100`} preserveAspectRatio="none">
      {slice.map((p, i) => <rect key={i} x={i} width={0.8} y={50 - p * 50} height={Math.max(1, p * 100)} />)}
    </svg>
  )
}

function AddClip({ b, t, apply }: { b: Bundle; t: number; apply: (op: TimelineOp) => Promise<unknown> }) {
  const [trackId, setTrackId] = useState('')
  const [assetId, setAssetId] = useState('')
  const track = b.tracks.find((tr) => tr.id === trackId)
  const options = track ? b.assets.filter((a) => accepts(track, a)) : []
  const add = () => {
    if (!track) return
    const base = { id: '', track_id: track.id, start_ms: Math.round(t), in_ms: 0, volume: track.idx === 2 ? 0.3 : 1 }
    if (track.kind === 'text') return apply({ type: 'add', clip: { ...base, asset_id: null, out_ms: 3000, transform_json: JSON.stringify({ text: 'Chữ mới', size: 64, y: 0.5 }) } })
    const a = options.find((a) => a.id === assetId)
    if (a) apply({ type: 'add', clip: { ...base, asset_id: a.id, out_ms: meta(a).duration_ms ?? 5000, transform_json: null } })
  }
  return (
    <span className="add-clip">
      <select value={trackId} onChange={(e) => { setTrackId(e.target.value); setAssetId('') }}>
        <option value="">+ Thêm vào track…</option>
        {b.tracks.map((tr) => <option key={tr.id} value={tr.id}>{TRACK_NAME[tr.idx] ?? tr.kind}</option>)}
      </select>
      {track && track.kind !== 'text' && (
        <select value={assetId} onChange={(e) => setAssetId(e.target.value)}>
          <option value="">chọn tài sản</option>
          {options.map((a) => <option key={a.id} value={a.id}>{a.kind} v{a.version} · {a.path.split(/[\\/]/).pop()}</option>)}
        </select>
      )}
      {track && <button disabled={track.kind !== 'text' && !assetId} onClick={add}>Thêm tại {fmt(t)}</button>}
    </span>
  )
}

function Inspector({ c, b, apply, onDelete }: { c: Clip; b: Bundle; apply: (op: TimelineOp) => Promise<unknown>; onDelete: () => void }) {
  const track = b.tracks.find((tr) => tr.id === c.track_id)!
  const asset = b.assets.find((a) => a.id === c.asset_id)
  const [d, setD] = useState(c)
  const [tr, setTr] = useState<Transform>(transform(c))
  const sec = (ms: number | null) => (ms == null ? '' : (ms / 1000).toString())
  const ms = (v: string) => Math.round(parseFloat(v || '0') * 1000)
  const num = (k: keyof Transform, label: string, min: number, max: number, step: number, def: number) => (
    <label key={k}>
      {label} <input type="number" min={min} max={max} step={step} value={(tr[k] as number | undefined) ?? def} onChange={(e) => setTr({ ...tr, [k]: parseFloat(e.target.value) })} />
    </label>
  )
  const versions = asset?.scene_id ? b.assets.filter((a) => a.scene_id === asset.scene_id && a.kind === asset.kind) : []
  const save = () => apply({ type: 'update', clip: { ...d, transform_json: Object.keys(tr).length ? JSON.stringify(tr) : null } })
  return (
    <div className="inspector-form">
      <b>{TRACK_NAME[track.idx]} · {asset ? `${asset.kind} v${asset.version}` : 'chữ'}</b>
      <label>Bắt đầu (s) <input type="number" step={0.1} min={0} value={sec(d.start_ms)} onChange={(e) => setD({ ...d, start_ms: ms(e.target.value) })} /></label>
      <h5>Cắt</h5>
      {track.kind !== 'text' && <label>Cắt đầu – in (s) <input type="number" step={0.1} min={0} value={sec(d.in_ms)} onChange={(e) => setD({ ...d, in_ms: ms(e.target.value) })} /></label>}
      <label>{track.kind === 'text' ? 'Kết thúc sau (s)' : 'Cắt cuối – out (s)'} <input type="number" step={0.1} min={0} value={sec(d.out_ms)} onChange={(e) => setD({ ...d, out_ms: e.target.value === '' ? null : ms(e.target.value) })} /></label>
      {track.kind !== 'text' && <h5>Âm lượng</h5>}
      {track.kind !== 'text' && <label>Âm lượng <input type="range" min={0} max={2} step={0.05} value={d.volume} onChange={(e) => setD({ ...d, volume: +e.target.value })} /> {d.volume.toFixed(2)}</label>}
      {versions.length > 1 && (
        <label>
          Phiên bản
          <select value={d.asset_id ?? ''} onChange={(e) => setD({ ...d, asset_id: e.target.value })}>
            {versions.map((v) => <option key={v.id} value={v.id}>v{v.version} · {fmt(meta(v).duration_ms ?? 0)}</option>)}
          </select>
        </label>
      )}
      {track.kind === 'video' && (
        <>
          <h5>Khung hình &amp; màu</h5>
          <label>
            Khung hình
            <select value={tr.fit ?? 'contain'} onChange={(e) => setTr({ ...tr, fit: e.target.value as Transform['fit'] })}>
              <option value="contain">Vừa khung (viền đen)</option>
              <option value="cover">Lấp khung (cắt, phóng to, dịch)</option>
            </select>
          </label>
          {tr.fit === 'cover' && [num('zoom', 'Phóng to', 1, 4, 0.05, 1), num('x', 'Vị trí ngang 0–1', 0, 1, 0.05, 0.5), num('y', 'Vị trí dọc 0–1', 0, 1, 0.05, 0.5)]}
          {num('brightness', 'Độ sáng', -1, 1, 0.05, 0)}
          {num('contrast', 'Tương phản', 0, 3, 0.05, 1)}
          {num('saturation', 'Bão hòa', 0, 3, 0.05, 1)}
        </>
      )}
      {track.kind === 'audio' && [num('fade_in_ms', 'Mờ vào (ms)', 0, 10000, 100, 0), num('fade_out_ms', 'Mờ ra (ms)', 0, 10000, 100, 0)]}
      {track.kind === 'text' && (
        <>
          <label>Chữ <textarea rows={3} value={tr.text ?? ''} onChange={(e) => setTr({ ...tr, text: e.target.value })} /></label>
          {num('size', 'Cỡ (theo 1080p)', 12, 200, 2, 48)}
          {num('y', 'Vị trí dọc 0–1', 0, 1, 0.05, 0.85)}
          <label>Màu <input value={tr.color ?? 'white'} onChange={(e) => setTr({ ...tr, color: e.target.value })} /></label>
        </>
      )}
      <div className="row">
        <button className="primary" onClick={save}>Lưu</button>
        <button className="danger" onClick={onDelete}>Xóa clip</button>
      </div>
    </div>
  )
}
