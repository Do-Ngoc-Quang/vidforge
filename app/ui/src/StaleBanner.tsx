import type { Bundle } from './api'

/** Shown when generated voices or shots are not on the timeline yet. */
export default function StaleBanner({ b, run }: { b: Bundle; run: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> }) {
  const { voice_off_timeline: v, video_off_timeline: s, timeline_clips } = b.status
  if (!timeline_clips || !(v + s)) return null
  return (
    <div className="banner warn">
      Timeline chưa có {[v && `${v} giọng`, s && `${s} shot`].filter(Boolean).join(' và ')} đã sinh, nên bản xuất sẽ thiếu.
      <button className="primary" onClick={() => run('timeline_sync', { projectId: b.project.id })}>Cập nhật timeline</button>
      <span className="muted small">Chỉ thêm clip còn thiếu, giữ nguyên phần đã chỉnh.</span>
    </div>
  )
}
