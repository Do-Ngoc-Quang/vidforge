# Khảo sát giao diện VidForge (21/11/2026)

Cách làm: chạy `cargo tauri dev` với cổng debug WebView2, dùng Chrome DevTools Protocol để bấm qua từng tab và chụp màn hình cửa sổ thật (1440×844, hệ số 1.25). Dữ liệu là 2 dự án "demo" bạn đã tạo trước đó.

Mức ưu tiên: **P0** là lỗi hoặc dữ liệu gây hiểu sai, **P1** là luồng làm việc, **P2** là trình dựng, **P3** là trau chuốt.

## Ảnh chụp

| Màn hình | Ảnh |
| --- | --- |
| Trang đầu | ![](ux/01-home.png) |
| Kịch bản | ![](ux/02-script.png) |
| Giọng và cảnh | ![](ux/03-media.png) |
| Dựng (bảng tác vụ mở) | ![](ux/04-timeline.png) |
| Dựng (bảng tác vụ thu gọn, chọn clip) | ![](ux/08-timeline-video.png) |
| Xuất | ![](ux/05-export.png) |
| Kiểm tra và đăng | ![](ux/06-check.png) |
| Dự án 2, xem nhà cung cấp | ![](ux/09-project2-media.png) |

## P0. Lỗi và dữ liệu gây hiểu sai

1. **Timeline lỗi thời mà không có cảnh báo, nên bản xuất bị câm.** Ở dự án 1, giọng cảnh 1–2 được sinh *sau* lần "Dựng từ cảnh" và sau cả hai lần xuất. Vì vậy track Giọng trống (ảnh 08) và cả hai bản xuất không có lời đọc. Không có chỗ nào báo cho người dùng biết.
   → Mỗi khi có tài sản mới mà timeline chưa dùng, hiện dải thông báo ở tab Dựng và tab Xuất: "2 giọng mới chưa lên timeline · [Cập nhật timeline]". Nút này chỉ thêm clip còn thiếu, không xóa phần đã chỉnh tay. Nếu timeline sửa sau lần xuất cuối, đánh dấu bản xuất đó là "cũ".
2. **"Sẵn sàng đăng" bật được khi video chưa đạt.** Dự án 1 đã được đánh dấu sẵn sàng (ảnh 06) dù 3/5 cảnh chưa có giọng và bản xuất không có tiếng.
   → Thêm các kiểm tra tự động, đặt trên checklist tay: mọi cảnh có giọng và shot, timeline không lỗi thời, có bản xuất 1080p mới hơn lần sửa timeline cuối. Nút chỉ bật khi cả hai phần đều đạt.
3. **Ô nhắc khai báo AI bị vỡ dòng** (ảnh 06). `.card` dùng `flex-direction: column` nên đoạn chữ thường và phần in đậm bị tách thành 3 dòng. → Bọc nội dung trong `<p>`.
4. **Nhãn tác vụ lặp chữ: "Cảnh cảnh 5"** (ảnh 02). → Hiện "Cảnh 5 · sinh video", "Cảnh 5 · proxy", "Giọng · cảnh 2".
5. **Báo "ElevenLabs: missing, Anthropic: missing"** dù `.env` có khóa demo (ảnh 09), vì app không đọc `.env`. Người dùng dễ nghĩ là lỗi. → Ở chế độ demo hiện "không cần (demo)". Đồng thời đọc `.env` khi chạy dev.
6. **Đường dẫn dữ liệu quá dài** làm sidebar có thanh cuộn ngang (ảnh 09). → Cắt ngắn ở giữa, có nút "Mở thư mục" và "Sao chép".

## P1. Luồng làm việc

7. **Bảng tác vụ chiếm khoảng 1/3 màn hình và luôn mở**, dù toàn job đã "xong". Nó che timeline: chỉ còn thấy track Hình (ảnh 04 so với ảnh 08).
   → Mặc định thu gọn thành một dòng trạng thái. Chỉ tự mở khi có job lỗi. Có bộ lọc "Đang chạy / Lỗi / Tất cả" và nút xóa các job đã xong. Gộp các job chạy theo lô ("Sinh cảnh: 3/5 xong").
8. **Không biết đang ở bước nào và bước tiếp là gì.** Các tab đánh số "1–2, 3–5, 6…" nhưng không cho biết tiến độ.
   → Biến thanh tab thành một dãy bước có trạng thái: "Kịch bản ✓ 5 cảnh", "Giọng 2/5", "Cảnh 5/5", "Timeline ⚠ lỗi thời", "Xuất ✓", "Đăng". Thêm nút **"Làm tiếp các bước còn thiếu"** chạy giọng → cảnh → dựng → bản xem nhanh, chỉ cần xác nhận chi phí một lần.
