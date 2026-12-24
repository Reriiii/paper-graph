# Paper Graph 049 · Chọn nguồn và kiểm tra từng ý

24/12/2026 · code 5bdbec9 · đối chiếu [048](../048-adaptive-retrieval/results.vi.md) · [số liệu theo câu](metrics.csv)

## Kết luận

Giữ cách xếp hạng mới và kiểm tra nguồn cho chat NVIDIA. Reader nhận đủ bằng chứng thường xuyên hơn trên mẫu 048. Chưa đủ dữ liệu để khẳng định tỷ lệ trả lời đúng tăng. Hỏi lại tránh chọn sai bài nhưng có thể làm người dùng mất thêm lượt. Các quy tắc về chủ thể, tiêu đề mục và phủ định dựa trên dấu hiệu tiếng Anh và tiếng Việt. Reviewer vẫn có thể bỏ sót ý trong một câu dài, và câu phủ định đúng nhưng không có dấu hiệu rõ ràng có thể bị từ chối.

## So sánh retrieval có ghép cặp

Phát lại 129 lượt 048 với cùng câu hỏi, phạm vi, tập ứng viên và thứ tự Cohere đã ghi. Dùng cửa sổ đầu 12 hoặc 32 excerpt, chưa áp dụng bước hỏi lại. Hit@10 cần một passage phủ ít nhất 50% ký tự của một đoạn nhãn đúng bài. Reader hit và full xét hợp khoảng ký tự theo từng đoạn nhãn với cùng ngưỡng, tương ứng ít nhất một và tất cả các đoạn. Recall trung bình theo câu. Full không đồng nghĩa đọc 100% ký tự hoặc trả lời đúng.

| 103 câu, 6 bài mỗi thư viện | 048 | 049 |
|---|---:|---:|
| Hit@10 | 84 | 85 |
| Recall@10 | 75,03% | 74,51% |
| MRR@10 | 0,5340 | 0,5369 |
| Reader hit | 79 | 79 |
| Reader full | 59 | 64 |
| Reader recall | 67,23% | 69,51% |

- Full tăng ở 9, 18, 20, 40, 42, 58, 69, 94 và giảm ở 43, 59, 100. Giữ nguyên thứ tự Cohere cũng đạt 64. 049 đưa đoạn vector hạng nhất đủ ngưỡng lên vị trí hai nếu top 10 bỏ hẳn bài đó. Bốn lần can thiệp không đổi full so với Cohere. Thử dịch cửa sổ cuối theo từ khóa chỉ đạt 63, đã bỏ.
- 18 lượt giới hạn một bài giữ nguyên 18 hit và 13 full. 8 câu không có đáp án giữ nguyên top 10 và để trống điểm retrieval. Không chạy lại toàn bộ 129 lượt sinh câu trả lời.
- Mẫu độc lập gồm 6 bài tiếp theo khi sắp khóa tăng dần và bỏ 53 bài đầu, 109 passage. 21 câu khớp nhãn trong 23 câu, 20 chuỗi câu hỏi phân biệt vì hai bài cùng hỏi “What was the baseline?”. Dùng chung kết quả tìm kiếm cho câu trùng và đối chiếu hai nhãn riêng. Bản đo ban đầu thiếu thứ tự trước khi trộn nên đã thu lại toàn bộ 20 trace bằng bản đo có ghi trường này. Không chạy LLM ở bước này. Không có lượt degraded. Hit@10 giữ 16/21, reader hit giữ 15/21, full tăng 11 lên 12 nhờ câu 6 và reader recall tăng 59,92% lên 63,49%. Chưa thay đổi chính sách sau khi thấy mẫu này.

## Kiểm chứng ứng dụng thật

Qua Playwright CLI, mỗi lượt tối đa 140 giây. Cấu hình BGE-M3, Cohere, 10 passage, NVIDIA Nemotron 3.5 Super đọc và duyệt. Chỉ dùng văn bản QASPER dev v0.3, không thử PDF hay OCR. Thời gian tính từ client. Các nhóm có chạy đồng thời.

- Chạy lại cả 8 câu có they hoặc their trong 18 câu đa nguồn được chấm trực tiếp ở 048. Cả 8 yêu cầu chọn nguồn, 9–85 ms, không gọi reader hay reviewer. Trước đó 67 và 88 nhầm bài, 7, 47, 91 trả đúng, 45, 84, 109 timeout. Không tính hỏi lại là trả lời đúng.
- Tiếp tục hội thoại 47 với tên bài đầy đủ trả đúng 22.880 người dùng trong 21,93 giây. Hỏi tiếp số blog không lặp tên bài vẫn trích đúng bài 18 và trả 41.094 sau 14,89 giây.
- Hai ca 57 và 79 từng kết luận sai về tối ưu siêu tham số và công trình liên quan đều từ chối, lần lượt 67,51 và 12,86 giây. Không có lượt review trong trace. Chỉ kiểm thử với reader giả lập mới cô lập được tác động của bộ kiểm tra cục bộ.
- 6 câu mới chọn câu có nhãn khớp đầu tiên của từng bài, chỉ định một nguồn. Bốn câu được trả lời và hai từ chối. Trung vị 28,78 giây. Chấm thủ công theo nhãn và đoạn trích, một số nhãn bất đồng.

| Lượt mới | Giây | Đánh giá |
|---|---:|---|
| 1 | 16,57 | Từ chối. Hai nhãn bất đồng về baseline. |
| 5 | 63,31 | Đúng cách gán nhãn tweet. Trích dẫn thiếu phần nối tên từng đội với mã đích. |
| 10 | 37,82 | Đạt. Có bằng chứng cho tác dụng của pre-training. |
| 12 | 54,73 | Một phần. Có PPDB, thiếu book corpus theo nhãn có đáp án. Hai nhãn khác cho rằng không thể trả lời. |
| 14 | 19,75 | Trích đúng SVM và LR. Chưa bao quát toàn bộ baseline theo hai nhãn. |
| 17 | 16,91 | Bỏ sót baseline mà hai nhãn cùng xác nhận. |

Tổng cộng 18 lượt chat trực tiếp gồm 8 hỏi lại, 4 từ chối, 6 trả lời và 0 lỗi hoặc timeout. Kiểm tra lại SQLite thấy 11/11 trích dẫn khớp văn bản của đúng passage và bài đã ghi. Các lượt chọn có chủ đích, không dùng để suy ra điểm QASPER chính thức hay so sánh NotebookLM.

## Kiểm tra và đọc dữ liệu

cargo xtask check và cargo leptos build đều qua. Kiểm thử có trường hợp đổi nội dung nguồn, câu hỏi graph, bằng chứng chia đoạn, Related Work, dòng thiếu ID và reviewer sẵn sàng duyệt một phủ định không có căn cứ. Không thêm crate, schema, biến môi trường hay lượt gọi model.

Trong metrics.csv, previous dùng số lượt 048. new dùng thứ tự 21 câu mới. scope là số bài của phép đo retrieval. Cột live_049 chỉ điền khi chạy lại đúng đầu vào và phạm vi đó trên bản 049. Lượt đổi phạm vi và hội thoại tiếp nối được ghi riêng ở trên. Không lưu văn bản hay phản hồi model trong Git.
