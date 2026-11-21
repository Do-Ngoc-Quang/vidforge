import { ask } from '@tauri-apps/plugin-dialog'
import { useCallback, useEffect, useState } from 'react'
import { Library, Settings } from './WorkspaceSettings'
import { call, errText, fileUrl, NEXT, STEPS, stepOf, type Card, type Idea, type Project, type Workspace } from './api'

/** Home: one tile per workspace with counts per step, and what to do today. */
export function Home({ workspaces, projects, onWorkspace, onOpen }: {
  workspaces: Workspace[]
  projects: Card[]
  onWorkspace: (slug: string) => void
  onOpen: (id: string) => void
}) {
  const live = projects.filter((p) => !p.archived)
  // today: unfinished work, the one nearest to done first
  const today = live
    .filter((p) => stepOf(p) < 4)
    .sort((a, b) => stepOf(b) - stepOf(a) || b.updated_at.localeCompare(a.updated_at))
    .slice(0, 8)
  const wsName = (slug: string) => workspaces.find((w) => w.slug === slug)?.name ?? slug
  return (
    <div className="home">
      <h2>Không gian</h2>
      <div className="tiles">
        {workspaces.map((w) => {
          const mine = live.filter((p) => p.workspace_id === w.slug)
          const counts = STEPS.map((_, i) => mine.filter((p) => stepOf(p) === i).length)
          return (
            <button key={w.slug} className="tile" onClick={() => onWorkspace(w.slug)}>
              <div className="tile-name">{w.name}</div>
              <div className="muted small tile-style">{w.style.visual}</div>
              <div className="tile-counts">
                {STEPS.map((s, i) => (
                  <span key={s} className={`count step${i} ${counts[i] ? '' : 'zero'}`} title={s}>
                    <b>{counts[i]}</b> {s}
                  </span>
                ))}
              </div>
            </button>
          )
        })}
      </div>
      <h2>Hôm nay</h2>
      {today.length ? (
        <ul className="today">
          {today.map((p) => (
            <li key={p.id} onClick={() => onOpen(p.id)}>
              <span className={`pill step${stepOf(p)}`}>{STEPS[stepOf(p)]}</span>
              <span className="grow">{p.title}</span>
              <span className="muted small">{wsName(p.workspace_id)}</span>
              <span className="next">{stepOf(p) === 3 && p.blockers ? 'Xem lại trước khi đăng' : NEXT[stepOf(p)]} →</span>
            </li>
          ))}
        </ul>
      ) : (
        <p className="muted">Không còn việc dang dở. Mở một không gian để thêm ý tưởng.</p>
      )}
    </div>
  )
}

