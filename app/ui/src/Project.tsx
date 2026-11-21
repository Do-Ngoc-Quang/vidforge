import { listen } from '@tauri-apps/api/event'
import { ask, message, open } from '@tauri-apps/plugin-dialog'
import { useCallback, useEffect, useRef, useState } from 'react'
import { call, errText, fileUrl, fmt, meta, previewPath, type Asset, type Bundle, type Job, type LibraryItem, type Project, type Scene, type Workspace } from './api'
import Jobs, { JobsPanel } from './Jobs'
import StaleBanner from './StaleBanner'
import Timeline from './Timeline'

const TABS = ['Kịch bản', 'Giọng & cảnh', 'Dựng', 'Xuất & đăng'] as const
type Tab = (typeof TABS)[number]
type Mark = { state: 'done' | 'warn' | 'todo'; text: string }

/** One status line per step, shown under its tab. */
function marks(b: Bundle): Record<Tab, Mark> {
  const s = b.status
  const off = s.voice_off_timeline + s.video_off_timeline
  return {
    'Kịch bản': s.scenes ? { state: 'done', text: `${s.scenes} cảnh` } : { state: 'todo', text: 'chưa có' },
    'Giọng & cảnh': {
      state: s.scenes && s.voiced === s.scenes && s.shot === s.scenes ? 'done' : 'todo',
      text: `giọng ${s.voiced}/${s.scenes} · shot ${s.shot}/${s.scenes}`,
    },
    'Dựng': !s.timeline_clips ? { state: 'todo', text: 'trống' } : off ? { state: 'warn', text: `thiếu ${off} tài sản` } : { state: 'done', text: `${s.timeline_clips} clip` },
    'Xuất & đăng': b.project.ready ? { state: 'done', text: 'sẵn sàng đăng' } : s.has_export && !s.export_current ? { state: 'warn', text: 'bản xuất cũ' } : s.export_current ? { state: 'todo', text: s.blockers.length ? `${s.blockers.length} việc còn thiếu` : 'chờ tick' } : { state: 'todo', text: 'chưa xuất' },
  }
}

/** Ask for the cost, then queue shots (all scenes or only those without one). */
async function confirmShots(b: Bundle, run: Run, draft: boolean, resolution: string, onlyMissing: boolean) {
  const args = { projectId: b.project.id, draft, resolution, onlyMissing }
  const est = await call<{ count: number; credits: number; no_voice: number; note: string }>('shot_estimate', args).catch(() => null)
  if (!est) return run('shot_estimate', args) // shows the error
  if (!est.count) return message('Không có cảnh nào cần sinh shot.')
  const warn = est.no_voice ? `
⚠ ${est.no_voice} cảnh chưa có giọng: shot sẽ dài mặc định 5 giây.` : ''
  if (await ask(`Gửi ${est.count} shot cho Higgsfield (${resolution}${draft ? ', bản nháp' : ''}).
Ước tính ≈ ${est.credits} credit.${warn}
(${est.note})
Tiếp tục?`))
    return run('shots_generate_all', args)
}

/** The first unfinished step and how to do it. */
function nextStep(b: Bundle, run: Run, go: (t: Tab) => void): { label: string; act: () => unknown } | null {
  const s = b.status
  const pid = b.project.id
  const pending = b.jobs.filter(active).length
  if (pending) return { label: `Đang chạy ${pending} tác vụ…`, act: () => {} }
  if (!s.scenes) return { label: 'Viết kịch bản', act: () => (b.project.topic.trim() ? run('script_generate', { projectId: pid }) : go('Kịch bản')) }
  if (s.voiced < s.scenes) return { label: `Sinh giọng cho ${s.scenes - s.voiced} cảnh còn thiếu`, act: () => (go('Giọng & cảnh'), run('voice_generate_all', { projectId: pid, onlyMissing: true })) }
  if (s.shot < s.scenes) return { label: `Sinh shot cho ${s.scenes - s.shot} cảnh còn thiếu…`, act: () => (go('Giọng & cảnh'), confirmShots(b, run, false, '720p', true)) }
  if (!s.timeline_clips) return { label: 'Dựng timeline', act: () => (go('Dựng'), run('timeline_build', { projectId: pid, subtitles: true })) }
  if (s.voice_off_timeline + s.video_off_timeline) return { label: 'Đưa tài sản mới lên timeline', act: () => (go('Dựng'), run('timeline_sync', { projectId: pid })) }
  if (!s.export_current) return { label: 'Xuất MP4 1080p', act: () => (go('Xuất & đăng'), run('export_start', { projectId: pid, preview: false })) }
  if (!b.project.ready) return { label: 'Mở danh sách kiểm tra', act: () => go('Xuất & đăng') }
  return null
}

