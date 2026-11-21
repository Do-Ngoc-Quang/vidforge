import { listen } from '@tauri-apps/api/event'
import { ask } from '@tauri-apps/plugin-dialog'
import { useCallback, useEffect, useState } from 'react'
import { call, errText, fileUrl, when, wsColor, type Card, type Project, type Workspace } from './api'
import { Board, Home } from './Board'
import ProjectView from './Project'

type Local = { ollama_ok: boolean; model: string; tts_ok: boolean; sd_ok: boolean; sd: string; ollama: string; tts_python: string }
type Info = { local: Local | null; mode: string; warning: string | null; data_dir: string; ffmpeg: boolean; ffprobe: boolean; higgsfield_cli: boolean; elevenlabs_key: string; anthropic_key: string; providers: string[] }

/** The checks shown in the provider card: tools that must exist for the current mode. */
const checks = (i: Info) => [i.ffmpeg, i.ffprobe, ...(i.local ? [i.local.ollama_ok, i.local.tts_ok, i.local.sd_ok] : [i.higgsfield_cli])]

export default function App() {
  const [info, setInfo] = useState<Info | null>(null)
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [projects, setProjects] = useState<Card[]>([])
  const [filter, setFilter] = useState('')
  const [archived, setArchived] = useState(false)
  const [current, setCurrent] = useState<string | null>(null)
  const [creating, setCreating] = useState(false)
  const [error, setError] = useState('')

  const reloadProjects = useCallback(
    () => call<Card[]>('project_list', { includeArchived: archived }).then(setProjects).catch((e) => setError(errText(e))),
    [archived],
  )

  useEffect(() => {
    call<Info>('providers_check').then(setInfo).catch((e) => setError(errText(e)))
    const load = () => call<Workspace[]>('workspace_list').then(setWorkspaces)
    load()
    const un = listen('workspaces-changed', load)
    return () => void un.then((f) => f())
  }, [])

  useEffect(() => {
    reloadProjects()
    // job progress events are frequent: refresh the cards at most every 500 ms
    let t = 0
    const soon = () => {
      clearTimeout(t)
      t = window.setTimeout(reloadProjects, 500)
    }
    const uns = [listen('project-changed', soon), listen('job-updated', soon)]
    return () => {
      clearTimeout(t)
      uns.forEach((u) => u.then((f) => f()))
    }
  }, [reloadProjects])

  const act = async (cmd: string, args: Record<string, unknown>) => {
    setError('')
    try {
      const r = await call<Project | null>(cmd, args)
      await reloadProjects()
      return r
    } catch (e) {
      setError(errText(e))
    }
  }

  // Ctrl+0 home, Ctrl+1..9 workspace boards, Ctrl+N new project, Ctrl+K quick open
  const [palette, setPalette] = useState(false)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.shiftKey) return
      const k = e.key.toLowerCase()
      if (k === 'k') setPalette((v) => !v)
      else if (k === 'n') setCreating(true)
      else if (k === '0') (setFilter(''), setCurrent(null))
      else if (/^[1-9]$/.test(k) && workspaces[+k - 1]) (setFilter(workspaces[+k - 1].slug), setCurrent(null))
      else return
      e.preventDefault()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [workspaces])

  const wsName = (slug: string) => workspaces.find((w) => w.slug === slug)?.name ?? slug
  const shown = projects.filter((p) => !filter || p.workspace_id === filter)
  const currentProject = projects.find((p) => p.id === current)
  const filterWs = workspaces.find((w) => w.slug === filter)

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          <span className="logo">▶</span>
          VidForge
          {info && <span className={`badge ${info.mode}`} title={info.warning ?? 'Mọi nhà cung cấp là bản giả lập, không tốn credit'}>{info.mode === 'demo' ? 'Demo' : info.mode === 'local' ? 'Local' : info.mode}</span>}
        </div>
        <button className="search" onClick={() => setPalette(true)} title="Ctrl+K">
          <span>Tìm dự án, ý tưởng…</span>
          <kbd>Ctrl K</kbd>
        </button>
        <button className="primary newbtn" onClick={() => setCreating(true)} title="Ctrl+N">+ Dự án mới</button>
        <ul className="nav">
          <li className={!filter && !current ? 'active' : ''} onClick={() => (setFilter(''), setCurrent(null))}>⌂ Trang chủ</li>
        </ul>
        <h4>Không gian</h4>
        <ul className="nav">
          {workspaces.map((w) => (
            <li key={w.slug} className={filter === w.slug && !current ? 'active' : ''} onClick={() => (setFilter(w.slug), setCurrent(null))}>
              <i className="dot" style={{ background: wsColor(workspaces, w.slug) }} />
              <span className="grow">{w.name}</span>
              <span className="muted small">{projects.filter((p) => p.workspace_id === w.slug && !p.archived).length || 0}</span>
            </li>
          ))}
        </ul>
        <h4>Gần đây</h4>
        <ul className="nav recent">
          {[...projects].filter((p) => !p.archived).sort((x, y) => y.updated_at.localeCompare(x.updated_at)).slice(0, 4).map((p) => (
            <li key={p.id} className={current === p.id ? 'active' : ''} onClick={() => setCurrent(p.id)} title={p.title}>
              <span className="thumb">{p.thumb ? <video src={fileUrl(p.thumb) + '#t=0.5'} muted preload="metadata" /> : null}</span>
              <span className="grow">{p.title}</span>
            </li>
          ))}
          {!projects.length && <li className="muted">Chưa có dự án</li>}
        </ul>
        <label className="inline small muted"><input type="checkbox" checked={archived} onChange={(e) => setArchived(e.target.checked)} /> Hiện dự án đã lưu trữ</label>
        <span className="grow" />
        {info && (
          <details className="checks provider">
            <summary>
              <i className="dot" style={{ background: info.ffmpeg && info.ffprobe ? '#f2b01e' : '#d64541' }} />
              <b>Nhà cung cấp</b>
              <span className="muted small">{checks(info).filter(Boolean).length}/{checks(info).length} sẵn sàng</span>
            </summary>
            <ul>
              <li className={info.ffmpeg ? 'ok' : 'bad'}>ffmpeg {info.ffmpeg ? 'có' : 'thiếu'}</li>
              <li className={info.ffprobe ? 'ok' : 'bad'}>ffprobe {info.ffprobe ? 'có' : 'thiếu'}</li>
              {info.local ? (
                <>
                  <li className={info.local.ollama_ok ? 'ok' : 'bad'} title={info.local.ollama}>Ollama ({info.local.model}) {info.local.ollama_ok ? 'có' : 'thiếu'}</li>
                  <li className={info.local.tts_ok ? 'ok' : 'bad'} title={info.local.tts_python}>VieNeu-TTS {info.local.tts_ok ? 'có' : 'thiếu'}</li>
                  <li className={info.local.sd_ok ? 'ok' : 'bad'} title={info.local.sd}>Stable Diffusion (hình) {info.local.sd_ok ? 'có' : 'thiếu'}</li>
                </>
              ) : (
                <>
                  <li>Higgsfield CLI: {info.higgsfield_cli ? 'đã cài' : 'chưa cài'} (demo không gọi)</li>
                  <li>ElevenLabs: {info.elevenlabs_key}</li>
                  <li>Anthropic: {info.anthropic_key}</li>
                </>
              )}
              <li>Đang dùng: {info.providers.join(', ')}</li>
              {info.warning && <li className={info.mode === 'local' ? 'muted' : 'bad'}>{info.warning}</li>}
              <li className="muted small">Dữ liệu: {info.data_dir}</li>
            </ul>
          </details>
        )}
        {info && <div className="muted small provider-note">{info.mode === 'demo' ? 'Đang chạy mock · không gọi dịch vụ thật' : info.mode === 'local' ? 'Chữ, giọng và hình chạy local · không tốn phí' : info.mode}</div>}
        {error && <div className="error" onClick={() => setError('')}>{error}</div>}
      </aside>
      <main className="main">
        {current ? (
          <>
            {currentProject && (
              <div className="crumb">
                <i className="dot" style={{ background: wsColor(workspaces, currentProject.workspace_id) }} />
                <button className="link-btn" onClick={() => (setFilter(currentProject.workspace_id), setCurrent(null))}>{wsName(currentProject.workspace_id)}</button>
                <span className="muted">/</span>
                <b>{currentProject.title}</b>
                <span className="grow" />
                <ProjectMenu
                  p={currentProject}
                  onRename={(title) => act('project_update', { project: { ...currentProject, title } })}
                  onDuplicate={async () => {
                    const d = await act('project_duplicate', { id: currentProject.id })
                    if (d) setCurrent(d.id)
                  }}
                  onArchive={async () => {
                    if (!currentProject.archived && !(await ask(`Lưu trữ "${currentProject.title}"? Dự án và tệp vẫn giữ nguyên, chỉ ẩn khỏi danh sách.`))) return
                    await act('project_archive', { id: currentProject.id, archived: !currentProject.archived })
                    if (!currentProject.archived) setCurrent(null)
                  }}
                />
              </div>
            )}
            <ProjectView key={current} id={current} workspace={workspaces.find((w) => w.slug === currentProject?.workspace_id)} />
          </>
        ) : filterWs ? (
          <Board ws={filterWs} color={wsColor(workspaces, filterWs.slug)} projects={projects} onOpen={setCurrent} onError={setError} onNew={() => setCreating(true)} />
        ) : (
          <Home workspaces={workspaces} projects={projects} onWorkspace={setFilter} onOpen={setCurrent} />
        )}
      </main>
      {palette && (
        <Palette
          workspaces={workspaces}
          projects={projects}
          onClose={() => setPalette(false)}
          onPick={(kind, id) => {
            setPalette(false)
            if (kind === 'project') setCurrent(id)
            else if (kind === 'ws') (setFilter(id), setCurrent(null))
            else if (id === 'home') (setFilter(''), setCurrent(null))
            else setCreating(true)
          }}
        />
      )}
      {creating && (
        <NewProject
          workspaces={workspaces}
          defaultWs={filter || workspaces[0]?.slug || ''}
          onClose={() => setCreating(false)}
          onCreate={async (args) => {
            const p = await act('project_create', args)
            if (p) {
              setCreating(false)
              setCurrent(p.id)
            }
          }}
        />
      )}
    </div>
  )
}

