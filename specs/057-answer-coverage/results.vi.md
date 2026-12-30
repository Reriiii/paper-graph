# 057 · Độ đầy đủ của câu trả lời liệt kê

## Điểm yếu và thay đổi

Khi hỏi về một danh sách, trích dẫn có thể đúng với từng mục đã nêu nhưng bỏ qua các mục khác. Ở mốc [v0.6.1](../056-grounded-retrieval/results.vi.md), câu 713 thiếu đoạn mô tả thí nghiệm ngay ở lượt đọc. Với 695 và 765, AI thấy bằng chứng nhưng chọn câu khái quát.

- Chat chỉ áp dụng thay đổi cho yêu cầu liệt kê trong một bài đã đọc đủ phạm vi. Bộ chọn ưu tiên đoạn liệt kê, so sánh và giải thích cùng văn bản liền kề. Dùng tối đa 12 vị trí ưu tiên trong giới hạn 32 trích đoạn. Giữ nguyên ID, nhóm bảng và bước kiểm tra quyền truy cập.
- Trước khi duyệt, phát hiện một số trường hợp nguồn chỉ cho ví dụ hoặc thiếu tên trong danh sách ngắn có số lượng rõ ràng. Yêu cầu đọc lại một lần nếu còn lượt và có dữ liệu để sửa. Nếu vẫn thiếu thì từ chối, không gắn trích dẫn. Bản sửa vẫn phải qua kiểm tra từng nhận định và bước duyệt của mô hình.
- Không thêm dịch vụ, mô hình hay chỉ mục. Dùng lại hạn mức hai lượt đọc. Việc đọc lại có thể tốn thêm thời gian và lượt gọi so với duyệt ngay.

## Đo tại máy

QASPER dev v0.3, 200 câu ở offset 600–799. Có 189 câu có nhãn vị trí bằng chứng. So sánh cùng dữ liệu với nhánh xử lý danh sách tắt và bật. Lấy đầu vào thực của lượt đọc đầu, dùng mô hình giả trả về từ chối. Chỉ sau đó mới so với nhãn theo khoảng ký tự giao nhau. Mỗi đoạn chuẩn được đếm một lần trong mỗi câu.

| Kiểu tìm | Câu có ít nhất một đoạn chuẩn trước → sau | Đoạn chuẩn thấy được trước → sau | Câu có đoạn chuẩn trong 10 kết quả đầu |
| --- | --- | --- | --- |
| Từ khóa | 146 → 150 (79,37%) | 268 → 275 | 160/189 |
| Cục bộ | 146 → 149 (78,84%) | 274 → 282 | 161/189 |

Đối chiếu từng câu sau tinh chỉnh, số đoạn chuẩn thấy được không giảm ở bất kỳ câu nào. Chế độ cục bộ tìm thêm bằng chứng đầu tiên ở 685, 686, 713 và thấy thêm đoạn ở 739, 754. Chế độ từ khóa tìm thêm bằng chứng đầu tiên ở 644, 685, 686, 766. Bản thử ban đầu làm mất bằng chứng ở hai câu khi tìm cục bộ. Đã thu hẹp cách chọn đoạn cho câu hỏi cực trị, bộ dữ liệu và mô hình đối chứng. Kết quả trên đo độ bao phủ đầu vào. Một phần đoạn trùng nhãn chưa bảo đảm đủ thông tin để trả lời. Mẫu này đã dùng để tinh chỉnh nên cần đo tiếp trên tập độc lập.

## Chạy thử với NVIDIA

Dùng tìm kiếm cục bộ và NVIDIA miễn phí trên dữ liệu công khai. Chọn ba ca đã biết lỗi và hai ca đối chiếu. Chạy thêm 685 và 686 vì đây là hai câu mới thấy bằng chứng ở cả hai chế độ. Điểm F1 theo thang 0–100. Các lần lặp được ghi riêng vì cùng cấu hình có thể cho kết quả khác nhau.