export default function ProjectView({ id, workspace }: { id: string; workspace?: Workspace }) {
  const [b, setB] = useState<Bundle | null>(null)
  const [tab, setTab] = useState<Tab>(TABS[0])
  const [error, setError] = useState('')
  const timer = useRef<number>(0)

  const reload = useCallback(() => call<Bundle>('project_open', { id }).then(setB).catch((e) => setError(errText(e))), [id])

  useEffect(() => {
    reload()
    // job progress arrives often: coalesce reloads
    const soon = () => {
      clearTimeout(timer.current)
      timer.current = window.setTimeout(reload, 150)
    }
    const uns = [
      listen<Job>('job-updated', (e) => e.payload.project_id === id && soon()),
      listen<{ project_id: string }>('project-changed', (e) => e.payload.project_id === id && soon()),
    ]
    return () => uns.forEach((u) => u.then((f) => f()))
  }, [id, reload])

  // wraps a command: shows its error, reloads after
  const run = useCallback(
    async (cmd: string, args?: Record<string, unknown>) => {
      setError('')
      try {
        const r = await call(cmd, args)
        await reload()
        return r
      } catch (e) {
        setError(errText(e))
      }
    },
    [reload],
  )

  if (!b) return <div className="empty">Đang mở…</div>
  const m = marks(b)
  const next = nextStep(b, run, setTab)
  return (
    <div className="project">
      <header className="project-head">
        <h2>{b.project.title}</h2>
        <span className="chip">{b.project.aspect_ratio}</span>
        {b.status.scenes > 0 && <span className="chip">{b.status.scenes} cảnh</span>}
        {b.project.ready && <span className={`pill ${b.status.blockers.length ? 'failed' : 'ok'}`}>{b.status.blockers.length ? 'Sẵn sàng đăng · cần xem lại' : 'Sẵn sàng đăng'}</span>}
        <span className="grow" />
        {next && <button className="primary" disabled={next.label.startsWith('Đang chạy')} onClick={next.act}>Bước tiếp: {next.label}</button>}
      </header>
      <nav className="tabs steps">
        {TABS.map((t, i) => (
          <button key={t} className={`step ${m[t].state} ${t === tab ? 'active' : ''}`} onClick={() => setTab(t)}>
            <span className="step-no">{m[t].state === 'done' ? '✓' : m[t].state === 'warn' ? '!' : i + 1}</span>
            <span className="step-text"><b>{t}</b><small>{m[t].text}</small></span>
          </button>
        ))}
      </nav>
      {error && <div className="error" onClick={() => setError('')}>{error}</div>}
      <section className="tab-body">
        {tab === TABS[0] && <ScriptTab b={b} run={run} workspace={workspace} />}
        {tab === TABS[1] && (
          <div className="media-grid">
            <MediaTab b={b} run={run} />
            <JobsPanel jobs={b.jobs} scenes={b.scenes} run={run} />
          </div>
        )}
        {tab === TABS[2] && <Timeline b={b} run={run} />}
        {tab === TABS[3] && (
          <div className="export-grid">
            <ExportTab b={b} run={run} />
            <div className="stack">
              <CheckTab b={b} run={run} />
              <YouTube b={b} run={run} />
            </div>
          </div>
        )}
      </section>
      {tab !== TABS[1] && <Jobs jobs={b.jobs} scenes={b.scenes} run={run} />}
    </div>
  )
}

type Run = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>
type TabProps = { b: Bundle; run: Run }

