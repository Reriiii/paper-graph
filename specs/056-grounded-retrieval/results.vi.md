# Kiểm chứng câu trả lời và tìm kiếm cục bộ · 30/12/2026

**Giữ nguyên [baseline-qa-01](../../docs/stability-baseline.vi.md).** Trên QASPER dev 600–799, hệ thống tìm thấy ít nhất một đoạn chuẩn trong 10 kết quả đầu cho **161/189 câu có nhãn bằng chứng (85,19%)**. Tìm theo từ khóa đạt 160/189 (84,66%). Mục tiêu đề xuất là 95%. Tập này đã dùng khi sửa thuật toán. Cần kiểm tra độc lập trước khi công bố tỷ lệ tin cậy.

## Nút thắt từ lần chạy cũ

Lượt `dev-600-200-1798555364255171800` dùng từ khóa cả 200 câu, chấm được 185 câu, có 13 timeout và 2 lỗi. Answer F1 toàn tập là 37,92 và Evidence F1 là 45,69. Đây là số đo trước thay đổi. Phân nhóm mỗi câu một lần theo đoạn chuẩn đi xa nhất trong quá trình xử lý, dựa trên `diagnosis.locations`.

| Kết quả ở lượt cũ | Số câu |
| --- | ---: |
| Đã dẫn ít nhất một đoạn chuẩn | 95 |
| Có đoạn chuẩn trong cửa sổ đọc nhưng chưa dẫn | 55 |
| Có trong top 10 nhưng chưa đưa vào cửa sổ đọc | 15 |
| Có trong văn bản nhưng nằm ngoài cả top 10 và cửa sổ đọc | 18 |
| Không tìm được vị trí của bất kỳ đoạn chuẩn nào trong văn bản | 6 |
| Không có nhãn bằng chứng | 11 |

Có 5 câu ngoài top 10 mà bước đọc tiếp vẫn tìm thấy đoạn chuẩn, gồm 3 câu đã dẫn và 2 câu từ chối. Trong 55 câu đã thấy bằng chứng nhưng không dẫn, có 32 lượt từ chối, 13 câu trả lời, 9 timeout và 1 lỗi. Khi phân loại theo câu, ưu tiên trích dẫn và nội dung đã đọc trước khi xét top 10 ban đầu.

Đối chiếu thủ công 13 câu đã trả lời cho thấy nhiều nguyên nhân. Câu 635 dẫn phụ lục mô tả trực tiếp cách thu thập dữ liệu Food.com. Câu 626 có đoạn nói rõ mức cải thiện nhỏ. Cả hai đều có thể dùng bằng chứng ở vị trí khác nhãn chuẩn. Câu 664 lại suy rộng từ ví dụ tiếng Nga thành khẳng định loại trừ các ngôn ngữ khác. Cần kiểm chứng cả phạm vi của lời phủ định. Không quy tất cả ca lệch đoạn chuẩn thành sai sự thật.

## Thay đổi

- [Duyệt câu Có/Không](../../crates/notebook/src/agent/binary.rs) trong Chat tương tác. Sau kiểm tra tại máy, Reviewer nhận câu hỏi và bằng chứng, không thấy bản nháp. Máy đối chiếu hướng kết luận, phạm vi, xung đột, ID và đoạn trích nguyên văn. Với nhiều ID do Reader chọn, Reviewer phải chứng minh từng ID. Một đoạn bị cắt vẫn có thể cần phần liền kề. Dùng lượt duyệt hiện có. Auto có thể dùng lại cùng model, nên hai lượt vẫn có thể cùng sai. Câu trả lời dạng diễn giải giữ luồng duyệt cũ.
- [Tìm kiếm dự phòng](../../crates/search/src/hybrid/local.rs) cho Chat miễn phí. Chế độ Auto có thể dùng chỉ mục văn bản sẵn có, bổ sung dạng số ít hoặc số nhiều tiếng Anh, tính độ tương đồng TF-IDF và xếp hạng theo độ phủ từ cùng các cặp từ liền nhau. Chỉ tính trong phạm vi nguồn đã chọn. Khi reranker NVIDIA lỗi, có thể xếp hạng tại máy. Không tải trọng số hay lưu thêm vector. Cách này có thể bỏ sót cách diễn đạt khác và truy vấn khác ngôn ngữ. Sinh văn bản vẫn cần Reader.
- [Tra bảng](../../crates/notebook/src/agent/table.rs) hỗ trợ mẫu câu hỏi Anh và Việt chỉ rõ bảng, hàng và cột. Trả nguyên số hoặc tỷ lệ phần trăm kèm dẫn chứng nếu có một ô duy nhất trong một bài đầy đủ. Từ chối nếu trùng, thiếu hoặc chỉ có chú thích. Câu hỏi chung về chỉ số có thể đưa tối đa sáu hàng kèm tiêu đề cho Reader và vẫn phải qua Reviewer. Chưa bổ sung OCR.

## Đo lại truy xuất trên 200 câu

[Kiểm thử ngoại tuyến](../../crates/notebook/examples/agentic_eval/chat.rs) kiểm tra dấu vân tay QASPER dev v0.3, dùng chung cơ sở dữ liệu tạm và cùng phạm vi một bài. Chỉ đối chiếu đáp án chuẩn sau truy xuất. Một lần trúng là có ít nhất một khoảng ký tự giao với đoạn chuẩn. Không chấm mức độ chứng minh nội dung.

