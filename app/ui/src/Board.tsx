import { ask } from '@tauri-apps/plugin-dialog'
import { useCallback, useEffect, useState } from 'react'
import { Library, Settings } from './WorkspaceSettings'
import { call, errText, fileUrl, NEXT, segs, STEPS, stepOf, when, wsColor, type Card, type Idea, type Project, type Workspace } from './api'

/** Home: greeting, what to continue, one tile per workspace. */
export function Home({ workspaces, projects, onWorkspace, onOpen }: {
  workspaces: Workspace[]
  projects: Card[]
  onWorkspace: (slug: string) => void
  onOpen: (id: string) => void
}) {
  const live = projects.filter((p) => !p.archived)
  // unfinished work, the one nearest to done first
  const today = live
    .filter((p) => stepOf(p) < 4)
    .sort((a, b) => stepOf(b) - stepOf(a) || b.updated_at.localeCompare(a.updated_at))
    .slice(0, 8)
  const wsName = (slug: string) => workspaces.find((w) => w.slug === slug)?.name ?? slug
  const hour = new Date().getHours()
  const hello = hour < 11 ? 'Chào buổi sáng' : hour < 14 ? 'Chào buổi trưa' : hour < 18 ? 'Chào buổi chiều' : 'Chào buổi tối'
  const weekAgo = Date.now() - 7 * 864e5
  const stats = [
    ['Sẵn sàng đăng', live.filter((p) => stepOf(p) === 3).length],
    ['Đã đăng tuần này', live.filter((p) => p.published_at && new Date(p.published_at.replace(' ', 'T') + 'Z').getTime() > weekAgo).length],
    ['Credit ước tính', Math.round(live.reduce((n, p) => n + p.credits, 0))],
  ] as const
  return (
    <div className="home">
      <div className="row home-head">
        <div className="grow">
          <h1>{hello}</h1>
          <p className="muted">{today.length ? `${today.length} video đang dở. Việc nên làm trước nằm ngay bên dưới.` : 'Không còn việc dang dở. Mở một không gian để thêm ý tưởng.'}</p>
        </div>
        {stats.map(([l, n]) => (
          <div key={l} className="stat"><span className="muted small">{l}</span><b>{n}</b></div>
        ))}
      </div>
      {today.length > 0 && (
        <>
          <h3>Làm tiếp <span className="count">{today.length}</span></h3>
          <ul className="today">
            {today.map((p) => {
              const step = stepOf(p)
              const review = step === 3 && p.blockers > 0
              return (
                <li key={p.id} onClick={() => onOpen(p.id)}>
                  <span className="thumb big">{p.thumb ? <video src={fileUrl(p.thumb) + '#t=0.5'} muted preload="metadata" /> : null}</span>
                  <div className="grow">
                    <div className="row"><b>{p.title}</b><span className={`pill step${step}`}>{review ? 'Cần xem lại' : STEPS[step]}</span></div>
                    <div className="muted small"><i className="dot" style={{ background: wsColor(workspaces, p.workspace_id) }} /> {wsName(p.workspace_id)} · sửa {when(p.updated_at)}</div>
                  </div>
                  <div className="prog">
                    <div className="segs">{segs(p).map((c, i) => <i key={i} className={c} />)}</div>
                    <span className="muted small">{p.scenes ? `giọng ${p.voiced}/${p.scenes} · shot ${p.shot}/${p.scenes}` : 'chưa có kịch bản'}</span>
                  </div>
                  <button className={step >= 2 ? 'primary' : ''} onClick={() => onOpen(p.id)}>{review ? 'Xem lại trước khi đăng' : NEXT[step]} →</button>
                </li>
              )
            })}
          </ul>
        </>
      )}
      <div className="row"><h3 className="grow">Không gian</h3></div>
      <div className="tiles">
        {workspaces.map((w) => {
          const mine = live.filter((p) => p.workspace_id === w.slug)
          const counts = STEPS.map((_, i) => mine.filter((p) => stepOf(p) === i).length)
          return (
            <button key={w.slug} className="tile" onClick={() => onWorkspace(w.slug)}>
              <div className="tile-name"><i className="dot" style={{ background: wsColor(workspaces, w.slug) }} /> {w.name}</div>
              <div className="muted small tile-style">{w.style.visual}</div>
              <div className="tile-counts">
                {STEPS.map((s, i) => (
                  <span key={s} className={`chip ${counts[i] ? `step${i}` : 'zero'}`} title={s}>{s} {counts[i]}</span>
                ))}
              </div>
            </button>
          )
        })}
      </div>
    </div>
  )
}

/** One workspace: idea backlog plus a column per step. */
export function Board({ ws, color, projects, onOpen, onError, onNew }: {
  ws: Workspace
  color: string
  onNew: () => void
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
        <i className="dot big" style={{ background: color }} />
        <h2>{ws.name}</h2>
        <span className="chip">{ws.aspect_ratio}</span>
        <span className="chip">{ws.style.visual}</span>
        <span className="grow" />
        <button className="primary" onClick={onNew}>+ Dự án mới</button>
      </div>
      <div className="utabs" role="tablist">
        {([['board', 'Bảng'], ['library', 'Thư viện'], ['settings', 'Cài đặt']] as const).map(([k, l]) => (
          <button key={k} role="tab" aria-selected={tab === k} className={tab === k ? 'on' : ''} onClick={() => setTab(k)}>{l}</button>
        ))}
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
              {!col.length && <div className="empty-col">Chưa có dự án</div>}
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
      {p.thumb ? <video className="bthumb" src={fileUrl(p.thumb) + '#t=0.5'} muted preload="metadata" /> : <div className="bthumb" />}
      <div className="btitle">{p.title}</div>
      <div className="segs">{segs(p).map((c, i) => <i key={i} className={c} />)}</div>
      <div className="row small">
        {step === 4 ? <span className="muted">đăng {p.published_at?.slice(0, 10)}</span> : p.blockers > 0 && step === 3 ? <span className="pill failed">Cần xuất lại</span> : p.scenes ? <span className={`pill step${step}`}>{step === 1 ? `Giọng ${p.voiced}/${p.scenes}` : `${p.scenes} cảnh`}</span> : <span className="muted">chưa có kịch bản</span>}
        <span className="grow" />
        <span className="muted">{when(p.updated_at).split(', ').pop()}</span>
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
