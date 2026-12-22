# Kiểm chứng luồng chat 040

22/12/2026 · Windows debug · [Kiến trúc](../../docs/qa-architecture.md) · [Mốc 039](../039-unify-chat-evidence/results.vi.md)

## Phạm vi đã triển khai

- Khi có một bài được chọn và đọc được trọn phần thân theo giới hạn hiện có, yêu cầu trích nguyên chú thích có thể được giải quyết trước khi xếp hạng. Chỉ trả trực tiếp dòng độc lập, có nhãn nhận diện được. Thiếu hoặc mâu thuẫn thì từ chối. Dòng có dấu hiệu bị cắt cần đọc thêm. Chưa thể suy ra ảnh từ văn bản chú thích.
- Với chat có Reader và Reviewer, các đoạn gửi sang model phân biệt văn bản, hàng bảng có nhãn và chú thích bảng, hình hoặc biểu đồ. Một hàng trong cùng passage được giữ nguyên khi tìm thêm hoặc rút ngắn ngữ cảnh. Trích một giá trị trong hàng cũng giữ các phần mang tiêu đề và điều kiện. Mỗi phần tối đa 300 ký tự. Không gộp các hàng rời khi chưa biết quan hệ giữa các ô.
- Một số câu hỏi trực tiếp tiếng Anh và tiếng Việt được đọc với tối đa 12 đoạn, khi chỉ có một bài và đọc được đủ phần thân. Câu phức tạp và lượt cuối dùng tối đa 32 đoạn. Đây là quy tắc theo câu chữ. Tôn trọng model người dùng đã chọn. Không thêm lượt gọi model để phân loại.
- Không gửi lời từ chối rỗng đi duyệt. Mọi khẳng định do model tạo vẫn cần duyệt. Lần duyệt đầu có thể yêu cầu sửa dựa trên chứng cứ hiện có hoặc tìm một chuỗi tối đa 80 ký tự trong phạm vi được phép. Chỉ tìm trong bộ nhớ, lấy tối đa 16 đoạn mới. Phản hồi sửa là dữ liệu JSON. Hết một cơ hội bổ sung hoặc không có dữ kiện mới thì dừng. Luồng đánh giá agent riêng vẫn dùng chính sách cũ.

## Kiểm tra qua Playwright CLI

Dùng bản sao cơ sở dữ liệu AirQA công khai, tệp PDF và văn bản trích xuất của 039. Ghim Nemotron 3.5 Super, BGE-M3 và BGE Reranker Base, truy xuất 10 đoạn. Mỗi lượt là hội thoại mới chọn duy nhất một bài. Đo từ lúc gửi đến hết stream, hạn 150 giây. Sau khi lưu, mở lại hội thoại và so trích dẫn với vùng văn bản đánh dấu. Dữ liệu tham chiếu không đi vào yêu cầu. Bản chạy là `1f9181d`. Sau đó `6ce451e` bổ sung điều kiện dấu kết câu khi trích nguyên chú thích do thấy một khối ở PDF đối chứng bị cắt giữa câu. Thay đổi này không áp dụng cho ba câu giữ riêng.

Sau khi build lại bản sửa, chạy lại hai câu cục bộ qua Playwright. MAE trả Linear trong 8 ms, cả hai trích dẫn khớp. Hình 9999 bị từ chối trong 4 ms. Không có sự kiện xếp hạng hoặc sinh nội dung cho hai lượt này.

### Đối chứng đã dùng khi phát triển

| Câu | 039 | 040 | Quan sát |
|---|---:|---:|---|
| 053401 | 7–9 ms | 5 ms | Linear, 2/2 trích dẫn khớp văn bản |
| Hỏi chú thích Hình 9999 bằng tiếng Việt | — | 6 ms | Từ chối, không gọi model sinh |
| neg2 | 50.281 ms | 37.227 ms | Từ chối đúng, không gọi Reviewer |
| 08a9f1 Mixer | Hủy khi đang duyệt | Hủy ở 150.026 ms | Đang đọc lần đầu, không lưu trích dẫn |

Với neg2, embedding mất 4.644 ms, xếp hạng tại máy 4 ms, rerank 2.527 ms. Reader mất 30.041 ms với 3.683 token vào, 798 ra. So với 039, riêng Reader chậm hơn 11.733 ms nhưng đã tránh được bước duyệt từng mất 24.926 ms. Với Mixer, Reader bắt đầu sau 7.687 ms, chưa trả kết quả khi hủy. Các lần đo đối chứng diễn ra trong lúc workspace có tác vụ nhập PDF và chạy kiểm tra Rust. Tốc độ provider thay đổi và mỗi ca chỉ đo một lần ở 040.

### Ba câu giữ riêng

