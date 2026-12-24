# Paper Graph 048 · Kiểm chứng trên 36 bài QASPER dev mới

24/12/2026 · 6bdaa95 · 6 thư viện × 6 bài · 971 passage · 129 lượt qua Playwright CLI

## Kết luận

Khả năng tìm tài liệu có ích cho việc tra cứu có người kiểm tra. Chưa đủ cơ sở công bố chất lượng trả lời ổn định. Tìm được một phần bằng chứng không đảm bảo câu trả lời đúng, đặc biệt khi câu hỏi không nêu bài nào. Giữ cấu hình BGE-M3 và Cohere trong các lần đo tiếp theo để cô lập ảnh hưởng của xếp hạng và đọc.

## Mẫu và phương pháp

- Sắp khóa bài trong QASPER dev v0.3 tăng dần, bỏ 17 bài đầu rồi lấy 36 bài tiếp theo. Chia theo thứ tự thành 6 nhóm, không dùng nhãn để chọn thứ hạng. Mẫu này không trùng hai mẫu điều chỉnh 048. Không thay thuật toán sau khi thấy điểm.
- 119 câu gốc, 111 có ít nhất một người trả lời được. 103 câu có bằng chứng khớp văn bản (181 cặp câu và đoạn) và được chạy trên cả thư viện chứa bài gốc. 8 câu còn lại trong 111 câu thiếu nhãn khớp, không tính điểm. 8 câu tất cả nhãn đều không trả lời được dùng để kiểm tra từ chối trên bài gốc.
- 18 câu trả lời thật chọn trước bằng cách lấy câu đầu tiên có nhãn khớp của mỗi bài thứ 2, 4, …, 36. Chạy mỗi câu ở phạm vi một bài và sáu bài. Tổng 44 lượt thật gồm 36 lượt có đáp án và 8 lượt kiểm tra từ chối. 85 lượt khác chỉ đo retrieval rồi dừng trước LLM. Không tính các lượt dừng sớm là từ chối.
- Dùng bản sao mã Rust có ghi thêm thứ hạng và khoảng ký tự ở lần đọc đầu, qua /api/ask với hội thoại mới, graph tắt, giới hạn 10 passage, BGE-M3 và Cohere v5.0 Pro ghim cố định, Nemotron 3.5 Super đọc và review. Thử nghiệm dùng văn bản abstract và full_text của QASPER, không kiểm tra file PDF hay OCR. Không gửi nhãn cho model. Các lượt bắt đầu cách nhau khoảng 6,3 giây, có lượt LLM chồng thời gian. Đợt chạy được nối tiếp sau lượt 75. Không chạy lại để thay thế timeout.
- Hit@10 cần ít nhất một passage thuộc bài gốc chứa từ 50% số ký tự của một đoạn nhãn. MRR@10 dùng nghịch đảo hạng đầu đạt ngưỡng trong top 10. Recall xét hợp các khoảng ký tự theo từng nhãn rồi trung bình theo câu. Cửa sổ reader dùng đúng excerpt lần đầu, có thể bị cắt ở giới hạn 12 hoặc 32 excerpt. Nhiều câu gốc dùng đại từ, không nêu tên bài. Điểm sáu bài đo khả năng tìm đúng bài gốc khi có nhiễu, không đo tổng hợp liên bài.

## Tìm bằng chứng trên 103 câu

| Bước | Hit@1 | Hit@5 | Hit@10 | Recall@10 | MRR@10 |
|---|---:|---:|---:|---:|---:|
| FTS5 | 20 | 51 | 68 | 57,7% | 0,327 |
| BGE-M3 | 26 | 58 | 72 | 61,4% | 0,381 |
| RRF | 25 | 64 | 74 | 64,6% | 0,387 |
| Cohere trên 24 ứng viên đã bảo vệ | 43 | 72 | 85 | 74,5% | 0,539 |
| Sau khi trộn lại hạng vector | 43 | 71 | 84 | 75,0% | 0,534 |

4 câu không có passage đạt ngưỡng trong hợp hai danh sách ban đầu. 9 câu nữa mất ở giới hạn 24, 6 ở giới hạn top 10 và 5 ở bước đưa vào prompt. 79/103 câu (76,7%) còn ít nhất một đoạn đạt ngưỡng trong prompt, 59/103 đủ tất cả các đoạn. Recall prompt 67,2%. Nếu chỉ tính 97 câu có đủ nhãn văn bản của ít nhất một người gán nhãn, Hit@10 là 82/97 và prompt 77/97.

| Thư viện | Câu | Top 10 | Prompt có ít nhất một đoạn | Prompt đủ các đoạn |
|---|---:|---:|---:|---:|
| 1 | 14 | 9 | 9 | 6 |
| 2 | 21 | 18 | 16 | 13 |
| 3 | 17 | 15 | 15 | 11 |
| 4 | 14 | 13 | 12 | 10 |
| 5 | 21 | 17 | 15 | 10 |
| 6 | 16 | 12 | 12 | 9 |

