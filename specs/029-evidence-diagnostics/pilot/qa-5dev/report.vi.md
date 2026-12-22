# So sánh các cấu hình truy hồi cho NVIDIA Super

Tôi ưu tiên **Cloudflare BGE-M3 → Cohere Rerank → NVIDIA Super** để kiểm chứng trên tập lớn hơn. Cấu hình này hoàn thành 20/20 câu ngay lượt đầu, dùng một nguồn embedding, trả lời 17 câu và từ chối đúng câu duy nhất được nhất trí là không có đáp án. RRF kết hợp ba embedding rồi dùng Cloudflare Rerank là đối chứng gần nhất. Chưa có bằng chứng để chuyển cấu hình mặc định hoặc kết luận tốt hơn NVIDIA khi các dịch vụ của NVIDIA hoạt động bình thường.

## Lượt đầu trên QASPER dev

Nhánh NVIDIA cũ không tạo được dự đoán nào do lỗi lập chỉ mục. Bảng bên dưới dùng FTS5 làm đối chứng khả dụng trên cùng câu hỏi. Bảng đo đầu ra sau bước kiểm tra của Super. Có 20 câu trong 5 bài, nên chỉ một câu từ 0 lên 100 có thể đổi trung bình 5 điểm.

Các cột A và E lần lượt là Answer F1 và Evidence F1, thang 0–100. A17 và E17 chỉ xét 17 câu có đáp án thống nhất. TC17 đếm số lần từ chối trong 17 câu đó. Cột TL sai ghi 1 nếu hệ thống trả lời câu duy nhất được nhất trí là không có đáp án. p50 và p95 tính bằng giây, chưa bao gồm thời gian API embedding và rerank.

| Cấu hình | A | E | Trả lời | Từ chối | Lỗi | A17 | E17 | TC17 | TL sai | p50 | p95 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| FTS5 | 41,371 | 35,833 | 15 | 4 | 1 | 36,907 | 30,392 | 2 | 1 | 1,994 | 6,632 |
| BGE-M3 + Cohere Rerank | 44,335 | 56,667 | 17 | 3 | 0 | 40,394 | 60,784 | 2 | 0 | 1,596 | 3,404 |
| RRF + Cohere Rerank | 31,572 | 54,167 | 15 | 3 | 2 | 37,143 | 63,725 | 3 | 1 | 1,875 | 7,390 |
| Ba embedding, RRF | 43,115 | 50,000 | 18 | 1 | 1 | 44,842 | 58,824 | 1 | 1 | 1,614 | 2,462 |
| RRF + Cloudflare Rerank | 44,633 | 54,167 | 16 | 4 | 0 | 40,745 | 51,961 | 2 | 0 | 1,997 | 3,355 |
| BGE-M3 | 37,466 | 44,167 | 12 | 7 | 1 | 38,195 | 46,078 | 6 | 1 | 1,797 | 5,802 |
| Cohere Embed 5 Pro | 28,560 | 35,333 | 13 | 6 | 1 | 27,718 | 35,686 | 5 | 1 | 1,714 | 2,708 |
| Gemini Embedding 2 | 38,522 | 41,667 | 13 | 7 | 0 | 33,555 | 37,255 | 5 | 1 | 1,797 | 2,894 |

### Các cặp đáng chú ý

