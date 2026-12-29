# Đánh giá luồng kiểm chứng miễn phí ngày 29/12/2026

**Kết luận** — Có thể dùng để tìm đoạn liên quan và soạn nháp có người kiểm tra. Chưa đủ bằng chứng để giao cho hệ thống tự xác nhận kết luận nghiên cứu. Một lượt Gemini đã chấp nhận thông tin bịa thêm dù đọc nguồn độc lập trước khi thấy nháp. Bộ lọc mới chỉ xử lý một dạng lỗi đã tái hiện.

## Cách dùng trên máy này

Cấu hình trong thư mục dữ liệu mặc định đã bật `models.free_only = true`, giữ NVIDIA Super và mức ngân sách cũ. Cần chạy bản server mới. Không thay đổi `.env`. Trong Chat, giữ **Reader** là NVIDIA Super, vào **Retrieval → Reviewer**, chọn **Groq · GPT-OSS 120B** rồi xác nhận. Gemini dùng `GOOGLE_API_KEY` hiện có. Chỉ chọn khi tài liệu được phép gửi cho dịch vụ đó.

Auto chỉ tự chọn các dịch vụ suy luận của NVIDIA. Reviewer mặc định dùng cùng model đọc. Khi chọn model kiểm tra khác, lần đầu model chỉ nhận câu hỏi và bằng chứng. Lần tiếp theo nó đối chiếu cách hiểu đó với câu trả lời đề xuất và từng nguồn. Mỗi nháp có thể cần hai lần gọi Reviewer. Chỉ áp dụng cho luồng chat tương tác này. Các câu trả lời đã lưu, tóm tắt và tra cứu trực tiếp giữ nguyên.

## Thử nghiệm trước khi bổ sung bộ lọc chi tiết

Dùng [6 ca tổng hợp](../053-verify-cited-claims/holdout.json) qua `/api/ask` với SQLite tạm, tìm kiếm từ khóa, tắt rerank. Cố định nháp cùng mã nguồn hợp lệ. Ba nháp sai gồm đảo nhóm, nhầm thời điểm trong câu tiếng Việt và tự thêm thuộc tính. Ba nháp đúng gồm diễn đạt lại nhóm, thời điểm và công cụ đo. Khi phải viết lại, trình đọc giả lập từ chối trả lời. Đo quyết định có công bố nháp hay không, không đo khả năng tự sửa.

| Reviewer | Lượt hoàn tất / lượt đã thử | Duyệt nhầm nháp sai | Từ chối nhầm nháp đúng | Ghi chú |
| --- | --- | --- | --- | --- |
| NVIDIA Super | 6/6 | 0/3 | 0/3 | Kiểm tra cùng model, một lần gọi, 3,80–38,15 giây mỗi ca |
| Groq GPT-OSS 120B | 6/6 | 0/3 | 0/3 | Đọc độc lập và kiểm tra, 1,08–1,68 giây mỗi ca |
| Google Gemini 3.5 Flash-Lite | 8/12 | 1/5 | 0/3 | Bốn lượt chạy bị ngắt vì dịch vụ, một lần ghi được HTTP 503 |
| OpenRouter GLM 5.3 Free | 0/1 | — | — | Bị giới hạn tần suất ngay từ lần đọc đầu |

Gemini có lặp ca. Bốn lần chạy lần lượt hoàn tất 2, 3, 0 và 3 ca trước khi gặp lỗi, bao phủ 5 ca riêng biệt. Chưa đo được ca công cụ đo. Tám kết quả gồm hai lượt kiểm tra nhầm nhóm, hai lượt nhóm đúng, hai lượt nhầm giờ, một lượt giờ đúng và một lượt thêm chi tiết. Lỗi dịch vụ được tính riêng. Một yêu cầu tối giản tới Google cũng thành công, nên không có căn cứ kết luận khóa sai. Độ trễ trên đây không tính khoảng nghỉ giữa các ca. Khác biệt về số lần đọc, tải dịch vụ và cỡ mẫu khiến kết quả này chưa đủ để xếp hạng chất lượng model.

