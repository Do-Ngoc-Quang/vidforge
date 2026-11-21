# VidForge chạy local, không tốn phí, theo hướng agent

Khảo sát ngày 21/11/2026. Số tốc độ lấy từ bài viết/README, **chưa đo trên máy này**.

## 1. Máy hiện tại quyết định mọi thứ

| | |
|---|---|
| CPU | Intel i7-1195G7, 4 nhân |
| RAM | 15,7 GB |
| GPU | Intel Iris Xe (tích hợp, không có VRAM riêng) |
| Ổ đĩa | còn trống 75 GB |

Hệ quả: **không chạy được video AI sinh từ chữ** (Wan 2.2, LTX-Video cần GPU rời 12–16 GB VRAM; chạy bằng CPU thì cỡ chục phút đến hàng chục phút cho 5 giây, và 16 GB RAM sẽ phải dùng swap). Giọng đọc, mô hình ngôn ngữ nhỏ và ảnh tĩnh thì chạy được bằng CPU.

## 2. Thay từng nhà cung cấp

| Việc | Hiện tại (tốn phí) | Đề xuất local/miễn phí | Ghi chú |
|---|---|---|---|
| Viết kịch bản, dàn ý | Anthropic | **Ollama + Qwen3 8B hoặc Qwen3.5 4B (Q4)** | 8B chiếm ~6 GB RAM, khoảng 8–15 token/giây (chưa kiểm chứng). Tiếng Việt tốn nhiều token, một kịch bản 5–8 cảnh vài phút. Phải thử chất lượng tiếng Việt trên máy. |
| Giọng đọc | ElevenLabs | **VieNeu-TTS** (bản GGUF 0.3B q4/q8, chạy CPU). Dự phòng: ZeroTTS, KorvaTTS, VietTTS | Kiểm tra giấy phép của đúng bản tải về trước khi dùng thương mại. TiHon-TTS bị CC BY-NC nên loại. |
| Hình/Video | Higgsfield | Xem mục 3: **không sinh video AI**, ghép từ ảnh, đồ họa và clip có sẵn | Đây là thay đổi lớn nhất. |
| Nghiên cứu thị trường | (chưa có) | RSS, YouTube Data API (khóa miễn phí, 10.000 đơn vị/ngày), Google Trends không chính thức, SearXNG chạy local | Cần internet, nhưng miễn phí. |
| Dựng, xuất | FFmpeg local | giữ nguyên | |

## 3. Hình ảnh khi không có GPU

Ba nguồn, kết hợp được:

1. **Ảnh sinh local + chuyển động giả (Ken Burns).** FastSD CPU với OpenVINO: README ghi 0,82 giây/ảnh 512×512 (SDXS) trên i7-12700 để bàn; laptop 4 nhân chắc chậm hơn vài lần. Ảnh 512 px cần phóng lên 1080p, nên mềm. FFmpeg `zoompan` tạo chuyển động.
2. **Đồ họa vẽ bằng mã.** Biểu đồ, số liệu, chữ chuyển động render bằng webview của Tauri hoặc FFmpeg. Rất hợp không gian "Tài chính" (phong cách đã là "biểu đồ, đồ họa số liệu"), nhanh, sắc nét, không cần mô hình.
3. **Clip stock miễn phí (Pexels, Pixabay).** Khóa miễn phí, cho dùng thương mại không bắt buộc ghi nguồn. Hạn mức Pexels 200 yêu cầu/giờ và 20.000/tháng, Pixabay 100/phút. Pexels cấm dùng API để làm bộ dữ liệu huấn luyện AI; Pixabay cấm tải lại hotlink (phải tải về). Không còn "local thuần" vì cần internet.

Đề xuất theo không gian: Tài chính → (2) là chính; Khoa học/Lịch sử → (3) + (1); Tâm lý → (1) + chữ chuyển động; Công nghệ → quay màn hình (đã có nhập video).

Chất lượng cuối là kiểu video giải thích/slideshow có chuyển động, **không phải cảnh phim do AI sinh**. Cần chấp nhận điều này.

## 4. Ứng dụng như một agent

Vòng lặp mỗi không gian, mỗi bước là một job trong hàng đợi đã có:

```
Nghiên cứu → Chấm điểm ý tưởng → Kịch bản → Giọng → Hình → Dựng → Xuất → Kiểm tra
     ↑                                                                    │
     └──────────── bạn duyệt ở các điểm dừng, không tự đăng ───────────────┘
```

