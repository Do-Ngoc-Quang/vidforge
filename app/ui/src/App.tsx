import { listen } from '@tauri-apps/api/event'
import { useCallback, useEffect, useState } from 'react'
import { call, errText, type Project, type Workspace } from './api'
import ProjectView from './Project'

type Info = { mode: string; warning: string | null; data_dir: string; ffmpeg: boolean; ffprobe: boolean; higgsfield_cli: boolean; elevenlabs_key: string; anthropic_key: string; providers: string[] }

export default function App() {
  const [info, setInfo] = useState<Info | null>(null)
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [projects, setProjects] = useState<Project[]>([])
  const [filter, setFilter] = useState<string>('')
  const [current, setCurrent] = useState<string | null>(null)
  const [error, setError] = useState('')
  const [form, setForm] = useState({ workspace: '', title: '', topic: '', aspect_ratio: '' })

  const reloadProjects = useCallback(() => call<Project[]>('project_list').then(setProjects).catch((e) => setError(errText(e))), [])

  useEffect(() => {
    call<Info>('providers_check').then(setInfo).catch((e) => setError(errText(e)))
    call<Workspace[]>('workspace_list').then((w) => {
      setWorkspaces(w)
      setForm((f) => ({ ...f, workspace: w[0]?.slug ?? '' }))
    })
    reloadProjects()
    const un = listen('project-changed', () => reloadProjects())
    return () => void un.then((f) => f())
  }, [reloadProjects])

  const create = async () => {
    setError('')
    try {
      const p = await call<Project>('project_create', { workspace: form.workspace, title: form.title, topic: form.topic, aspectRatio: form.aspect_ratio || null })
      setForm((f) => ({ ...f, title: '', topic: '' }))
      await reloadProjects()
      setCurrent(p.id)
    } catch (e) {
      setError(errText(e))
    }
  }

  const wsName = (slug: string) => workspaces.find((w) => w.slug === slug)?.name ?? slug
  const shown = projects.filter((p) => !filter || p.workspace_id === filter)

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          VidForge
          {info && <span className={`badge ${info.mode}`} title={info.warning ?? ''}>{info.mode === 'demo' ? 'DEMO · mock' : info.mode}</span>}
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
          <li className={!filter ? 'active' : ''} onClick={() => setFilter('')}>Tất cả</li>
          {workspaces.map((w) => (
            <li key={w.slug} className={filter === w.slug ? 'active' : ''} onClick={() => setFilter(w.slug)}>{w.name}</li>
          ))}
        </ul>
        <h4>Dự án</h4>
        <ul className="list">
          {shown.map((p) => (
            <li key={p.id} className={current === p.id ? 'active' : ''} onClick={() => setCurrent(p.id)}>
              {p.title} {p.ready && <span className="pill ok">sẵn sàng</span>}
              <div className="muted small">{wsName(p.workspace_id)} · {p.aspect_ratio}</div>
            </li>
          ))}
          {!shown.length && <li className="muted">Chưa có dự án</li>}
        </ul>
        <h4>Dự án mới</h4>
        <div className="form">
          <select value={form.workspace} onChange={(e) => setForm({ ...form, workspace: e.target.value })}>
            {workspaces.map((w) => <option key={w.slug} value={w.slug}>{w.name}</option>)}
          </select>
          <input placeholder="Tên dự án" value={form.title} onChange={(e) => setForm({ ...form, title: e.target.value })} />
          <textarea placeholder="Chủ đề / ý tưởng" value={form.topic} onChange={(e) => setForm({ ...form, topic: e.target.value })} />
          <select value={form.aspect_ratio} onChange={(e) => setForm({ ...form, aspect_ratio: e.target.value })}>
            <option value="">Tỷ lệ mặc định của không gian</option>
            <option value="16:9">16:9 (YouTube)</option>
            <option value="9:16">9:16 (Shorts)</option>
          </select>
          <button className="primary" disabled={!form.title.trim()} onClick={create}>Tạo dự án</button>
        </div>
        {error && <div className="error">{error}</div>}
      </aside>
      <main className="main">
        {current ? <ProjectView key={current} id={current} workspace={workspaces.find((w) => w.slug === projects.find((p) => p.id === current)?.workspace_id)} /> : <div className="empty">Chọn hoặc tạo một dự án.</div>}
      </main>
    </div>
  )
}