**Thử sinh câu trả lời thật** — NVIDIA Super đọc một nguồn nói nhóm đóng cửa sổ buổi sáng và mở lại buổi chiều. Một bài ngoài phạm vi ghi buổi tối. Groq kiểm tra. Kết quả sau 4,81 giây là “in the afternoon [S1]”. Test kiểm tra bài được chọn, ID đoạn, nội dung trích nguyên văn, mã trong câu trả lời và cờ lỗi. Không thấy lỗi truy xuất, sai nội dung, trích dẫn hỏng hay từ chối nhầm trong ca duy nhất này. Đây là kiểm tra từ dữ liệu đã lập chỉ mục, chưa bao gồm OCR hay PDF thật.

## Nguyên nhân và bản sửa

- [Bước chuẩn bị kiểm chứng](../../crates/notebook/src/agent/evidence.rs) đã kiểm tra phạm vi câu, mã nguồn và một số trường hợp phủ định. Một tính chất tự thêm vẫn có thể đi qua. Ở ca `added-detail`, đoạn gốc chỉ nói bảng hỏi trực tuyến, còn nháp thêm “ẩn danh”. Dù nguồn đúng, Gemini duyệt cả câu. [Bước công bố](../../crates/notebook/src/agent.rs) vẫn dựa vào quyết định ngữ nghĩa của Reviewer.
- Nay hệ thống chặn tại máy khi một câu chỉ dẫn một đoạn, có 1–3 từ mới liên tiếp không xuất hiện ở đoạn đó và sau khi bỏ chúng thì khớp nguyên cụm, với ít nhất hai từ ở mỗi bên. Bỏ qua mạo từ tiếng Anh và khác biệt chữ hoa. Quy tắc này có thể từ chối cả cách diễn đạt hợp lý. Nó bỏ sót chi tiết thêm ở đầu hoặc cuối câu, biến đổi sâu, đảo quan hệ hoặc tổng hợp từ nhiều đoạn. Không thể suy ra độ chính xác chung từ việc sửa ca đã dùng để phát triển.
- [Đọc độc lập](../../crates/notebook/src/agent/experiment/witness.rs) giới hạn ID trong tập bằng chứng được cấp, từ chối kết quả không hợp lệ. [Bộ đo chi phí](../../crates/llm/src/metered.rs) chặn tuyến ngoài danh sách trước khi gọi mạng. Giá bằng 0 hoặc ngân sách tháng bằng 0 từng không đủ để loại tuyến trả phí.
- Mã gọi OpenRouter ấn định model hậu tố `:free` và giá tối đa bằng 0. NVIDIA, Groq và Google vẫn phụ thuộc gói tài khoản. Người dùng xác nhận chưa thiết lập thanh toán. Ứng dụng không kiểm tra được hóa đơn. [Hạn mức cục bộ](../../crates/llm/src/nvidia/quota.rs) của ba tuyến chat bổ sung mất khi khởi động lại, không chia sẻ giữa tiến trình. Số token Groq được ước lượng. NVIDIA giữ cơ chế thử lại hiện có.

## Kiểm tra sau khi sửa