9. **Thứ tự "giọng trước, cảnh sau" chỉ là một dòng chữ nhỏ.** Dự án 2 có shot nhưng không có giọng (ảnh 09), nên mọi shot mặc định dài 5 giây và sẽ lệch khi có giọng.
   → Khi sinh cảnh cho cảnh chưa có giọng, hỏi: "Sinh giọng trước (khuyên dùng) / Vẫn sinh 5 giây".
10. **Không phân biệt được hai dự án cùng tên "demo"** (ảnh 01). Ngoài ra chưa có cách đổi tên, xóa hay lưu trữ dự án.
    → Hiện ngày cập nhật, ảnh thu nhỏ từ shot đầu và tiến độ, kèm menu ⋯ (đổi tên, nhân bản, lưu trữ). Form "Dự án mới" đang chiếm cố định nửa dưới sidebar; chuyển thành nút "+ Dự án mới" mở hộp thoại.
11. **Tab Kịch bản:**
    - Lưu khi rời ô nhưng không có phản hồi → thêm chữ nhỏ "Đã lưu".
    - Mỗi lời đọc nên có số giây ước tính khi đọc (khoảng 14 ký tự/giây), tô đỏ nếu vượt 30 giây.
    - Cho kéo để đổi thứ tự cảnh.
    - Có nút "Viết lại cảnh này" thay vì phải viết lại cả kịch bản.

## P2. Timeline và trình dựng

12. **Chỉnh trong ô thuộc tính không xem trước được** (ảnh 08: đã chọn "Lấp khung" nhưng khung xem chưa đổi, phải bấm Lưu). → Áp lên khung xem ngay khi kéo, rồi ghi một bản sửa khi thả chuột. Dùng thanh trượt cho phóng to, vị trí và màu thay vì ô nhập số.
13. **Cắt clip phải gõ số.** → Thêm tay nắm ở hai mép clip để kéo cắt. Cho clip bám vào playhead và mép clip bên cạnh. Kéo thanh thời gian để tua. Phím ←/→ để bước, Delete để xóa clip.
14. **Nhãn clip là tên tệp ("shot02_v1.mp4").** → Hiện "Cảnh 2 · v1" kèm ảnh thu nhỏ. Clip chữ cần hiện đầu câu và có tooltip đầy đủ.
15. **Chọn phiên bản shot nằm sâu trong ô thuộc tính.** → Ở tab Giọng và cảnh, đánh dấu phiên bản "đang dùng trên timeline" và thêm nút "Dùng bản này" / "Bỏ bản này".

## P3. Trau chuốt

16. Tab Giọng và cảnh: trình phát âm thanh to hơn ảnh shot. → Dùng lưới với ảnh shot lớn hơn, đặt trình phát nhỏ gọn, hiện credit đã dùng cho từng cảnh.
17. Tab Xuất: video bị cắt ở mép dưới (ảnh 05). → Giới hạn chiều cao theo khung nhìn. Thêm nút "Mở thư mục" và "Sao chép đường dẫn", hiện ngày giờ xuất.
18. Thông báo: hiện chỉ có dải báo lỗi đỏ. → Thêm toast cho các việc thành công ("Đã xếp 5 shot vào hàng đợi").
19. Tiếp cận: thêm viền focus rõ, tăng tương phản cho chữ mờ (`--muted`), thêm `aria-label` cho các nút chỉ có ký hiệu (▶, ↶, ↷).

## Nên làm trước

Năm việc đáng làm nhất, tính theo công sức bỏ ra so với lợi ích:

1. Mục 1: cảnh báo timeline lỗi thời và nút cập nhật.
2. Mục 2: kiểm tra tự động cho nút "Sẵn sàng đăng".
3. Mục 7: thu gọn bảng tác vụ.
4. Mục 8: dãy bước có trạng thái và nút "Làm tiếp".
5. Các lỗi nhỏ 3, 4, 5 và 6: mỗi lỗi chỉ vài dòng.

## Đã sửa (21/11/2026)

Năm việc nên làm trước đã xong và đã thử trên app thật:

- **Mục 1, timeline cũ:**
  - Dải cảnh báo ở tab Dựng và tab Xuất, kèm nút "Cập nhật timeline" (lệnh `timeline_sync`). Nút này chỉ thêm clip còn thiếu và có thể hoàn tác.
  - Mỗi bản xuất lưu `clips_hash`, nên app biết bản xuất nào không còn khớp timeline.
