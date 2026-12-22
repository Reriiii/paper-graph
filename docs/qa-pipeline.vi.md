# Thiết kế pipeline hỏi đáp dựa trên bằng chứng

Đề xuất ngày 22/12/2026 cho chat tương tác, đối chiếu với v0.3.0 (`2407061`). Kế hoạch thử nghiệm dựa trên [quyết định kiến trúc 001](qa-architecture.md). [Báo cáo triển khai 038](../specs/038-verify-chat-evidence/results.vi.md) ghi rõ phần đã áp dụng, kết quả kiểm chứng và các lỗi còn lại.

Xem [kết quả thực nghiệm trên 5 câu AirQA và 1 câu kiểm soát](../specs/037-qa-pilot/results.vi.md) và giới hạn của từng phép so sánh trước khi chọn cấu hình.

**Ưu tiên** đo chi phí của lần đọc và kiểm tra đầu tiên, sau đó thử giữ đủ quan hệ giữa các ô trong bảng trước khi gửi yêu cầu cho model. Giữ hybrid retrieval, cấu hình Auto và lựa chọn thủ công hiện tại trong phép so sánh đầu. Không cần huấn luyện router, thay vector index hay dựng thêm service để kiểm tra hai giả thuyết này.

## 1. Thời gian đi đâu?

Tính lại từ hai bản ghi Playwright cục bộ `data/eval-035/live.json` (nhóm Auto) và `data/eval-036/results.json` (records). Cùng reader Nemotron 3.5 Super, BGE cho embedding và reranking, 10 passage. Hai mẫu có câu trùng nhau và khác phiên bản nên phân tích riêng. [Báo cáo 036](../specs/036-improve-grounded-answers/results.md) ghi điều kiện chạy và kết quả từng câu.

| Mẫu | Đến Matched | Đọc lần đầu | Kiểm tra ngay sau lần đọc đầu | Các bước tiếp theo | Tổng server |
|---|---:|---:|---:|---:|---:|
| 035, 13 lượt | 69,38 s | 548,10 s | 272,14 s | 199,65 s | 1.089,30 s |
| 036, 3 lượt | 14,80 s | 136,35 s | 99,92 s | 46,40 s | 297,47 s |

Mỗi khoảng kết thúc ở sự kiện tiếp theo hoặc cuối trace, kể cả lúc bị hủy. Nếu reader gọi công cụ trước khi review, mọi bước từ công cụ đó thuộc cột tiếp theo. Khoảng Matched → Reading cộng lại 25 ms và 8 ms. Hai cột đọc và kiểm tra đầu chiếm **75,3%** và **79,4%** tổng thời gian server. Đây là thời gian chờ quan sát được, có thể gồm truyền mạng, hàng đợi, retry HTTP, sinh token và xử lý nội bộ. Chưa có số đo tách riêng thời gian suy luận.

| Ca 036 | Truy xuất | Đọc | Kiểm tra | Sửa và kiểm tra lại | Trình duyệt |
|---|---:|---:|---:|---:|---:|
| 053401, MAE nhỏ nhất | 5,1 s | 10,0 s | 23,4 s | — | 45,7 s, trả lời đúng |
| 08bd3a, danh sách baseline và phương pháp đứng đầu | 5,6 s | 105,1 s | ≥31,6 s đã chờ | — | 150,0 s, hủy khi đang kiểm tra |
| neg2, hỏi số liệu GPT-4 không có trong bảng | 4,1 s | 21,2 s | 44,9 s | 46,4 s | 120,3 s, bác bỏ tiền đề sai |

