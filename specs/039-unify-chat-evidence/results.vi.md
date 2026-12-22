# Kiểm chứng luồng chat 039

22/12/2026 · Windows debug · mã ứng dụng `6cd8cb9` · [Đối chiếu 038](../038-verify-chat-evidence/results.vi.md) · [Sơ đồ](../../docs/qa-architecture.md)

## Phạm vi

- Luồng chat thông thường và NVIDIA dùng chung các phép kiểm tra tài liệu có sẵn. Một số câu về bảng, tập mục, biểu đồ, URL hoặc hình có thể kết thúc ngay sau bước này. Kiểm tra hình cần cấu hình cổng vision loopback. Truy xuất theo graph tôn trọng tùy chọn hiện có và giới hạn nguồn.
- Với câu so sánh thuộc mẫu hỗ trợ và một bài có thể đọc đầy đủ, dùng toàn bộ đoạn gốc của hàng có nhãn để kiểm tra giá trị trước khi xếp hạng từ xa. Các phần trích dẫn vẫn giữ giới hạn 300 ký tự và cùng trỏ về đoạn gốc. Không cấp kết quả khi có hai hàng cùng khớp, đồng hạng hoặc giá trị hỏng.
- Lượt đọc cuối chỉ được đề xuất đáp án, tính hoặc từ chối. Giữ giới hạn hai lượt đọc, hai lượt kiểm tra. Khi bật debug, log tách thời gian embedding, xếp hạng cục bộ, reranking và số token theo vai trò. Không đưa câu hỏi hay câu trả lời vào các sự kiện mới.

## Thử nghiệm qua Playwright CLI

Dùng bản sao riêng của workspace AirQA công khai, mỗi lượt chọn một bài và hội thoại mới. Ghim Nemotron 3.5 Super, BGE-M3 và BGE Reranker Base, 10 đoạn. Gọi `/api/ask` qua trình duyệt. Mốc thời gian tính đến cuối stream, giới hạn 150 giây. Đọc lại hội thoại và đối chiếu trích dẫn với vùng văn bản đã lưu. Tách câu hỏi biến thể khỏi câu gốc. Không gửi nhãn tham chiếu.

| Ca | 038 | 039 | Kết quả 039 |
|---|---:|---:|---|
| 053401, MAE nhỏ nhất | 5.826 ms | 9 ms, lặp 7 ms | Linear, đủ hai trích dẫn |
| Đảo thứ tự phương án | 4.550 ms | 7 ms | Linear |
| Hỏi MAE lớn nhất | 4.567 ms | 7 ms | k-NN |
| Tập dữ liệu giả | 5.124 ms | 7 ms | Từ chối |
| 03e450, tỷ lệ thiếu mẫu số | 6 ms | 4 ms | Hỏi lại, không tính điểm |
| neg2, tiền đề sai về GPT-4 | 51.645 ms | 50.281 ms | Từ chối, không bịa số |
| 08a9f1, Mixer | 122.204 ms, hết token | 150.008 ms theo server | Hủy ở Reviewer, không có đáp án |

Số liệu 038 lấy từ nhiều lần chạy trong [báo cáo 038](../038-verify-chat-evidence/results.vi.md). Biến thể kiểm tra cùng hành vi, câu chữ có thể khác. Sáu lượt đầu của bảng trên (tính cả lần lặp MAE, chưa gồm neg2) không có sự kiện xếp hạng hay sinh văn bản trong log và bộ đếm token sinh không tăng. Chỉ so sánh trong phạm vi mẫu kiểm thử và cấu hình đã ghim. Auto vẫn có thể kiểm tra trạng thái provider trước khi xử lý câu hỏi.

Lần kiểm tra đầu thiếu thư mục `extracted` của bản sao nên không đọc được văn bản trang. Sau khi bổ sung từ cùng workspace và chạy lại, cả 8 trích dẫn của bốn câu được trả lời đều nằm trong vùng tô sáng. Mở lịch sử trên giao diện và bấm S2 cho thấy đúng hàng Coarser với các MAE 0,046, 0,034 và 0,038. Console không ghi nhận lỗi.

## Thời gian của các lượt cần model

| Ca | Embedding | Xếp hạng cục bộ | Rerank | Reader | Reviewer |
|---|---:|---:|---:|---:|---:|
| neg2 | 4.297 ms | 17 ms | 2.717 ms | 18.308 ms | 24.926 ms |
| Mixer | 3.743 ms | 10 ms | 3.170 ms | 34.370 ms | 108.706 ms đã chờ |

Với neg2, Reader dùng 3.481 token vào và 767 ra. Reviewer dùng 3.238 vào và 2.074 ra. Tổng 6.719 vào và 2.841 ra khớp chênh lệch bộ đếm. Với Mixer, Reader dùng 3.786 vào và 2.074 ra. Trình duyệt hủy ở 150 giây. Hội thoại ghi trạng thái lỗi, không lưu trích dẫn. Reviewer bắt đầu ở 41.302 ms và chưa trả số token trước khi bị hủy. Chưa thể kết luận đã sửa được lỗi chạm trần. Cả hai lượt chỉ đi qua lần đọc và kiểm tra đầu tiên.

`cargo leptos build` và `cargo xtask check` đều qua. Lần kiểm tra SSR đầu tiên gặp lỗi thiếu phương thức mới khi liên kết với bản build cũ của `domain`. Sau khi dọn riêng cache của crate và chạy lại từ đầu, fmt, Clippy, test workspace, SSR và Clippy WASM đều đạt. Các test được đánh dấu bỏ qua trong cấu hình mặc định vẫn giữ nguyên.

## Phạm vi kiểm chứng

Dữ liệu giả lập kiểm tra hàng dài có giá trị cuối quyết định đáp án, đồng hạng, số dính, giới hạn hành động cuối, quyền truy cập graph, thay nguồn trong lúc đọc ảnh và cổng vision không hợp lệ. Hai luồng dùng cùng fixture kiểm tra hình, biểu đồ và URL. Chưa chạy máy chủ VLM thực. Các câu thử nghiệm đã được dùng khi phát triển. Không tính điểm AirQA chính thức hoặc suy ra tốc độ chung.

Chưa thay đổi cách đọc PDF, huấn luyện bộ phân tuyến hay triển khai kiểm tra ngữ nghĩa có điều kiện. Hàng có nhãn chỉ được ghép trong cùng đoạn cho phép so sánh hỗ trợ. Các lượt sinh văn bản thông thường vẫn nhận các trích đoạn ngắn. Ưu tiên tiếp theo là đo độ đầy đủ của bằng chứng trước khi gửi sang model, đặc biệt với bảng và hình nhiều phần.