/** The "..." menu of the open project: rename, duplicate, archive. */
function ProjectMenu({ p, onRename, onDuplicate, onArchive }: {
  p: Card
  onRename: (title: string) => unknown
  onDuplicate: () => unknown
  onArchive: () => unknown
}) {
  const [menu, setMenu] = useState(false)
  const [editing, setEditing] = useState(false)
  const [title, setTitle] = useState(p.title)
  const commit = () => {
    setEditing(false)
    if (title.trim() && title !== p.title) onRename(title.trim())
    else setTitle(p.title)
  }
  return (
    <div className="pmenu">
      {editing && (
        <input autoFocus value={title} aria-label="Tên dự án" onChange={(e) => setTitle(e.target.value)} onBlur={commit} onKeyDown={(e) => (e.key === 'Enter' ? commit() : e.key === 'Escape' && (setTitle(p.title), setEditing(false)))} />
      )}
      <button className="menu-btn" aria-label="Tùy chọn dự án" onClick={() => setMenu(!menu)}>⋯</button>
      {menu && (
        <div className="menu" onMouseLeave={() => setMenu(false)}>
          <button onClick={() => (setMenu(false), setEditing(true))}>Đổi tên</button>
          <button onClick={() => (setMenu(false), onDuplicate())}>Nhân bản (giữ kịch bản)</button>
          <button onClick={() => (setMenu(false), onArchive())}>{p.archived ? 'Bỏ lưu trữ' : 'Lưu trữ'}</button>
        </div>
      )}
    </div>
  )
}