- Khi dùng BGE-M3 làm nguồn ứng viên, thêm Cohere Rerank tăng 7,23 điểm Answer F1 và 13,16 điểm Evidence F1 trên 19 câu có dự đoán ở cả hai nhánh. Trong 17 câu có đáp án thống nhất, số lần từ chối giảm từ 6 xuống 2.
- So với FTS5, BGE-M3 + Cohere Rerank tăng 3,12 điểm Answer F1 và 16,67 điểm Evidence F1 trên 19 cặp. Theo Answer F1 có 7 câu tăng, 9 câu bằng và 3 câu giảm. Khi lần lượt loại từng bài báo, chênh lệch Answer F1 dao động từ +0,66 tới +6,30. Với câu `50be4a`, FTS5 dẫn các ví dụ về từ vựng thể thao và cảm xúc. Nhánh mới trả lời trực tiếp rằng kiến thức có sẵn là các đặc trưng đã gán nhãn, đưa Evidence F1 từ 0 lên 100.
- RRF + Cloudflare Rerank hơn BGE-M3 + Cohere Rerank 0,30 điểm Answer F1 nhưng kém 2,50 điểm Evidence F1 trên đủ 20 cặp. Theo Answer F1 nhánh RRF này thắng 3, hòa 13 và thua 4. Khi bỏ từng bài, chênh lệch Answer F1 đổi dấu trong khoảng −1,00 đến +0,72. Thêm hai nguồn embedding chưa cho thấy lợi ích rõ ràng.
- Trên 18 cặp có dự đoán, thêm Cohere Rerank vào RRF giảm 7,27 điểm Answer F1 và tăng 4,63 điểm Evidence F1. Lợi ích của reranking phụ thuộc vào tập ứng viên. Không nên dùng một mình chỉ số truy hồi để chọn cấu hình.
- Với BGE-M3 + Cohere Rerank, 11 trong 17 câu được trả lời có ít nhất một trích dẫn trùng đoạn chuẩn. Sáu câu còn lại cần đọc lại để phân biệt dẫn sai bằng chứng và dẫn đúng đoạn khác với nhãn. Chỉ có một câu thống nhất không có đáp án, nên chưa thể kết luận về khả năng từ chối an toàn.
- Dù p95 của RRF + Cloudflare Rerank chỉ là 3,36 giây, một lượt kéo dài 43,73 giây. Riêng bước sinh bản nháp Super mất 42,47 giây, HTTP 200. Với 20 câu, p95 có thể bỏ qua lần chậm nhất.

## Độ ổn định

Kiểm tra lại 135 dự đoán đã lưu của 7 nhánh mới. Tất cả đều khớp đúng 5 đoạn được chọn. Trên 128 dự đoán có nhãn bằng chứng, số đoạn chuẩn mà reader thấy khớp với số tìm thấy ở top 5 đã đo trước đó. Có 15 nhóm trùng cả câu hỏi lẫn toàn bộ cửa sổ bằng chứng giữa ít nhất hai cấu hình. Trong đó 7 nhóm khác chuỗi trả lời cuối cùng, 4 nhóm thay đổi giữa trả lời và từ chối. Đây là những nhóm trùng tự nhiên giữa các nhánh, không đại diện cho tỷ lệ dao động trên toàn bộ câu hỏi.

Lượt đầu có 6 lỗi trong 160 lượt ở 8 nhánh đã đến reader. Cả 6 lỗi đều liên quan đến ID bằng chứng. Có 4 lỗi ở cùng câu `0fc2b5`, nơi người gán nhãn bất đồng. Các lần HTTP 502 của Super được thử lại tự động trong lượt chạy, tách biệt với việc chạy lại một câu chưa lưu được dự đoán.

Trong câu `6a6338` về thuật ngữ chuyên ngành trên Wikipedia, rrf và cfr cùng đưa một cửa sổ bằng chứng cho Super. Hai bản nháp đều là “No” kèm ID 1, 2, 3. Reviewer duyệt ở rrf, nhưng từ chối ở cfr vì các đoạn không nói rõ quan hệ cần xác minh. Đây là một trong hai câu có nhãn trái nhau. Cả độ ổn định của reviewer và độ nhất quán của nhãn đều cần được xem xét.

