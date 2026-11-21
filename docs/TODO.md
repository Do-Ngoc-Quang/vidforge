# Việc cần làm

Hệ điều hành: **Windows 11** (bước 1 trong "Việc cần kiểm tra khi bắt đầu" đã xác định).

## A. Môi trường
- [x] Rust 1.99, cargo, Node 22, npm, FFmpeg/ffprobe 9.0 (có sẵn)
- [x] tauri-cli 2.12.6
- [x] WebView2 157.0.4341.60
- [x] Visual Studio Community 2026 (MSVC)
- [x] CLI Higgsfield 1.2.2, đã đăng nhập (0 credit)
- [~] Khóa ElevenLabs/Anthropic: dùng khóa demo trong .env (Mock provider) cho tới khi có khóa thật

## B. Kiểm chứng trước khi code
- [ ] `higgsfield --help`: lệnh con, cờ JSON, tiến độ, mã thoát, hủy, idempotency -> cập nhật trait
- [ ] ElevenLabs: `model_id` tiếng Việt, chọn 1 giọng
- [ ] Seedance qua CLI có 1080p không (không thì 720p)
- [ ] Thử phát H.264 qua asset protocol của Tauri
- [ ] Chạy `shot01` thật trên Higgsfield, ghi giá credit
- [ ] Đối chiếu chính sách YouTube về nội dung AI

## C. Khung xương (M0)
- [x] `crates/core`, `providers`, `engine`
- [x] `app/src-tauri`: `cargo tauri init`; `app/ui`: Vite + React + TS
- [x] 5 `workspaces/*/workspace.toml` (voice_id để trống)
- [x] Hàng đợi job, UI danh sách dự án + bảng job (bộ nối `higgsfield_cli` thật: chờ chế độ live)

## D. Giai đoạn sau
M1 giọng + Claude · M2 timeline/FFmpeg · M3 workspace đầu · M4 đủ 5 workspace (xem docs/design.md)

## E. Kết quả kiểm tra CLI Higgsfield 1.2.2 (21/11/2026)
Đã cài `@higgsfield/cli`; chưa đăng nhập nên chưa chạy job thật.
- **JSON:** cờ toàn cục `--json` -> dùng được, không cần MCP.
- **Tách gửi/chờ:** `generate create <job_type> --param value` (không `--wait`) trả job id; `generate wait <id> [--timeout --interval --quiet]`; `generate get <id>`; `generate list [--video|--image|--audio] --size N`. Map: `submit`=create, `poll`=get.
- **Chờ liền:** `create --wait --wait-timeout 20m --wait-interval 5s`.
- **Ước giá:** `generate cost <job_type> ...` (cùng tham số với create) -> dùng cho màn xác nhận trước khi chạy lô. `account` xem credit.
- **Tham chiếu:** `--image-references`, `--video-references`, `--audio-references`, `--start-image`, `--end-image`; nhận UUID hoặc đường dẫn file (tự upload).
- **Model:** model Seedance tên `seedance_2_0` trong ví dụ; xem `model list --video --json` và `model get <job_type>` để biết tham số (duration, resolution, aspect ratio).
- **Chưa thấy trong --help:** lệnh hủy job, cờ idempotency key, mã thoát. Cần thử thật (`generate get --help`, thử Ctrl+C, đọc tài liệu repo higgsfield-ai/cli). Nếu không có idempotency: lưu job id ngay sau create, không gửi lại khi chưa có id.
- [ ] `higgsfield auth login` (cần bạn đăng nhập trình duyệt)
- [ ] `higgsfield model list --video --json` và `model get seedance_2_0`: ghi duration/resolution (1080p?)
- [ ] Cập nhật mục "Hợp đồng trait" trong docs/design.md theo trên