type Hit = { kind: 'project' | 'ws' | 'cmd'; id: string; label: string; hint: string }
/** Ctrl+K: type to jump to a project, a workspace or a command. */
function Palette({ workspaces, projects, onClose, onPick }: {
  workspaces: Workspace[]
  projects: Card[]
  onClose: () => void
  onPick: (kind: Hit['kind'], id: string) => void
}) {
  const [q, setQ] = useState('')
  const [i, setI] = useState(0)
  // accent-insensitive match: "tai chinh" finds "Tài chính"
  const norm = (s: string) => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/đ/g, 'd').replace(/Đ/g, 'D').toLowerCase()
  const all: Hit[] = [
    { kind: 'cmd', id: 'new', label: 'Dự án mới', hint: 'Ctrl+N' },
    { kind: 'cmd', id: 'home', label: 'Trang chủ', hint: 'Ctrl+0' },
    ...workspaces.map((w, n) => ({ kind: 'ws' as const, id: w.slug, label: w.name, hint: n < 9 ? `Ctrl+${n + 1}` : 'không gian' })),
    ...projects.filter((p) => !p.archived).map((p) => ({ kind: 'project' as const, id: p.id, label: p.title, hint: workspaces.find((w) => w.slug === p.workspace_id)?.name ?? '' })),
  ]
  const hits = all.filter((h) => !q.trim() || norm(`${h.label} ${h.hint}`).includes(norm(q.trim()))).slice(0, 12)
  const pick = (h?: Hit) => h && onPick(h.kind, h.id)
  return (
    <div className="modal-backdrop" onMouseDown={onClose}>
      <div className="modal palette" role="dialog" aria-label="Mở nhanh" onMouseDown={(e) => e.stopPropagation()}>
        <input
          autoFocus
          value={q}
          placeholder="Tìm dự án, không gian, lệnh…"
          aria-label="Tìm nhanh"
          onChange={(e) => (setQ(e.target.value), setI(0))}
          onKeyDown={(e) => {
            if (e.key === 'Escape') onClose()
            else if (e.key === 'ArrowDown') (e.preventDefault(), setI(Math.min(i + 1, hits.length - 1)))
            else if (e.key === 'ArrowUp') (e.preventDefault(), setI(Math.max(i - 1, 0)))
            else if (e.key === 'Enter') pick(hits[i])
          }}
        />
        <ul className="hits" role="listbox">
          {hits.map((h, n) => (
            <li key={h.kind + h.id} role="option" aria-selected={n === i} className={n === i ? 'on' : ''} onMouseEnter={() => setI(n)} onClick={() => pick(h)}>
              <span className="pill">{{ project: 'dự án', ws: 'không gian', cmd: 'lệnh' }[h.kind]}</span>
              <span className="grow">{h.label}</span>
              <span className="muted small">{h.hint}</span>
            </li>
          ))}
          {!hits.length && <li className="muted">Không thấy gì</li>}
        </ul>
      </div>
    </div>
  )
}