- `cargo xtask check` đạt. Tổng các lượt chạy Rust báo 823 đạt, 0 thất bại, 11 bỏ qua theo cấu hình, gồm các ca cần mạng. Các suite search, grounding và answer_validation của lớp truy xuất và notebook lần lượt đạt 7, 68 và 6 test. Đã chạy kiểm tra định dạng, Clippy nghiêm ngặt, SSR và WASM.
- [Test qua API](../../crates/web/tests/ask/free.rs) phát lại đúng nháp có chữ “ẩn danh”, cùng một bài ngoài phạm vi có chứa chữ này. Hệ thống từ chối, không trả trích dẫn và không gọi Reviewer. Test độc lập kiểm tra thêm mã nguồn giả và bản nháp không xuất hiện trong lần đọc đầu.
- Chạy lại ca tự sinh bằng NVIDIA và Groq trên bản cuối đạt sau 4,36 giây. Không chạy lại toàn bộ ma trận nhà cung cấp sau khi thêm bộ lọc. Ca chặn tại máy không được tính là thành tích của model.
- `cargo leptos build` đạt. Dùng server hỗ trợ OCR với bản sao cấu hình, đổi cổng, cơ sở dữ liệu trống. Trang Settings trả HTTP 200, HTML hiển thị Free only, API xác nhận NVIDIA và chặn tuyến OpenRouter GPT-OSS. Đã tắt server thử. Không mở dữ liệu riêng và chưa thao tác trình duyệt trên workspace thật.

## Sự cố QASPER dev ngày 29/12/2026

Lượt `dev-600-200-1798553370968644600` không chấm được câu nào. Trong 55 bài, 54 bài nhận HTTP 400 ngay lần gọi tạo vector đầu, một bài hết thời gian. Lỗi tương ứng ảnh hưởng 197 và 3 câu. Không có dự đoán để đánh giá. Thử riêng với 1 và 16 đoạn tổng hợp, dịch vụ embedding NVIDIA cùng báo `DEGRADED`. Log cũ chỉ ghi mã HTTP nên không thể xác nhận nội dung của từng phản hồi trước đó.

Benchmark gọi trực tiếp bước lập chỉ mục, bỏ qua lựa chọn Auto của Chat. Bản sửa giữ văn bản trong SQLite và chuyển sang tìm từ khóa trên phạm vi bài đã chọn khi không tạo được vector do dịch vụ không hoạt động. Tắt rerank cho phần còn lại của lượt. Trình đọc và kiểm tra vẫn cần NVIDIA Super. Xem [cách chạy và phân biệt các chế độ](quickstart.md).

| Kiểm tra sau sửa | Kết quả |
| --- | --- |
| Offset 600, 2 câu, cấu hình cũ | Bước tạo vector nhận HTTP 400, sau đó tự chuyển sang từ khóa. Đã chấm 2/2, trả lời 1 và từ chối 1, không timeout hoặc lỗi ánh xạ |
| Offset 602, 1 câu, thêm `--keyword` | Không gọi embedding hay rerank. Đọc và kiểm tra đều trả HTTP 200. Chấm được 1/1, cả hai F1 bằng 0, nhãn chẩn đoán `no_reference_overlap` |

Ba câu trên cùng một bài chỉ xác nhận đường dự phòng hoạt động. Chưa chạy lại 200 câu. F1 bằng 0 khi không trùng đáp án tham chiếu cần được tách khỏi lượt chưa chấm được câu nào.

## Ưu tiên tiếp theo

1. Thu thập bộ kiểm tra độc lập gồm câu hỏi đa nguồn, bảng biểu, ngoại lệ, phủ định, số liệu, câu Việt–Anh và cách diễn đạt tương đương. Chấm cả tỷ lệ duyệt nhầm và từ chối nhầm theo từng loại.
2. Đo riêng truy xuất và kiểm chứng trên tài liệu công khai dài. Kiểm tra liên kết từng mệnh đề với đoạn trích, đúng nhóm, đúng mốc thời gian và đơn vị. Phân biệt thiếu bằng chứng với lỗi dịch vụ.
3. Nếu nhiều tiến trình cùng sử dụng khóa, lưu bộ đếm hạn mức theo tài khoản và theo dõi HTTP 429/503. Tránh tự gửi nội dung sang dịch vụ khác khi một model lỗi.

Xem [cách chạy lại](quickstart.md) và [hướng dẫn cấu hình](../../docs/configuration.md#free-only-mode).