/** Shows "Đang lưu…" then "Đã lưu" around a save call. */
function useSaved() {
  const [state, setState] = useState<'' | 'saving' | 'saved'>('')
  const t = useRef(0)
  const wrap = async (f: () => Promise<unknown>) => {
    setState('saving')
    await f()
    setState('saved')
    clearTimeout(t.current)
    t.current = window.setTimeout(() => setState(''), 2000)
  }
  const badge = state && <span className="saved small">{state === 'saving' ? 'Đang lưu…' : '✓ Đã lưu'}</span>
  return [wrap, badge] as const
}

function ScriptTab({ b, run, workspace }: TabProps & { workspace?: Workspace }) {
  const [p, setP] = useState<Project>(b.project)
  // sync only when the stored values change, so a reload does not wipe what is being typed
  useEffect(() => setP(b.project), [b.project.topic, b.project.aspect_ratio, b.project.outline]) // eslint-disable-line react-hooks/exhaustive-deps
  const [saving, badge] = useSaved()
  const [drag, setDrag] = useState<{ id: string; over: string | null } | null>(null)
  const busy = b.jobs.some((j) => j.kind === 'script' && !j.scene_id && active(j))
  const save = (next: Project) => saving(() => run('project_update', { project: next }))
  const move = (ids: string[]) => run('scene_reorder', { projectId: b.project.id, ids })
  const ids = b.scenes.map((s) => s.id)
  const drop = (target: string) => {
    if (!drag || drag.id === target) return setDrag(null)
    const rest = ids.filter((i) => i !== drag.id)
    rest.splice(rest.indexOf(target) + (ids.indexOf(drag.id) < ids.indexOf(target) ? 1 : 0), 0, drag.id)
    setDrag(null)
    move(rest)
  }
  const total = b.scenes.reduce((n, s) => n + (s.duration_ms ?? readMs(s.narration)), 0)
  const outline = b.project.outline.split('\n').filter(Boolean)
  return (
    <div className="script-grid">
      <div className="stack">
        <div className="row"><h3 className="grow">Cảnh</h3><span className="muted small">{b.scenes.length} cảnh · đọc khoảng {fmt(total)}</span></div>
        {b.scenes.map((s, i) => (
          <SceneEditor
            key={s.id}
            s={s}
            label={outline[i]}
            run={run}
            rewriting={b.jobs.some((j) => j.kind === 'script' && j.scene_id === s.id && active(j))}
            dragOver={drag?.over === s.id && drag.id !== s.id}
            onDragStart={() => setDrag({ id: s.id, over: null })}
            onDragOver={() => drag && drag.over !== s.id && setDrag({ ...drag, over: s.id })}
            onDrop={() => drop(s.id)}
            onDragEnd={() => setDrag(null)}
            onUp={i > 0 ? () => move(ids.map((x, k) => (k === i - 1 ? s.id : k === i ? ids[i - 1] : x))) : undefined}
            onDown={i < ids.length - 1 ? () => move(ids.map((x, k) => (k === i + 1 ? s.id : k === i ? ids[i + 1] : x))) : undefined}
          />
        ))}
        <button onClick={() => run('scene_add', { projectId: b.project.id })}>+ Thêm cảnh</button>
      </div>
      <aside className="stack">
        <div className="card">
          <div className="row"><label>Chủ đề</label>{badge}</div>
          <textarea rows={3} value={p.topic} onChange={(e) => setP({ ...p, topic: e.target.value })} onBlur={() => p.topic !== b.project.topic && save(p)} />
          <label>Tỷ lệ</label>
          <select value={p.aspect_ratio} onChange={(e) => save({ ...p, aspect_ratio: e.target.value })}>
            <option value="16:9">16:9 · YouTube</option>
            <option value="9:16">9:16 (Shorts)</option>
          </select>
          <button
            className="primary"
            disabled={busy || !p.topic.trim()}
            onClick={async () => {
              if (b.scenes.length && !(await ask('Viết lại kịch bản sẽ thay toàn bộ cảnh hiện có (tài sản cũ vẫn giữ). Tiếp tục?'))) return
              await save(p)
              run('script_generate', { projectId: b.project.id })
            }}
          >
            {busy ? 'Claude đang viết…' : b.scenes.length ? 'Viết lại toàn bộ (Claude)' : 'Viết dàn ý + kịch bản (Claude)'}
          </button>
          {b.scenes.length > 0 && <span className="muted small">Viết lại sẽ thay {b.scenes.length} cảnh hiện có. Giọng và shot đã sinh được giữ lại cho đến khi bạn sinh lại.</span>}
        </div>
        {outline.length > 0 && (
          <div className="card">
            <b>Dàn ý</b>
            <ol className="outline">
              {outline.map((l, i) => <li key={i}><span>{l}</span>{b.scenes[i] && <span className="muted mono small">{fmt(b.scenes[i].duration_ms ?? readMs(b.scenes[i].narration))}</span>}</li>)}
            </ol>
          </div>
        )}
        {workspace && (
          <div className="card">
            <b>Quy tắc của không gian</b>
            <span className="muted small">{workspace.checklist.items.join(' · ')}</span>
            <span className="muted small">Sửa trong Cài đặt của không gian.</span>
          </div>
        )}
      </aside>
    </div>
  )
}