/** One workspace: idea backlog plus a column per step. */
export function Board({ ws, projects, onOpen, onError }: {
  ws: Workspace
  projects: Card[]
  onOpen: (id: string) => void
  onError: (e: string) => void
}) {
  const [tab, setTab] = useState<'board' | 'settings' | 'library'>('board')
  const [ideas, setIdeas] = useState<Idea[]>([])
  const [picked, setPicked] = useState<string[]>([])
  const [title, setTitle] = useState('')
  const reload = useCallback(() => call<Idea[]>('idea_list', { workspace: ws.slug }).then(setIdeas).catch((e) => onError(errText(e))), [ws.slug, onError])
  useEffect(() => {
    reload()
  }, [reload])

  const run = async (cmd: string, args: Record<string, unknown>) => {
    try {
      const r = await call<unknown>(cmd, args)
      await reload()
      return r
    } catch (e) {
      onError(errText(e))
    }
  }
  const addIdea = async () => {
    if (!title.trim()) return
    await run('idea_add', { workspace: ws.slug, title, note: '' })
    setTitle('')
  }

  const startPicked = async () => {
    const ids = picked.filter((id) => ideas.some((i) => i.id === id))
    if (!ids.length || !(await ask(`Tạo ${ids.length} dự án và viết kịch bản cho từng dự án?`, { okLabel: 'Tạo và viết', cancelLabel: 'Hủy' }))) return
    for (const id of ids) await run('idea_start', { id, workspace: ws.slug, writeScript: true })
    setPicked([])
  }

  const mine = projects.filter((p) => p.workspace_id === ws.slug && !p.archived)
  return (
    <div className="board-wrap">
      <div className="row board-head">
        <h2>{ws.name}</h2>
        <span className="muted small grow">{ws.aspect_ratio} · {ws.style.visual}</span>
        <div className="seg" role="tablist">
          {([['board', 'Bảng'], ['library', 'Thư viện'], ['settings', 'Cài đặt']] as const).map(([k, l]) => (
            <button key={k} role="tab" aria-selected={tab === k} className={tab === k ? 'on' : ''} onClick={() => setTab(k)}>{l}</button>
          ))}
        </div>
      </div>
      {tab === 'settings' && <Settings ws={ws} onError={onError} />}
      {tab === 'library' && <Library ws={ws} onError={onError} />}
      {tab === 'board' && (
      <div className="board">
        <section className="col">
          <h4>Ý tưởng <span className="muted">{ideas.length}</span></h4>
          <form className="row" onSubmit={(e) => (e.preventDefault(), addIdea())}>
            <input className="grow" value={title} onChange={(e) => setTitle(e.target.value)} placeholder="Thêm ý tưởng…" title="Enter để lưu" aria-label="Ý tưởng mới" />
          </form>
          {ideas.length > 1 && (
            <div className="row">
              <label className="inline small"><input type="checkbox" checked={picked.length === ideas.length} onChange={(e) => setPicked(e.target.checked ? ideas.map((i) => i.id) : [])} /> Chọn tất cả</label>
              <span className="grow" />
              <button className="primary small-btn" disabled={!picked.length} onClick={startPicked} title="Mỗi ý tưởng thành một dự án, kịch bản được viết trong hàng đợi">
                Bắt đầu {picked.length || ''} + viết kịch bản
              </button>
            </div>
          )}
          {ideas.map((i) => (
            <div key={i.id} className="bcard idea">
              <label className="inline">
                {ideas.length > 1 && <input type="checkbox" checked={picked.includes(i.id)} onChange={(e) => setPicked(e.target.checked ? [...picked, i.id] : picked.filter((x) => x !== i.id))} aria-label={`Chọn ${i.title}`} />}
                {i.title}
              </label>
              <div className="row">
                <button
                  className="primary small-btn"
                  onClick={async () => {
                    const p = (await run('idea_start', { id: i.id, workspace: ws.slug })) as Project | undefined
                    if (p) onOpen(p.id)
                  }}
                >
                  Bắt đầu
                </button>
                <span className="grow" />
                <button className="small-btn" aria-label={`Xóa ý tưởng ${i.title}`} onClick={async () => (await ask(`Xóa ý tưởng "${i.title}"?`)) && run('idea_delete', { id: i.id })}>
                  Xóa
                </button>
              </div>
            </div>
          ))}
        </section>
        {STEPS.map((s, i) => {
          const col = mine.filter((p) => stepOf(p) === i)
          return (
            <section key={s} className="col">
              <h4>{s} <span className="muted">{col.length}</span></h4>
              {col.map((p) => <BoardCard key={p.id} p={p} onOpen={() => onOpen(p.id)} onError={onError} />)}
            </section>
          )
        })}
      </div>
      )}
    </div>
  )
}

function BoardCard({ p, onOpen, onError }: { p: Card; onOpen: () => void; onError: (e: string) => void }) {
  const step = stepOf(p)
  const [publishing, setPublishing] = useState(false)
  const [url, setUrl] = useState('')
  const publish = (published: boolean, link = '') =>
    call('project_publish', { id: p.id, published, url: link }).then(() => setPublishing(false)).catch((e) => onError(errText(e)))
  return (
    <div className="bcard" onClick={onOpen}>
      {p.thumb && <video className="bthumb" src={fileUrl(p.thumb) + '#t=0.5'} muted preload="metadata" />}
      <div className="btitle">{p.title}</div>
      <div className="muted small">
        {step === 4 ? `đăng ${p.published_at?.slice(0, 10)}` : p.scenes ? `giọng ${p.voiced}/${p.scenes} · shot ${p.shot}/${p.scenes}` : 'chưa có kịch bản'}
        {p.blockers > 0 && step === 3 && <span className="pill failed"> cần xem lại</span>}
      </div>
      {step === 4 && p.youtube_url && <div className="small mono link" title={p.youtube_url}>{p.youtube_url}</div>}
      <div onClick={(e) => e.stopPropagation()}>
        {step === 3 &&
          (publishing ? (
            <form className="row" onSubmit={(e) => (e.preventDefault(), publish(true, url))}>
              <input autoFocus className="grow" value={url} onChange={(e) => setUrl(e.target.value)} placeholder="https://youtu.be/… (có thể bỏ trống)" aria-label="Liên kết YouTube" />
              <button className="primary small-btn" type="submit">Lưu</button>
              <button className="small-btn" type="button" onClick={() => setPublishing(false)}>Hủy</button>
            </form>
          ) : (
            <button className="small-btn" onClick={() => setPublishing(true)}>Đánh dấu đã đăng</button>
          ))}
        {step === 4 && <button className="small-btn" onClick={() => publish(false)}>Bỏ đánh dấu</button>}
      </div>
    </div>
  )
}
