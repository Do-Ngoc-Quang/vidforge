import { useEffect, useRef, useState } from 'react'
import type { Job, Scene } from './api'

const LABEL: Record<string, string> = { queued: 'chờ', running: 'đang chạy', succeeded: 'xong', failed: 'lỗi', canceled: 'đã hủy' }
const KIND: Record<string, string> = { script: 'Viết kịch bản', voice: 'Sinh giọng', video: 'Sinh shot', proxy: 'Tạo proxy', export: 'Xuất video' }
const FILTERS = { active: 'Đang chạy', failed: 'Lỗi', all: 'Tất cả' } as const
type Filter = keyof typeof FILTERS

const isActive = (j: Job) => j.status === 'queued' || j.status === 'running'
const isFailed = (j: Job) => j.status === 'failed'

/** Collapsed to one status line by default; opens by itself when a job fails. */
export default function Jobs({ jobs, scenes, run }: { jobs: Job[]; scenes: Scene[]; run: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> }) {
  const [open, setOpen] = useState(false)
  const [filter, setFilter] = useState<Filter>('active')
  const [logOf, setLogOf] = useState<string | null>(null)
  const failed = jobs.filter(isFailed).length
  const seenFailed = useRef(failed)
  useEffect(() => {
    if (failed > seenFailed.current) {
      setOpen(true)
      setFilter('failed')
    }
    seenFailed.current = failed
  }, [failed])

  const sceneNo = (id: string | null) => {
    const s = scenes.find((s) => s.id === id)
    return s ? ` · cảnh ${s.idx + 1}` : ''
  }
  const credits = jobs.reduce((n, j) => n + (j.result_json ? (JSON.parse(j.result_json).credits ?? 0) : 0), 0)
  const active = jobs.filter(isActive)
  const running = jobs.filter((j) => j.status === 'running')
  const avg = running.length ? running.reduce((n, j) => n + (j.progress ?? 0), 0) / running.length : 0
  const shown = jobs.filter((j) => (filter === 'active' ? isActive(j) : filter === 'failed' ? isFailed(j) || j.status === 'canceled' : true))
  const done = jobs.filter((j) => j.status === 'succeeded').length

  return (
    <div className={`jobs ${open ? 'open' : ''}`}>
      <div className="jobs-head" onClick={() => setOpen(!open)}>
        <b>Tác vụ</b>
        {active.length ? (
          <>
            <span>{active.length} đang chờ/chạy</span>
            <div className="bar"><div style={{ width: `${avg * 100}%` }} /></div>
          </>
        ) : (
          <span className="muted">không có tác vụ đang chạy</span>
        )}
        {failed > 0 && <span className="pill failed">{failed} lỗi</span>}
        <span className="muted small">{credits} credit (ước tính, demo)</span>
        <span className="grow" />
        {open ? '▾ thu gọn' : '▴ mở'}
      </div>
      {open && (
        <div className="jobs-body">
          <div className="row jobs-filter">
            {(Object.keys(FILTERS) as Filter[]).map((f) => (
              <button key={f} className={filter === f ? 'active' : ''} onClick={() => setFilter(f)}>{FILTERS[f]}</button>
            ))}
            <span className="grow" />
            {done > 0 && <button onClick={() => run('job_clear', { projectId: jobs[0].project_id })}>Xóa {done} tác vụ đã xong</button>}
          </div>
          <table>
            <tbody>
              {shown.map((j) => (
                <tr key={j.id} className={j.status}>
                  <td>{KIND[j.kind] ?? j.kind}{sceneNo(j.scene_id)}</td>
                  <td className="muted small">{j.provider}</td>
                  <td><span className={`pill ${j.status}`}>{LABEL[j.status]}</span></td>
                  <td className="progress-cell">
                    {j.status === 'running' && <div className="bar"><div style={{ width: `${(j.progress ?? 0) * 100}%` }} /></div>}
                  </td>
                  <td className="muted small">lần {j.attempts}</td>
                  <td className="err small" title={j.error ?? ''}>{j.error}</td>
                  <td className="actions">
                    {isActive(j) && <button onClick={() => run('job_cancel', { id: j.id })}>Hủy</button>}
                    {(isFailed(j) || j.status === 'canceled') && <button onClick={() => run('job_retry', { id: j.id })}>Thử lại</button>}
                    {j.log && <button onClick={() => setLogOf(logOf === j.id ? null : j.id)}>Nhật ký</button>}
                  </td>
                </tr>
              ))}
              {!shown.length && <tr><td className="muted">Không có tác vụ ở mục này.</td></tr>}
            </tbody>
          </table>
          {logOf && <pre className="log">{jobs.find((j) => j.id === logOf)?.log}</pre>}
        </div>
      )}
    </div>
  )
}

/** Side panel of the voice & shots tab: running, failed and finished jobs at a glance. */
export function JobsPanel({ jobs, scenes, run }: { jobs: Job[]; scenes: Scene[]; run: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> }) {
  const running = jobs.filter(isActive)
  const failed = jobs.filter((j) => isFailed(j) || j.status === 'canceled')
  const done = jobs.filter((j) => j.status === 'succeeded')
  const credits = jobs.reduce((n, j) => n + (j.result_json ? (JSON.parse(j.result_json).credits ?? 0) : 0), 0)
  const no = (id: string | null) => {
    const s = scenes.find((s) => s.id === id)
    return s ? ` · cảnh ${s.idx + 1}` : ''
  }
  return (
    <aside className="card jobs-panel">
      <div className="row"><b className="grow">Tác vụ</b><span className="muted small">{credits} credit ước tính</span></div>
      {running.length > 0 && <h5>Đang chạy · {running.length}</h5>}
      {running.map((j) => (
        <div key={j.id} className="jp-item">
          <div className="row"><span className="grow">{KIND[j.kind] ?? j.kind}{no(j.scene_id)}</span><button className="small-btn" onClick={() => run('job_cancel', { id: j.id })}>Hủy</button></div>
          {j.status === 'running' && <div className="bar"><div style={{ width: `${(j.progress ?? 0) * 100}%` }} /></div>}
        </div>
      ))}
      {failed.length > 0 && (
        <div className="row"><h5 className="grow">Lỗi · {failed.length}</h5><button className="link-btn small" onClick={() => run('job_clear_failed', { projectId: jobs[0].project_id })}>Xóa</button></div>
      )}
      {failed.map((j) => (
        <div key={j.id} className="jp-item bad">
          <div>{KIND[j.kind] ?? j.kind}{no(j.scene_id)} <span className="muted small">lần {j.attempts}</span></div>
          {j.error && <div className="small">{j.error}</div>}
          <button className="small-btn" onClick={() => run('job_retry', { id: j.id })}>Thử lại</button>
        </div>
      ))}
      {done.length > 0 && (
        <>
          <div className="row"><h5 className="grow">Xong · {done.length}</h5><button className="link-btn small" onClick={() => run('job_clear', { projectId: jobs[0].project_id })}>Xóa</button></div>
          {done.slice(0, 5).map((j) => <div key={j.id} className="small muted">✓ {KIND[j.kind] ?? j.kind}{no(j.scene_id)}</div>)}
        </>
      )}
      {!jobs.length && <span className="muted small">Chưa có tác vụ.</span>}
    </aside>
  )
}