- **Nghiên cứu:** thu xu hướng từ RSS, YouTube, Google Trends; LLM local gom nhóm, loại trùng với dự án đã có, chấm điểm theo phong cách của không gian. Kết quả vào cột **Ý tưởng** (đã có bảng `ideas`).
- **Điểm dừng người duyệt:** sau khi chọn ý tưởng, sau kịch bản, trước khi xuất. Không bao giờ tự đăng (đã là nguyên tắc của app).
- **Giới hạn tài nguyên:** chỉ chạy một mô hình nặng một lúc (RAM 16 GB), có thể đặt lịch chạy ban đêm.
- **Khớp kiến trúc hiện có:** `crates/providers` đã có trait cho LLM, giọng, video với bản mock. Thêm `OllamaLlm`, `LocalTts`, `StillsVideo`, `TrendSource` cùng trait, chọn bằng `VIDFORGE_PROVIDER_MODE=local`. Giao diện, hàng đợi, timeline, kiểm tra giữ nguyên.

Giới hạn trung thực: nghiên cứu thị trường **không thể hoàn toàn local**, vì dữ liệu nằm trên mạng. Có thể miễn phí, không thể offline. Google Trends không có API chính thức nên có thể bị chặn. LLM 8B local phân tích thị trường nông hơn mô hình lớn.

## 5. Lộ trình đề xuất

0. **Đo thử trên máy (nửa ngày).** Cài Ollama + Qwen3, VieNeu-TTS, FastSD CPU; đo thời gian và nghe/xem chất lượng thật. Tải vài GB nên cần bạn đồng ý. Kết quả quyết định các bước sau.
1. **Provider local cho chữ và giọng.** Thay hai mock; kịch bản và giọng thật chạy local.
2. **Provider hình.** Ảnh tĩnh + Ken Burns, rồi bộ vẽ biểu đồ, rồi clip stock tùy chọn.
3. **Mô-đun nghiên cứu** đổ vào cột Ý tưởng.
4. **Chế độ agent:** chạy cả vòng với điểm dừng duyệt, đặt lịch.

## 6. Kết quả đo thật trên máy này (21/11/2026)

Thư mục thử nghiệm: `C:idforge-lab` (15 GB, ngoài repo). Chưa tích hợp vào app.

| Thành phần | Kết quả |
|---|---|
| **LLM** Qwen3 8B Q4 (Ollama 0.40.17, CPU) | 7,2 token/giây. Kịch bản 5 cảnh trong 72 giây (430 token), JSON hợp lệ. **Sai số liệu:** ghi "7%/năm, 20 năm tăng hơn 10 lần" (đúng là ~3,9 lần) và bịa nguồn "Vietcombank". |
| **Giọng** VieNeu-TTS v3 Turbo (ONNX, CPU, Apache 2.0) | RTF 0,44–0,72: 3,3–5,6 giây cho 7,6 giây âm thanh, 48 kHz. Lần chạy đầu tải mô hình ~280 giây. Có thành phần `watermarker` trong thư viện, cần xem có gắn dấu vào âm thanh không. Cần nghe bằng tai để đánh giá, file ở `out/tts_v3turbo.wav`. |
| **Ảnh** sd.cpp + SD-Turbo 512×512, 4 bước | Vulkan (Iris Xe): ~18–27 giây/ảnh. CPU thuần: ~66 giây. Ảnh minh họa không chữ đẹp (đồng xu mọc cây), **ảnh biểu đồ ra chữ loạn**. |
| **Chuyển động** FFmpeg zoompan | 1,1 giây cho clip 5 giây 1280×720. |

Ước tính một video 5 cảnh (~35 giây): kịch bản ~1,5 phút + giọng ~20 giây + 5 ảnh ~2 phút + dựng/xuất ~1 phút ≈ **5 phút**, không tốn phí.

Hệ quả cho thiết kế:
- **Số liệu phải tính bằng mã, không để LLM tự tính.** Agent cho LLM chỉ chọn công thức và tham số, mã tính kết quả và vẽ biểu đồ; nguồn trích dẫn lấy từ dữ liệu thật, không cho LLM bịa.
- Biểu đồ và chữ vẽ bằng mã (đã dự kiến ở mục 3). Ảnh AI chỉ dùng cho cảnh minh họa không chữ.
- SD-Turbo ra ảnh vuông 512 px; cần thử 640×384 và phóng lên. Mô hình này gốc là "research artifact", **giấy phép thương mại chưa xác nhận**, phải kiểm tra hoặc đổi sang mô hình có giấy phép rõ ràng trước khi đăng video kiếm tiền.
- Qwen3 8B đủ dùng để viết khung kịch bản nhưng cần bước kiểm tra sự thật; thử thêm bản 4B nhanh hơn và mô hình khác về tiếng Việt.

## 7. Đã tích hợp: chế độ `local`

Bật bằng biến môi trường trước khi chạy app:

