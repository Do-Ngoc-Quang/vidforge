import { listen } from '@tauri-apps/api/event'
import { ask } from '@tauri-apps/plugin-dialog'
import { useCallback, useEffect, useState } from 'react'
import { call, errText, fileUrl, type Card, type Project, type Workspace } from './api'
import { Board, Home } from './Board'
import ProjectView from './Project'

type Info = { mode: string; warning: string | null; data_dir: string; ffmpeg: boolean; ffprobe: boolean; higgsfield_cli: boolean; elevenlabs_key: string; anthropic_key: string; providers: string[] }

/** "2026-11-21 09:34:00" (UTC from SQLite) -> local short date-time. */
const when = (s: string) => new Date(s.replace(' ', 'T') + 'Z').toLocaleString('vi-VN', { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' })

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

  const wsName = (slug: string) => workspaces.find((w) => w.slug === slug)?.name ?? slug
  const shown = projects.filter((p) => !filter || p.workspace_id === filter)
  const currentProject = projects.find((p) => p.id === current)
  const filterWs = workspaces.find((w) => w.slug === filter)

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          VidForge
          {info && <span className={`badge ${info.mode}`} title={info.warning ?? 'Mọi nhà cung cấp là bản giả lập, không tốn credit'}>{info.mode === 'demo' ? 'DEMO · mock' : info.mode}</span>}
        </div>
        {info && (
          <details className="checks">
            <summary>Kiểm tra nhà cung cấp</summary>
            <ul>
              <li className={info.ffmpeg ? 'ok' : 'bad'}>ffmpeg {info.ffmpeg ? 'có' : 'thiếu'}</li>
              <li className={info.ffprobe ? 'ok' : 'bad'}>ffprobe {info.ffprobe ? 'có' : 'thiếu'}</li>
              <li>Higgsfield CLI: {info.higgsfield_cli ? 'đã cài' : 'chưa cài'} (demo không gọi)</li>
              <li>ElevenLabs: {info.elevenlabs_key}</li>
              <li>Anthropic: {info.anthropic_key}</li>
              <li>Đang dùng: {info.providers.join(', ')}</li>
              {info.warning && <li className="bad">{info.warning}</li>}
              <li className="muted small">Dữ liệu: {info.data_dir}</li>
            </ul>
          </details>
        )}
        <h4>Không gian</h4>
        <ul className="list">
          <li className={!filter && !current ? 'active' : ''} onClick={() => (setFilter(''), setCurrent(null))}>Trang chủ</li>
          {workspaces.map((w) => (
            <li key={w.slug} className={filter === w.slug && !current ? 'active' : ''} onClick={() => (setFilter(w.slug), setCurrent(null))}>
              {w.name} <span className="muted small">{projects.filter((p) => p.workspace_id === w.slug && !p.archived).length || ''}</span>
            </li>
          ))}
        </ul>
        <div className="row section-head">
          <h4>Dự án</h4>
          <span className="grow" />
          <button className="primary small-btn" onClick={() => setCreating(true)}>+ Dự án mới</button>
        </div>
        <ul className="cards">
          {shown.map((p) => (
            <ProjectCard
              key={p.id}
              p={p}
              ws={wsName(p.workspace_id)}
              active={current === p.id}
              onOpen={() => setCurrent(p.id)}
              onRename={(title) => act('project_update', { project: { ...p, title } })}
              onDuplicate={async () => {
                const d = await act('project_duplicate', { id: p.id })
                if (d) setCurrent(d.id)
              }}
              onArchive={async () => {
                if (!p.archived && !(await ask(`Lưu trữ "${p.title}"? Dự án và tệp vẫn giữ nguyên, chỉ ẩn khỏi danh sách.`))) return
                await act('project_archive', { id: p.id, archived: !p.archived })
                if (!p.archived && current === p.id) setCurrent(null)
              }}
            />
          ))}
          {!shown.length && <li className="muted">Chưa có dự án</li>}
        </ul>
        <label className="inline small muted"><input type="checkbox" checked={archived} onChange={(e) => setArchived(e.target.checked)} /> Hiện dự án đã lưu trữ</label>
        {error && <div className="error" onClick={() => setError('')}>{error}</div>}
      </aside>
      <main className="main">
        {current ? (
          <>
            {currentProject && (
              <div className="crumb">
                <button className="link-btn" onClick={() => (setFilter(currentProject.workspace_id), setCurrent(null))}>← {wsName(currentProject.workspace_id)}</button>
              </div>
            )}
            <ProjectView key={current} id={current} workspace={workspaces.find((w) => w.slug === currentProject?.workspace_id)} />
          </>
        ) : filterWs ? (
          <Board ws={filterWs} projects={projects} onOpen={setCurrent} onError={setError} />
        ) : (
          <Home workspaces={workspaces} projects={projects} onWorkspace={setFilter} onOpen={setCurrent} />
        )}
      </main>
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

function ProjectCard({ p, ws, active, onOpen, onRename, onDuplicate, onArchive }: {
  p: Card
  ws: string
  active: boolean
  onOpen: () => void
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
    <li className={`card-item ${active ? 'active' : ''} ${p.archived ? 'archived' : ''}`} onClick={onOpen}>
      <div className="thumb">{p.thumb ? <video src={fileUrl(p.thumb) + '#t=0.5'} muted preload="metadata" /> : <span>{p.scenes ? `${p.scenes} cảnh` : 'mới'}</span>}</div>
      <div className="card-body">
        {editing ? (
          <input autoFocus value={title} onClick={(e) => e.stopPropagation()} onChange={(e) => setTitle(e.target.value)} onBlur={commit} onKeyDown={(e) => (e.key === 'Enter' ? commit() : e.key === 'Escape' && (setTitle(p.title), setEditing(false)))} />
        ) : (
          <div className="card-title">
            {p.title}
            {p.published_at ? <span className="pill ok">đã đăng</span> : p.ready && <span className={`pill ${p.blockers ? 'failed' : 'ok'}`}>{p.blockers ? 'cần xem lại' : 'sẵn sàng'}</span>}
            {p.archived && <span className="pill">lưu trữ</span>}
          </div>
        )}
        <div className="muted small">{ws} · {p.aspect_ratio}</div>
        <div className="muted small">
          {p.scenes ? `giọng ${p.voiced}/${p.scenes} · shot ${p.shot}/${p.scenes}` : 'chưa có kịch bản'} · {when(p.updated_at)}
        </div>
      </div>
      <button
        className="menu-btn"
        aria-label="Tùy chọn dự án"
        onClick={(e) => {
          e.stopPropagation()
          setMenu(!menu)
        }}
      >
        ⋯
      </button>
      {menu && (
        <div className="menu" onClick={(e) => e.stopPropagation()} onMouseLeave={() => setMenu(false)}>
          <button onClick={() => (setMenu(false), setEditing(true))}>Đổi tên</button>
          <button onClick={() => (setMenu(false), onDuplicate())}>Nhân bản (giữ kịch bản)</button>
          <button onClick={() => (setMenu(false), onArchive())}>{p.archived ? 'Bỏ lưu trữ' : 'Lưu trữ'}</button>
        </div>
      )}
    </li>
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