## F. Đã đăng nhập (21/11/2026)
- Workspace duy nhất: `Private`, gói **free, 0 credit** -> chưa chạy được job thật; cần nạp credit/nâng gói trước khi chạy `shot01`. Đã `workspace set` workspace này (bắt buộc cho `model`/`account`).
- `seedance_2_0` (Seedance 2.0): `--prompt` (bắt buộc), `--duration` (integer, mặc định 5), `--resolution` 480p/720p/**1080p**/4k (mặc định 720p), `--aspect_ratio` auto/16:9/9:16/4:3/3:4/1:1/21:9, `--generate_audio` (mặc định true), `--mode std|fast` (fast chỉ 480p/720p), `--bitrate_mode`, `--genre`.
- Tối đa 9 ảnh, 3 video, 3 audio tham chiếu, tổng 12; audio tham chiếu cần kèm ảnh hoặc video.
- Trong repo `VideoRequest.resolution` nên cho phép 480p–4k; khoảng `duration` thật chưa rõ (design.md ghi 4–30, CLI chỉ nói integer).

## G. Seedance 2.5 (`seedance_2_5`) qua CLI
- Tham số: `--prompt` (bắt buộc), `--duration` (integer, **tối thiểu 4**, 30 chạy được), `--resolution` 480p/720p/1080p/4k (mặc định 720p), `--aspect_ratio` auto/21:9/16:9/4:3/1:1/3:4/9:16, `--generate_audio` (mặc định true), `--bitrate_mode`, `--draft` (bản nháp rẻ) hoặc `--draft_job_id`.
- `--mode`: `t2v` (mặc định, không nhận tham chiếu), `omni_reference` (cần >=1 tham chiếu; mới được dùng start/end image), `video_edit` (đúng 1 video), `video_extension` (>=1 video, bắt buộc `--extension_mode backward|forward`).
- Giới hạn: tối đa 50 tham chiếu, 30 ảnh (tính cả start/end).
- Giá ước tính (`generate cost`): 5s 1080p = **80 credit**; 30s (720p mặc định) = **210 credit**. Seedance 2.0: 5s 1080p = 60 credit.
- Khớp design.md: khoảng 4–30 giây đúng với CLI (đã xác nhận: 3 bị từ chối, 31 bị từ chối, 4 và 30 hợp lệ).
- Hệ quả cho trait: `VideoRequest` cần thêm `mode` và `draft`; ảnh tham chiếu phải dùng `omni_reference`, không dùng được với `t2v`.
- Dùng `--draft` để xem thử trước khi chạy bản đầy đủ nhằm tiết kiệm credit (giá nháp 4s: **12 credit**).

## H. Hủy job, idempotency, mã thoát (CLI 1.2.2)
- **Hủy job: không có.** Không lệnh nào trong `--help` của gốc, `generate`, `create`, `get`, `wait` nói tới cancel. `cancel` trong binary chỉ là hủy context Go và hủy review xuất bản project. -> `VideoProvider::cancel` làm ở phía ứng dụng: dừng `wait`/tiến trình CLI, đánh dấu `canceled` cục bộ; job phía Higgsfield vẫn chạy và vẫn tính credit. Giao diện phải nói rõ điều này.
- **Idempotency: có cờ `--idempotency-key`** (tối đa 255 ký tự), thấy trong binary `hf.exe` nhưng **không hiện trong `--help`**. `generate cost` không nhận cờ này (báo "Unknown params"). **Chưa kiểm chứng trên `create`** vì 0 credit và không muốn tạo job thật. Việc cần làm: nạp credit, chạy `create --draft true --idempotency-key K` hai lần cùng K, xem có ra cùng job id không.
- **Mã thoát:** `generate get` job không tồn tại = **3**; thiếu tham số bắt buộc = **4**. Các mã còn lại (0 thành công; mã cho lỗi mạng, bị chặn nội dung, hết credit) chưa đo. Nên parse `--json` thay vì chỉ dựa mã thoát.
- Cách xử lý tạm nếu cờ idempotency không hoạt động: ghi `remote_id` ngay sau `create`; chưa có `remote_id` mà tiến trình bị ngắt thì chuyển `failed` và hỏi người dùng (đúng như design.md).

