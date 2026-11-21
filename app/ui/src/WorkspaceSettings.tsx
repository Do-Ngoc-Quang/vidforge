import { ask, open } from '@tauri-apps/plugin-dialog'
import { useCallback, useEffect, useState } from 'react'
import { call, errText, fileUrl, fmt, type LibraryItem, type Workspace } from './api'

const SECTIONS = ['Chung', 'Phong cách hình ảnh', 'Giọng đọc', 'Mẫu prompt kịch bản', 'Kiểm tra trước khi đăng']
const join = (dir: string, rel: string) => `${dir.replace(/[\\/]+$/, '')}/${rel}`
const fill = (tpl: string, topic: string, w: Workspace) =>
  tpl.replaceAll('{{topic}}', topic).replaceAll('{{style}}', w.style.visual).replaceAll('{{negative}}', w.style.negative)

/** Edit workspace.toml + prompt template. Saved straight to the workspace folder. */
export function Settings({ ws, onError }: { ws: Workspace; onError: (e: string) => void }) {
  const [f, setF] = useState<Workspace>(ws)
  const [tpl, setTpl] = useState('')
  const [savedTpl, setSavedTpl] = useState('')
  const [topic, setTopic] = useState('Vì sao lãi kép mạnh như vậy')
  const [sample, setSample] = useState('Xin chào, đây là giọng đọc thử của kênh.')
  const [audio, setAudio] = useState('')
  const [busy, setBusy] = useState(false)
  const [saved, setSaved] = useState(false)

  useEffect(() => {
    setF(ws)
    call<string>('workspace_template', { slug: ws.slug }).then((t) => (setTpl(t), setSavedTpl(t))).catch((e) => onError(errText(e)))
  }, [ws, onError])

  const dirty = JSON.stringify(f) !== JSON.stringify(ws) || tpl !== savedTpl
  const set = <K extends keyof Workspace>(k: K, v: Workspace[K]) => (setF({ ...f, [k]: v }), setSaved(false))
  const items = f.checklist.items
  const setItems = (next: string[]) => set('checklist', { items: next })
  const move = (i: number, d: number) => {
    const next = [...items]
    ;[next[i], next[i + d]] = [next[i + d], next[i]]
    setItems(next)
  }

  const save = async () => {
    setBusy(true)
    try {
      await call('workspace_save', { cfg: f, template: tpl })
      setSavedTpl(tpl)
      setSaved(true)
    } catch (e) {
      onError(errText(e))
    } finally {
      setBusy(false)
    }
  }
  const addRef = async () => {
    const path = await open({ multiple: false, filters: [{ name: 'Ảnh', extensions: ['png', 'jpg', 'jpeg', 'webp'] }] })
    if (typeof path === 'string') call('workspace_add_reference', { slug: ws.slug, path }).catch((e) => onError(errText(e)))
  }
  const testVoice = () => {
    setAudio('')
    call<string>('voice_test', { slug: ws.slug, voice: f.voice, text: sample }).then(setAudio).catch((e) => onError(errText(e)))
  }

  const [at, setAt] = useState(0)
  // highlight the section nearest the top while scrolling
  useEffect(() => {
    const io = new IntersectionObserver((es) => es.forEach((e) => e.isIntersecting && setAt(+e.target.id.slice(4))), { rootMargin: '-10% 0px -50% 0px' })
    SECTIONS.forEach((_, i) => { const el = document.getElementById(`set-${i}`); el && io.observe(el) })
    return () => io.disconnect()
  }, [])

  return (
    <div className="settings-layout">
    <nav className="subnav" aria-label="Mục cài đặt">
      {SECTIONS.map((t, i) => (
        <button key={t} className={at === i ? 'on' : ''} onClick={() => (setAt(i), document.getElementById(`set-${i}`)?.scrollIntoView({ behavior: 'smooth', block: 'start' }))}>{t}</button>
      ))}
    </nav>
    <div className="settings stack">
      <div className="row save-bar">
        <span className="muted small">Lưu vào workspaces/{ws.slug}/workspace.toml và {ws.script.template}</span>
        <span className="grow" />
        {saved && !dirty && <span className="pill ok">đã lưu</span>}
        <button disabled={!dirty || busy} onClick={() => (setF(ws), setTpl(savedTpl))}>Hoàn tác</button>
        <button className="primary" disabled={!dirty || busy} onClick={save}>Lưu cài đặt</button>
      </div>

      <section className="card" id="set-0">
        <h4>Chung</h4>
        <label>Tên không gian</label>
        <input value={f.name} onChange={(e) => set('name', e.target.value)} />
        <label>Tỷ lệ mặc định cho dự án mới</label>
        <select value={f.aspect_ratio} onChange={(e) => set('aspect_ratio', e.target.value)}>
          <option value="16:9">16:9 (YouTube)</option>
          <option value="9:16">9:16 (Shorts)</option>
        </select>
      </section>

      <section className="card" id="set-1">
        <h4>Phong cách hình ảnh</h4>
        <label>Mô tả phong cách (thêm vào mọi prompt sinh cảnh)</label>
        <textarea rows={2} value={f.style.visual} onChange={(e) => set('style', { ...f.style, visual: e.target.value })} />
        <label>Tránh (negative)</label>
        <textarea rows={2} value={f.style.negative} onChange={(e) => set('style', { ...f.style, negative: e.target.value })} />
        <label>Ảnh tham chiếu ({f.style.references.length}) · khi có ảnh, cảnh được sinh ở chế độ omni_reference để giữ phong cách</label>
        <div className="refs">
          {f.style.references.map((r) => (
            <figure key={r} className="ref">
              <img src={fileUrl(join(ws.dir, r))} alt={r} />
              <button className="small-btn" aria-label={`Bỏ ảnh ${r}`} onClick={() => set('style', { ...f.style, references: f.style.references.filter((x) => x !== r) })}>×</button>
            </figure>
          ))}
          <button className="ref add" onClick={addRef} disabled={dirty} title={dirty ? 'Lưu thay đổi trước khi thêm ảnh' : ''}>+ Thêm ảnh</button>
        </div>
      </section>

      <section className="card" id="set-2">
        <h4>Giọng đọc</h4>
        <div className="grid2">
          <div><label>Nhà cung cấp</label><input value={f.voice.provider} onChange={(e) => set('voice', { ...f.voice, provider: e.target.value })} /></div>
          <div><label>Model</label><input value={f.voice.model} onChange={(e) => set('voice', { ...f.voice, model: e.target.value })} /></div>
          <div><label>Voice ID</label><input value={f.voice.voice_id} placeholder="demo: để trống" onChange={(e) => set('voice', { ...f.voice, voice_id: e.target.value })} /></div>
          <div><label>Ngôn ngữ</label><input value={f.voice.language} onChange={(e) => set('voice', { ...f.voice, language: e.target.value })} /></div>
        </div>
        <label>Câu đọc thử</label>
        <div className="row">
          <input className="grow" value={sample} onChange={(e) => setSample(e.target.value)} />
          <button onClick={testVoice} disabled={!sample.trim()}>Nghe thử</button>
        </div>
        {audio && <audio controls autoPlay src={fileUrl(audio)} />}
        <span className="muted small">Bản demo dùng giọng giả lập (tiếng bíp), không gọi ElevenLabs.</span>
      </section>

      <section className="card" id="set-3">
        <h4>Mẫu prompt viết kịch bản</h4>
        <span className="muted small">Biến: {'{{topic}}'} (bắt buộc), {'{{style}}'}, {'{{negative}}'}</span>
        <div className="tpl">
          <textarea className="mono" rows={16} value={tpl} onChange={(e) => (setTpl(e.target.value), setSaved(false))} aria-label="Mẫu prompt" />
          <div className="stack">
            <input value={topic} onChange={(e) => setTopic(e.target.value)} aria-label="Chủ đề xem trước" placeholder="Chủ đề xem trước" />
            <pre className="preview">{fill(tpl, topic, f)}</pre>
          </div>
        </div>
      </section>

      <section className="card" id="set-4">
        <h4>Danh sách kiểm tra trước khi đăng</h4>
        {items.map((it, i) => (
          <div key={i} className="row">
            <input className="grow" value={it} onChange={(e) => setItems(items.map((x, j) => (j === i ? e.target.value : x)))} aria-label={`Mục ${i + 1}`} />
            <button className="small-btn" disabled={!i} onClick={() => move(i, -1)} aria-label="Lên">↑</button>
            <button className="small-btn" disabled={i === items.length - 1} onClick={() => move(i, 1)} aria-label="Xuống">↓</button>
            <button className="small-btn" onClick={() => setItems(items.filter((_, j) => j !== i))} aria-label="Xóa mục">×</button>
          </div>
        ))}
        <div className="row">
          <button className="small-btn" onClick={() => setItems([...items, ''])}>+ Thêm mục</button>
          <span className="muted small">Đổi số mục sẽ bỏ dấu tick ở các mục mới của dự án đang làm.</span>
        </div>
      </section>
    </div>
    </div>
  )
}