function NewProject({ workspaces, defaultWs, onClose, onCreate }: {
  workspaces: Workspace[]
  defaultWs: string
  onClose: () => void
  onCreate: (args: Record<string, unknown>) => unknown
}) {
  const [f, setF] = useState({ workspace: defaultWs, title: '', topic: '', aspect_ratio: '' })
  const ws = workspaces.find((w) => w.slug === f.workspace)
  return (
    <div className="modal-backdrop" onMouseDown={onClose}>
      <div className="modal" role="dialog" aria-label="Dự án mới" onMouseDown={(e) => e.stopPropagation()} onKeyDown={(e) => e.key === 'Escape' && onClose()}>
        <h3>Dự án mới</h3>
        <label>Không gian</label>
        <select value={f.workspace} onChange={(e) => setF({ ...f, workspace: e.target.value })}>
          {workspaces.map((w) => <option key={w.slug} value={w.slug}>{w.name}</option>)}
        </select>
        {ws && <p className="muted small">Phong cách: {ws.style.visual}</p>}
        <label>Tên dự án</label>
        <input autoFocus value={f.title} onChange={(e) => setF({ ...f, title: e.target.value })} placeholder="Ví dụ: Vì sao kim tự tháp đứng vững 4500 năm" />
        <label>Chủ đề / ý tưởng</label>
        <textarea rows={3} value={f.topic} onChange={(e) => setF({ ...f, topic: e.target.value })} placeholder="Claude dùng chủ đề này để viết dàn ý và kịch bản" />
        <label>Tỷ lệ</label>
        <select value={f.aspect_ratio} onChange={(e) => setF({ ...f, aspect_ratio: e.target.value })}>
          <option value="">Mặc định của không gian ({ws?.aspect_ratio})</option>
          <option value="16:9">16:9 (YouTube)</option>
          <option value="9:16">9:16 (Shorts)</option>
        </select>
        <div className="row modal-actions">
          <span className="grow" />
          <button onClick={onClose}>Hủy</button>
          <button className="primary" disabled={!f.title.trim()} onClick={() => onCreate({ workspace: f.workspace, title: f.title, topic: f.topic, aspectRatio: f.aspect_ratio || null })}>
            Tạo dự án
          </button>
        </div>
      </div>
    </div>
  )
}
