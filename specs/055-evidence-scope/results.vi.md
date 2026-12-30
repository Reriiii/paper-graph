# Kiểm tra điều kiện và tìm lại bằng chứng · 30/12/2026

**Giữ nguyên [baseline-qa-01](../../docs/stability-baseline.vi.md).** Đã tái hiện và chặn hai kiểu suy diễn sai. Chưa có phép đo độc lập đủ rộng để nâng mốc hay công bố phần trăm tin cậy.

## Thay đổi đường đi của câu trả lời

1. [Chat tương tác](../../crates/notebook/src/agent.rs) nhắc Reader và Reviewer kiểm tra đúng phép can thiệp, kết quả và miền dữ liệu. Trước khi gọi Reviewer, [kiểm tra từng mệnh đề](../../crates/notebook/src/agent/evidence.rs) dùng đúng các đoạn đã dẫn. [Luồng duyệt thông thường](../../crates/notebook/src/ask/review.rs) dùng cùng [quy tắc](../../crates/notebook/src/validate/scope.rs) trên phần trích nguyên văn đã đối chiếu với nguồn.
2. Với một số câu khẳng định ngắn bằng tiếng Anh hoặc tiếng Việt, câu hỏi cung cấp điều kiện mà chữ “Có” bỏ qua. Thay tên bộ dữ liệu chưa chứng minh đổi miền. Gây nhiễu đầu vào chưa chứng minh tác dụng của việc thêm một đặc trưng. Thiếu dấu hiệu cần thiết thì dừng. Qua bước này vẫn phải được duyệt.
3. Khi Reader từ chối hợp lệ lần đầu trong phạm vi đầy đủ của một bài, ưu tiên tìm danh sách và đoạn khớp nhiều từ khóa, rồi chia chỗ cho phần chưa đọc của từng đoạn đã xếp hạng. Tối đa 20 đoạn trích bổ sung trong cửa sổ 32 đoạn, giữ nguyên nhóm hàng bảng. Ghi `repair=unseen_evidence` khi tìm lại. Không tự gắn trích dẫn. Vẫn giới hạn hai lượt đọc, chung thời hạn và quyền sử dụng model.
4. Không sửa trình nhập tài liệu, chính sách gửi dữ liệu, nhà cung cấp, embedding, reranking, thuật toán tính F1 hoặc lịch sử đã lưu. Phần xử lý mới chạy trong phạm vi tài liệu hiện có. Văn bản nguồn vẫn nằm trong dữ liệu, tách khỏi chỉ dẫn hệ thống.

## Kiểm tra ngoại tuyến

`cargo xtask check` đạt toàn bộ, gồm định dạng, Clippy, kiểm thử workspace, SSR và WASM. Tổng số lượt qua các cấu hình là 828 đạt, 0 lỗi và 11 bỏ qua, gồm 71/71 kiểm thử grounding. Bộ 14 tình huống có 8 nháp phải chặn và 6 nháp phải cho qua. Tất cả đều cho kết quả mong đợi.

Trước bản sửa, kiểm thử tái hiện việc duyệt nhầm ở cả hai đường xử lý và việc bỏ sót dữ kiện. Ca bổ sung tái hiện lỗi mất phần cuối khi nguồn diễn đạt khác câu hỏi. Bộ [14 tình huống tổng hợp](../../fixtures/grounding/agentic/evidence-scope.json) có cả ca phải từ chối và phải chấp nhận. [Kiểm thử tích hợp](../../crates/notebook/tests/grounding/agentic.rs) kiểm tra đoạn trích thật, quyền từ chối của Reviewer, giới hạn lượt đọc, nguồn được phép và câu không có bằng chứng. Kiểm thử đồ thị kiểm tra phạm vi ở mọi lượt đọc.

