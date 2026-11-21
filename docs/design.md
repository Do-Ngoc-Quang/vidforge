# Thiết kế công cụ làm video AI bằng Rust

Nov 21, 2026 · @Quang

Tài liệu này là thiết kế để triển khai bằng Claude Code: một ứng dụng desktop Tauri 2 (lõi Rust, giao diện TypeScript) tạo video AI cho 5 lĩnh vực, mỗi lĩnh vực là một không gian làm việc riêng. Các quyết định đã chốt nằm trong bảng đầu tiên; mọi điểm chưa kiểm chứng được gom ở mục “Việc cần kiểm tra khi bắt đầu”.

## Phạm vi

Ứng dụng desktop cho một người dùng, chạy trên máy cá nhân, không có máy chủ riêng.

- **Làm:** viết kịch bản bằng Claude, sinh giọng bằng ElevenLabs, sinh cảnh bằng Higgsfield, dựng timeline và xuất MP4.
- **Không làm ở giai đoạn đầu:** đăng YouTube tự động, nhiều người dùng, phát hành cho người khác.
- **Hệ điều hành mục tiêu:** chưa xác định; hỏi người dùng trước khi cấu hình build và đóng gói.

## Quyết định chính

Bảy quyết định dưới đây quyết định phần lớn công sức; mỗi dòng đều đổi được sau này nhờ lõi Rust tách khỏi giao diện.