Ba lượt có thêm tổng cộng 18,55 s ngoài trace server. [API chat](../crates/web/src/api/ask.rs#L108) có bước chọn và kiểm tra model trước khi hỏi. Chưa thể quy hết chênh lệch cho bước này. Mốc 150 s do trình duyệt thử nghiệm đặt, còn [AskService](../crates/notebook/src/ask.rs#L568) đặt 300 s cho agent tương tác. Cắt mọi vòng lặp vẫn để nguyên đường đi của ca hết giờ 036. Ca neg2 cho thấy cần đo cả giá trị của một lần sửa.

## 2. Ca kiểm chứng thiết kế

**08bd3a.** Đối chiếu bản trích xuất cục bộ của bài [Peng và cộng sự, ACL 2024, trang PDF 4 và 6](https://aclanthology.org/2024.acl-long.492.pdf#page=6) với bản gốc. Mục Baselines nêu năm phương pháp. Trong Bảng 2, TopK + MDL có trung bình 76,7 cao nhất trong nhóm này. Hàng Ours đạt 77,9 nhưng thuộc phương pháp đề xuất. Lấy số lớn nhất toàn bảng sẽ trả lời sai.

Ở bản trích xuất, trang 6 có caption Bảng 2 tại khối 3, tiêu đề Average ở khối 12, năm dòng baseline ở khối 18. Xen giữa có số liệu dịch máy của bảng khác. Các vị trí này đánh số từ 1 trong bản lưu, chỉ phục vụ chẩn đoán. [Bộ chọn caption](../crates/notebook/src/agent/evidence.rs#L89) ưu tiên caption cùng tối đa một trích đoạn mỗi phía. Mỗi trích đoạn dài tối đa 300 ký tự và [agent](../crates/notebook/src/agent.rs#L313) giữ tối đa 32 trích đoạn mỗi lượt. Không có bản ghi đủ để kết luận chính xác các ô nào đã đến reader.

Phép thử cần giữ đồng thời danh sách phương pháp ở trang 4, tiêu đề, năm dòng và hàng dễ gây nhầm ở trang 6. Chỉ xếp hạng sau khi xác nhận cột, tập phương pháp và chiều so sánh. Nếu cấu trúc đã mất, trả phần danh sách có dẫn nguồn khi giao diện cho phép, ghi rõ chưa xác nhận được thứ hạng. Đầu ra benchmark yêu cầu đủ hai phần vẫn tính thiếu.

**03e450.** Bản 035 dẫn đúng đoạn nhưng tính train/tổng, trong khi nhãn dùng train/test. Với 268 mẫu train trong 606 mẫu, hai cách tính là 0,44 và 0,79 nếu phần còn lại đều là test. Phải xác minh cách chia tập và ghi rõ mẫu số. Khi câu hỏi mơ hồ, trình bày hai cách có nhãn nếu đủ dữ liệu hoặc hỏi lại. Không suy mẫu số từ đáp án benchmark.

**Kiểm tra trên dữ liệu cũ.** [Thử nghiệm OCR và vision 018](../specs/018-ocr-throughput/full-benchmark.md) tìm thấy ít nhất một trang gán nhãn ở 643/844 câu, nhưng chỉ 134/844 câu trích được một trang gán nhãn. Tìm đúng trang chưa chứng minh nhìn thấy đủ dữ liệu. Đây là cấu hình cũ, không dùng các tỷ lệ này làm điểm v0.3.0.

## 3. Những gì có thể áp dụng từ paper và mã nguồn

| Nguồn đã đọc | Quyết định cho Paper Graph |
|---|---|
| [Adaptive-RAG, NAACL 2024](https://aclanthology.org/2024.naacl-long.389/) phân tuyến theo độ phức tạp. [Mã đánh giá](https://github.com/starsuzi/Adaptive-RAG/blob/0c88670af8707667eb5c1163151bb5ce61b14acb/classifier/postprocess/postprocess_utils.py#L28-L42) chọn giữa các kết quả tính sẵn. | Phân tuyến theo bằng chứng thực sự có sau truy xuất. Bỏ nhánh trả lời từ trí nhớ. Không suy tốc độ triển khai từ mã chấm điểm. |
| [EfficientRAG, EMNLP 2024](https://aclanthology.org/2024.emnlp-main.199/) dùng các thành phần đã huấn luyện để tìm tiếp và lọc dữ liệu qua nhiều bước. | Thử tìm cục bộ một lần theo trường còn thiếu. Đo chi phí bỏ sót ở câu nhiều bước trước khi cân nhắc huấn luyện. |
| [PaperQA2](https://arxiv.org/abs/2409.13740) nghiên cứu tổng hợp tài liệu khoa học. [PaperQA hiện hành](https://github.com/Future-House/paper-qa/blob/c692d0dfeac4a0296599f7fe21a253a58b7ac12a/src/paperqa/docs.py#L521-L567) tách số đoạn lấy về và tùy chọn tóm tắt. [Lost in the Middle](https://aclanthology.org/2024.tacl-1.9/) cho thấy vị trí bằng chứng có thể ảnh hưởng kết quả. | Tách số ứng viên khỏi ngân sách đọc. Thử xếp các bằng chứng cùng quan hệ cạnh nhau, dùng nguyên văn. Tránh thêm một lượt tóm tắt cho từng đoạn. |
| [TAT-QA](https://aclanthology.org/2021.acl-long.254/) và [TAGOP](https://github.com/NExTplusplus/TAT-QA/blob/870accc41953dcde885aabeb963d94aabdc0fbc3/tag_op/tagop/modeling_tagop.py#L625-L680) tách chọn số và thực hiện phép toán. [TRACE](https://aclanthology.org/2026.emnlp-main.2594/) xét quan hệ giữa bảng và văn bản khi cần đủ tập dữ liệu. | Ràng buộc từng toán hạng với hàng, cột và đơn vị rồi tính trong Rust. Chỉ dựng quan hệ cho lượt hỏi hiện tại. Không cho model thực thi SQL. |
| [Sufficient Context, ICLR 2025](https://research.google/pubs/sufficient-context-a-new-lens-on-retrieval-augmented-generation-systems-2/) phân biệt thiếu thông tin và dùng sai thông tin. [ALCE](https://aclanthology.org/2023.emnlp-main.398/) kiểm tra hỗ trợ từ cả cụm nguồn và [đóng góp của từng nguồn](https://github.com/princeton-nlp/ALCE/blob/246c476a4edfc564266b7346b6e29ef4861ae937/eval.py#L350-L415). | Chấm riêng đủ bằng chứng, đúng đáp án, đủ trích dẫn và từng trích dẫn có ích. Dùng người đánh giá mù khi có tranh chấp. Không thêm một giám khảo LLM vào mọi lượt chat. |
| [ColPali](https://arxiv.org/abs/2407.01449) và [MaxSim](https://github.com/illuin-tech/colpali/blob/97487f8871ff4d5d2284411fe61bdcd2cfe99894/colpali_engine/utils/processing_utils.py#L134-L159) dùng nhiều vector cho mỗi trang ảnh. | Chỉ thử chỉ mục ảnh nếu lỗi tìm sai trang còn đáng kể. Với trang đã đúng nhưng mất quan hệ hàng cột, thử đọc vùng bảng trước. |

Các liên kết mã nguồn cố định theo commit. Các dự án ngoài cung cấp cách thiết kế và đối chứng. Kết quả trong paper chưa dự báo được mức tăng trên Paper Graph.

## 4. Luồng đề xuất trong một lượt

```mermaid
flowchart TD
    Q[AskService giữ phạm vi, phiên bản nguồn và ngân sách] --> R[Tách yêu cầu từng phần]
    R --> H[Hybrid search và xếp hạng theo cấu hình]
    H --> B[Gom đoạn gốc, tiêu đề, ô và phản chứng]
    B --> D{Rust xác minh đầy đủ được?}
    D -->|Có| V[Kiểm tra từng kết luận và tính toán]
    D -->|Cần diễn giải| L[Reader chọn bằng chứng và đề xuất]
    L --> V
    D -->|Thiếu dữ liệu| G{Còn một lần bổ sung hữu ích?}
    V -->|Cần kiểm tra ngữ nghĩa| J[Reviewer]
    V -->|Đã chứng minh| F[Kiểm tra lại nguồn trong giao dịch]
    V -->|Thiếu| G
    J -->|Đạt| F
    J -->|Chỉ rõ chỗ thiếu| G
    G -->|Có, tiêu lượt bổ sung| B
    G -->|Không| A[Giữ phần đã xác minh hoặc từ chối]
    A --> F
    F -->|Nguồn còn hợp lệ| O[Hiển thị và lưu cùng một kết quả]
```

1. **Giữ phạm vi.** [AskService](../crates/notebook/src/ask.rs#L568) sở hữu ngân sách, hủy và snapshot. Câu hỏi tiếp nối chỉ kế thừa thực thể được phép, xác minh lại nguồn. Tách cục bộ các yêu cầu rõ ràng như tra cứu, so sánh, danh sách, giải thích. Câu mơ hồ đi qua reader. Không thêm lượt phân loại LLM.
2. **Tìm và gom.** Dùng [Retriever](../crates/search/src/hybrid.rs) và model đã chọn. Bảo toàn ứng viên cho từng vế và từng bài khi so sánh. Gom theo tài liệu, phiên bản và định danh bảng hoặc mục. Đưa nhãn, đơn vị, hàng, số và ngoại lệ vào cùng nhóm. Khử trùng theo vị trí gốc. Khi thiếu chỗ, loại nhóm ít liên quan trước, ghi rõ phần bị thiếu. Giữ giới hạn hiện tại, kiểm tra cả số token theo provider. Không cắt mất nhãn rồi giữ số.
3. **Xác minh theo loại câu.** Với bảng, cần xác định thực thể, dataset, split, đơn vị, chiều so sánh và các dòng hợp lệ, kể cả đồng hạng. Với câu hỏi phủ định, cực trị hoặc liệt kê hết, cần kiểm tra đủ biên và toàn bộ tập liên quan. [ordered_body](../crates/search/src/hybrid.rs#L170) có giới hạn 512 passage và 512 KiB mỗi bài. Quá giới hạn hoặc mất trang thì đánh dấu thiếu. Với tổng hợp, giữ dẫn chứng của từng nhận định, nêu mâu thuẫn, không so sánh hai thí nghiệm khác điều kiện như tương đương.
4. **Đọc hình khi cần.** Ưu tiên văn bản gốc, dùng OCR đã cấu hình khi thiếu chữ. Khi mất bố cục, chỉ dùng vùng ảnh gốc đã xác định, có quyền và có bộ đọc tương thích. [Server](../crates/web/src/server.rs#L85) hiện gắn bộ kiểm tra ảnh cho chế độ local. Tên model có VL không bảo đảm luồng chat đã gửi ảnh. Không tự chuyển ảnh lên cloud. Nếu không thể xác minh vùng, nêu giới hạn cụ thể.
5. **Công bố.** Dữ liệu nguồn và đầu ra của model đều không đáng tin cậy. Chỉ chấp nhận ID đã cấp, kiểm tra đoạn gốc, phạm vi, phiên bản và trang hoặc vùng ảnh. Dùng [giao dịch lưu hội thoại](../crates/store/src/conversations.rs) để kiểm tra lại trước khi phát câu trả lời. Khi nguồn thay đổi, dừng kết quả phụ thuộc vào nguồn đó. UI chỉ phát trạng thái tiến độ trước khi kiểm tra xong.

### Ngân sách gọi model

Số dưới đây là trần thử nghiệm cho **lượt sinh nội dung** trên toàn câu hỏi, gồm cả đọc ảnh nếu có. Theo dõi riêng embedding, reranking, probe, retry HTTP và chi phí. Mọi bước dùng chung thời hạn. Chỉ khởi chạy bước mới nếu còn ngân sách cho cả kiểm tra và lưu kết quả.

| Trường hợp | Lượt sinh | Điều kiện |
|---|---:|---|
| Tra cứu hoặc phép tính có thể chứng minh bằng Rust | 0 | Chỉ áp dụng cho toán tử đã kiểm thử, cách hiểu duy nhất, đầy đủ bằng chứng. Dùng mẫu kết quả kèm nguồn. |
| Reader chỉ chọn ID hoặc toán hạng | 1 | Rust tự xác nhận được cả cách hiểu, quan hệ và kết quả. Chạy song song với kiểm tra cũ trên dữ liệu thử trước khi cho phép bỏ reviewer. |
| Giải thích, tổng hợp, kết luận có diễn giải | 2 | Reader và reviewer. Reviewer nhận câu hỏi, từng nhận định, bằng chứng liên quan cùng ngoại lệ và phản chứng. Giữ toàn bộ ngữ cảnh khi kiểm tra từ chối hoặc tính đầy đủ. |
| Reader báo thiếu trước review | Tối đa 3 | Đọc, bổ sung dữ liệu cục bộ, đọc lại, kiểm tra. |
| Reviewer chỉ ra một lỗi có thể sửa | Tối đa 4 | Đọc, kiểm tra, sửa có mục tiêu, kiểm tra lại. Không thêm lượt tổng hợp cuối. |

[Agent hiện tại](../crates/notebook/src/agent.rs#L328) đặt lại bộ đếm khi thấy bằng chứng mới và có nhánh tổng hợp sau khi kẹt. Đề xuất thay bằng **một lần bổ sung chung** cho mọi vế. Yêu cầu nêu trường thiếu hoặc ràng buộc bị vi phạm. Chỉ thử lại khi có thêm bằng chứng hoặc thu hẹp được lựa chọn hợp lệ. Giữ ID đã xác nhận. Dừng khi lặp trạng thái, mâu thuẫn không giải được hoặc hết ngân sách. Không dùng lỗi mạng làm lý do chạy lại cả lượt với provider khác. Tách lỗi vận hành khỏi từ chối do thiếu bằng chứng.

## 5. Kế hoạch thử nghiệm theo thứ tự

**M0 · Đo trước khi đổi.** Từ [web](../crates/web/src/api/ask.rs), [agent](../crates/notebook/src/agent.rs) và [NVIDIA client](../crates/llm/src/nvidia.rs#L378), nối các mốc bằng ID tạm của lượt và lần gọi. Ghi thời gian chọn model, truy xuất từ khóa, embedding, xếp hạng, gom nguồn, từng lần đọc và review, retry, hủy và lưu. Ghi model thực dùng, số token nếu có, kích thước từng gói, lý do kết thúc, số phần đủ bằng chứng. Không lưu prompt, suy luận nội bộ, nội dung tài liệu hay khóa. Chỉ ghi ID chứng cứ chi tiết trên bộ công khai cô lập. Client hiện gom phản hồi hoàn chỉnh. Để trống thời gian đến token đầu khi không quan sát được token, không dùng thời điểm hiện chữ trên UI thay thế.

**M1 · Chi phí kiểm tra.** Trên các đề xuất cố định từ dữ liệu công khai, so sánh riêng reviewer Super với `reasoning_effort=low` và `none` theo [API NVIDIA](https://build.nvidia.com/nvidia/nemotron-3.5-super-vl-120b-a12b/apireference). Kiểm tra endpoint thực sự hỗ trợ cùng JSON schema. Giữ nguyên prompt, model, bằng chứng và trần 8.192 token. Đây là giới hạn, chưa biết lượng token sinh thực tế. Đưa cả đề xuất sai và thiếu nguồn vào phép thử. Theo dõi chấp nhận sai, từ chối sai, JSON lỗi, cắt đầu ra và thời gian. Thử riêng reader trên ca đọc lâu, rồi mới thử hạ trần đầu ra theo vai trò. Không thay đồng thời hai vai trò.

**M2 · Chất lượng bằng chứng.** Giữ cùng reader và reviewer, so sánh ba đầu vào trên cùng câu hỏi.

- A dùng cách ghép hiện tại.
- B dùng cùng ứng viên với A, ghép theo nhãn, dòng, đơn vị và phản chứng trong cùng ngân sách. Thử mở rộng vùng lân cận trong phép đo riêng.
- C dùng bằng chứng tối thiểu do người đánh dấu, bỏ đáp án và nhãn chấm khỏi prompt. Chỉ dùng để chẩn đoán ngoại tuyến.

Nếu dữ kiện vắng trong ứng viên A, đo lại truy xuất. Nếu có trong ứng viên nhưng mất khi ghép, sửa đóng gói. Nếu C vẫn sai, kiểm tra cách hiểu câu hỏi, phép tính và quyết định của reviewer. Đối chiếu từng giai đoạn với nhãn thủ công. Không suy nguyên nhân từ một lần đổi đầu ra.

**M3 · Giới hạn vòng lặp.** So sánh chính sách hiện tại với một lần bổ sung trên cùng cấu hình tốt nhất từ M1–M2. Đếm số câu từ sai thành đúng và ngược lại, số lượt model, thời gian, chi phí và số câu hết giờ. Sau đó mới thử lược reviewer trên thao tác xác minh được bằng [verified_lookup](../crates/notebook/src/verified.rs) và [count_difference](../crates/notebook/src/count_difference.rs). Giữ nguyên đường xử lý câu mở cho đến khi có đối chứng riêng.

**Cỡ mẫu và quyết định.** Bắt đầu với 6 ca hồi quy gồm 053401, 08bd3a, neg2, 03e450, 045fd6 và 08a9f1. Chạy qua Playwright trên workspace công khai cô lập, cố định model, chỉ mục, deadline và cache. Đảo thứ tự A/B, lặp hai cặp mỗi ca cho một thay đổi, tối đa 24 lượt cho phép so sánh đầu cuối đầu tiên. Dừng khi vượt hạn mức. Không chạy toàn bộ AirQA để sàng lọc cấu hình.

Trước phát hành, khóa cấu hình và tập giữ kín theo PDF hoặc nhóm bài có liên hệ. Bổ sung câu hỏi tiếng Việt, nhiều bài, câu tiếp nối, tài liệu thiếu trang và nguồn thay đổi giữa lượt. Đo tỷ lệ **trả lời đúng, đủ dẫn chứng trong hạn** trên tổng số câu trả lời được. Tách tỷ lệ chấp nhận sai tiền đề, từ chối nhầm, đủ chứng cứ sau gom, chất lượng citation, chi phí và tỷ lệ hủy. Báo p50/p95 khi đủ mẫu, công bố cả lượt bị cắt ở deadline. Không dùng sáu ca đã xem để tuyên bố chất lượng sản phẩm hay so sánh với NotebookLM.

Áp dụng [điều kiện phát hành của quyết định 001](qa-architecture.md#migration-and-release-checks), gồm khoảng tin cậy ghép cặp theo nhóm tài liệu, kiểm tra phạm vi và citation còn hiệu lực. Chọn đường xử lý theo nhóm câu trước khi chạy. Giữ v0.3.0 cho nhóm chưa đủ bằng chứng cải thiện, không gửi lại câu hỏi khi một lượt đang chạy bị lỗi.
