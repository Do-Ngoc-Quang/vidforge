import { listen } from '@tauri-apps/api/event'
import { ask, message, open } from '@tauri-apps/plugin-dialog'
import { useCallback, useEffect, useRef, useState } from 'react'
import { call, errText, fileUrl, fmt, meta, previewPath, type Asset, type Bundle, type Job, type Project, type Scene, type Workspace } from './api'
import Jobs from './Jobs'
import Timeline from './Timeline'

const TABS = ['1–2 Ý tưởng & kịch bản', '3–5 Giọng & cảnh', '6 Dựng', '7 Xuất', '8 Kiểm tra & đăng'] as const

export default function ProjectView({ id, workspace }: { id: string; workspace?: Workspace }) {
  const [b, setB] = useState<Bundle | null>(null)
  const [tab, setTab] = useState<(typeof TABS)[number]>(TABS[0])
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
  return (
    <div className="project">
      <header className="project-head">
        <h2>{b.project.title}</h2>
        <span className="muted">{workspace?.name} · {b.project.aspect_ratio}</span>
        {b.project.ready && <span className="pill ok">Sẵn sàng đăng</span>}
      </header>
      <nav className="tabs">
        {TABS.map((t) => (
          <button key={t} className={t === tab ? 'active' : ''} onClick={() => setTab(t)}>{t}</button>
        ))}
      </nav>
      {error && <div className="error" onClick={() => setError('')}>{error}</div>}
      <section className="tab-body">
        {tab === TABS[0] && <ScriptTab b={b} run={run} />}
        {tab === TABS[1] && <MediaTab b={b} run={run} />}
        {tab === TABS[2] && <Timeline b={b} run={run} />}
        {tab === TABS[3] && <ExportTab b={b} run={run} />}
        {tab === TABS[4] && <CheckTab b={b} run={run} />}
      </section>
      <Jobs jobs={b.jobs} scenes={b.scenes} run={run} />
    </div>
  )
}

type Run = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>
type TabProps = { b: Bundle; run: Run }

function ScriptTab({ b, run }: TabProps) {
  const [p, setP] = useState<Project>(b.project)
  useEffect(() => setP(b.project), [b.project])
  const busy = b.jobs.some((j) => j.kind === 'script' && (j.status === 'queued' || j.status === 'running'))
  const save = (next: Project) => run('project_update', { project: next })
  return (
    <div className="stack">
      <label>Chủ đề</label>
      <textarea rows={3} value={p.topic} onChange={(e) => setP({ ...p, topic: e.target.value })} onBlur={() => save(p)} />
      <div className="row">
        <label>Tỷ lệ</label>
        <select value={p.aspect_ratio} onChange={(e) => save({ ...p, aspect_ratio: e.target.value })}>
          <option value="16:9">16:9</option>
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
          {busy ? 'Claude đang viết…' : 'Viết dàn ý + kịch bản (Claude)'}
        </button>
      </div>
      {b.project.outline && (
        <div className="card">
          <b>Dàn ý</b>
          <ol>{b.project.outline.split('\n').map((l, i) => <li key={i}>{l}</li>)}</ol>
        </div>
      )}
      {b.scenes.map((s) => <SceneEditor key={s.id} s={s} run={run} />)}
      <button onClick={() => run('scene_add', { projectId: b.project.id })}>+ Thêm cảnh</button>
    </div>
  )
}

function SceneEditor({ s, run }: { s: Scene; run: Run }) {
  const [v, setV] = useState(s)
  useEffect(() => setV(s), [s])
  const save = () => (v.narration !== s.narration || v.visual_prompt !== s.visual_prompt) && run('scene_update', { id: s.id, narration: v.narration, visualPrompt: v.visual_prompt })
  return (
    <div className="card scene">
      <div className="row">
        <b>Cảnh {s.idx + 1}</b>
        {s.duration_ms != null && <span className="muted">giọng {fmt(s.duration_ms)}</span>}
        <span className="grow" />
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

  const all = async () => {
    const est = (await call<{ count: number; credits: number; note: string }>('shot_estimate', { projectId: pid, draft, resolution }).catch(() => null))
    if (!est) return run('shot_estimate', { projectId: pid, draft, resolution }) // shows the error
    if (!est.count) return message('Chưa có cảnh nào có mô tả hình ảnh.')
    if (await ask(`Gửi ${est.count} shot cho Higgsfield (${resolution}${draft ? ', bản nháp' : ''}).\nƯớc tính ≈ ${est.credits} credit.\n(${est.note})\nTiếp tục?`))
      run('shots_generate_all', { projectId: pid, draft, resolution })
  }
  const importFile = async (kind: 'video' | 'music') => {
    const path = await open({ multiple: false, filters: [kind === 'video' ? { name: 'Video', extensions: ['mp4', 'mov', 'mkv', 'webm'] } : { name: 'Âm thanh', extensions: ['mp3', 'wav', 'm4a', 'aac', 'ogg', 'flac'] }] })
    if (typeof path === 'string') run('asset_import', { projectId: pid, path, kind })
  }
  const imports = b.assets.filter((a) => !a.scene_id && (a.kind === 'video' || a.kind === 'music'))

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
              <button disabled={!!sj} onClick={() => run('shot_generate', { sceneId: s.id, draft, resolution })}>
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
      {exports.map((a) => (
        <div key={a.id} className="card">
          <b>{meta(a).preview ? 'Xem nhanh' : 'Bản xuất'} v{a.version}</b> <span className="muted">{fmt(meta(a).duration_ms ?? 0)} · {meta(a).width}×{meta(a).height}</span>
          <video className="export-video" src={fileUrl(a.path)} controls />
          <code className="small">{a.path}</code>
        </div>
      ))}
    </div>
  )
}

function CheckTab({ b, run }: TabProps) {
  const ticks: boolean[] = JSON.parse(b.project.checklist_json)
  const allOk = ticks.length > 0 && ticks.every(Boolean)
  const hasExport = b.assets.some((a) => a.kind === 'export' && !meta(a).preview)
  const save = (next: boolean[], ready = b.project.ready && next.every(Boolean)) =>
    run('project_update', { project: { ...b.project, checklist_json: JSON.stringify(next), ready } })
  return (
    <div className="stack">
      <p>Danh sách kiểm tra của không gian. Nút “Sẵn sàng đăng” chỉ bật khi tick hết.</p>
      {b.checklist_items.map((item, i) => (
        <label key={i} className="check">
          <input type="checkbox" checked={!!ticks[i]} onChange={(e) => save(ticks.map((t, k) => (k === i ? e.target.checked : t)))} /> {item}
        </label>
      ))}
      {!hasExport && <p className="muted">Chưa có bản xuất 1080p.</p>}
      <div className="row">
        <button className="primary" disabled={!allOk || b.project.ready} onClick={() => save(ticks, true)}>Sẵn sàng đăng</button>
        {b.project.ready && <button onClick={() => save(ticks, false)}>Bỏ đánh dấu</button>}
      </div>
      <div className="card warn">
        Đăng thủ công trên YouTube Studio. Nhớ bật khai báo <b>nội dung bị thay đổi hoặc tạo bằng AI</b> khi tải lên. Ứng dụng không đăng tự động.
      </div>
    </div>
  )
}
