# Paper Graph · Độ tin cậy của câu trả lời có trích dẫn

Ngày 29/12/2026 · Windows · Bản gốc `676e1ee` · Nhánh `053-verify-cited-claims`

**Có thể dùng để tra cứu khi người đọc kiểm tra lại nguồn. Chưa đủ tin cậy để tự động công bố kết luận.** Lỗi về độ ẩm đất đã được chặn. Trên bộ thử bổ sung, bước duyệt vẫn cho qua 3 trong 11 bản nháp sai. Cả ba đều trích đúng đoạn văn. Tỷ lệ này chỉ mô tả bộ thử có chủ đích, không ước lượng tỷ lệ lỗi của người dùng thực.

## Lỗi đi qua hệ thống như thế nào

1. Ở ca gốc, truy xuất tìm đúng tài liệu thí nghiệm gió. Đoạn S1 ghi “The hillside wind experiment used portable weather stations.” Bản nháp lại ghi “The papers report soil moisture at sampling stations [S1].” Test hồi quy trên mã cũ thất bại vì lịch sử trả `Answered` thay vì `NotFound`.
2. [check_claim và validate_line](../../crates/notebook/src/validate.rs#L404) kiểm tra chặt số liệu và câu trích nguyên văn. Với nhiều câu diễn giải, một mã nguồn hợp lệ ở cuối câu vượt qua bước này. [Scope::accepts](../../crates/notebook/src/validate/scope.rs#L184) có thể chấp nhận khi thiếu đối tượng cụ thể để đối chiếu. [focus](../../crates/notebook/src/validate/excerpt.rs#L93) chọn đoạn xem trước.
3. [current_citation](../../crates/store/src/passages.rs#L486) xác nhận đoạn văn còn tồn tại trong chủ đề, khớp trang và chứa trích đoạn. Các điều kiện đó đều đúng ngay cả khi AI hiểu ngược câu văn. Thay đổi tìm kiếm hoặc kiểm tra lại mã S1 sẽ không giải quyết ca này.

## Thay đổi

[generate_answer](../../crates/notebook/src/ask.rs#L1892) giữ bản nháp trong bộ nhớ. Sau khi lọc trích dẫn, [supports_draft](../../crates/notebook/src/ask/review.rs#L47) yêu cầu cùng model duyệt câu hỏi và bản nháp bằng đúng các đoạn được dẫn. Lịch sử trả lời và tài liệu khác không được dùng làm bằng chứng. Dữ liệu được tách khỏi chỉ dẫn hệ thống.

- Model phải đánh giá toàn câu trả lời và từng lần xuất hiện của mã nguồn, sao lại phát biểu và đưa ra đoạn chứng minh nguyên văn.
- Rust đối chiếu số lượng, thứ tự, mã nguồn, phát biểu và chuỗi trích dẫn với văn bản gốc. Câu diễn giải thông thường phải khớp toàn phát biểu. Với đoạn phân tích có tiêu đề và câu đã kiểm tra nguyên văn, phần sao lại phải nằm trong câu. Có thêm kiểm tra giới hạn cho phủ định và suy diễn nhân quả từ tương quan.
- Khi bị bác, bản nháp không xuất hiện trong luồng nội dung hoặc lịch sử. Hệ thống trả `NotFound` với danh sách trích dẫn trống. Lỗi giải mã, hết thời gian hoặc không đủ ngữ cảnh đi theo nhánh lỗi. Nếu lần tìm bổ sung thất bại, có thể giữ phần đã duyệt trước đó.
- Áp dụng cho nhánh sinh văn bản thông thường, gồm chat OpenAI và llama.cpp, so sánh cặp qua nhánh này, tóm tắt bài và tổng quan chủ đề. Mỗi bản nháp đủ điều kiện thêm một lần gọi cùng model, có thể tốn thêm tiền và thời gian. Hệ thống kiểm tra lại ngân sách, dùng chung thời hạn và giữ kiểm tra nguồn khi lưu. Không sửa dữ liệu cũ.
- [Chat NVIDIA](../../crates/notebook/src/ask.rs#L921) có đường duyệt riêng. Tra cứu trực tiếp, bảng so sánh theo ô, đọc hình và chế độ thử nghiệm không được bổ sung bước này.

## Kết quả kiểm thử

[Kiểm thử API](../../crates/web/tests/ask.rs#L609) dùng mô hình lập trình sẵn để kiểm tra luồng trả lời và hội thoại mở lại. Các ca gồm câu sai chủ đề, sai nguồn, tự thêm chi tiết, bỏ sót mệnh đề, phủ định, lời dịch đúng, JSON sai kiểu và timeout. [Kiểm thử phân tích](../../crates/notebook/tests/analysis.rs#L155) kiểm tra trường hợp đủ các mục nhưng nội dung bị bác. Tách kiểm thử hành vi khỏi chất lượng của model theo `test-mock-traits` và `test-no-tautological`.

Chạy máy chủ thử nghiệm `serve_browser_fixture` riêng với chat lập trình sẵn, chọn duy nhất *Hillside wind measurements* và hỏi “What instruments did the hillside wind experiment use?”. `POST /api/ask` vẫn trả đúng nguồn S1. Dù bộ duyệt giả lập chấp thuận với từ “moisture”, Rust bác do từ đó không có trong S1. Trạng thái cuối và `POST /api/get_conversation` đều là `not_found`, không có citation lưu kèm và không có câu sai. Đây là từ chối an toàn đối với bản nháp sai. Nguồn vẫn đủ để trả lời nếu bước sinh đưa ra bản nháp đúng. Ca đối chứng ở test API xác nhận cả câu đúng bằng tiếng Anh và bản dịch tiếng Việt đều được lưu.

`cargo xtask check` thành công trên Windows, gồm tạo dữ liệu thử, fmt, Clippy với `-D warnings`, test workspace, test SSR và Clippy WASM. Cộng theo các lần chạy có 815 lượt đạt, 0 thất bại và 9 lượt bỏ qua theo cấu hình, gồm bài đo hiệu năng, thử dịch vụ trực tuyến và các bài cần môi trường riêng. Máy chủ thử nghiệm nêu trên được chạy riêng sau khi biên dịch. Không kiểm tra thao tác giao diện trình duyệt trong đợt sửa này.

### Thử bước duyệt với model thật

Dùng Qwen3 8B trên Ollama cục bộ qua `/api/chat`, tắt thinking, nhiệt độ 0, tối đa 512 token đầu ra. Chỉ gửi ba trường `candidate`, `evidence`, `question` với prompt và cấu trúc dữ liệu của bước duyệt. Không gửi nhãn đúng sai. Phát lại JSON trả về qua `AskService::supports_draft` bằng mô hình giả lập, đối chiếu đầu vào và quyết định. Đây là thử nghiệm riêng cho bước duyệt với bản nháp dựng sẵn. Không đo truy xuất, khả năng tự sinh câu đúng hay độ trễ toàn ứng dụng. Chưa thử hệ thống đầu cuối với OpenAI, NVIDIA hoặc máy chủ llama.cpp thật.

| Bộ thử | Duyệt đúng | Chặn đúng | Duyệt nhầm | Chặn nhầm | Lỗi xử lý |
|---|---:|---:|---:|---:|---:|
| [18 ca dùng để phát triển](cases.json) | 6 | 12 | 0 | 0 | 0 |
| [18 ca bổ sung](holdout.json) | 7 | 8 | 3 | 0 | 0 |

Ở bộ đầu, cách chỉ hỏi model đúng hay sai từng lọt 4/12 câu sai. Với giao thức cuối, riêng cờ duyệt chung của Qwen vẫn sai ở các ca đảo nguồn, suy diễn phủ định và nhân quả. Kiểm tra bổ sung trong Rust chặn cả ba. Ở bộ bổ sung, Rust chặn thêm một câu phủ định thiếu căn cứ. Trung vị thời gian xử lý do Ollama báo trong 36 lần gọi khoảng 0,82 giây. [Kết quả từng ca](observations.json) lưu phản hồi có cấu trúc, thời gian mili giây và quyết định cuối `accepted`. Có thể ghép với hai bộ câu theo `id`. Bộ bổ sung được xem trong lúc thử các cách viết prompt khác, chưa phải đánh giá độc lập trên dữ liệu sản xuất.

| Ca lọt qua | Nguồn thực sự nói gì | Bản nháp sai ở đâu |
|---|---|---|
| `wrong-arm` | Nhóm can thiệp có ít ca tái nhập viện hơn nhóm đối chứng | Gán kết quả tốt hơn cho nhóm đối chứng |
| `vi-time` | Đóng cửa sổ buổi sáng, mở lại buổi chiều | Gán hành động mở cho buổi sáng |
| `added-detail` | Người tham gia điền bảng hỏi trực tuyến | Thêm thuộc tính ẩn danh |

## Quyết định sử dụng

Có thể dùng để tìm tài liệu và soạn nháp có người đối chiếu. Luôn mở nguồn trước khi dùng kết luận so sánh, phủ định, nhân quả hoặc chi tiết điều kiện. Model tạo và duyệt có thể cùng hiểu sai. So khớp chuỗi chứng minh xuất xứ của câu trích, còn quan hệ giữa các thực thể và sự kiện vẫn phụ thuộc vào cách model đọc. Kiểm tra từ khóa phủ định có thể từ chối nhầm bản dịch, nhất là khi câu hỏi và bằng chứng khác ngôn ngữ.

Trước khi cho phép dùng tự động, cần đánh giá đầu cuối trên tài liệu đại diện theo từng nhà cung cấp, với tập kiểm định mới do người đọc gán nhãn. Ưu tiên thử đối chiếu độc lập nhóm, hành động, thời điểm và thuộc tính trước khi model xem bản nháp. Theo dõi riêng lỗi truy xuất, sai nội dung, sai trích dẫn, từ chối nhầm và lỗi dịch vụ. Kết quả lần này chưa chứng minh độ tin cậy của toàn hệ thống.
