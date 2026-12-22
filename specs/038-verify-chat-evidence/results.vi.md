# Kiểm chứng pipeline chat 038

22/12/2026 · Windows debug · [Thử nghiệm 037](../037-qa-pilot/results.vi.md) · [Thiết kế](../../docs/qa-pipeline.vi.md)

**Kết luận** — Kiểm tra trực tiếp các ô đã sửa được ca MAE từng trả sai dù trích dẫn đúng. Câu cần model đọc và kiểm tra vẫn có thể mất hơn hai phút. Chưa đủ cơ sở để công bố độ chính xác tổng quát hoặc đổi model mặc định.

## Phạm vi triển khai

- Phân biệt phản hồi bị cắt, đầu ra sai định dạng, hủy, hết giờ và thiếu bằng chứng. Ghi một lần số token NVIDIA trả về khi có, kể cả khi không giải mã được nội dung. Dừng khi gặp lỗi model, tránh gọi tổng hợp lại trên kết quả hỏng.
- Mở thêm đoạn cạnh chú thích bảng, hình hoặc phần mô tả phương pháp trong bài được chọn. Chat tương tác trên tuyến NVIDIA giới hạn hai lượt đọc và hai lượt kiểm tra. Dừng khi thao tác đọc thêm không mang lại văn bản mới. Chế độ đánh giá riêng vẫn có cấu hình vòng lặp riêng.
- So sánh bằng Rust khi câu hỏi tiếng Anh nêu phương án, hướng so sánh và bảng thuộc một bài. Đối chiếu tiêu đề, chỉ số, hàng và các giá trị thập phân. Chỉ công bố khi xác định được một đáp án duy nhất. Dẫn cả tiêu đề và số liệu, kiểm tra lại phiên bản nguồn trước khi lưu. Chỉ hỗ trợ một số bố cục hàng có nhãn hoặc văn bản liền kề. Chưa tái dựng bảng PDF tổng quát.
- Hỏi lại khi một số cách diễn đạt tiếng Anh yêu cầu một tỷ lệ cho cả train và test nhưng thiếu mẫu số. Chỉ ghép lựa chọn trực tiếp với câu hỏi của người dùng ngay trước lời hỏi lại. Giữ phạm vi bài đang chọn.

## Sáu lượt đầu trên `db1caf9`

Playwright CLI gọi `/api/ask` qua trình duyệt trên loopback, dùng bản sao AirQA công khai tách biệt. Mỗi câu mở hội thoại mới với một bài. Ghim `nvidia/nemotron-3.5-super-vl-120b-a12b`, BGE-M3, BGE Reranker, 10 đoạn, nhiệt độ 0, mức suy luận low, trần 8.192 token. Không gửi đáp án tham chiếu. Cột tìm xong là mốc Matched phía server. Tổng thời gian do trình duyệt đo tới cuối stream hoặc khi hủy ở 150 giây, chưa tính lúc mở lại trích dẫn.

| Ca | Tìm xong (s) | Tổng (s) | Đối chiếu thủ công |
|---|---:|---:|---|
| 053401 · MAE nhỏ nhất | 5,752 | 5,772 | Đúng Linear, tính cục bộ. |
| 08bd3a · baselines | 4,190 | 150,012 | Bắt đầu kiểm tra ở 97,311 s. Trình duyệt hủy, không công bố. |
| 08a9f1 · mixer | 4,027 | 122,204 | Hết token khi đọc, lưu lỗi. |
| 03e450 · tỷ lệ | 6,410 | 85,809 | Sai mẫu số dù cả hai trích dẫn khớp văn bản. |
| neg2 · tiền đề sai | 5,362 | 51,645 | Từ chối, không bịa kết quả GPT-4. Chưa giải thích tiền đề sai. |
| 045fd6 · số tham số | 4,060 | 146,109 | Hết token khi đọc, lưu lỗi. |

