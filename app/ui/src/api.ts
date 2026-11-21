import { convertFileSrc, invoke } from '@tauri-apps/api/core'

export type Workspace = {
  slug: string
  name: string
  aspect_ratio: string
  style: { visual: string; negative: string; references: string[] }
  voice: { provider: string; model: string; voice_id: string; language: string }
  script: { template: string }
  checklist: { items: string[] }
  /** absolute folder of the workspace (reference images are relative to it) */
  dir: string
}
export type LibraryItem = { id: string; workspace_id: string; kind: 'intro' | 'outro' | 'music' | 'shot'; name: string; path: string; duration_ms: number | null; created_at: string }
export type Project = {
  id: string
  workspace_id: string
  title: string
  aspect_ratio: string
  topic: string
  outline: string
  checklist_json: string
  ready: boolean
  archived: boolean
  created_at: string
  updated_at: string
  published_at: string | null
  youtube_url: string
}
/** project_list row: project plus progress counts. */
export type Card = Project & { thumb: string | null; scenes: number; voiced: number; shot: number; blockers: number; credits: number }
export type Idea = { id: string; workspace_id: string; title: string; note: string; created_at: string }

export const STEPS = ['Kịch bản', 'Giọng & cảnh', 'Dựng', 'Sẵn sàng', 'Đã đăng'] as const
export const NEXT = ['Viết kịch bản', 'Tạo giọng và cảnh', 'Dựng và xuất video', 'Đăng lên YouTube', ''] as const
/** Board column of a project, 0..4 (index into STEPS). */
export const stepOf = (p: Card) =>
  p.published_at ? 4 : p.ready ? 3 : !p.scenes ? 0 : p.voiced < p.scenes || p.shot < p.scenes ? 1 : 2
/** Dot colour of a workspace, by its position in the list. */
const WS_COLORS = ['#34c26b', '#f0647d', '#8b6cf0', '#f2b01e', '#2bb3ee']
export const wsColor = (list: Workspace[], slug: string) => WS_COLORS[Math.max(0, list.findIndex((w) => w.slug === slug)) % WS_COLORS.length]

/** "2026-11-21 09:34:00" (UTC from SQLite) -> local short date-time. */
export const when = (s: string) => new Date(s.replace(' ', 'T') + 'Z').toLocaleString('vi-VN', { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' })

/** Four progress segments of a card (script, voice & shots, build, export) as css classes. */
export const segs = (p: Card): ('done' | 'now' | 'warn' | '')[] => {
  const s = stepOf(p)
  return [
    p.scenes ? 'done' : 'now',
    !p.scenes ? '' : s >= 2 ? 'done' : 'now',
    s >= 3 ? 'done' : s === 2 ? 'now' : '',
    s >= 3 ? (p.blockers ? 'warn' : 'done') : '',
  ]
}
export type Scene = { id: string; project_id: string; idx: number; narration: string; visual_prompt: string; duration_ms: number | null }
export type Asset = { id: string; project_id: string; scene_id: string | null; kind: string; version: number; path: string; meta_json: string | null; created_at: string }
export type Track = { id: string; project_id: string; kind: 'video' | 'audio' | 'text'; idx: number }
export type Clip = { id: string; track_id: string; asset_id: string | null; start_ms: number; in_ms: number; out_ms: number | null; volume: number; transform_json: string | null }
export type Job = {
  id: string
  project_id: string
  scene_id: string | null
  kind: string
  provider: string
  status: 'queued' | 'running' | 'succeeded' | 'failed' | 'canceled'
  progress: number | null
  request_json: string
  result_json: string | null
  error: string | null
  remote_id: string | null
  attempts: number
  log: string
  created_at: string
}
export type Status = {
  scenes: number
  voiced: number
  shot: number
  voice_off_timeline: number
  video_off_timeline: number
  timeline_clips: number
  export_current: boolean
  has_export: boolean
  blockers: string[]
}
export type Bundle = { project: Project; checklist_items: string[]; scenes: Scene[]; assets: Asset[]; tracks: Track[]; clips: Clip[]; jobs: Job[]; status: Status }
export type Transform = {
  fit?: 'contain' | 'cover'
  zoom?: number
  x?: number
  y?: number
  brightness?: number
  contrast?: number
  saturation?: number
  fade_in_ms?: number
  fade_out_ms?: number
  text?: string
  size?: number
  color?: string
}
export type TimelineOp = { type: 'add'; clip: Clip } | { type: 'update'; clip: Clip } | { type: 'delete'; id: string }

export const call = <T,>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args)

export const meta = (a?: Asset | null): { duration_ms?: number; has_audio?: boolean; width?: number; height?: number; credits?: number; source?: string; preview?: boolean; clips_hash?: string } =>
  a?.meta_json ? JSON.parse(a.meta_json) : {}

export const transform = (c: Clip): Transform => (c.transform_json ? JSON.parse(c.transform_json) : {})

export const fileUrl = (path: string) => convertFileSrc(path)

/** Proxy of a video asset if it exists, else the original. */
export const previewPath = (assets: Asset[], a: Asset) => assets.find((p) => p.kind === 'proxy' && meta(p).source === a.id)?.path ?? a.path

/** Timeline end of a clip, falling back to the asset duration. */
export const clipEnd = (c: Clip, assets: Asset[]) => {
  const out = c.out_ms ?? meta(assets.find((a) => a.id === c.asset_id)).duration_ms ?? c.in_ms + 5000
  return c.start_ms + out - c.in_ms
}

export const fmt = (ms: number) => {
  const s = Math.max(0, ms) / 1000
  return `${Math.floor(s / 60)}:${(s % 60).toFixed(1).padStart(4, '0')}`
}

export const errText = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : JSON.stringify(e))
