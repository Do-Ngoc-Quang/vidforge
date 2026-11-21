# Việc cần làm (chưa code)

Hệ điều hành: **Windows 11** (bước 1 trong "Việc cần kiểm tra khi bắt đầu" đã xác định).

## A. Môi trường
- [x] Rust 1.99, cargo, Node 22, npm, FFmpeg/ffprobe 9.0 (có sẵn)
- [ ] `cargo install tauri-cli --version "^2" --locked`
- [ ] Kiểm tra WebView2 Runtime (Win11 thường có sẵn)
- [ ] VS Build Tools (MSVC) nếu chưa có
- [ ] Cài CLI Higgsfield (xác minh tên gói `@higgsfield/cli`), rồi `higgsfield auth login`
- [ ] Lấy khóa API ElevenLabs, Anthropic -> lưu bằng `keyring`, không ghi vào repo

## B. Kiểm chứng trước khi code
- [ ] `higgsfield --help`: lệnh con, cờ JSON, tiến độ, mã thoát, hủy, idempotency -> cập nhật trait
- [ ] ElevenLabs: `model_id` tiếng Việt, chọn 1 giọng
- [ ] Seedance qua CLI có 1080p không (không thì 720p)
- [ ] Thử phát H.264 qua asset protocol của Tauri
- [ ] Chạy `shot01` thật trên Higgsfield, ghi giá credit
- [ ] Đối chiếu chính sách YouTube về nội dung AI

## C. Khung xương (M0)
- [ ] `crates/core` (đã có Store + migration), `providers` và `engine` (đang là stub `add`)
- [ ] `app/src-tauri`: `cargo tauri init`; `app/ui`: Vite + React + TS
- [ ] 5 `workspaces/*/workspace.toml` (mẫu trong docs/design.md)
- [ ] Hàng đợi job, bộ nối `higgsfield_cli`, UI danh sách dự án + bảng job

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
