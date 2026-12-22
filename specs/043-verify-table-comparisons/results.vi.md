# 043 · Kiểm chứng so sánh bảng và trích dẫn ngày 23/12/2026

Dùng bản sao dữ liệu AirQA công khai đã xử lý ở [042](../042-intelligent-document-rag/results.vi.md), mỗi câu chọn một bài và mở hội thoại mới. Không nhập hoặc lập chỉ mục lại. Playwright CLI đo thời gian từ lúc gửi đến hết stream và kiểm tra từng đoạn trích trên vùng đánh dấu của bài được chọn. Các câu này là ca hồi quy đã biết, không dùng để ước lượng tỷ lệ chính xác trên tài liệu mới.

## So sánh cục bộ

| Ca | Kết quả | Thời gian API |
|---|---|---:|
| 13a0a5 tiếng Anh, Auto | OpenCLIP-VIT-H/14 | 17 ms |
| Cùng câu hỏi tiếng Việt, Auto | OpenCLIP-VIT-H/14 | 10 ms |
| Bài có tiêu đề khác trong câu hỏi | Thiếu bằng chứng | 7 ms |
| Hai câu Damped Spring | TRS-ODEN | 7 và 7 ms |
| Hai cách hỏi về biểu đồ | Llama-7B | 8 và 7 ms |
| 053401 và 0b1cad | Linear và Italian | 7 và 7 ms |
| Sai số thành viên, hình không có, sai nguồn | Đều từ chối | 7 ms mỗi lượt |

Tám câu có đáp án cho 37/37 đoạn trích đúng bài và khớp vùng đánh dấu sau chuẩn hóa khoảng trắng. Bốn câu thiếu bằng chứng đều được từ chối và không kèm trích dẫn. Cả 12 lượt Auto đều xử lý cục bộ. Khi gửi câu tiếng Việt qua giao diện, thời gian từ lúc bấm gửi đến khi thấy S10 là 283 ms. Bấm S10 mở phần cuối hàng CLIP VIT-L/14 trang 5.

Ghim NVIDIA Nemotron 3.5 Super, BGE-M3 và BGE Reranker như 042 rồi lặp câu 13a0a5. Lượt này trả cùng kết quả trong 10 ms, không cần Reader hay Reviewer. Ở 042, trình duyệt đã hủy sau 150 giây. Bốn trích dẫn đầu liên kết Table 1 với các phát biểu về teacher. Sáu trích dẫn còn lại giữ cả ba hàng, mỗi hàng hai phần. OpenCLIP-VIT-H/14 đạt Average 81.4, cao hơn 72.5 và 59.1, đồng thời đứng đầu cả năm tập con và OOD Average trong nhóm. APM (Ours) đạt 84.9 nhưng không được nêu là teacher.

Tên in trên bảng là `OpenCLIP-VIT-H/14`, còn nhãn AirQA ở [lần đo 041](../041-recover-pdf-evidence/validation.vi.md) là `OpenCLIP-VITH/14`. Kết quả đúng theo nghĩa và đúng chữ trên bảng. Nếu so khớp chuỗi tuyệt đối với nhãn, ca này vẫn trượt.

## Hai ca cần kiểm duyệt

Cùng cấu hình ghim, 10 đoạn, hai yêu cầu chạy chồng thời gian trong khi kiểm tra Rust. Giới hạn 150 giây mỗi lượt. Đơn vị thời gian là giây. Token chỉ tính hai lần sinh văn bản mỗi câu.

| Ca | 042 | 043 | Truy xuất | Reader | Reviewer | Token vào / ra |
|---|---:|---:|---:|---:|---:|---:|
| 12a70e | 74,44 | 133,53 | 7,73 | 57,43 | 68,36 | 8.129 / 6.172 |
| 179702 | 88,65 | 74,43 | 5,03 | 26,22 | 43,17 | 7.366 / 3.670 |

- **12a70e** trả VE và VR. Có 6 đoạn dẫn thay cho 3, thêm tên bảng, điều kiện zero-shot, các hàng điểm đối chiếu và mô tả tác vụ. Thứ tự tiêu đề cột vẫn bị tách trong PDF. Người đọc cần xem bảng gốc để xác nhận ánh xạ từng số.
- **179702** trả Open. Có 4 đoạn dẫn thay cho 3, gồm quy tắc và cả phần đầu danh sách ngoại lệ chứa các cụm bắt đầu bằng “how”.
- Cả 10 đoạn dẫn đều khớp nguồn. Hai lượt đều dùng một Reader và một Reviewer. Không có vòng sửa hoặc yêu cầu bổ sung gửi model. Hai lượt đơn lẻ chưa tách được tác động của tải máy, độ dài đầu ra và thời gian chờ provider.

## Phạm vi áp dụng

Điều kiện chọn cục bộ gồm một bài đầy đủ, dạng câu hỏi teacher hoặc student được hỗ trợ, tên nhận diện duy nhất và đồng thuận giữa các cột điểm. Vai trò được suy ra từ những phát biểu hỗ trợ trong phần thảo luận cùng trang. Văn bản bị thiếu, chia cột sai hoặc mô tả một nhóm không đầy đủ vẫn có thể gây từ chối hoặc bỏ sót thành viên. Với câu do Reader tạo, bước bổ sung ngữ cảnh chạy sau kiểm tra ID và trước kiểm duyệt. Chỉ dùng dữ liệu thuộc phạm vi hiện tại. Không tăng giới hạn 10 trích dẫn.

`cargo xtask check` đạt cả kiểm tra định dạng, Clippy, workspace, SSR và WASM. Tổng các dòng kết quả có 727 lượt test đạt và 7 lượt đánh dấu bỏ qua. `cargo leptos build` thành công với OCR. Xem [cách tái hiện](quickstart.md). Không thêm thư viện, tài khoản hoặc thay đổi cấu hình model.