## I. Chế độ demo để build trước (21/11/2026)
- **Quyết định (21/11/2026): mock toàn bộ khi xây dựng.** Không gọi CLI Higgsfield, ElevenLabs, Anthropic thật; không dùng khóa thật. Chỉ viết `Mock*Provider` (Higgsfield, giọng, LLM), `VIDFORGE_PROVIDER_MODE=demo` cố định. Bộ nối live (`higgsfield_cli`, elevenlabs, anthropic) làm sau, khi người dùng cho phép. FFmpeg vẫn dùng thật (cục bộ, không tốn tiền).
- Việc chờ khóa/credit thật (không chặn build): kiểm `--idempotency-key`, `model_id` tiếng Việt + chọn giọng, chạy `shot01` thật, đo mã thoát, thử H.264 trên webview (làm được ngay khi có vỏ Tauri).
- Bước tiếp theo: M0 (`cargo tauri init` trong app/src-tauri, Vite+React trong app/ui, hàng đợi job, `Mock*Provider`).

## J. Đã xây (21/11/2026, chế độ demo)
Chạy: `cd app/src-tauri && cargo tauri dev`. Test: `cargo test --workspace` (cần ffmpeg trên PATH).
- **core:** Store đủ CRUD (dự án, cảnh, tài sản có version, track, clip, job), undo/redo bằng ảnh chụp toàn timeline trong `edits`, đọc `workspace.toml` + mẫu `prompts/explainer.md`. Migration `0002_app.sql` thêm topic, outline, checklist, ready, log của job.
- **providers:** trait theo design.md + `MockVideoProvider` (job "từ xa" lưu ra tệp nên sống qua lần tắt app, cùng idempotency key thì cùng job, prompt chứa `BLOCKED` mô phỏng bị chặn nội dung), `MockVoiceProvider`, `MockLlmProvider`, `estimate_credits`. `VIDFORGE_PROVIDER_MODE=live` hiện vẫn chạy demo, kèm cảnh báo.
- **engine:** ffprobe, proxy 540p, dạng sóng, xuất `-/filter_complex` (trim/scale/pad hoặc cover+zoom, eq màu, tpad, drawtext đọc từ tệp, atrim/volume/afade/adelay/amix), tiến độ từ `-progress pipe:1`.
- **app:** runner giới hạn 2 job mỗi nhà cung cấp; hủy = abort và kill ffmpeg; khi mở lại: video có remote_id thì poll tiếp, proxy/export thì chạy lại, còn lại chuyển failed. Sau mỗi video tự xếp job proxy. Các lệnh IPC như design.md, thêm `shot_estimate`, `asset_import`, `asset_waveform`, `timeline_build`.
- **UI:** 5 tab theo 8 bước (kịch bản và sửa cảnh; giọng và cảnh có version cùng xác nhận chi phí trước khi chạy lô; timeline kéo thả, phát proxy, dạng sóng, inspector cắt/âm lượng/mờ/khung hình/màu/chữ, Ctrl+Z/Y; xuất 540p/1080p; checklist và nút "Sẵn sàng đăng"), bảng tác vụ (hủy, thử lại, nhật ký).
- **Giới hạn đã biết:** clip hình chồng nhau bị đẩy nối tiếp, chưa có chuyển cảnh; chưa nhập ảnh tĩnh; FFmpeg lấy từ PATH, chưa đóng gói sidecar; CSP đang tắt (`csp: null`); dữ liệu nằm ở `%APPDATA%/com.vidforge.desktop/projects` (hoặc `VIDFORGE_DATA_DIR` nếu là đường dẫn tuyệt đối).
- **Còn lại khi có khóa/credit:** bộ nối live `higgsfield_cli`, `elevenlabs`, `anthropic` (khóa lưu bằng `keyring`), cùng các mục kiểm chứng ở B và I.