| Cấu hình | Trúng / 189 | Thêm so với từ khóa | Mất so với từ khóa |
| --- | ---: | ---: | ---: |
| Từ khóa | 160 | 0 | 0 |
| Cục bộ lần đầu | 157 | 5 | 8 |
| Cục bộ sau sửa | 161 | 1 | 0 |

Bản đầu xếp lại cả tập ứng viên mở rộng nên làm rơi bằng chứng. Bản cuối giữ các đoạn BM25 đã chọn, chỉ thêm biến thể từ khi còn chỗ và sắp lại trong giới hạn kết quả. Cả hai cách đều trượt 28 câu có nhãn. Có 11 câu không mang nhãn bằng chứng. Cần thêm ít nhất 19 câu trúng trên mẫu này để đạt 95%.

## Kiểm tra NVIDIA trực tiếp

Chạy từng câu công khai bằng `--chat --free-nvidia --local-retrieval --limit 1 --timeout 180`. Cả hai lần đều hoàn tất 4/4, không timeout. Bản cuối ghi nhận cả hai bước truy xuất và xếp hạng ở máy. Bốn câu được chọn để chẩn đoán lỗi đã biết.

| Offset | Bản cuối | Thời gian |
| ---: | --- | ---: |
| 604 | Từ chối sau hai lượt đọc. Ba nhãn hình hoặc bảng vắng trong văn bản, hai đoạn khác đã hiện. | 15,60 giây |
| 644 | Trả lời Transformer và RNN-Search, Answer F1 66,67, Evidence F1 100. | 6,32 giây |
| 663 | Bước duyệt không xác nhận được câu Có/Không, từ chối dù đáp án chuẩn là Yes. | 39,35 giây |
| 673 | Chặn nháp thiếu căn cứ về miền dữ liệu. Đáp án chuẩn là No. | 79,79 giây |

Lần đầu ở câu 663, hệ thống trả lời Yes, Answer F1 100 và Evidence F1 0. Bản cuối ghi `binary_unverified`. Log không tách nguyên nhân cụ thể cho quyết định này. Khác biệt giữa hai lượt chưa đủ để kết luận thay đổi nào gây ra kết quả. Cả hai lần đều từ chối câu 604 và 673. Chưa chạy lại toàn bộ 200 câu với model sinh.

### Kiểm tra thêm ba câu từ nhóm trả lời thiếu ý

Trên cùng bản cuối, chạy lại từng câu bằng cùng cấu hình. Cả ba kết thúc với câu trả lời được duyệt, Evidence F1 đều bằng 0. Đoạn trích hỗ trợ một phần nội dung nhưng câu trả lời còn thiếu chi tiết so với nhãn.

| Offset | Kết quả | Vị trí bằng chứng chuẩn |
| ---: | --- | --- |
| 695 | Nêu đoạn và dòng, thiếu phân trang PDF. | Có đoạn đã hiện nhưng không dẫn. |
| 713 | Nêu single và multi-attention, thiếu biến thể có hoặc không có tầng chiếu. | Một đoạn ngoài cửa sổ đọc, một đoạn ngoài tập ứng viên. |
| 765 | Nêu thiên lệch khi gán nhãn và thu thập dữ liệu, thiếu ví dụ về việc bỏ qua ngữ cảnh xã hội. | Có đoạn đã hiện nhưng không dẫn. |

Ưu tiên tiếp theo là kiểm tra độ đầy đủ của câu trả lời liệt kê. Khi nguồn chỉ nêu ví dụ, tìm đoạn mô tả đầy đủ các trường hợp trước khi duyệt. Cần đo riêng số ý thiếu và số ý tự thêm. Cả bảy câu trực tiếp đều là ca đã biết, không dùng để ước tính tỷ lệ đúng chung.

## Kiểm tra phần mềm

`cargo xtask check` đạt 834 lượt qua các cấu hình, 0 lỗi, 12 lượt đánh dấu bỏ qua. Có 74/74 kiểm thử grounding. Bộ kiểm thử ví dụ đánh giá có 10 ca đạt và một ca ngoại tuyến yêu cầu dữ liệu QASPER đã chạy riêng thành công. `cargo xtask perf` đạt 3/3. Trên 5.000 đoạn, tìm từ khóa mất 32,44 ms và hybrid với bộ tạo vector giả lập mất 101,95 ms. Đây là kiểm tra hiệu năng chung. `cargo leptos build` thành công với giao diện WASM và máy chủ hỗ trợ OCR.

**Đối chiếu mốc cũ qua API Ask.** Dùng dữ liệu tổng hợp, tìm từ khóa và tắt reranker như ở mốc cũ. Cả 6/6 quyết định khớp kỳ vọng. Ba nháp đúng được duyệt, ba nháp sai bị chặn. Ca `added-detail` bị chặn tại máy, năm ca còn lại dùng tổng cộng 10 lượt Groq. Ca sinh thật dùng NVIDIA Super và Groq trả lời `in the afternoon [S1]` sau 2,41 giây, trích đúng bài trong phạm vi và bỏ qua bài gây nhiễu. Các phép kiểm tra này xác nhận giữ được hành vi cũ trên bộ cố định. Chúng không bao phủ hết câu hỏi mới.

Xem [lệnh tái hiện](quickstart.md) và [cấu hình](../../docs/configuration.md#free-only-mode).