| Offset | Answer F1 | Evidence F1 | Giây | Kiểm tra nội dung ở phiên bản cuối |
| ---: | ---: | ---: | ---: | --- |
| 695 | 84,62 | 40,00 | 8,20 | Có đủ trang, đoạn, dòng và điều kiện phân trang chỉ áp dụng cho PDF. |
| 713 | 44,44 | 66,67 | 12,69 | Có single/multi-attention và có/không có tầng chiếu. Thiếu tên các kiến trúc và số cơ chế chú ý theo các đáp án tham chiếu. |
| 765 | 24,76 | 66,67 | 72,27 | Sau một lượt sửa, nêu được thiên lệch lấy mẫu và việc gán nhãn bỏ qua ngữ cảnh. Trả lời dài và có một trích dẫn thừa chỉ là mảnh câu. |
| 644 | 66,67 | 100,00 | 4,43 | Đúng Transformer và RNN-Search. |
| 635 | 44,44 | 0,00 | 8,77 | Dẫn đúng phụ lục nói về thu thập dữ liệu từ Food.com. Nhãn chuẩn ở đoạn khác. |
| 685 | 83,33 | 100,00 | 17,79 | Nêu đúng hai phần thưởng về nhận diện mỉa mai và giữ nguyên cảm xúc. |
| 686 | — | — | 126,69 | Lỗi `ModelUnavailable` khi duyệt. Chưa công bố câu trả lời. |
| 686 chạy lại | 27,03 | 0,00 | 36,24 | Có dẫn chứng cho khác biệt giữa nghĩa đen và nghĩa hàm ý. Thiếu khó khăn về diễn giải, ít nghiên cứu và mô hình đối chứng. |

Lượt đầu trên bảy câu có sáu câu trả lời, một lỗi, không có từ chối hay hết hạn 180 giây. Ở câu 686, bước đọc thành công sau 19,28 giây. Bước duyệt nhận HTTP 200 nhưng kết thúc với trạng thái lỗi sau 107,40 giây. Nhật ký không đủ để xác định lỗi do nội dung phản hồi hay quá trình xử lý. Nên ghi mã lỗi chi tiết cho từng bước, không lưu nội dung nguồn hay khóa.

Lượt chạy lại câu 686 thấy đoạn chuẩn trong đầu vào nhưng không dẫn đoạn này. Hai đoạn được dẫn có liên quan và hỗ trợ những gì AI nói. Câu trả lời vẫn thiếu ý mà người hỏi cần. Cần kiểm tra từng ý trong câu hỏi với các đoạn đã thấy ngay cả khi từng câu đã viết đều có bằng chứng.

Trong lần kiểm tra trước khi bổ sung quy tắc về tổng số, 713 ghi tổng cộng bốn mô hình (43,49 giây), dễ gây hiểu nhầm giữa bốn kiến trúc và tám cấu hình. Nay khi câu hỏi về biến thể không yêu cầu đếm, bộ kiểm tra chặn một số cách diễn đạt tổng số trong tiếng Anh và tiếng Việt. Đã tái hiện nhánh sửa bằng mô hình giả. Ở lần chạy thật cuối, AI không tự thêm tổng ngay từ đầu, nên không thể quy toàn bộ thay đổi cho bộ kiểm tra.

Cũng trước điều chỉnh cuối, cùng bản thực thi với 765 từng từ chối sau 30,54 giây (`unsupported_claim`) rồi trả lời ở lần lặp sau 56,12 giây (Answer F1 28,89 và Evidence F1 66,67). Chưa chứng minh tính ổn định của nhà cung cấp hay mức tăng F1 trên toàn bộ tập.

## Kiểm thử

`cargo xtask check` hoàn tất với 841 lượt kiểm thử đạt và 12 lượt bỏ qua theo cấu hình. Trong đó, cả 80 kiểm thử về bằng chứng và trích dẫn đều đạt. Kiểm tra định dạng, Clippy, máy chủ SSR và WASM đều đạt. Đã chạy riêng phép đo QASPER cục bộ và sáu kiểm thử mới. Xem [lệnh tái hiện](quickstart.md).

## Kết luận

Giữ nguyên [mốc hiện tại](../../docs/stability-baseline.vi.md). Tìm kiếm cục bộ đạt 85,19% trong 10 kết quả đầu trên tập phát triển, còn thiếu 19 câu để đạt ít nhất 180/189 theo mục tiêu 95%. Cần kiểm tra riêng 28 câu không có đoạn chuẩn trong 10 kết quả đầu, phân biệt thiếu văn bản với xếp hạng chưa tốt. Với câu có bằng chứng, cần đánh dấu từng ý bắt buộc, ý nói thêm và trích dẫn thừa. Câu 635 cho thấy điểm trùng đoạn không thể thay thế việc đối chiếu nội dung.

Các quy tắc chỉ nhận ra một số cách hỏi bằng tiếng Anh và tiếng Việt. Kiểm tra thiếu tên dựa trên danh sách ngắn gồm 2–5 tên đơn. Có thể bỏ sót cách diễn đạt khác hoặc từ chối nhầm. Cần đo trên ít nhất 200 câu độc lập tách theo bài, gồm cả bảng, nhiều nguồn và câu không có đáp án, trước khi công bố độ tin cậy.