| Hạng mục | Lựa chọn | Lý do |
| --- | --- | --- |
| Khung ứng dụng | Tauri 2 (lõi Rust, giao diện web) | Timeline kéo thả, dạng sóng âm, bảng điều khiển làm nhanh hơn bằng web; người phát triển đã quen TypeScript |
| Xem trước | Bản proxy H.264 độ phân giải thấp, phát bằng thẻ video của webview | Không phải tự viết trình phát và bộ giải mã |
| Dựng và xuất | FFmpeg chạy như tiến trình phụ (sidecar) | Mẫu này đã dùng trong ứng dụng Tauri khác: [Frame](https://www.mintlify.com/66HEX/frame/development/architecture) chạy FFmpeg sidecar, đọc `time=` từ stderr để tính phần trăm |
| Kết nối MCP | `rmcp` (SDK Rust chính thức), bật tính năng client | Hỗ trợ stdio qua tiến trình con, Streamable HTTP và OAuth 2.0, theo [docs.rs](https://docs.rs/crate/rmcp/3.9.0) |
| Nhà cung cấp | Các trait Rust (`VideoProvider`, `VoiceProvider`, `LlmProvider`), mỗi trait có bản cài đặt qua CLI, MCP hoặc REST tùy nhà cung cấp | Nhà cung cấp nào chưa có MCP vẫn dùng được; thay nhà cung cấp không đụng đến phần còn lại |
| Lưu dự án | SQLite cho cấu trúc, thư mục trên đĩa cho tệp media | Hoàn tác, khôi phục khi sập máy, truy vấn trạng thái tác vụ |
| Khóa API | Kho khóa của hệ điều hành (crate `keyring`) | Không lưu khóa trong tệp dự án |

## Chọn khung giao diện

Tauri 2 thắng vì phần khó nhất của ứng dụng là timeline và xem trước, còn khung thuần Rust nào cũng buộc bạn tự viết hai phần đó; đổi lại, giao diện không còn là Rust.

| Khung | Điểm mạnh | Điểm yếu với ứng dụng video | Giấy phép |
| --- | --- | --- | --- |
| Tauri 2 | Dùng webview của hệ điều hành nên nhẹ hơn Electron; giao diện viết bằng web | Giao diện không phải Rust; hành vi hơi khác nhau giữa webview Windows, macOS, Linux | MIT/Apache-2.0 (chưa kiểm lại) |
| egui | Chế độ tức thời, dựng công cụ và bảng điều khiển nhanh; Rerun dùng cho trình xem dữ liệu | Phải quản lý chi phí vẽ lại; màn hình lớn cần bộ nhớ đệm; khả năng tiếp cận còn yếu | Apache-2.0 |
| iced | Kiến trúc Elm, trạng thái rõ ràng, hợp màn hình phức tạp có hoạt ảnh | Nhiều mã khuôn mẫu; biên dịch lần đầu có thể mất vài phút | MIT |
| Slint | Ngôn ngữ `.slint` khai báo, xem trước trực tiếp, có liên kết Python, JS, C++ | Ba hình thức cấp phép; bản xem trước có thể khác bản cuối một chút | Miễn phí bản quyền, GPLv3 hoặc thương mại |
| GPUI | Vẽ bằng GPU; bản ứng dụng gốc của Cap đo được CPU khi phát giảm từ 76,6% xuống 17,5% | Bản gốc của Cap còn thử nghiệm, thiếu một số tính năng của bản cũ | Chưa kiểm |

Các bài đã mở ([so sánh egui, iced, Slint](https://www.pistack.xyz/posts/2026-08-25-rust-gui-frameworks-egui-iced-slint-comparison/) và [Cap v0.6](https://alternativeto.net/news/2026/9/cap-launches-v0-6-with-a-rebuilt-video-editor-3d-scenes-and-a-native-desktop-app/)) không nói gì về widget timeline hay trình phát video có sẵn trong khung thuần Rust nào. Nếu bạn muốn 100% Rust, chi phí là tự vẽ timeline bằng canvas và tự đưa khung hình vào texture GPU. Lõi Rust tách riêng vẫn giữ nguyên, nên có thể đổi khung giao diện sau.

## Kiến trúc

&#91;embedded content: kiến trúc · giao diện, lõi Rust, dịch vụ ngoài\]

Giao diện chỉ nói chuyện với lõi bằng lệnh và sự kiện, nên đổi khung giao diện không đụng tới ba crate bên dưới. Higgsfield, giọng nói và Claude đều đi qua `providers`; FFmpeg chỉ do `engine` gọi.

## Cấu trúc mã nguồn

Tên dự án `vidforge` là tên tạm.

```text
vidforge/
  Cargo.toml              # cargo workspace
  crates/
    core/                 # mô hình dự án, SQLite, hàng đợi tác vụ, đọc workspace.toml
    providers/            # trait và bộ nối: higgsfield_cli, elevenlabs, anthropic (sau: higgsfield_mcp)
    engine/               # ffprobe, tạo proxy, dựng bộ lọc FFmpeg, xuất
  app/
    src-tauri/            # vỏ Tauri 2: lệnh IPC, sự kiện, sidecar FFmpeg
    ui/                   # React + TypeScript + Vite
  workspaces/
    science-history/workspace.toml
    psychology/workspace.toml
    finance-business/workspace.toml
    tech-ai/workspace.toml
    health-fitness/workspace.toml
```

`core`, `providers` và `engine` không phụ thuộc Tauri; chỉ `src-tauri` phụ thuộc cả ba. Nhờ vậy kiểm thử lõi bằng `cargo test` được và đổi khung giao diện sau này không đụng tới lõi. Thư viện dự kiến: `tokio`, `sqlx` (SQLite), `serde`, `reqwest`, `async-trait`, `thiserror`, `keyring`, và `rmcp` khi cần MCP. Claude Code chọn bản ổn định mới nhất khi bắt đầu và khóa trong `Cargo.lock`. React là mặc định cho giao diện; đổi sang Svelte cũng được vì lõi không phụ thuộc.

## Mô hình dữ liệu

SQLite, mỗi dự án có một thư mục media riêng. Mọi thay đổi timeline ghi vào bảng `edits` để hoàn tác và làm lại.

```sql
CREATE TABLE workspaces (id TEXT PRIMARY KEY, slug TEXT UNIQUE NOT NULL, name TEXT NOT NULL);
CREATE TABLE projects (
  id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspaces(id),
  title TEXT NOT NULL, aspect_ratio TEXT NOT NULL DEFAULT '16:9',
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE scenes (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id),
  idx INTEGER NOT NULL, narration TEXT NOT NULL, visual_prompt TEXT NOT NULL,
  duration_ms INTEGER, UNIQUE (project_id, idx));
CREATE TABLE assets (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id),
  scene_id TEXT REFERENCES scenes(id),
  kind TEXT NOT NULL CHECK (kind IN ('video','image','voice','music','proxy','export')),
  version INTEGER NOT NULL DEFAULT 1, path TEXT NOT NULL, meta_json TEXT, created_at TEXT NOT NULL);
CREATE TABLE tracks (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id),
  kind TEXT NOT NULL CHECK (kind IN ('video','audio','text')), idx INTEGER NOT NULL);
CREATE TABLE clips (
  id TEXT PRIMARY KEY, track_id TEXT NOT NULL REFERENCES tracks(id),
  asset_id TEXT REFERENCES assets(id), start_ms INTEGER NOT NULL,
  in_ms INTEGER NOT NULL DEFAULT 0, out_ms INTEGER, volume REAL NOT NULL DEFAULT 1.0,
  transform_json TEXT);
CREATE TABLE jobs (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id),
  scene_id TEXT REFERENCES scenes(id),
  kind TEXT NOT NULL CHECK (kind IN ('script','voice','video','proxy','export')),
  provider TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('queued','running','succeeded','failed','canceled')),
  progress REAL, request_json TEXT NOT NULL, result_json TEXT, error TEXT,
  idempotency_key TEXT NOT NULL, remote_id TEXT, attempts INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE edits (
  id INTEGER PRIMARY KEY AUTOINCREMENT, project_id TEXT NOT NULL REFERENCES projects(id),
  op_json TEXT NOT NULL, inverse_json TEXT NOT NULL, undone INTEGER NOT NULL DEFAULT 0);
```

Sinh lại một cảnh tạo thêm một dòng `assets` với `version` tăng thêm 1 và giữ nguyên bản cũ, giống cách `generate.py` lưu `shot03_v2.mp4`. Cấu hình từng lĩnh vực nằm ở `workspace.toml`; bảng `workspaces` chỉ lưu id và tên.

## Tác vụ và trạng thái

Mỗi bước tạo ra tài sản (giọng, cảnh, proxy, xuất) là một dòng trong `jobs`.

- **Trạng thái:** `queued`, `running`, rồi `succeeded`, `failed` hoặc `canceled`. Từ `failed` và `canceled`, người dùng bấm thử lại để tạo lần chạy mới (`attempts` tăng 1, khóa idempotency mới).
- **Mở lại ứng dụng:** tác vụ đang `running` và có `remote_id` thì hỏi lại trạng thái thay vì gửi mới. Nếu chưa có `remote_id`, gửi lại với cùng khóa idempotency khi nhà cung cấp hỗ trợ; nếu không, chuyển `failed` và để người dùng quyết định, để không trừ credit hai lần.
- **Song song:** giới hạn theo nhà cung cấp, mặc định 2.
- **Bị chặn nội dung:** nếu nhà cung cấp từ chối nội dung, chuyển `failed` kèm lý do và không tự thử lại.
- **Trước khi chạy cả lô:** giao diện hiện số shot sẽ gửi và hỏi xác nhận, vì giá credit qua CLI chưa biết.

## Giao tiếp giao diện và lõi

Lệnh (giao diện gọi lõi) và sự kiện (lõi báo giao diện) đi qua Tauri IPC. Các tên dưới đây là gợi ý ban đầu, đổi được.

| Lệnh | Việc |
| --- | --- |
| `workspace_list` | Liệt kê không gian từ thư mục `workspaces/` |
| `project_create`, `project_open` | Tạo hoặc mở dự án |
| `script_generate` | Gọi Claude viết kịch bản và shot list |
| `voice_generate(scene_id)` | Sinh giọng cho một cảnh |
| `shot_generate(scene_id)` | Sinh cảnh; tạo `version` mới nếu đã có |
| `job_cancel`, `job_retry` | Hủy hoặc chạy lại tác vụ |
| `timeline_apply(op)`, `timeline_undo`, `timeline_redo` | Sửa timeline qua bảng `edits` |
| `export_start(project_id)` | Xuất MP4 |
| `providers_check` | Kiểm tra CLI đã cài và đã đăng nhập, khóa API đủ hay chưa |

| Sự kiện | Dữ liệu |
| --- | --- |
| `job-updated` | id tác vụ, trạng thái, tiến độ |
| `project-changed` | id dự án, phần đã đổi (cảnh, tài sản, timeline) |
| `export-progress` | id dự án, phần trăm |

## Kết nối MCP và nhà cung cấp

Ứng dụng đóng vai MCP client và gọi `tools/call` trực tiếp từ pipeline, không đi qua LLM, để kết quả lặp lại được và không tốn token.

### Higgsfield

Higgsfield có máy chủ MCP tại `https://mcp.higgsfield.ai/mcp`, quảng cáo 30+ mô hình ảnh và video ([trang MCP](https://higgsfield.ai/mcp?rp=%2Fmcp)). Trang đó không nêu giao thức truyền, cách xác thực, giá credit, và không nhắc Seedance. Nếu phải dùng MCP thay cho CLI, bước đầu là gọi `tools/list` khi kết nối, rồi cho bạn ánh xạ tool nào làm việc gì.

**Đã chốt đường nối: ưu tiên CLI.** CLI `@higgsfield/cli` (cài bằng npm, đăng nhập bằng `higgsfield auth login` qua trình duyệt, kèm skill `higgsfield-ai/skills`) là cách trang Higgsfield đưa ra cho tác nhân, bên cạnh tab MCP. Ứng dụng chạy CLI như tiến trình con và chỉ kiểm tra đã cài, đã đăng nhập, nên không giữ khóa API. Nếu `higgsfield --help` cho thấy không có đầu ra JSON để đọc tiến độ, chuyển sang MCP (gọi trực tiếp `tools/call`); REST chỉ còn là dự phòng. Tên lệnh con và định dạng đầu ra chưa xem được, cần kiểm tra khi cài thật.

- **Dự phòng:** REST API Seedance 2.5 (`/bytedance/seedance-2.5/...`) mà script `generate.py` đã dùng, có sẵn cơ chế idempotency key.
- **Tránh bản cộng đồng** [jfikrat/higgsfield-mcp](https://github.com/jfikrat/higgsfield-mcp): nó dùng token phiên trình duyệt và chạy `fetch()` trong một tab Chrome để vượt bảo vệ chống bot. Cách này có nguy cơ bị khóa tài khoản và sẽ hỏng khi Higgsfield đổi giao diện.
- **Ánh xạ khả năng:** mỗi nhà cung cấp có một tệp `provider.toml` ghi khả năng (`generate_video`, `tts`) kèm tên tool và ánh xạ tham số, vì tên tool và schema khác nhau theo từng máy chủ.

### Giọng nói

Tiếng Việt là tiêu chí quyết định. Giá dưới đây lấy từ [bài của Deepgram](https://deepgram.com/blog/best-text-to-speech-apis-2026), một bên cạnh tranh, nên cần xác nhận trên trang giá trước khi tính toán.

| Nhà cung cấp | Tiếng Việt | Giá tham khảo | Ghi chú |
| --- | --- | --- | --- |
| ElevenLabs | Có ở Turbo v2.5, [công bố 30/07/2024](https://elevenlabs.io/blog/introducing-vietnamese-norwegian-and-hungarian); v3 nói 70+ ngôn ngữ nhưng nguồn đã mở chưa nêu rõ tiếng Việt | Starter 5 USD/tháng (30 nghìn ký tự); Pro 99 USD/tháng (500 nghìn ký tự) | Nhân bản giọng từ gói Starter |
| Google Cloud TTS | Chưa xác nhận từ nguồn đã mở | Chirp 3 HD 30 USD/triệu ký tự | Nghe thử trước khi chọn |
| Azure Speech | Chưa xác nhận từ nguồn đã mở | Neural chuẩn 16 USD/triệu ký tự | Nghe thử trước khi chọn |
| OpenAI TTS | Chưa xác nhận từ nguồn đã mở | 15 USD/triệu ký tự | Có streaming, không nhân bản giọng |
| Cartesia Sonic | Không thấy trong nguồn | Báo giá qua sales | Nhân bản giọng từ 3 giây âm thanh |
| Deepgram Aura-2 | Không (7 ngôn ngữ, không có tiếng Việt) | 0,030 USD/nghìn ký tự | Loại |

Đã chốt: dùng ElevenLabs. Các nhà cung cấp trong nước (FPT.AI, Viettel AI) chưa được khảo sát.

### Claude

Lõi Rust gọi Messages API của Anthropic bằng `reqwest` để viết kịch bản và xuất shot list theo định dạng JSON giống `shots.json`. Độ dài âm thanh (đo bằng `ffprobe`) quyết định số cảnh và độ dài từng cảnh, vì mỗi clip Seedance dài từ 4 đến 30 giây.

### Hợp đồng trait

```rust
#[async_trait]
pub trait VideoProvider: Send + Sync {
    async fn submit(&self, req: VideoRequest, key: IdempotencyKey) -> Result<RemoteId>;
    async fn poll(&self, id: &RemoteId) -> Result<RemoteStatus>;
    async fn cancel(&self, id: &RemoteId) -> Result<()>;
}

pub enum RemoteStatus { Queued, Running(Option<f32>), Done(Vec<OutputFile>), Failed(String) }

pub struct VideoRequest {
    pub prompt: String,
    pub duration_s: u8,
    pub resolution: String,
    pub aspect_ratio: String,
    pub reference_images: Vec<PathBuf>,
    pub generate_audio: bool,
    pub mode: VideoMode,   // T2v | OmniReference | VideoEdit | VideoExtension
    pub draft: bool,       // bản nháp rẻ (4s ≈ 12 credit)
}

#[async_trait]
pub trait VoiceProvider: Send + Sync {
    async fn synthesize(&self, req: VoiceRequest) -> Result<OutputFile>;
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    async fn complete(&self, req: LlmRequest) -> Result<String>;
}
```

- `duration_s` nằm trong khoảng 4–30; đã xác nhận qua CLI `seedance_2_5` (21/11/2026). Ảnh tham chiếu chỉ dùng được với `mode = OmniReference`.
- CLI Higgsfield 1.2.2: `submit` = `generate create --json`, `poll` = `generate get <id> --json`. **Không có lệnh hủy**, nên `cancel` chỉ dừng tiến trình cục bộ và đánh dấu `canceled`; job phía Higgsfield vẫn chạy. Có cờ `--idempotency-key` (ẩn, chưa kiểm chứng trên `create`). Chi tiết ở docs/TODO.md mục E–H.
- **Chế độ demo:** mỗi trait có bản `Mock*Provider` (trả tệp mẫu, không tốn credit, không cần khóa). Chọn bằng biến `VIDFORGE_PROVIDER_MODE=demo|live` (mặc định `demo`).
- Nếu CLI chỉ chạy đến khi xong mà không tách được gửi và hỏi trạng thái, `submit` khởi chạy tiến trình con, `poll` đọc trạng thái tiến trình, tiến độ là `Running(None)`.
- Khóa API của ElevenLabs và Anthropic lưu bằng `keyring`. Higgsfield dùng phiên đăng nhập của CLI.
- Mỗi nhà cung cấp có giới hạn chạy song song riêng, mặc định 2 như `generate.py`.

## Dựng và xuất

Xem trước dùng bản proxy, xuất dùng bản gốc; cả hai do `engine` gọi FFmpeg.

1. **Đo:** chạy `ffprobe -print_format json -show_streams -show_format` cho mọi tệp nhập, lưu thời lượng, độ phân giải và có âm thanh hay không vào `assets.meta_json`.
2. **Proxy:** H.264 và AAC, cao 540 px, khung khóa dày (mỗi giây một khung) để tua mượt. Các giá trị này chỉnh được sau khi thử.
3. **Xem trước:** thẻ `<video>` đọc proxy qua giao thức asset của Tauri (bật trong `tauri.conf.json`, giới hạn trong thư mục dự án). Bản đầu phát timeline bằng cách đổi nguồn giữa các proxy theo clip, có thể giật ở chỗ chuyển.
4. **Xuất:** dịch timeline thành `filter_complex`. Mỗi clip hình qua `trim`, `setpts`, `scale` và `pad` về cỡ đích rồi `concat`; mỗi clip âm qua `atrim`, `volume`, `afade` rồi trộn bằng `amix`; chữ chèn bằng `drawtext`. Ghi bộ lọc ra tệp để tránh giới hạn độ dài dòng lệnh (`-filter_complex_script`, hoặc `-/filter_complex` ở FFmpeg mới; kiểm tra theo bản FFmpeg đóng gói).
5. **Tiến độ:** chạy FFmpeg với `-progress pipe:1 -nostats`, đọc `out_time_us` chia cho tổng thời lượng để ra phần trăm. Hủy là dừng tiến trình.
6. **Mặc định:** MP4 H.264 và AAC, tỷ lệ theo dự án (16:9 hoặc 9:16).

## Năm không gian làm việc

Mỗi lĩnh vực là một không gian riêng, dùng chung một lõi và chỉ khác nhau ở tệp `workspace.toml` cùng kho tài nguyên của nó.

| Lĩnh vực | Hình ảnh mặc định | Kiểm tra nội dung trước khi đăng |
| --- | --- | --- |
| Khoa học, lịch sử, giải mã thế giới | Hoạt hình 2D, bản đồ, mô hình minh họa | Mỗi khẳng định gắn một nguồn; giả thuyết phải ghi rõ là giả thuyết |
| Tâm lý, phát triển bản thân | Hoạt hình nhẹ, chữ chuyển động, giọng điềm tĩnh | Dẫn nghiên cứu khi nói "khoa học chứng minh"; không chẩn đoán hay hướng dẫn điều trị |
| Tài chính cá nhân, kinh doanh | Biểu đồ, đồ họa số liệu | Số liệu có nguồn và ngày; có dòng "không phải tư vấn đầu tư"; không hứa mức thu nhập |
| Công nghệ, AI | Quay màn hình, ảnh sản phẩm, cảnh AI làm hình nền | Chỉ nói về tính năng bạn đã tự thử; ghi ngày kiểm tra vì phần mềm đổi nhanh |
| Sức khỏe, dinh dưỡng, thể hình | Hoạt hình giải phẫu, minh họa bài tập | Dẫn nguồn y khoa; có cảnh báo; không dùng nhân vật AI đóng vai bác sĩ |

Mỗi không gian chứa:

- **Style bible:** nhân vật, ảnh tham chiếu, bảng màu, phong cách hình ảnh.
- **Âm thanh mặc định:** giọng đọc, nhạc nền, hiệu ứng.
- **Mẫu prompt:** mẫu viết kịch bản và mẫu mô tả cảnh riêng cho lĩnh vực.
- **Danh sách kiểm tra:** nút "Sẵn sàng đăng" chỉ bật khi tick hết, kèm nhắc khai báo nội dung AI khi đăng lên YouTube.

Lĩnh vực công nghệ cần nhập cả tệp quay màn hình, nên timeline phải xử lý được cảnh AI lẫn cảnh quay thật. Tài chính và sức khỏe là hai nơi rủi ro chính sách cao nhất: theo chính sách YouTube (cần đối chiếu lại khi triển khai), nhân vật AI đóng vai chuyên gia ở chủ đề nhạy cảm không được kiếm tiền.

### Mẫu `workspace.toml`

```toml
slug = "science-history"
name = "Khoa học, lịch sử và giải mã thế giới"
aspect_ratio = "16:9"

[style]
visual = "Hoạt hình 2D, bản đồ, mô hình minh họa"
negative = "No text, no subtitles, no logos."
references = ["refs/host.png"]

[voice]
provider = "elevenlabs"
model = "eleven_turbo_v2_5"   # kiểm tra lại với tài liệu ElevenLabs
voice_id = ""                 # điền sau khi nghe thử
language = "vi"

[script]
template = "prompts/explainer.md"

[checklist]
items = [
  "Mỗi khẳng định có nguồn",
  "Giả thuyết ghi rõ là giả thuyết",
  "Đã khai báo nội dung AI khi đăng",
]
```

Bốn không gian còn lại dùng cùng cấu trúc, chỉ đổi `style`, `script` và `checklist` theo bảng ở trên.

## Theo dõi tiến trình và chỉnh sửa

Mỗi video là một dự án đi qua tám bước; từng bước là một tác vụ trong hàng đợi, có trạng thái, tiến độ và nút thử lại.

1. **Ý tưởng và dàn ý:** bạn nhập chủ đề, Claude đề xuất dàn ý.
2. **Kịch bản:** Claude viết lời đọc theo từng cảnh; bạn sửa trực tiếp.
3. **Giọng đọc:** gọi nhà cung cấp giọng nói cho từng cảnh và đo độ dài âm thanh.
4. **Shot list:** chia cảnh theo độ dài âm thanh, sinh prompt hình ảnh từ style bible.
5. **Sinh cảnh:** gửi các shot cho Higgsfield, chạy song song có giới hạn; xem từng shot khi xong, giữ, bỏ hoặc sinh lại thành phiên bản mới.
6. **Dựng:** kéo shot lên timeline, chỉnh cắt, thứ tự, âm lượng, nhạc nền, phụ đề.
7. **Xuất:** FFmpeg ghép và mã hóa, hiện phần trăm.
8. **Kiểm tra và đăng:** tick danh sách kiểm tra của không gian, rồi đăng thủ công lên YouTube Studio.

Trong bước 3 và bước 5, các cảnh chạy song song với nhau; bước 4 phải đợi bước 3 xong vì cần độ dài âm thanh.

**Theo dõi tiến trình:** bảng tác vụ hiện trạng thái (chờ, đang chạy, xong, lỗi, đã hủy), thanh tiến độ, nhật ký thô của nhà cung cấp và số credit đã dùng nếu nhà cung cấp trả về. Tác vụ bị ngắt khi tắt máy sẽ được nối tiếp lần mở sau, theo cơ chế idempotency key của `generate.py`.

**Chỉnh sửa khung hình, hình ảnh, âm thanh:**

- Khung hình: cắt, phóng to, dịch chuyển, đổi tỷ lệ 16:9 sang 9:16 cho Shorts.
- Hình ảnh: thay một shot bằng phiên bản khác của nó, chỉnh màu cơ bản, chèn chữ.
- Âm thanh: nhiều track (giọng, nhạc, hiệu ứng), chỉnh âm lượng, mờ vào ra, hiện dạng sóng.
- Hoàn tác và làm lại, vì mọi thay đổi ghi vào SQLite.

Xem trước dùng bản proxy độ phân giải thấp; chỉ khi xuất mới dựng lại từ bản gốc.

## Kế hoạch triển khai

Năm giai đoạn, mỗi giai đoạn kết thúc bằng một thứ chạy được. Thời gian là ước tính thô cho một lập trình viên làm riêng.

1. **M0, khung xương (1–2 tuần):** cargo workspace (`core`, `providers`, `engine`), vỏ Tauri 2 với UI React trống, migration SQLite, hàng đợi tác vụ, bộ nối `higgsfield_cli`, danh sách dự án và bảng tác vụ trong UI. Xong khi: `cargo build` và `cargo test` qua; nút “Tạo shot” chạy CLI và tệp video xuất hiện trong thư mục dự án; tắt ứng dụng giữa chừng rồi mở lại thì tác vụ đang chạy được nối tiếp hoặc báo lỗi rõ, không gửi trùng khi CLI cho phép tránh trùng.
2. **M1, giọng nói và Claude (1–2 tuần):** bộ nối ElevenLabs, bộ nối Anthropic Messages, đo âm thanh bằng ffprobe, lệnh `script_generate`, chia shot theo độ dài âm thanh. Bộ nối MCP chỉ làm nếu CLI không đủ. Xong khi: một chủ đề cho ra kịch bản, giọng đọc và shot list lưu trong dự án.
3. **M2, timeline (3–5 tuần):** proxy, timeline nhiều track, cắt và sắp xếp, âm lượng, hoàn tác, xuất bằng FFmpeg. Xong khi: xuất được một video 3 phút hoàn chỉnh. Thử phát H.264 trong webview trên hệ điều hành thật ngay giai đoạn này.
4. **M3, không gian đầu tiên (1–2 tuần):** `workspace.toml` cho khoa học và lịch sử, mẫu prompt, danh sách kiểm tra và nút “Sẵn sàng đăng”. Xong khi: làm trọn một video từ chủ đề đến tệp xuất bằng không gian này.
5. **M4, đủ năm không gian (2–3 tuần):** `workspace.toml` cho bốn lĩnh vực còn lại, nhập tệp quay màn hình, tỷ lệ 9:16 cho Shorts.

Đăng YouTube tự động nằm ngoài phạm vi; làm riêng sau M4 nếu cần.

## Rủi ro và điểm chưa kiểm chứng

- **Higgsfield chưa kiểm chứng:** trang chính thức không nêu cách xác thực hay danh sách tool. Chưa có khóa API thật nên `generate.py` mới chỉ chạy thử với máy chủ giả; chạy `shot01` thật là việc đầu tiên.
- **Giá credit qua API chưa công bố:** ứng dụng cần màn hình ước tính chi phí và hỏi xác nhận trước khi chạy cả lô.
- **Tiếng Việt:** ngoài ElevenLabs Turbo v2.5, các nhà cung cấp còn lại chưa được xác nhận bằng nguồn đã mở.
- **FFmpeg đi kèm ứng dụng:** nghĩa vụ giấy phép (LGPL hoặc GPL) phụ thuộc bản build; bạn chỉ dùng cá nhân nên chưa cần xử lý; kiểm tra lại nếu sau này phát hành.
- **Phát video trong webview:** khả năng phát H.264 khác nhau giữa các hệ điều hành; thử sớm ở M2.
- **Chính sách YouTube:** năm không gian làm việc khiến việc sản xuất hàng loạt rất dễ; giữ bước duyệt tay, khai báo nội dung AI, không bật đăng tự động.
- **`rmcp` đổi nhanh:** docs.rs liệt kê bản mới nhất là 3.11.0 (ngày 17/11/2026); khóa phiên bản trong `Cargo.toml` và đọc ghi chú thay đổi trước khi nâng.

## Việc cần kiểm tra khi bắt đầu

Claude Code làm các việc này trước khi viết mã và cập nhật tài liệu theo kết quả.

1. Hỏi hệ điều hành chính của người dùng; quyết định cách build và đóng gói FFmpeg.
2. Cài CLI Higgsfield, chạy `higgsfield --help` và các lệnh con tạo ảnh, video. Ghi lại tên lệnh, cờ đầu ra JSON, cách lấy tiến độ, mã thoát, cách hủy, có khóa idempotency không. Cập nhật mục “Hợp đồng trait”.
3. Xác nhận với tài liệu ElevenLabs: `model_id` cho tiếng Việt (Turbo v2.5 theo bài công bố) và chọn một giọng.
4. Xác nhận Seedance qua CLI có hỗ trợ 1080p không; nếu không thì mặc định 720p.
5. Thử phát H.264 qua giao thức asset của Tauri trên hệ điều hành thật.
6. Dùng bản ổn định mới nhất của Tauri 2, `sqlx`, `rmcp` (docs.rs ghi 3.11.0 ngày 17/11/2026) và khóa trong `Cargo.lock`.
7. Đối chiếu lại chính sách YouTube về nội dung AI trước khi viết danh sách kiểm tra từng không gian.

## Nguồn

Số liệu lấy ngày 21/11/2026 từ các trang đã mở:

- [rmcp trên docs.rs](https://docs.rs/crate/rmcp/3.9.0): tính năng client, giao thức truyền, OAuth
- [Trang MCP của Higgsfield](https://higgsfield.ai/mcp?rp=%2Fmcp): địa chỉ máy chủ, mô hình quảng cáo
- [jfikrat/higgsfield-mcp](https://github.com/jfikrat/higgsfield-mcp): bản MCP cộng đồng, cách xác thực
- [So sánh egui, iced, Slint](https://www.pistack.xyz/posts/2026-08-25-rust-gui-frameworks-egui-iced-slint-comparison/)
- [Cap v0.6](https://alternativeto.net/news/2026/9/cap-launches-v0-6-with-a-rebuilt-video-editor-3d-scenes-and-a-native-desktop-app/): trình dựng video bằng GPUI
- [Kiến trúc Frame](https://www.mintlify.com/66HEX/frame/development/architecture): mẫu Tauri + FFmpeg sidecar
- [So sánh API đọc văn bản của Deepgram](https://deepgram.com/blog/best-text-to-speech-apis-2026): giá và ngôn ngữ
- [ElevenLabs thêm tiếng Việt](https://elevenlabs.io/blog/introducing-vietnamese-norwegian-and-hungarian)