Lỗi “Provide 1 to 10 evidence IDs” phát sinh sau khi reader sinh câu trả lời có nội dung nhưng danh sách ID không thỏa điều kiện của `crates/notebook/src/agent/evidence.rs`. Schema của `crates/notebook/src/agent.rs` cho phép danh sách rỗng để hỗ trợ từ chối. Chế độ đọc cố định ghi lỗi nếu bản nháp không hợp lệ. Agent sản phẩm còn có thể chuyển sang bước điều tra. Cần đo riêng chế độ đầy đủ trước khi suy rộng tỷ lệ lỗi. Giữ bước kiểm tra trích dẫn, bổ sung kiểm thử cho trường hợp câu trả lời và danh sách ID mâu thuẫn.

### Sau khi thử lại

Thử lại một lần trên 6 câu lỗi của các nhánh đã đến reader, giữ nguyên mọi dự đoán đã hoàn thành. Có 3/6 lượt phục hồi. BGE-M3 và Cohere Embed 5 Pro mỗi nhánh bổ sung được 1 dự đoán nhưng cả hai đều nhận 0 điểm ở câu đó. RRF + Cohere Rerank bổ sung một lần từ chối ở câu `6a6338` có nhãn trái nhau. Lần từ chối khớp một nhãn nên Answer F1 và Evidence F1 cùng tăng 5 điểm, lên 36,572 và 59,167. Ba lỗi còn lại thuộc FTS5, RRF và RRF + Cohere Rerank. Lượt chạy lại NVIDIA cũ tiếp tục thất bại cả 5 bài ở bước embedding, HTTP 400. [Bảng đầy đủ sau khi thử lại](retry/summary.csv).

## Cách đo

Chạy ngày 20/12/2026 ở commit `580f8dc`, cùng một bản thực thi cho các nhánh dev. Chọn 5 bài đầu theo ID trong QASPER dev v0.3. Tổng cộng 419 đoạn văn riêng biệt trong từng bài và 20 câu hỏi. Có 17 câu được toàn bộ người gán nhãn xem là có thể trả lời, 2 câu có ý kiến trái nhau và 1 câu thống nhất là không có đáp án. Nhóm 19 câu dùng khi đo truy hồi gồm cả 2 câu có ý kiến trái nhau. Chỉ dùng nhãn khi chấm ngoại tuyến.

Tất cả các nhánh dev dùng NVIDIA `nvidia/nemotron-3.5-super-vl-120b-a12b` cho cả đọc và kiểm tra, cùng prompt và cùng cơ chế kiểm tra trích dẫn. Chạy một lượt đọc có kiểm tra, không có vòng gọi công cụ của agent đầy đủ. Chạy tuần tự theo cấu hình để tránh vượt hạn mức, nên biến động dịch vụ theo thời gian có thể ảnh hưởng so sánh.

| Mã | Nguồn bằng chứng |
|---|---|
| retrieved | Hệ thống NVIDIA cũ dùng Nemotron 3.5 Embed 8B và Rerank 8B |
| keyword | SQLite FTS5 của dự án, đối chứng có thể chạy khi dịch vụ vector lỗi |
| cf | Cloudflare Workers AI `@cf/baai/bge-m3`, 1.024 chiều |
| co | Cohere `embed-v5.0-pro`, 512 chiều |
| gg | Google `gemini-embedding-2`, 512 chiều |
| rrf | Hợp nhất cf, co và gg bằng tổng 1/(60 + thứ hạng), tính từ 1 |
| single | 10 ứng viên của cf, xếp hạng lại bằng Cohere `rerank-v5.0-pro` |
| cor | 10 ứng viên của rrf, xếp hạng lại bằng Cohere `rerank-v5.0-pro` |
| cfr | 10 ứng viên của rrf, xếp hạng lại bằng Cloudflare `@cf/baai/bge-reranker-base` |