/** Reading time estimate for Vietnamese narration, ~14 characters per second (same as the mock voice). */
const readMs = (text: string) => Math.round((text.trim().length / 14) * 1000)

function SceneEditor({ s, label, run, rewriting, dragOver, onDragStart, onDragOver, onDrop, onDragEnd, onUp, onDown }: {
  s: Scene
  label?: string
  run: Run
  rewriting: boolean
  dragOver: boolean
  onDragStart: () => void
  onDragOver: () => void
  onDrop: () => void
  onDragEnd: () => void
  onUp?: () => void
  onDown?: () => void
}) {
  const [v, setV] = useState(s)
  useEffect(() => setV(s), [s.narration, s.visual_prompt, s.idx]) // eslint-disable-line react-hooks/exhaustive-deps
  const [saving, badge] = useSaved()
  const [draggable, setDraggable] = useState(false)
  const save = () =>
    (v.narration !== s.narration || v.visual_prompt !== s.visual_prompt) &&
    saving(() => run('scene_update', { id: s.id, narration: v.narration, visualPrompt: v.visual_prompt }))
  const est = readMs(v.narration)
  return (
    <div
      className={`card scene ${dragOver ? 'drag-over' : ''}`}
      draggable={draggable}
      onDragStart={(e) => {
        e.dataTransfer.effectAllowed = 'move'
        onDragStart()
      }}
      onDragOver={(e) => {
        e.preventDefault()
        onDragOver()
      }}
      onDrop={(e) => {
        e.preventDefault()
        onDrop()
      }}
      onDragEnd={() => {
        setDraggable(false)
        onDragEnd()
      }}
    >
      <div className="row">
        <span className="handle" title="Kéo để đổi thứ tự" onMouseDown={() => setDraggable(true)} onMouseUp={() => setDraggable(false)}>⠿</span>
        <b>{s.idx + 1}</b>
        {label && <span className="pill step2">{label}</span>}
        <span className={`small ${est > 30000 ? 'bad' : 'muted'}`} title="Ước tính theo 14 ký tự/giây">
          đọc ≈ {fmt(est)}{est > 30000 && ' · dài hơn 30 giây, một shot không phủ hết'}
        </span>
        {s.duration_ms != null && <span className="muted small">· giọng thật {fmt(s.duration_ms)}</span>}
        {badge}
        <span className="grow" />
        <button aria-label="Lên trên" disabled={!onUp} onClick={onUp}>↑</button>
        <button aria-label="Xuống dưới" disabled={!onDown} onClick={onDown}>↓</button>
        <button disabled={rewriting} onClick={() => run('scene_rewrite', { sceneId: s.id })}>{rewriting ? 'Đang viết lại…' : 'Viết lại cảnh này'}</button>
        <button className="danger" onClick={async () => (await ask(`Xóa cảnh ${s.idx + 1}?`)) && run('scene_delete', { id: s.id })}>Xóa</button>
      </div>
      <label>Lời đọc</label>
      <textarea rows={2} value={v.narration} onChange={(e) => setV({ ...v, narration: e.target.value })} onBlur={save} />
      <label>Mô tả hình ảnh (prompt)</label>
      <textarea rows={2} value={v.visual_prompt} onChange={(e) => setV({ ...v, visual_prompt: e.target.value })} onBlur={save} />
    </div>
  )
}

