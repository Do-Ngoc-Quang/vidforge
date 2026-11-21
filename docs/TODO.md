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
