# 050 · Kiểm tra phần bằng chứng còn thiếu

24/12/2026 · 049 e298757 · 050 0da9326 và 4b238b2

## Thay đổi

- Sau câu hỏi chọn nguồn, người dùng có thể chỉ trả lời bằng tên đầy đủ của bài. 049 chỉ khôi phục câu hỏi ngay trước đó khi tên khớp duy nhất với một bài sẵn sàng trong phạm vi hiện tại. Một câu phủ định không liên quan ở đoạn bên cạnh không đủ để kết luận “Không”. Các câu độc lập cần trích dẫn riêng.
- Với một bài có toàn văn, 050 kiểm tra tên viết hoa và từ viết tắt trong từng ý. Nếu tên chưa được trích nhưng có ở chỗ khác trong bài, reader được xem đoạn đó để sửa câu trả lời. Không tự động gắn trích dẫn. Nếu đã hết lượt sửa thì từ chối.
- Nếu reader từ chối ngay ở câu hỏi liệt kê baseline hoặc tập dữ liệu, hệ thống tìm tối đa 8 đoạn khớp chưa đọc trong bài. Nhóm hàng bảng được giữ nguyên trong giới hạn cửa sổ. Chỉ đọc lại khi có đoạn mới. Hai cơ chế dùng chung tối đa một lần đọc bổ sung, không tăng giới hạn hay gọi lại dịch vụ embedding và rerank.

## Kiểm chứng ngoại tuyến

Các ca mới thất bại trước khi sửa. Sau khi sửa, kiểm thử bao gồm câu trả lời chỉ có tên bài, trích dẫn đã bị xóa, phủ định sai chủ thể, nhiều câu chung một trích dẫn, bổ sung đúng đoạn nối tên với mã, lặp lại câu thiếu căn cứ và tìm baseline bị bỏ sót. Kiểm thử kiểm soát xác nhận không đọc lại khi không còn đoạn mới và khi câu hỏi có/không chỉ nhắc đến baseline.

Phát lại 4 câu trả lời đã lưu của [049](../049-answer-reliability/results.vi.md) trên bản sao SQLite. Dùng nội dung trước các marker và đối chiếu từng trích dẫn theo passage và nguyên văn để dựng lại ID. Câu 5 tìm được một đoạn chứa cả Galatasaray với Target-1 và Fenerbahçe với Target-2. Câu 10, 12, 14 không kích hoạt kiểm tra tên. Như vậy, việc kiểm tra tên không phát hiện một mục bị thiếu hoàn toàn trong danh sách như book corpus ở câu 12. Phép phát lại này không đo câu trả lời cuối của model.

cargo xtask check qua toàn bộ fmt, Clippy, workspace tests, SSR và WASM. cargo leptos build thành công.

## Chạy trực tiếp

Dùng Playwright CLI với hai bản sao dữ liệu văn bản QASPER dev của 049. Ghim BGE-M3, Cohere, 10 passage và Nemotron 3.5 Super. Hai nhóm chạy đồng thời, tuần tự trong mỗi nhóm. Giữ giới hạn phía client 140 giây để so sánh, giữ toàn bộ lỗi. Số lượt từ nhóm sáu bài trùng với bảng 049. Không gửi nhãn cho model. Không kiểm tra OCR hay PDF.

### Lần đầu với 0da9326

| Lượt | Tìm 10 đoạn (giây) | Bước sau cùng | Kết quả |
|---|---:|---|---|
| 1 | 3,98 | Đọc | Timeout |
| 5 | 5,62 | Đọc | Timeout |
| 10 | 3,17 | Đọc | Timeout |
| 12 | 2,97 | Đọc | Timeout |
| 14 | 3,43 | Đọc | Timeout |
| 17 | 3,44 | Duyệt sau một lần tìm bổ sung | 107,20 giây, thiếu tên hệ thống |
| 57 | 3,21 | Đọc | Timeout |
| 79 | 3,19 | Đọc | Timeout |
| Tên bài sau 47 | 3,70 | Duyệt | Timeout |

Các lượt 47, 67 và 88 khi chưa chọn nguồn đều hỏi lại sau 62, 12 và 9 ms, không gọi model. Lượt kế tiếp của 47 chỉ nhập tiêu đề bài và đã đi tới review, chưa nhận được câu trả lời. Không chạy câu hỏi nối tiếp về số blog vì lượt này thất bại.

Trong 12 lượt đầu có 3 hỏi lại, 8 timeout và 1 trả lời. Trace lưu trong hội thoại ghi nhận 7 lượt dừng ở reader và 1 ở reviewer khi Playwright hủy yêu cầu. Không đủ dữ liệu xác định lỗi quota hay nguyên nhân từ nhà cung cấp. 049 có 4 câu trả lời và 2 từ chối trên cùng 6 câu chỉ định một bài. Lần này 5 câu timeout và 1 câu trả lời một phần. Không gộp timeout với từ chối và không rút ra kết luận về độ chính xác từ số câu hoàn thành.

### Kiểm tra lại câu 17 với 4b238b2

Cả hai nhãn đều nêu hệ thống phát hiện lỗi của Rei2016. 049 từ chối. Lần đầu 050 chỉ nêu điều kiện huấn luyện với dữ liệu gán nhãn thủ công. Hai trích dẫn đều khớp SQLite nhưng thiếu hệ thống đối chiếu.

Bản sửa ưu tiên tối đa bốn đoạn mô tả so sánh và phần nối tiếp trong cùng passage, dùng cửa sổ 32 đoạn hiện có cho câu baseline. Kiểm thử ngoại tuyến tìm thấy câu về Rei2016 trong bốn đoạn đó. Chạy lại riêng câu 17 mất 79,51 giây, tìm 10 passage trong 3,12 giây, một lượt đọc và một lượt duyệt. Câu trả lời lần này nêu điều kiện huấn luyện, Felice2014a và Rei2016. Bốn trích dẫn đều khớp đúng bài trong SQLite và có đoạn xác nhận Rei2016 được huấn luyện trên cùng FCE. Câu trả lời có thêm thông tin so với nhãn. Đây là một lần sửa có mục tiêu, không thay thế lượt đầu hay chứng minh chất lượng chung đã tăng.

## Giới hạn

Nhận diện tên dựa vào cách viết hoa, có thể bỏ sót tên ngắn, tên viết thường hoặc tên không hề xuất hiện trong nguồn. Trùng tên chưa chứng minh hai đối tượng là một. Việc xác minh liên hệ, phạm vi và danh sách đầy đủ vẫn cần reviewer. Tìm kiếm bổ sung chỉ áp dụng khi biết chính xác một bài và có đủ toàn văn. Lượt bổ sung có thể tăng thời gian so với dừng ngay. Không suy ra độ chính xác chung hay kết quả xếp hạng từ các ca chọn có chủ đích.