const active = (j: Job) => j.status === 'queued' || j.status === 'running'

function MediaTab({ b, run }: TabProps) {
  const [resolution, setResolution] = useState('720p')
  const [draft, setDraft] = useState(false)
  const pid = b.project.id
  const versions = (s: Scene, kind: string) => b.assets.filter((a) => a.scene_id === s.id && a.kind === kind).sort((x, y) => y.version - x.version)
  const sceneJob = (s: Scene, kind: string) => b.jobs.find((j) => j.scene_id === s.id && j.kind === kind && active(j))

  const all = () => confirmShots(b, run, draft, resolution, false)
  // shot length follows the voice: without one it defaults to 5 s and will not match later
  const shot = async (s: Scene, voicePending: boolean) => {
    if (s.duration_ms == null) {
      const msg = voicePending ? 'Giọng của cảnh này đang được sinh.' : 'Cảnh này chưa có giọng.'
      if (!voicePending && (await ask(`${msg} Độ dài shot dựa theo giọng đọc.

Sinh giọng trước? (khuyên dùng)`, { okLabel: 'Sinh giọng trước', cancelLabel: 'Không' })))
        return run('voice_generate', { sceneId: s.id })
      if (!(await ask(`${msg}
Vẫn sinh shot dài mặc định 5 giây?`, { okLabel: 'Vẫn sinh 5 giây', cancelLabel: 'Hủy' }))) return
    }
    return run('shot_generate', { sceneId: s.id, draft, resolution })
  }
  const importFile = async (kind: 'video' | 'music') => {
    const path = await open({ multiple: false, filters: [kind === 'video' ? { name: 'Video', extensions: ['mp4', 'mov', 'mkv', 'webm'] } : { name: 'Âm thanh', extensions: ['mp3', 'wav', 'm4a', 'aac', 'ogg', 'flac'] }] })
    if (typeof path === 'string') run('asset_import', { projectId: pid, path, kind })
  }
  const imports = b.assets.filter((a) => !a.scene_id && (a.kind === 'video' || a.kind === 'music'))
  const [library, setLibrary] = useState<LibraryItem[]>([])
  useEffect(() => {
    call<LibraryItem[]>('library_list', { workspace: b.project.workspace_id }).then(setLibrary).catch(() => setLibrary([]))
  }, [b.project.workspace_id])

  return (
    <div className="stack">
      <div className="row toolbar">
        <button onClick={() => run('voice_generate_all', { projectId: pid })} disabled={!b.scenes.length}>Sinh giọng tất cả cảnh</button>
        <select value={resolution} onChange={(e) => setResolution(e.target.value)}>
          {['480p', '720p', '1080p', '4k'].map((r) => <option key={r}>{r}</option>)}
        </select>
        <label className="inline"><input type="checkbox" checked={draft} onChange={(e) => setDraft(e.target.checked)} /> Bản nháp (4s, rẻ)</label>
        <button className="primary" onClick={all} disabled={!b.scenes.length}>Sinh cảnh tất cả…</button>
        <span className="grow" />
        <button onClick={() => importFile('video')}>Nhập video quay màn hình</button>
        <button onClick={() => importFile('music')}>Nhập nhạc nền</button>
        <select value="" onChange={(e) => e.target.value && run('library_use', { projectId: pid, id: e.target.value })} disabled={!library.length} aria-label="Lấy từ thư viện" title={library.length ? '' : 'Thư viện của không gian đang trống'}>
          <option value="">Từ thư viện…</option>
          {library.map((it) => <option key={it.id} value={it.id}>{{ intro: 'Intro', outro: 'Outro', music: 'Nhạc', shot: 'Cảnh' }[it.kind]}: {it.name}</option>)}
        </select>
      </div>
      <p className="muted small">Bước 4 (shot list) dùng độ dài giọng đọc: nên sinh giọng trước, mỗi shot dài 4–30 giây theo giọng.</p>
      {!b.scenes.length && <div className="muted">Chưa có cảnh. Viết kịch bản ở tab đầu.</div>}
      {b.scenes.map((s) => {
        const voices = versions(s, 'voice')
        const shots = versions(s, 'video')
        const vj = sceneJob(s, 'voice')
        const sj = sceneJob(s, 'video')
        return (
          <div key={s.id} className="card media-row">
            <div className="media-text">
              <b>Cảnh {s.idx + 1}</b> <span className="muted">{s.duration_ms != null ? fmt(s.duration_ms) : 'chưa có giọng'}</span>
              <p>{s.narration || <i className="muted">trống</i>}</p>
              <p className="muted small">{s.visual_prompt}</p>
            </div>
            <div className="media-col">
              <button disabled={!!vj} onClick={() => run('voice_generate', { sceneId: s.id })}>{vj ? 'Đang sinh giọng…' : voices.length ? 'Sinh lại giọng' : 'Sinh giọng'}</button>
              {voices[0] && <audio controls src={fileUrl(voices[0].path)} />}
              {voices.length > 1 && <span className="muted small">{voices.length} phiên bản giọng</span>}
            </div>
            <div className="media-col">
              <button disabled={!!sj} onClick={() => shot(s, !!vj)}>
                {sj ? `Đang sinh cảnh ${Math.round((sj.progress ?? 0) * 100)}%` : shots.length ? 'Sinh lại (phiên bản mới)' : 'Sinh cảnh'}
              </button>
              <div className="versions">
                {shots.map((a) => <ShotThumb key={a.id} a={a} assets={b.assets} />)}
              </div>
            </div>
          </div>
        )
      })}
      {!!imports.length && (
        <div className="card">
          <b>Tệp đã nhập</b>
          <ul>{imports.map((a) => <li key={a.id}>{a.kind === 'video' ? '🎞' : '🎵'} {a.path.split(/[\\/]/).pop()} · {fmt(meta(a).duration_ms ?? 0)}</li>)}</ul>
          <span className="muted small">Đưa lên timeline ở tab Dựng.</span>
        </div>
      )}
    </div>
  )
}