Trong năm câu có đáp án, một đúng, một sai, hai lỗi giới hạn đầu ra và một hết giờ. Câu kiểm soát tính riêng. Trung vị cả sáu lượt là 104,01 s, gồm cả lượt bị hủy. Thời gian đến Matched từ 4,03 đến 6,41 s. Trên ba lượt dài nhất, phần lớn thời gian nằm ở lần đọc hoặc kiểm tra đầu tiên. Giới hạn số vòng không khống chế được thời gian của một lần gọi.

Thêm một lượt lặp MAE đúng sau 3,287 s. Trong cả bảy lượt, chênh lệch bộ đếm `answer` là 24.857 token vào và 29.424 token ra. Chỉ tính các số đếm đã nhận, không thể suy ra chi phí đầy đủ của lượt hủy. Sáu trích dẫn từ ba câu trả lời đã lưu đều khớp đoạn được tô sáng. Kiểm tra trực tiếp lịch sử chat, mở S2, tải lại rồi mở S1 của câu MAE thành công. Không thấy lỗi console.

## Kiểm tra lại theo thay đổi

**Bảng MAE.** Đoạn 807 trang 8 chứa chú thích, đoạn 808 trang 8–9 cho k-NN 0,046, Linear 0,034 và IDW 0,038. Lượt d0 của 037 chọn IDW sau 145,701 s. [Bản 036](../036-improve-grounded-answers/results.md) từng chọn đúng sau 45,7 s. Khác cấu hình và thời điểm chạy nên không tính hệ số tăng tốc.

Trên `9a82052`, sau khi mở rộng hỗ trợ hàng có nhãn, câu gốc và bản đảo thứ tự lựa chọn đều trả Linear (4,035 và 4,550 s). Đổi yêu cầu sang lớn nhất trả k-NN (4,567 s). Đổi sang tên tập dữ liệu không tồn tại thì từ chối (5,124 s). Ba câu trả lời có hai trích dẫn khớp mỗi câu. Bộ đếm token sinh không tăng trong bốn lượt này. Truy xuất vẫn dùng provider.

**Tỷ lệ.** Đoạn 292 trang 3 cho phép tính train/tổng là 268/606 ≈ 0,44 và 250/1.194 ≈ 0,21. Đáp án cần train/test, tức 268/(606 − 268) ≈ 0,79 và 250/(1.194 − 250) ≈ 0,26. Trên `a8aa1e1`, câu gốc nhận lời hỏi lại sau 0,006 s, lưu `not_found`, không trích dẫn và không được điểm. Khi gửi tiếp `train/test` trong cùng hội thoại, ứng dụng trả đúng CUFS 0,79 và CUFSF 0,26 sau 115,783 s. Mốc tìm xong là 5,322 s và bắt đầu kiểm tra ở 76,238 s. Cả hai trích dẫn khớp cùng đoạn 292, không phải hai nguồn độc lập. Trên bản này, chạy lại MAE vẫn trả Linear sau 5,826 s với hai trích dẫn khớp.

## Giới hạn và kiểm tra

`cargo leptos build` và `cargo xtask check` đều qua trên bản cuối. Kiểm tra gồm fixture, fmt, Clippy với cảnh báo thành lỗi, test workspace và SSR, Clippy cho WASM. Test có dữ liệu giả lập cho lỗi JSON, giới hạn token, ghi nhận usage, phạm vi, mở đoạn kề, giới hạn vòng, so sánh số và hỏi lại.

Các ca đã dùng trong quá trình phát triển. Sau lần chạy sáu câu chỉ chạy lại có chọn lọc, không gộp các phiên bản thành điểm AirQA. Chưa kiểm tra trên tập giữ riêng, chưa dùng bộ chấm chính thức và chưa đánh giá tốc độ production. Ưu tiên tiếp theo là đo cách giảm thời gian và token của lần đọc đầu trên các ca mixer, tham số và baselines, đồng thời theo dõi tỷ lệ từ chối và độ đúng của trích dẫn.