## K. Làm việc theo không gian (đợt A, 2026-11-21)

- **Màn hình chính:** mỗi không gian một ô, đếm dự án theo bước; danh sách "Hôm nay" gồm việc dang dở, việc gần xong xếp trước, kèm bước tiếp theo. Ảnh: `docs/ux/17-home.png`.
- **Bảng không gian:** cột Ý tưởng cùng 5 cột Kịch bản, Giọng & cảnh, Dựng, Sẵn sàng, Đã đăng. Bước được suy ra từ tiến độ, không lưu riêng. Ảnh: `docs/ux/18-board.png`.
- **Ý tưởng:** bảng `ideas` (migration 0004). Nút "Bắt đầu" tạo dự án theo mặc định của không gian, rồi xóa ý tưởng đó.
- **Đã đăng:** cột `projects.published_at` và `youtube_url`. Chỉ đánh dấu được khi dự án đã sẵn sàng; liên kết phải dùng https và có thể để trống.

## L. Cài đặt không gian và thư viện (đợt B, 2026-11-21)

- **Cài đặt:** tab Cài đặt trong mỗi không gian sửa tên, tỷ lệ mặc định, phong cách, ảnh tham chiếu, giọng đọc (có nút nghe thử), mẫu prompt (xem trước với một chủ đề) và danh sách kiểm tra. Bấm lưu sẽ ghi vào `workspaces/<slug>/workspace.toml` và tệp mẫu prompt; app áp dụng ngay, không cần khởi động lại. Ảnh: `docs/ux/19`, `docs/ux/20`.
- **Giới hạn khi lưu:** tệp toml được ghi lại từ đầu nên mất chú thích và các khóa xếp theo bảng chữ cái. Mẫu prompt bắt buộc chứa `{{topic}}`.
- **Danh sách kiểm tra:** đổi số mục thì checklist của các dự án trong không gian được cắt bớt hoặc thêm ô chưa tick. Dự án nào có thêm mục mới sẽ mất trạng thái "sẵn sàng".
- **Ảnh tham chiếu:** được chép vào `workspaces/<slug>/refs/`. Khi có ảnh, yêu cầu sinh cảnh chạy ở chế độ `omni_reference` và kèm các ảnh đó.
- **Thư viện:** bảng `library` (migration 0005) gồm intro, outro, nhạc nền và cảnh dùng lại; tệp lưu ở `<data>/library/<slug>/`. Tab Giọng & cảnh có thêm ô "Từ thư viện…", chọn một mục thì mục đó được chép vào dự án như tệp nhập. Ảnh: `docs/ux/21`.
- **Chưa làm:** logo (engine chưa hỗ trợ ảnh tĩnh)

## M. Làm nhanh hơn (đợt C, 2026-11-21)

- **Bắt đầu nhiều ý tưởng cùng lúc:** tick chọn ý tưởng trên bảng, bấm "Bắt đầu N + viết kịch bản". Mỗi ý tưởng thành một dự án và việc viết kịch bản được đưa vào hàng đợi. Ảnh: `docs/ux/22`.
- **Dựng kèm intro, outro, nhạc:** "Dựng từ cảnh" tự đặt intro ở đầu, outro ở cuối và nhạc nền lặp hết video (âm lượng 0,15, giảm dần 1,5 giây ở cuối). Mặc định lấy mục mới nhất của từng loại trong thư viện; có ô chọn để đổi mục hoặc bỏ. Tệp đã chép vào dự án được dùng lại khi dựng lại. Ảnh: `docs/ux/23`.
- **Phím tắt:** Ctrl+K mở nhanh (tìm không dấu theo dự án, không gian, lệnh), Ctrl+N tạo dự án mới, Ctrl+0 về trang chủ, Ctrl+1..5 mở bảng không gian. Ảnh: `docs/ux/24`.