const KINDS: { kind: LibraryItem['kind']; label: string; hint: string }[] = [
  { kind: 'intro', label: 'Intro', hint: 'Đoạn mở đầu của kênh' },
  { kind: 'outro', label: 'Outro', hint: 'Đoạn kết, kêu gọi đăng ký' },
  { kind: 'music', label: 'Nhạc nền', hint: 'Nhạc dùng lại nhiều video' },
  { kind: 'shot', label: 'Cảnh dùng lại', hint: 'Shot đẹp đã sinh, b-roll' },
]

/** Reusable media of a workspace. */
export function Library({ ws, onError }: { ws: Workspace; onError: (e: string) => void }) {
  const [items, setItems] = useState<LibraryItem[]>([])
  const reload = useCallback(() => call<LibraryItem[]>('library_list', { workspace: ws.slug }).then(setItems).catch((e) => onError(errText(e))), [ws.slug, onError])
  useEffect(() => {
    reload()
  }, [reload])

  const add = async (kind: string) => {
    const audioOnly = kind === 'music'
    const path = await open({ multiple: false, filters: [audioOnly ? { name: 'Âm thanh', extensions: ['mp3', 'wav', 'm4a', 'aac', 'ogg', 'flac'] } : { name: 'Video', extensions: ['mp4', 'mov', 'mkv', 'webm'] }] })
    if (typeof path === 'string') call('library_import', { workspace: ws.slug, kind, path }).then(reload).catch((e) => onError(errText(e)))
  }
  const del = async (it: LibraryItem) => {
    if (await ask(`Xóa "${it.name}" khỏi thư viện? Dự án đã dùng vẫn giữ bản sao.`)) call('library_delete', { id: it.id }).then(reload).catch((e) => onError(errText(e)))
  }

  return (
    <div className="library">
      {KINDS.map(({ kind, label, hint }) => (
        <section key={kind} className="col">
          <h4>{label} <span className="muted">{items.filter((i) => i.kind === kind).length}</span></h4>
          <span className="muted small">{hint}</span>
          {items.filter((i) => i.kind === kind).map((it) => (
            <div key={it.id} className="bcard idea">
              {kind === 'music' ? <audio controls preload="none" src={fileUrl(it.path)} /> : <video className="bthumb" src={fileUrl(it.path)} controls muted preload="metadata" />}
              <div className="row">
                <span className="grow">{it.name}</span>
                <span className="muted small">{fmt(it.duration_ms ?? 0)}</span>
              </div>
              <button className="small-btn" onClick={() => del(it)}>Xóa</button>
            </div>
          ))}
          <button className="small-btn" onClick={() => add(kind)}>+ Nhập {label.toLowerCase()}</button>
        </section>
      ))}
    </div>
  )
}