function ShotThumb({ a, assets }: { a: Asset; assets: Asset[] }) {
  const m = meta(a)
  return (
    <figure className="shot">
      <video src={fileUrl(previewPath(assets, a))} controls muted preload="metadata" />
      <figcaption>v{a.version} · {fmt(m.duration_ms ?? 0)}{m.credits != null && ` · ${m.credits} cr`}</figcaption>
    </figure>
  )
}

function ExportTab({ b, run }: TabProps) {
  const job = b.jobs.find((j) => j.kind === 'export' && active(j))
  const exports = b.assets.filter((a) => a.kind === 'export').sort((x, y) => y.version - x.version)
  return (
    <div className="stack">
      <div className="row toolbar">
        <button disabled={!!job} onClick={() => run('export_start', { projectId: b.project.id, preview: true })}>Xuất bản xem nhanh (540p)</button>
        <button className="primary" disabled={!!job} onClick={() => run('export_start', { projectId: b.project.id, preview: false })}>Xuất MP4 1080p</button>
        {job && <button className="danger" onClick={() => run('job_cancel', { id: job.id })}>Hủy xuất</button>}
      </div>
      {job && (
        <div>
          <div className="bar big"><div style={{ width: `${(job.progress ?? 0) * 100}%` }} /></div>
          <span>{job.status === 'queued' ? 'Đang chờ…' : `${Math.round((job.progress ?? 0) * 100)}%`}</span>
        </div>
      )}
      <p className="muted small">Xuất dùng bản gốc (không dùng proxy), H.264 + AAC, tỷ lệ {b.project.aspect_ratio}.</p>
      <StaleBanner b={b} run={run} />
      {!b.status.export_current && b.status.has_export && <div className="banner warn">Bản xuất 1080p mới nhất không khớp timeline hiện tại. Xuất lại để có bản đúng.</div>}
      {exports.map((a) => (
        <div key={a.id} className="card">
          <div>
            <b>{meta(a).preview ? 'Xem nhanh' : 'Bản xuất'} v{a.version}</b> <span className="muted">{fmt(meta(a).duration_ms ?? 0)} · {meta(a).width}×{meta(a).height}</span>{' '}
            {meta(a).clips_hash && !meta(a).preview && (b.status.export_current && a === exports.find((e) => !meta(e).preview) ? <span className="pill ok">khớp timeline</span> : <span className="pill">cũ</span>)}
          </div>
          <video className="export-video" src={fileUrl(a.path)} controls />
          <code className="small">{a.path}</code>
        </div>
      ))}
    </div>
  )
}

