# 052 · Kiểm chứng ngoại tuyến ngày 25/12/2026

## Đã kiểm tra

- Kiểm thử ban đầu bằng model giả tái hiện việc thiếu trace và lỗi thừa khoảng trắng ở đầu và cuối đoạn. Bản sửa giữ nguyên nội dung trích và vị trí Unicode. Chỉ chuẩn hóa biên đoạn dự đoán để chấm điểm.
- Trên nguồn tổng hợp, reader nhìn thấy đoạn chứa đáp án. Một lượt trả lời đúng có trace đến review. Lượt khác từ chối ở reader và được phân loại là từ chối trên câu có đáp án, với trạng thái đoạn đã nhìn thấy nhưng chưa trích. Test riêng phân biệt các vị trí bị loại trước top-k, sau top-k, được khôi phục ở lượt hai và thiếu log.
- Dùng hai cặp bản ghi mẫu để kiểm tra đảo thứ tự ID, sai ID, trùng ID, câu hỏi khác nhau và timeout. Kiểm tra thêm CLI với hai thư mục tổng hợp có một câu. Chênh lệch Evidence F1 gốc là 100 điểm, bằng 0 sau khi chuẩn hóa cùng cách. Chênh lệch thời gian giả lập đúng bằng −5 ms.
- Kiểm tra file của 281 bài dev theo danh sách trong JSON gốc. Đủ 1.929 file có caption, đúng chữ ký PNG và dưới 4 MiB. Đây là kiểm tra file và metadata. Chưa đánh giá chất lượng đọc ảnh. Kiểm thử tổng hợp kiểm tra đường dẫn không hợp lệ, file mất, sai chữ ký và hai dòng cùng quy về một nhãn bảng.
- 20 test trong hai ví dụ agentic_eval và agentic_score đạt. `cargo xtask check` đạt, gồm fmt, Clippy, test workspace, SSR và WASM.

## Giới hạn

Không chạy benchmark, không phát lại log thật và không gọi provider trong lượt triển khai này. Không suy diễn điểm chất lượng mới. Lượt 051 cũ không có các cửa sổ đã đọc nên không thể khôi phục nguyên nhân mất đoạn chỉ từ log cũ. Cần dữ liệu lượt 052 do người vận hành chủ động chạy để đánh giá hiện tượng này.