```powershell
$env:VIDFORGE_PROVIDER_MODE = "local"
cargo tauri dev
```

- Chữ: `OllamaLlm` (`crates/providers/src/local.rs`) tự bật `ollama serve` nếu chưa chạy, gọi `/api/generate` với JSON schema của kịch bản (model không đặt sai tên trường được). Kịch bản sai định dạng được thử lại tối đa 3 lần.
- Giọng: `LocalVoice` giữ một tiến trình Python VieNeu (`tools/local_tts.py`, nhúng vào file chạy). Lần đầu tải model ~40 giây, các câu sau ~0,6 giây cho câu ngắn; 5 cảnh mất ~26 giây. Âm thanh đổi sang AAC bằng FFmpeg.
- Hình: `StillsVideo` giữ một `sd-server` (sd.cpp, Vulkan trên Iris Xe, SD-Turbo) chạy nền, mỗi ảnh 640×360 (hoặc 384×704 cho 9:16) ~10 giây, rồi FFmpeg làm chuyển động zoom/pan thành clip đúng độ dài giọng. Bốn kiểu chuyển động chọn theo prompt. Credit = 0. 5 cảnh mất ~70 giây; cả chuỗi kịch bản → giọng → hình ~3,5 phút.
- Prompt cho mô hình ảnh được lọc: bỏ câu "No text…" (mô hình đọc chữ "text" rồi vẽ chữ) và các câu có chữ tiếng Việt (ra rác).
- Ở chế độ local, bước viết kịch bản thêm yêu cầu: `visual_prompt` phải là vật thể/cảnh cụ thể, không biểu đồ, bảng, sơ đồ, biển báo, chữ. Không có yêu cầu này, ảnh biểu đồ ra chữ loạn (đã thử: 5/5 cảnh hỏng). Có yêu cầu này, ảnh sạch và đúng chủ đề (đồng hồ cát với đồng xu, heo đất, người đi về phía chân trời).
- Biểu đồ thật vẫn phải vẽ bằng mã (bước tiếp theo, chưa làm).
- Giới hạn: tác vụ hình nằm trong bộ nhớ, khởi động lại app giữa chừng thì job báo lỗi và phải sinh lại; khung 640×360 phóng lên 1080p nên hơi mềm; `VIDFORGE_SD_EXE`, `VIDFORGE_SD_MODEL`, `VIDFORGE_SD_URL` đổi đường dẫn.
- Biến cấu hình: `VIDFORGE_LAB` (mặc định `C:idforge-lab`), `VIDFORGE_OLLAMA_EXE`, `VIDFORGE_OLLAMA_MODELS`, `VIDFORGE_OLLAMA_URL`, `VIDFORGE_LLM_MODEL` (mặc định `qwen3:8b`), `VIDFORGE_TTS_PYTHON`.
- Thẻ "Nhà cung cấp" ở thanh bên hiện trạng thái Ollama và VieNeu.
- Test thật: `cargo test -p vidforge-providers -- --ignored --nocapture`.

Phát hiện khi chạy thật: `"format": "json"` của Ollama không ép tên trường (một cảnh trả về khóa `"0"` thay vì `narration`, lỗi 2 lần liên tiếp), nên phải dùng schema. Nội dung vẫn có thể bịa nguồn ("Vietcombank", "Ngân hàng Nhà nước 2023"): chưa xử lý, cần bước kiểm tra số liệu ở giai đoạn agent.

## Nguồn

- [VieNeu-TTS](https://github.com/pnnbao97/VieNeu-TTS), [bản GGUF 0.3B q4](https://huggingface.co/pnnbao-ump/VieNeu-TTS-0.3B-q4-gguf), [ZeroTTS](https://pypi.org/project/zerotts/), [KorvaTTS](https://pypi.org/project/korvatts/), [VietTTS](https://pypi.org/project/viet-tts/)
- [Best CPU-only local LLMs in 2026](https://www.popularai.org/p/best-cpu-only-local-llm-2026), [Micro Center: LLM cho 8/16/32 GB](https://www.microcenter.com/site/mc-news/article/best-local-llms-8gb-16gb-32gb-memory-guide.aspx)
- [Wan 2.2 yêu cầu VRAM](https://wan27.org/blog/wan-2-2-requirements-guide), [VRAM cho Wan 2.2 và LTX-2](https://evezone.evetech.co.za/quick-bytes/vram-needed-for-local-ai-video-generation-wan-2-2-and-ltx-2)
- [FastSD CPU](https://github.com/rupeshs/fastsdcpu)
- [Pixabay API](https://pixabay.com/api/docs/), [Pexels: giới hạn](https://help.pexels.com/hc/en-us/articles/900005851863-Do-I-have-to-pay-for-higher-limits)