[Danh sách khóa trước khi viết code](holdout.md) chọn ba PDF khác các bài đối chứng. Dùng nguyên câu hỏi cùng yêu cầu định dạng của AirQA. Chỉ bỏ marker do ứng dụng thêm và áp dụng cờ so chuỗi từng câu theo hàm eval_string_exact_match trên bản AirQA cục bộ. Giữ cả lỗi, từ chối và quá hạn trong mẫu số. Đây là phép đo chẩn đoán, chưa đủ để suy ra chất lượng trên toàn AirQA hoặc so với NotebookLM.

AirQA upstream `1548631`, corpus `f6b7503`. Trước khi chạy, cả ba PDF đều sẵn sàng và số đoạn thiếu chỉ mục BGE bằng 0.

| Câu | Kết thúc truy xuất | Tổng thời gian | Kết quả | Điểm |
|---|---:|---:|---|---:|
| ab369a · mã và dữ liệu công khai | 4.919 ms | 12.232 ms | Yes, khớp sau khi chuẩn hóa chữ hoa theo đề | 1 |
| b91a8c · so sánh hàng bảng | 4.917 ms | 150.012 ms | Hết hạn ở lượt đọc đầu | 0 |
| ba924c · độ giảm chính xác trên hình | 9.414 ms | 150.012 ms | Hết hạn ở lượt đọc đầu | 0 |

**Đúng và có bằng chứng trong hạn 1/3.** Một câu được công bố, không có câu công bố sai, không có từ chối. Lỗi quá hạn 2/3. Trích dẫn duy nhất khớp cả vị trí lẫn ý nghĩa, trang 1 ghi rõ tác giả công bố cả mã và dữ liệu. Reader mất 2.452 ms và Reviewer 4.843 ms cho câu này. Hai lượt còn lại được ghi nhận lỗi trong lịch sử và có 0 trích dẫn. Mỗi lượt đều lấy 10 đoạn và không ghi nhận suy giảm truy xuất. Cả ba câu có hướng dẫn định dạng nhiều dòng nên đi qua luồng đọc đầy đủ. Chưa có số đo tốc độ thật cho luồng đọc 12 đoạn.

Ở b91a8c, khối gốc sau chú thích Table 1 chứa dãy tên phương pháp rồi tới dãy số liền nhau. Cấu trúc hàng có nhãn không còn ở khối đó. Ở ba924c có chú thích cho hình nhưng bản thân chú thích chưa xác nhận giá trị đồ thị. Hai lần hủy đều nằm trong thời gian chờ Reader, trước khi có kết quả để duyệt. Không đủ dữ liệu phân biệt thời gian xếp hàng ở dịch vụ, mạng, sinh token và thử lại HTTP. Cần đo riêng các phần đó và kiểm tra khả năng phục hồi quan hệ hàng, cột từ tọa độ PDF trên tập mới.

## Kiểm tra kỹ thuật và giới hạn

- `cargo xtask fixtures`, `cargo test --locked -p notebook --test grounding` (39 ca đạt), `cargo leptos build` và `cargo xtask check` đều qua sau bản sửa cuối. Gate chạy fmt, Clippy nghiêm ngặt, test workspace, SSR và Clippy WASM. Bảy test đánh dấu bỏ qua theo cấu hình mặc định, gồm hiệu năng, replay và server fixture.
- Test offline kiểm tra việc giữ hàng khi cửa sổ bắt đầu từ phần cuối, từ chối nhãn trùng hoặc thiếu, tránh trích nguyên chú thích bị cắt, chọn cửa sổ 12 rồi mở rộng khi cần, tìm lại trong đúng nguồn, loại chuỗi điều khiển và ngăn lưu câu bị bác. Với nguồn giả lập, giữ đúng trích dẫn không chứng minh được model thực hiểu đúng quan hệ giữa các ô.
- Kiểm tra dữ liệu không tin cậy tại [evidence.rs](../../crates/notebook/src/agent/evidence.rs) và [agent.rs](../../crates/notebook/src/agent.rs). Nội dung trích dẫn và phản hồi sửa ở trường dữ liệu, không ghép vào chỉ dẫn hệ thống. Yêu cầu tìm bổ sung chỉ so chuỗi trong tập đã cấp quyền. Không bổ sung quyền, dịch vụ, nơi gửi dữ liệu hay thay đổi lưu trữ.
- Các mốc 150 giây là giới hạn phía trình duyệt. Lượt bị hủy không có số token hoàn chỉnh. Log chỉ có tổng số đoạn được chọn, không ghi nội dung riêng tư. Không thể tính recall các ô cần thiết từ số đoạn khớp. Chưa kiểm chứng VLM thực và chưa đo A/B có lặp cho từng thay đổi. Không có cơ sở tuyên bố cải thiện tốc độ chung.
