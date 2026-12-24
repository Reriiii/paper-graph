# 044 · Độ tin cậy của câu trả lời ngày 23/12/2026

## Mẫu AirQA đã chốt

[Quy tắc lấy mẫu và UUID](evaluation.md) được lưu ở 0533679 trước khi triển khai. Bốn PDF chưa xuất hiện trong các thư mục kiểm thử đã đối chiếu theo mã băm. Không xác nhận được chúng có từng xuất hiện trong huấn luyện model hay chưa. Đây là kiểm tra thăm dò trên bốn câu, chưa đủ để xếp hạng hay kết luận mức cải thiện so với 043.

Dùng bản 3b7231d trên Windows, workspace mới, Playwright CLI tải bốn PDF công khai, gọi API chat qua trình duyệt và đọc lại từng hội thoại. Mỗi lần chọn một tài liệu, ghim NVIDIA Nemotron 3.5 Super, Auto cho embedding và reranking, 10 đoạn. Chạy tuần tự, mỗi câu một lần, giới hạn 150 giây. Câu hỏi kèm yêu cầu định dạng gốc. Không gửi đáp án tham chiếu cho model. So thủ công với trường gold sau khi tách ký hiệu trích dẫn. Đơn vị thời gian là giây.

| Câu | Đáp án hệ thống | Khớp | Trước Reader | Reader | Reviewer | Tổng | Trích dẫn đúng vùng |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| ffb1bd | DDN | Có | 13,71 | 31,22 | 37,38 | 82,32 | 1/1 |
| ff40fb | FC-MTLF | Có | 8,59 | 18,36 | 30,21 | 57,16 | 2/2 |
| fb6b7a | Yes | Có | 11,58 | 2,28 | 31,41 | 45,28 | 1/1 |
| f64002 | Từ chối | Không | 4,63 | 81,31 | — | 85,94 | 0 trích dẫn |

Có 3 đáp án khớp, 1 lần từ chối câu có đáp án, 0 lỗi thực thi và 0 lần quá hạn. Trung vị 69,74 giây. Các khoảng từ lúc vào Reader đến khi kết thúc chiếm 232,18 trong 270,70 giây (85,8%). Thời gian theo dấu mốc Activity gồm cả mạng, hàng đợi và xử lý ứng dụng. Máy cũng chạy kiểm tra Rust. Nhật ký có ba lần NVIDIA báo DEGRADED cho reranker. Cả bốn lượt lưu cấu hình BGE cho embedding và reranking. Không gọi giám khảo trả phí.

## Chất lượng bằng chứng

Playwright kiểm tra mã bài, mã đoạn và văn bản tại vùng highlight của từng trích dẫn đã lưu sau chuẩn hóa khoảng trắng. Cả bốn đều khớp. Độ đủ của nội dung thấp hơn.

- **ffb1bd**. Trang 7 cho thấy DDN đạt 66,2%, đứng sau D3G với 77,5%. Trích dẫn thiếu đầu danh sách và chú thích về phạm vi trung bình. Phải xem thêm trang gốc để xác nhận hạng hai trên toàn bộ nhóm.
- **ff40fb**. Hai đoạn ghi điểm của FC-MTLF và REPE, đủ đối chiếu Intent và Slot. Cột Overall bị tách khỏi tên hàng. Cần xem bảng gốc nếu muốn xác minh toàn bộ tiêu chí.
- **fb6b7a**. Đoạn dẫn chỉ cho thấy các mô hình đối chứng suy giảm. Phát biểu xác nhận độ ổn định của mô hình được hỏi nằm phía sau vùng trích dẫn. Kết luận đúng nhưng bằng chứng chưa đủ.
- **f64002**. Câu hỏi cần phân loại lỗi lớn nhất cho sáu mô hình. Có nhãn và chú thích Figure 3 ở trang 7 nhưng chưa chứng minh được ánh xạ từng mô hình từ các đoạn đã đọc. Không có trích dẫn bịa. Trace không lưu toàn bộ ứng viên nên chưa xác định được lỗi đến từ truy xuất hay diễn giải hình.

Cả bốn câu dùng Reader. Chúng không đo trực tiếp khả năng tính cục bộ hoặc so sánh hai bài. Dùng [các ca ngoại tuyến](quickstart.md) cho hai nhóm này.

## Kiểm tra bổ sung ngoài mẫu

Trong một hội thoại riêng trên PDF thứ hai, hỏi “In Table 3, which model has the highest MTOP (Acc)?”. Bản 3b7231d chọn ORG + CS + TRANS và mở được cả ba hàng. Đối chiếu trang 5 cho thấy đó là các hàng của Bảng 4. Bộ tách đã gắn chú thích dưới của bảng trước cho bảng sau.

