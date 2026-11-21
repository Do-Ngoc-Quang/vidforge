import { useState } from 'react'
import type { Job, Scene } from './api'

const LABEL: Record<string, string> = { queued: 'chờ', running: 'đang chạy', succeeded: 'xong', failed: 'lỗi', canceled: 'đã hủy' }
const KIND: Record<string, string> = { script: 'Kịch bản', voice: 'Giọng', video: 'Cảnh', proxy: 'Proxy', export: 'Xuất' }

export default function Jobs({ jobs, scenes, run }: { jobs: Job[]; scenes: Scene[]; run: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> }) {
  const [open, setOpen] = useState(true)
  const [logOf, setLogOf] = useState<string | null>(null)
  const sceneNo = (id: string | null) => {
    const s = scenes.find((s) => s.id === id)
    return s ? `cảnh ${s.idx + 1}` : ''
  }
  const credits = jobs.reduce((n, j) => n + (j.result_json ? (JSON.parse(j.result_json).credits ?? 0) : 0), 0)
  const pending = jobs.filter((j) => j.status === 'queued' || j.status === 'running').length
  return (
    <div className={`jobs ${open ? 'open' : ''}`}>
      <div className="jobs-head" onClick={() => setOpen(!open)}>
        <b>Tác vụ</b> <span className="muted">{pending} đang chờ/chạy · {jobs.length} tổng · {credits} credit (ước tính, demo)</span>
        <span className="grow" />
        {open ? '▾' : '▴'}
      </div>
      {open && (
        <div className="jobs-body">
          <table>
            <tbody>
              {jobs.map((j) => (
                <tr key={j.id} className={j.status}>
                  <td>{KIND[j.kind] ?? j.kind} {sceneNo(j.scene_id)}</td>
                  <td className="muted small">{j.provider}</td>
                  <td><span className={`pill ${j.status}`}>{LABEL[j.status]}</span></td>
                  <td className="progress-cell">
                    {j.status === 'running' && <div className="bar"><div style={{ width: `${(j.progress ?? 0) * 100}%` }} /></div>}
                  </td>
                  <td className="muted small">lần {j.attempts}</td>
                  <td className="err small" title={j.error ?? ''}>{j.error}</td>
                  <td className="actions">
                    {(j.status === 'queued' || j.status === 'running') && <button onClick={() => run('job_cancel', { id: j.id })}>Hủy</button>}
                    {(j.status === 'failed' || j.status === 'canceled') && <button onClick={() => run('job_retry', { id: j.id })}>Thử lại</button>}
                    {j.log && <button onClick={() => setLogOf(logOf === j.id ? null : j.id)}>Nhật ký</button>}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {logOf && <pre className="log">{jobs.find((j) => j.id === logOf)?.log}</pre>}
        </div>
      )}
    </div>
  )
}