Bảy nhánh mới dùng bảng xếp hạng từ [lượt API thật trước đó](../providers-5dev/report.vi.md), chọn 5 đoạn đầu và đưa vào reader theo thứ tự văn bản. Super nhận yêu cầu mới ở mỗi lượt. FTS5 dùng cách chọn và cắt đoạn sẵn có của dự án. Chênh lệch với FTS5 bao gồm cả ảnh hưởng của cách đóng gói ngữ cảnh và số token. Các nhánh mới có cùng số đoạn nhưng độ dài có thể khác nhau. Lần đo này không đo lại độ sẵn sàng của các dịch vụ truy hồi mới. Thời gian tính trên lượt lưu được, gồm đọc, kiểm tra và phần xử lý nội bộ, loại thời gian chờ giữa câu và các API truy hồi đã lưu.

Dùng `agentic_score 0 5 --split dev --spans --timings --replay`. Answer F1 đo độ trùng từ, Evidence F1 so các đoạn chứa trích dẫn với bằng chứng gán nhãn. Mỗi điểm lấy kết quả tốt nhất trong các nhãn tham chiếu cho từng câu. Trên câu có nhãn không thể trả lời, từ chối và không trích dẫn có thể đạt 100 cho cả hai chỉ số. Điểm Evidence F1 không tự xác nhận mọi phát biểu đều được chứng minh. Lượt lỗi được tính 0 khi tính trung bình trên 20 câu. Với cả nhánh bị chặn trước khi có dự đoán, báo không đo được chất lượng.

## Đối chiếu với NVIDIA cũ

Trong lần thử đầu, 5/5 bài lỗi HTTP 400 khi lập chỉ mục. Không có câu nào đến reader. Kiểm tra trực tiếp endpoint embedding và rerank đều trả `DEGRADED` trong khi Super vẫn hoạt động. Lượt đánh giá thực tế dừng trước khi gọi rerank. Dữ kiện này chưa cho biết tài khoản còn bao nhiêu quota.

Chấm lại các dự đoán NVIDIA đầy đủ đã lưu bằng cùng phép chiếu `--spans` trên hai lát cắt **test** của đợt 028. Không gộp hoặc tính chênh lệch với dev vì khác câu hỏi, bản chạy và số bước điều tra.

| Lát cắt cũ | Trả lời | Từ chối | Lỗi | Answer F1 | Evidence F1 |
|---|---:|---:|---:|---:|---:|
| control-43-6 | 16/19 | 3 | 0 | 49,915 | 46,455 |
| control-250-2 | 7/8 | 1 | 0 | 40,457 | 44,345 |

## Tệp kiểm tra

- [Tổng hợp](summary.csv), [từng câu](per-question.csv), [so sánh từng cặp](paired.csv), [cùng cửa sổ bằng chứng](same-window.csv), [sau một lần thử lại câu lỗi](retry/summary.csv).
- `positive_*` là kết quả trên 17 câu có đáp án thống nhất. `negative_answered` là số lần trả lời câu thống nhất không có đáp án. `window_hit` và `cite_hit` là số câu có ít nhất một đoạn chuẩn trong đầu vào và trong trích dẫn công bố. `answered_no_ref` đếm câu đã trả lời nhưng không trùng đoạn chuẩn trong 19 câu có bằng chứng. Cột token chỉ tính kết quả đã lưu. Trong `paired.csv`, số liệu là model trừ control trên các câu cả hai cùng có dự đoán. Khoảng min–max xuất phát từ việc lần lượt bỏ đi từng bài trong 5 bài. Đây là phép kiểm tra độ nhạy.
- [Mã Rust và hướng dẫn chạy lại](../README.md). Các tệp `*.attempts.txt`, `*.score.txt`, nhật ký, dữ liệu gốc và bảng xếp hạng trong `target/provider-compare` chỉ lưu cục bộ.
- Dữ liệu SHA-256 `2ae7ee62a65b1c4225791c70de80c2aad4e8998cf1fd4f09a53103db4f21af93`. Bản chạy SHA-256 `50ee5b9aaa14e7187df54c50d79185c9624297b8ba53252cc256cdeec0ae7492`. Không thay đổi cấu hình ứng dụng.