function YouTube({ b, run }: TabProps) {
  const copy = (t: string) => navigator.clipboard?.writeText(t)
  const [title, setTitle] = useState(b.project.title)
  const [desc, setDesc] = useState(`${b.project.topic}\n\nNội dung được tạo với sự hỗ trợ của AI.`)
  const [url, setUrl] = useState(b.project.youtube_url)
  const done = !!b.project.published_at
  return (
    <div className="card">
      <b>Đăng lên YouTube</b>
      <div className="row"><label className="grow">Tiêu đề</label><button className="link-btn" onClick={() => copy(title)}>Sao chép</button></div>
      <input value={title} onChange={(e) => setTitle(e.target.value)} />
      <div className="row"><label className="grow">Mô tả</label><button className="link-btn" onClick={() => copy(desc)}>Sao chép</button></div>
      <textarea rows={4} value={desc} onChange={(e) => setDesc(e.target.value)} />
      <button onClick={() => call('open_studio').catch(() => {})}>Mở YouTube Studio ↗</button>
      <div className="banner info small">Nhớ bật khai báo “Nội dung bị thay đổi hoặc tạo bằng AI” khi tải lên. Ứng dụng không đăng tự động.</div>
      {b.project.ready && (done ? (
        <button onClick={() => run('project_publish', { id: b.project.id, published: false, url: '' })}>Bỏ đánh dấu đã đăng</button>
      ) : (
        <>
          <input value={url} onChange={(e) => setUrl(e.target.value)} placeholder="https://youtu.be/… (có thể bỏ trống)" aria-label="Liên kết YouTube" />
          <button className="primary" onClick={() => run('project_publish', { id: b.project.id, published: true, url })}>Đánh dấu đã đăng</button>
        </>
      ))}
      {!b.project.ready && <span className="muted small">Qua kiểm tra và bấm “Sẵn sàng đăng” để đánh dấu đã đăng.</span>}
    </div>
  )
}

function CheckTab({ b, run }: TabProps) {
  const ticks: boolean[] = JSON.parse(b.project.checklist_json)
  const allOk = ticks.length > 0 && ticks.every(Boolean)
  const blockers = b.status.blockers
  const save = (next: boolean[], ready = b.project.ready && next.every(Boolean) && !blockers.length) =>
    run('project_update', { project: { ...b.project, checklist_json: JSON.stringify(next), ready } })
  return (
    <div className="stack">
      <h3>Kiểm tra tự động</h3>
      {blockers.length ? (
        <ul className="autocheck">{blockers.map((x) => <li key={x} className="bad">✗ {x}</li>)}</ul>
      ) : (
        <p className="ok">✓ Mọi cảnh có giọng và shot, timeline đủ tài sản, bản xuất 1080p khớp timeline.</p>
      )}
      {b.project.ready && blockers.length > 0 && <div className="banner warn">Dự án đang đánh dấu sẵn sàng nhưng đã thay đổi sau đó. Xem lại các mục trên.</div>}
      <h3>Danh sách kiểm tra của không gian</h3>
      {b.checklist_items.map((item, i) => (
        <label key={i} className="check">
          <input type="checkbox" checked={!!ticks[i]} onChange={(e) => save(ticks.map((t, k) => (k === i ? e.target.checked : t)))} /> {item}
        </label>
      ))}
      <div className="row">
        <button className="primary" disabled={!allOk || blockers.length > 0 || b.project.ready} onClick={() => save(ticks, true)}>Sẵn sàng đăng</button>
        {!b.project.ready && (blockers.length > 0 || !allOk) && <span className="muted small">Cần qua kiểm tra tự động và tick hết danh sách.</span>}
        {b.project.ready && <button onClick={() => save(ticks, false)}>Bỏ đánh dấu</button>}
      </div>
    </div>
  )
}