- **Mục 2, "Sẵn sàng đăng":**
  - Thêm phần kiểm tra tự động: cảnh đủ giọng và shot, timeline đủ tài sản, bản xuất 1080p khớp timeline.
  - Backend cũng chặn, nên không thể đánh dấu sẵn sàng khi chưa đạt.
  - Dự án đã đánh dấu mà sau đó bị đổi thì hiện "Sẵn sàng đăng · cần xem lại".
- **Mục 7, bảng tác vụ:** mặc định thu gọn, hiện thanh tiến độ chung. Tự mở khi có job lỗi. Có bộ lọc Đang chạy / Lỗi / Tất cả và nút "Xóa N tác vụ đã xong".
- **Mục 8, dãy bước:**
  - Mỗi tab hiện trạng thái (✓, !, hoặc số thứ tự).
  - Nút "Bước tiếp" làm đúng bước còn thiếu đầu tiên: sinh giọng hoặc shot cho cảnh còn thiếu (có xác nhận chi phí, cảnh báo cảnh chưa có giọng), dựng, cập nhật timeline, xuất, mở checklist.
- **Mục 3–6:**
  - Ô nhắc khai báo AI không còn vỡ dòng.
  - Nhãn tác vụ đổi thành "Sinh giọng · cảnh 3".
  - Chế độ demo hiện "không cần (demo)" cho khóa API.
  - Đường dẫn dữ liệu xuống dòng thay vì tràn sidebar.

Ảnh sau khi sửa:

| Màn hình | Ảnh |
| --- | --- |
| Cảnh báo timeline cũ | ![](ux/11-after-stale-banner.png) |
| Sau khi cập nhật timeline | ![](ux/12-after-sync.png) |
| Kiểm tra tự động | ![](ux/13-after-check.png) |
| Bảng tác vụ, nhà cung cấp | ![](ux/14-after-jobs.png) |

Còn lại:
- Huy hiệu "sẵn sàng" ở danh sách dự án bên trái chưa phản ánh trạng thái "cần xem lại".
- `timeline_sync` đặt giọng tại vị trí bắt đầu của shot cùng cảnh mà không dời các clip sau. Nếu giọng dài hơn shot thì sẽ chồng sang cảnh kế; khi đó dùng "Dựng từ cảnh" để tính lại độ dài.

## Đã sửa đợt 2: các mục P1 còn lại (21/11/2026)

- **Mục 9, shot khi chưa có giọng:**
  - Bấm "Sinh cảnh" cho cảnh chưa có giọng thì app hỏi "Sinh giọng trước (khuyên dùng)". Nếu không, hỏi tiếp "Vẫn sinh 5 giây?".
  - Khi sinh cả lô, hộp xác nhận chi phí nói rõ số cảnh chưa có giọng.
- **Mục 10, danh sách dự án:**
  - Mỗi dự án là một thẻ có ảnh thu nhỏ (shot đầu), tiến độ giọng và shot, giờ cập nhật, và huy hiệu "sẵn sàng" hoặc "cần xem lại".
  - Menu ⋯ có Đổi tên (sửa ngay trên thẻ), Nhân bản (giữ kịch bản, không chép media), Lưu trữ / Bỏ lưu trữ, cùng ô "Hiện dự án đã lưu trữ".
  - "+ Dự án mới" mở hộp thoại thay cho form cố định ở sidebar.
- **Mục 11, tab Kịch bản:**
  - Hiện "Đang lưu… / ✓ Đã lưu" khi lưu.
  - Mỗi cảnh có thời gian đọc ước tính, tô đỏ nếu dài hơn 30 giây; đầu tab có tổng thời lượng.
  - Đổi thứ tự cảnh bằng cách kéo tay nắm ⠿ hoặc bấm ↑↓.
  - Nút "Viết lại cảnh này" chỉ gửi cảnh đó cho Claude.
- **Sửa thêm:**
  - Gõ dở trong ô cảnh không còn bị mất khi có sự kiện tác vụ tải lại dữ liệu.
  - `clips_hash` chuyển sang FNV-1a vì `DefaultHasher` cho kết quả khác sau khi build lại, làm bản xuất đúng bị báo "cũ". Các bản xuất làm trước bản sửa này sẽ hiện "cũ" một lần.
  - Thêm viền focus rõ cho bàn phím.

| Màn hình | Ảnh |
| --- | --- |
| Hộp thoại dự án mới | ![](ux/15-new-project-dialog.png) |
| Thẻ dự án, menu ⋯, tab kịch bản | ![](ux/16-project-cards-script.png) |