Bảo vệ thứ hạng semantic thay đổi 37/103 danh sách 24 ứng viên, không đổi số câu đạt Hit@24 (90). Giữ nguyên thứ tự Cohere trên chính 24 ứng viên này làm mốc đối chiếu. Trộn lại vector cứu 2 câu, mất 3 ở top 10. Phát lại hàm ghép prompt Rust theo thứ tự Cohere cho 79 câu trúng, 64 câu đủ nhãn và recall 69,5%. Trộn lại vector đổi 4 câu được và 4 câu mất ở prompt, còn 59 câu đủ nhãn. Kết quả trái chiều nên chưa có bằng chứng nên trộn cố định. Đây là so sánh trong 048, không phải chạy lại toàn bộ 047. Chưa có phép đo trả lời thật cho phương án phát lại.

## Trả lời thật

Chấm thủ công theo câu hỏi, nhãn, bài đích và trích dẫn. Cột đạt yêu cầu đúng nội dung chính, đủ ý cốt lõi, đúng bài và người đọc hiểu được. Không dùng điểm chính thức của QASPER. Các đáp án liên quan nhưng thiếu ý, mã tham chiếu hay đúng nội dung từ bài khác được ghi riêng trong [bảng số liệu từng lượt](metrics.csv).

| Cùng 18 câu | 1 bài | 6 bài |
|---|---:|---:|
| Hit@10 | 18 | 16 |
| Có bằng chứng trong prompt | 18 | 14 |
| Đạt | 11 | 8 |
| Đúng một phần | 1 | 2 |
| Chỉ trả mã tham chiếu | 1 | 0 |
| Sai nội dung trên đúng bài | 1 | 0 |
| Dùng bài khác | 0 | 3 |
| Từ chối | 1 | 2 |
| Timeout 140 giây | 3 | 3 |

19/36 lượt có đáp án đạt (52,8% tính cả timeout, 19/30 nếu bỏ timeout). Chỉ có 18 câu phân biệt, mỗi câu hỏi hai lần với phạm vi khác nhau. Lượt 12 nhầm chủ đề Reddit nêu ở phần giới thiệu với chủ đề lấy mẫu. Lượt 67 và 88 dựa vào bài khác để trả lời câu hỏi có phải chỉ dùng dữ liệu tiếng Anh. Lượt 112 định nghĩa NER đúng nhưng trích bài khác, có thể chấp nhận khi người dùng hỏi chung. Lượt 65 và 72 nói về kích thước hội thoại thử nghiệm thay vì độ dài lịch sử, hai nhãn gốc cũng bất đồng.

Trong 8 câu gắn nhãn không thể trả lời, 4 từ chối, 1 timeout và 3 trả lời. Lượt 57 suy ra không tự động tối ưu siêu tham số từ cấu hình huấn luyện. Lượt 79 dùng phần Related Work làm bằng chứng của chính bài. Lượt 127 có dẫn chứng thật về mức cải thiện 0,3 điểm mặc dù nhãn không có đáp án. Không gộp cả ba thành câu bịa.

58/58 trích dẫn khớp chuỗi trong đúng passage và bài ghi trên trích dẫn khi tra lại SQLite. Điều này không chứng minh đủ căn cứ. Lượt 4 thiếu từ frontpage ở cuối trích dẫn. Dữ liệu có BIBREF và INLINEFORM làm mất tên tài liệu hoặc công thức.

## Độ trễ và ưu tiên

- Trên 103 câu ở sáu bài, p50 / p90 retrieval là 3,06 / 3,44 giây. Trung vị embedding 2,57 giây, cục bộ 15,94 ms, rerank 470 ms. Không lượt nào báo degraded. Không tính lập chỉ mục hay Auto.
- 44 lượt thật có trung vị 37,9 giây và 7 lượt chạm giới hạn của Playwright (3 khi đọc và 4 khi review). 37 lượt hoàn tất có p50 / p90 là 30,8 / 98,6 giây. Không biết 7 lượt sẽ mất bao lâu nếu chờ tiếp. Theo tổng thời gian quan sát tới lúc hoàn tất hoặc bị ngắt, tìm đoạn chiếm khoảng 5,3%, đọc 62,7%, review 32,0%. Gồm chờ mạng và xử lý cục bộ, chưa thể quy hết cho nhà cung cấp.
- Ưu tiên phát hiện câu thiếu chủ thể khi có nhiều bài, yêu cầu người dùng chọn bài hoặc trả theo từng nguồn. Kiểm tra phân biệt phương pháp của bài và công trình liên quan, đặc biệt câu có/không. Đo tiếp trên câu định danh bài, so sánh trực tiếp thứ tự Cohere với trộn vector và ghi thời gian chờ từng bước khi chạy tuần tự.
- [metrics.csv](metrics.csv) dùng số thứ tự lượt, ID bài QASPER và ID câu. Hạng bằng 0 nghĩa là không tìm thấy trong danh sách của bước đó. Cột cited_paper_ids dùng ID nội bộ 1–36 theo thứ tự nạp. Các dòng end_to_end=false không chấm câu trả lời. Bảng chỉ giữ mã định danh, số liệu và nhãn đánh giá. Kết quả là phép đo nội bộ trên QASPER dev, không phải điểm chính thức của QASPER.