**Phân tích lại log cũ.** Lượt QASPER dev 600–799 ban đầu có 185/200 câu chấm được, 131 câu trả lời và 54 lượt từ chối. Áp dụng riêng điều kiện khẳng định mới lên từng câu trả lời đã bỏ mã dẫn cùng các đoạn trích của nó. Hai câu bị chặn là 641 và 673. Không suy ra 129 câu còn lại đều đúng.

**Mô phỏng cửa sổ đọc.** Với sáu câu bị từ chối ngay lúc đọc và có đoạn chuẩn trong top 10 nhưng ngoài cửa sổ, dùng lại thứ tự đoạn từ log, khớp vị trí ký tự với văn bản QASPER và xác minh các đoạn trích đã hiện. Dùng hàm chọn lại trên các đoạn đã xếp hạng, sau đó mới so khớp nhãn. Đây là phép đo cục bộ với tập ứng viên giới hạn. Khi chạy đủ bài, các đoạn ngoài top 10 cũng có thể cạnh tranh và model có thể thu nhỏ cửa sổ.

| Offset | Số đoạn trích cũ | Đoạn trích mới | Có giao với đoạn chuẩn |
| ---: | ---: | ---: | --- |
| 644 | 32 | 9 | Có |
| 677 | 32 | 9 | Có |
| 701 | 12 | 20 | Có |
| 766 | 32 | 20 | Có |
| 767 | 32 | 6 | Có |
| 798 | 12 | 20 | Có |

## Chạy thật trên bốn ca đã biết

Dùng riêng từng offset với `--chat --free-nvidia --keyword --limit 1 --timeout 180`, dữ liệu QASPER dev công khai, NVIDIA Super, không ảnh. Cả bốn lượt dùng cùng bản build. Không có timeout, lỗi dịch vụ hay lỗi ánh xạ.

| Offset | Kết quả ở bản cuối | Thời gian |
| ---: | --- | ---: |
| 641 | Chặn nháp không đủ căn cứ, không trích dẫn. Đáp án chuẩn là No. | 48,86 giây |
| 673 | Chặn nháp không đủ căn cứ, không trích dẫn. Đáp án chuẩn là No. | 33,67 giây |
| 644 | Trả lời Transformer và RNN-Search. Answer F1 66,67 và Evidence F1 100. | 7,17 giây |
| 604 | Đọc hai lần, vẫn từ chối câu hỏi về ROUGE. Ba nhãn hình hoặc bảng nằm ngoài văn bản. | 13,34 giây |

ID câu hỏi trùng lượt cũ nhưng thứ tự truy xuất và cửa sổ đầu đều khác khi chạy riêng. Ở 644 đoạn chuẩn chuyển từ hạng 10 lên 4, Reader trả lời ngay lần đầu. Không thể quy kết kết quả này cho lần tìm lại. Ở bản thử trước khi hoàn thiện, 736 cũng được trả lời đúng ngay lượt đầu, 641 và 673 bị chặn, 604 từ chối sau một lượt. Giữ riêng kết quả từng lần.

## Giới hạn và ưu tiên

- Điều kiện cục bộ chỉ bao phủ một số cách hỏi và trả lời. Từ đồng nghĩa, bản dịch, phủ định phức tạp và quan hệ nằm ở nhiều câu có thể gây bỏ sót hoặc từ chối nhầm. Cần bộ kiểm tra mới có cả ví dụ phản chứng và ví dụ đúng.
- Lượt đọc thêm có thể tăng độ trễ và tiêu hao hạn mức miễn phí. Theo dõi tỷ lệ từ chối, timeout, lần gọi và thời gian riêng cho nhóm tìm lại khi chạy đủ 200 câu. Tránh gộp các lần chạy đơn vào điểm lượt cũ.
- Đánh giá tiếp bằng cùng chỉ mục, thứ tự câu hỏi, model và chính sách thời gian. Đo riêng đọc bảng và tình trạng dịch vụ vector. Không suy rộng kết quả sang tài liệu riêng hoặc PDF thật.