Bản f54227f bỏ các hàng tổng hợp khi có hai chú thích khả dĩ ngay trên và dưới bảng có đường kẻ và hàng tô nền. Test hình học tổng hợp tái hiện lỗi trước sửa và kiểm tra cả trường hợp chú thích ở cột bên cạnh. Nhập lại cùng PDF vào workspace riêng, văn bản gốc còn nguyên ở vị trí kiểm tra. Cùng câu hỏi qua UI đã từ chối với 0 trích dẫn. Chưa khôi phục được ánh xạ đúng cho cả hai bảng. Cần xử lý lại PDF cũ để áp dụng sửa đổi. Bốn kết quả đã chốt ở trên vẫn thuộc bản trước sửa.

## Kiểm tra kỹ thuật

Playwright CLI phát lại 12 câu hồi quy 043 với Auto trên bản sao chỉ mục cũ, mỗi câu mở hội thoại mới. Lần đầu có hai từ chối ngoài dự kiến vì một nhãn ngoài nhóm teacher xuất hiện ba lần. Chuyển kiểm tra trùng tên về phạm vi xếp hạng và thêm ca hồi quy cho cả tên trùng trong nhóm lẫn ngoài nhóm. Lần cuối 8 câu trả lời, 4 từ chối và 37 đoạn trích đều khớp bản 043 về nội dung và nguồn. Activity ghi nhận 1–4 ms mỗi lượt, tất cả xử lý cục bộ. Không tái nhập bộ 043 nên kết quả này chỉ kiểm tra phần hỏi đáp trên chỉ mục sẵn có.

Bản sau sửa qua cargo xtask check với 777 lượt test đạt và 9 lượt đánh dấu bỏ qua. Bao gồm kiểm tra định dạng, Clippy, workspace, SSR và WASM. cargo leptos build với OCR thành công. Không thêm thư viện hoặc migration.

## Rà soát trước 045

Hai lỗi có thể tái hiện bằng dữ liệu tổng hợp. Trước 5d2aadd, câu “Compare these papers” có thể qua kiểm tra dù chỉ dẫn một bài. Trước d4a2500, câu trả lời có hoặc không có thể chỉ dẫn đoạn đối chứng khi kết luận nằm sau điểm cắt 300 ký tự. Tương tự, bảng dạng văn bản có thể mất các đối thủ ở phần trước.

Đã kiểm tra các cách hỏi so sánh tiếng Anh và tiếng Việt, kiểm tra danh sách ID gửi cho Reviewer và đối chiếu đoạn trích trả về. Việc bổ sung ngữ cảnh chỉ diễn ra trong cùng đoạn nguồn, giữ giới hạn 10 trích dẫn và không thêm lượt gọi model. Bản d4a2500 qua cargo xtask check với 778 lượt đạt, 9 bỏ qua và cargo leptos build có OCR.

### Chạy lại để chẩn đoán

Playwright CLI mở hội thoại mới trên bản sao chỉ mục công khai, giữ cấu hình model ban đầu. Các ca này đã được xem trước nên không tính lại điểm của mẫu đã chốt. Hai lượt đầu có cảnh báo NVIDIA reranker DEGRADED. Cấu hình lưu trong hội thoại là BGE cho cả hai bước truy xuất.

- **ffb1bd** lần đầu dừng sau 141,43 giây. Reader bắt đầu ở giây 13,11 và chạm giới hạn đầu ra trước khi gọi Reviewer. Hội thoại lưu lỗi với 0 trích dẫn.
- **fb6b7a** trả lời Yes sau 22,28 giây. Cả 3 trích dẫn đều khớp đoạn 285 trang 9. Trích dẫn thứ ba xác nhận trực tiếp mô hình cần hỏi vẫn ổn định khi thay đổi điều kiện.
- **ffb1bd** thử lại một lần trong hội thoại mới, trả lời DDN sau 144,84 giây. Reader bắt đầu ở giây 6,04 và Reviewer ở giây 45,49. Cả 2 trích dẫn khớp đoạn 32 trang 7, bao phủ 24 điểm số. Chú thích xác định phạm vi trung bình trên các miền kiểm thử vẫn nằm ở đoạn khác. Không thể tách riêng ảnh hưởng của bản sửa và sự biến động của model qua lượt chạy này.

## Quyết định chuyển giai đoạn

Đề xuất bắt đầu 045 với luồng cài đặt, kiểm tra cấu hình và thông báo lỗi có hướng xử lý. Ưu tiên cho người dùng biết bước nào gặp lỗi và cho phép chủ động thử lại khi model hết ngân sách đầu ra. Giữ kiểm tra 044 trong CI. Cần đánh giá độc lập trên mẫu rộng hơn trước khi công bố độ chính xác. Đặc biệt cần kiểm tra bảng nhiều cấp, chú thích tách khỏi bảng và hình so sánh nhiều nhóm sau khi nhập lại PDF.
