# Bảng và hình trong Paper Graph đang mất thông tin ở đâu?

Phân tích ngày 22/12/2026, mã ứng dụng [040](../specs/040-route-chat-evidence/results.vi.md) tại `53485e4`. [Sơ đồ luồng hiện tại](qa-architecture.md).

**Ưu tiên khôi phục quan hệ giữa chữ, số và vị trí trên trang trước khi thay model.** Có thể lấy lại hàng bảng và các điểm của một biểu đồ đường từ hai PDF công khai đã lỗi. Tốc độ sinh là vấn đề riêng. Không có dữ liệu chứng minh mất bố cục gây ra timeout.

## 1. Những gì đo được

Đọc dữ liệu cục bộ của 040, đối chiếu bản trích xuất với PDF gốc và log. Workspace có 19 ID bài, 18 tệp văn bản trích xuất, thiếu ID 2. Không gửi lại câu hỏi hoặc PDF cho dịch vụ bên ngoài. Hai ca AirQA dưới đây đã biết đáp án, từ nay chỉ dùng để chẩn đoán và hồi quy.

| Dữ liệu đã lưu | Bài | Trang | Chú thích bảng | Chú thích hình | TableRow | ChartSeries |
|---|---:|---:|---:|---:|---:|---:|
| Kế thừa từ 039 | 15 | 282 | 91 | 109 | 0 | 0 |
| Nhập mới ở 040 | 3 | 66 | 35 | 34 | 0 | 0 |
| Tổng | 18 | 348 | 126 | 143 | 0 | 0 |

Đếm trường `kind` trong các khối của `data/eval-040/extracted`. Có 84 trang mang chú thích bảng, 30 trang có trên một chú thích bảng. Có 99 trang mang chú thích hình. Không có khối `OcrRegion`. Có 379 khối `ImageRegion`, trong đó có cả con trỏ đến trang PDF. [Bộ trích xuất](../crates/extract/src/pdf.rs#L556) tạo một con trỏ cho mỗi trang còn ngân sách. Số này không đo số hình được nhận dạng. Số chú thích cũng không phải số bảng hoặc hình thật được gán nhãn thủ công. Không thể suy ra recall từ các số đếm này.

15 bản cũ chưa được nhập lại bằng 040. Số đếm mô tả dữ liệu mà hệ thống có sẵn. Hệ thống vẫn có thể đọc một số hàng phẳng bằng [phép so sánh cục bộ](../crates/notebook/src/agent/comparison.rs#L262) hoặc từ văn bản. Đây là lý do 053401 vẫn đúng trong 5–8 ms.

| Câu | Bắt đầu Reader | Chờ sau mốc này đến khi trình duyệt hủy | Reviewer |
|---|---:|---:|---|
| b91a8c, bảng | 4,919 s | 145,093 s | Chưa gọi |
| ba924c, biểu đồ | 9,418 s | 140,594 s | Chưa gọi |
| 08a9f1, sơ đồ đối chứng | 7,687 s | 142,339 s | Chưa gọi |

Thời gian chờ là hiệu gần đúng giữa thời gian đầu cuối của trình duyệt và mốc phía server. Mỗi câu truy xuất được 10 đoạn. Log không giữ danh sách ID hay nội dung prompt. Không thể kết luận đã lấy đúng trang, đủ ô hay Reader đã thấy toàn bộ dữ liệu. [NVIDIA client](../crates/llm/src/nvidia.rs#L96) cấu hình HTTP 220 s, [có nhánh thử lại](../crates/llm/src/nvidia.rs#L350) và [trần 8.192 token](../crates/llm/src/nvidia.rs#L378) cho yêu cầu đang xét. Hạn 150 s thuộc phép đo qua trình duyệt. Chưa quan sát được thời gian xếp hàng, thời gian đến token đầu, số lần thử thực tế hay số token của lượt bị hủy. Không quy nguyên nhân cho việc hết token, vòng lặp hoặc nhà cung cấp.

## 2. Bảng b91a8c cần cả hàng số lẫn định nghĩa nhóm

Bản AirQA của TANGO, trang PDF 4, Table 1. [Bản arXiv, trang 7](https://arxiv.org/pdf/2310.06427#page=7) trình bày cùng kết quả nhưng đảo hàng và cột. Đây cũng là lý do không nên giả định phương pháp luôn nằm ở một chiều cố định.

Câu hỏi yêu cầu chọn phương pháp tốt nhất trên Damped Spring **trong ba baseline đơn tác tử**. Đoạn giải thích trong bài xác định ba thành viên. Bảng cho MSE theo thang 10⁻², càng thấp càng tốt.

| Phương pháp | Giá trị in trong bảng | Thuộc nhóm cần so sánh |
|---|---:|---|
| LatentODE | 3,3419 | Có |
| HODEN | 8,7950 | Có |
| TRS-ODEN | **1,7595** | Có |
| TANGO | 0,5944 | Không |

Nếu chỉ tìm số nhỏ nhất của toàn hàng sẽ chọn nhầm TANGO. Trong bản trích xuất, khối sau chú thích dài 368 ký tự. Sáu tên cột và 24 số đứng trước tên bốn hàng. Hai cột cuối lại nằm cạnh tên hàng. Chuỗi gần nhất với Damped Spring là 0,6171 và 0,9692, cả hai đều thuộc các biến thể khác. Quan hệ đã mất trước khi chia đoạn.

Đối chứng bằng cách đọc trực tiếp tọa độ từ PDF với Poppler `pdftotext -bbox` và so với `-layout`. Trong hệ tọa độ này chữ Damped bắt đầu ở y ≈ 89,75, ba giá trị đều ở y ≈ 89,69. Tâm theo x của ba tiêu đề lần lượt xấp xỉ 180,06, 216,42 và 253,92, lệch dưới 0,01 đơn vị tọa độ so với tâm ba ô số tương ứng. Tên TRS-ODEN còn xuất hiện với chỉ số dưới GNN ở cột kế bên. Phải giữ chỉ số dưới để phân biệt hai cột. Đây là kiểm tra khả năng khôi phục từ PDF gốc, chưa chứng minh kết quả tương tự trên thư viện Rust.

### Ba điểm cần sửa

1. [Trích bảng](../crates/extract/src/pdf/layout.rs#L43) chỉ đưa lưới vào nhánh chung khi cả trang có đúng một chú thích bảng và một lưới đạt yêu cầu. [Kiểm tra hàng](../crates/extract/src/pdf/layout.rs#L225) đòi hỏi header, ô đều và không gộp. [Nhánh bổ sung](../crates/extract/src/pdf/layout.rs#L81) tìm tiêu đề Dataset và một số cột đếm. Bảng TANGO dùng Method và cột tên mô hình. Log cũ không cho biết bộ dò thiếu lưới hay lưới đã bị loại ở điều kiện nào.
2. [Bộ nhận dạng câu so sánh](../crates/notebook/src/agent/comparison.rs#L237) yêu cầu mẫu câu có dataset, with và danh sách lựa chọn. Câu thật dùng “table one” và mô tả nhóm. [Chuẩn hóa nhãn](../crates/domain/src/dto.rs#L268) không chuyển one thành 1. Chỉ sửa cách nhận số bảng vẫn thiếu tập đối tượng.
3. [Gom hàng](../crates/notebook/src/agent/evidence.rs#L99) chỉ nhận dạng văn bản theo định dạng hàng có nhãn. [Cửa sổ quanh chú thích](../crates/notebook/src/agent/evidence.rs#L233) dùng thứ tự đoạn và trang. Hai cơ chế không khôi phục được ô đã mất hoặc tự nối nhận định ở thân bài với đúng ba cột.

**Đề xuất.** Ghép từng caption với vùng bảng bằng vị trí, tách các bảng cạnh nhau, dùng tọa độ từ và đường kẻ để dựng header, ô, chỉ số dưới, đơn vị và ô gộp. Lưu quan hệ với trang, vùng, phiên bản nguồn và chữ gốc. Truy xuất bảng cha khi một hàng khớp. Lấy thêm đoạn định nghĩa nhóm. Chỉ cho Rust xếp hạng sau khi đã xác minh đủ thành viên, hướng tối ưu, thang đo, điều kiện và trường hợp hòa. Nếu còn hai cách gán cột hợp lý thì giữ bằng chứng nhưng không công bố người thắng.

## 3. Biểu đồ ba924c còn đủ điểm trong đồ họa vector

[Figure 2 và Table 2, trang 4 của bài EMNLP](https://aclanthology.org/2024.emnlp-main.811.pdf#page=4) cùng xét thay đổi accuracy khi tác vụ đích là MMLU Abstract Algebra. Hình có bốn ô biểu đồ theo mô hình, bốn màu theo lịch sử tác vụ và bảy độ dài hội thoại. Table 2 chỉ cho số liệu ở L = 6. Table 3 trên cùng trang lại có tác vụ đích khác.

### Kiểm tra độc lập trên PDF

Trang 4 không có ảnh raster nhúng theo `pdfimages -list`. Chuyển riêng trang này sang SVG bằng `pdftocairo` để xem các đường vẽ. Đối chiếu nhãn và màu với trang hiển thị. Phân biệt các đường dữ liệu với đường lưới, dải sai số và mẫu màu ở chú giải. Trên đúng trang này, 16 đường có một điểm mở đầu và sáu đoạn thẳng, tổng cộng 112 điểm. Không dùng tiêu chí bảy điểm làm quy tắc chung cho các tài liệu khác.

Trong hệ tọa độ cục bộ chung của các đường, vạch 0 ở y = 87,282782 và +20 ở y = 118,966928. Đổi sang thang tung độ bằng `20 × (y − 87,282782) / 31,684146`. Ghép điểm cuối mỗi đường với giá trị trung tâm tương ứng trong Table 2. Trên 16 cặp, sai lệch tuyệt đối trung bình **0,0082** và lớn nhất **0,0767** điểm trên trục % thay đổi. Độ lệch này mô tả một hình đã đối chiếu bằng tay, chưa phải sai số của hệ thống.

| Mô hình | Trung bình 28 điểm mỗi ô | Chỉ ba tác vụ lịch sử khác đích, 21 điểm | Chỉ L = 6, bốn số từ Table 2 |
|---|---:|---:|---:|
| GPT-3.5 | −0,28 | −4,76 | −1,64 |
| GPT-4 | −5,89 | −7,60 | −6,01 |
| Llama-7B | **−13,38** | **−16,31** | **−11,52** |
| Mistral-7B | +6,07 | −1,37 | +3,53 |

Câu hỏi không quy định rõ cách tổng hợp “overall”. Ba cách kiểm tra đều cho Llama-7B giảm nhiều nhất, khớp nhãn AirQA. Đây là các trung bình không trọng số do người phân tích chọn, không phải ba chỉ số do tác giả công bố. Không dùng riêng lát cắt L = 6 để khẳng định kết quả cho mọi độ dài. Nếu những cách hiểu hợp lý đổi thứ hạng, ứng dụng cần hỏi rõ hoặc ghi điều kiện.

### Vì sao pipeline hiện tại không đọc các điểm này?

- [OCR](../crates/extract/src/pdf/ocr.rs#L43) dành cho trang có ít hơn [32 ký tự chữ hoặc số](../crates/extract/src/pdf.rs#L29) và cần ảnh nhúng phù hợp. Trang này có nhiều chữ và được vẽ bằng vector. [Bộ đọc biểu đồ](../crates/extract/src/pdf/chart.rs#L55) đi từ vùng OCR và nhận dạng một bố cục cột có hai dãy số, chưa xử lý bốn ô biểu đồ đường.
- [Chunker](../crates/ingest/src/chunk.rs#L124) tách khối hình khỏi văn bản thông thường. [Đường đọc ảnh](../crates/notebook/src/ask.rs#L925) cần bộ xác minh cục bộ. Workspace 040 dùng NVIDIA, không có [cổng vision loopback](../crates/domain/src/settings.rs#L481). [Bộ định tuyến](../crates/notebook/src/visual.rs#L289) kiểm tra giới hạn 260 byte trước khi bỏ chỉ dẫn định dạng. Câu thật dài 340 byte ASCII và cũng không nêu trang hay số hình. Chỉ bật cổng vision sẽ chưa giải quyết ca này.
- [Reader](../crates/notebook/src/agent.rs#L164) gửi JSON ở dạng văn bản tới [NVIDIA](../crates/llm/src/nvidia.rs#L254). Tên model có VL không đảm bảo có pixel trong request. Trích xuất cũ giữ được nhiều nhãn và số nhưng chia tên mô hình, số và tác vụ lịch sử thành những khối khác nhau.

**Đề xuất.** Tìm vùng theo tác vụ đích, tên mô hình và caption, kể cả khi câu hỏi không có số hình. Ưu tiên bảng số liệu đi kèm nếu khớp đủ điều kiện. Với biểu đồ vector, xác định khung từng ô, hệ trục, đơn vị, chú giải, biến đổi tọa độ và vùng cắt. Dùng bảng cùng bài để kiểm tra các điểm trùng nhau. Với ảnh raster hoặc trục không xác định được, chỉ chuyển vùng cần đọc sang VLM đã được cấu hình và cho phép. Giữ độ chính xác phù hợp với độ phân giải, từ chối xếp hạng khi sai số có thể đảo thứ tự.

## 4. Sơ đồ 08a9f1 cần giữ liên kết giữa các khối

Ở trang 7, Figure 3 của Monarch Mixer, nhãn Monarch long conv còn nguyên nhưng ba nhãn short conv bị đọc thành ba từ short rồi tới ba từ conv. Văn bản bên cạnh mô tả phép tích chập theo cách khác. Chỉ lấy các từ xuất hiện gần nhau có thể lẫn giữa Sequence Mixer và Dimension Mixer.

**Đề xuất.** Cắt vùng con theo nhãn, bảo toàn chữ và tọa độ trong từng khối. Nếu câu hỏi cần quan hệ, đưa cả đầu nối hoặc mũi tên vào vùng kiểm tra. Đánh giá khả năng đọc nhãn riêng với khả năng xác định hai khối có nối nhau hay không. Với cấu trúc chưa rõ, dùng VLM trên vùng đã chọn. Cần mở lại được đúng trang và vùng làm chứng cứ.

## 5. Kinh nghiệm từ paper và mã nguồn

| Vấn đề | Nguồn và phần đáng áp dụng |
|---|---|
| Bảng thiếu đường kẻ | [pdfplumber](https://github.com/jsvine/pdfplumber/blob/stable/pdfplumber/table.py) suy biên từ các từ căn hàng. Thử trên tọa độ gốc trước khi thêm model. |
| Cột, tiêu đề, ô gộp | [TableFormer](https://arxiv.org/abs/2203.01017) và [Docling](https://github.com/docling-project/docling/blob/main/docling/models/stages/table_structure/table_structure_model.py) cho thấy có thể dự đoán cấu trúc rồi gắn chữ PDF vào ô. [Table Transformer](https://github.com/microsoft/table-transformer/blob/main/src/inference.py) tách bước dựng ô từ cấu trúc và token. |
| So sánh theo nhóm trong văn bản | [TAT-QA](https://aclanthology.org/2021.acl-long.254/) kết hợp chọn bằng chứng ở bảng và văn bản với phép toán. Áp dụng cách tách nhiệm vụ, không chuyển điểm trên dữ liệu tài chính thành kỳ vọng cho bài nghiên cứu. |
| Khoanh vùng hình | [PDFFigures 2](https://github.com/allenai/pdffigures2) ghép nội dung hình, bảng và caption từ bài báo. Dùng vị trí để tách nhiều vùng cùng trang. |
| Đọc điểm và so sánh | [ChartDetective](https://damienmasson.com/pdfs/chartdetective.pdf) khai thác lệnh vẽ vector và cho người dùng tương tác. [DePlot](https://aclanthology.org/2023.findings-acl.660/) tách chuyển biểu đồ thành bảng khỏi suy luận. Hai nguồn gợi ý cách biểu diễn, không bảo đảm tự động đọc đúng mọi biểu đồ. |
| Thiếu trang liên quan | [ColPali](https://arxiv.org/abs/2407.01449) dùng biểu diễn ảnh trang để truy xuất. Chỉ thử nếu phép đo xác nhận tìm sai trang là lỗi đáng kể. Tìm đúng trang vẫn cần đọc đúng ô và chú giải. |

## 6. Thứ tự triển khai và kiểm chứng

1. **Đo trước.** Ghi số caption, lưới tìm được, lý do loại từng lưới, số hàng còn sau chunking, vùng tìm được, kiểu input thực tế và số lần gọi theo vai trò. Tách thời gian bắt đầu HTTP, nhận header, nhận xong, parse, retry và hủy. Không suy ra thời gian token đầu từ thời điểm nhận header. Không log prompt, ảnh, khóa hay văn bản riêng tư. Chỉ đối chiếu ID vùng chi tiết trong workspace công khai cô lập.
2. **Khôi phục bảng trong Rust.** Bắt đầu với bảng đơn, sau đó nhiều bảng trên trang và tiêu đề gộp. Bản `pdf_oxide 0.3.78` đang khóa trong Cargo.lock có `extract_words`, `extract_spans`, `extract_paths` và `extract_tables_in_rect_with_config` theo mã thư viện cục bộ. Bộ dò bảng mặc định đã dùng từ và nét kẻ. Cần xác định lỗi ở vùng, gán ô hay điều kiện loại trước khi tự viết lại bộ dò. Chạy trong tiến trình con với giới hạn thời gian và số đối tượng. Thay đổi trích xuất phải được kiểm tra trên tài liệu nhập lại, chỉ re-embed đoạn thay đổi và giữ kiểm tra phiên bản nguồn.
3. **Đọc hình theo loại.** Trước hết ghép caption, vùng trang và bảng liên quan. Thử khôi phục biểu đồ đường vector có trục tuyến tính. Kiểm riêng hình raster, biểu đồ nhiều trục, trục logarit và sơ đồ. Kiểm xem nét và phép biến đổi được thư viện Rust trả về có đủ để tái lập kết quả SVG hay không. Chưa đề xuất thêm runtime, tự gửi ảnh lên cloud hay cài model mới.
4. **So sánh có kiểm soát.** Cố định PDF, model, lựa chọn embedding và reranker, giới hạn thời gian. So bản 040 với bản có vùng đúng do người gán để tách lỗi retrieval. Tiếp theo cấp bảng ô hoặc chuỗi điểm đã kiểm tra để tách lỗi phân tích khỏi lỗi suy luận. Đo ngoại tuyến trước. Chỉ dùng model thật trên mẫu nhỏ khi cần, giữ cả lỗi và timeout trong mẫu số.
5. **Đo trên bài mới.** Khóa tập theo PDF trước khi sửa, thêm câu tiếng Việt, bảng đảo chiều, số âm, thang đo, đồng hạng, hình nhiều ô và câu không đủ bằng chứng. Dùng [PubTables-1M và GriTS](https://github.com/microsoft/table-transformer) để kiểm cấu trúc bảng, [ChartQAPro](https://arxiv.org/abs/2504.05506) cho biểu đồ và từ chối, [SPIQA test-B/C](https://huggingface.co/datasets/google/spiqa) cho câu hỏi do người viết về bài khoa học. Tách phép đo từng thành phần khỏi AirQA đầu cuối.

| Tầng | Chỉ số quyết định |
|---|---|
| Định vị | Recall trang và vùng đúng trong top 1, top 3. Tỷ lệ chọn nhầm bảng hoặc ô biểu đồ cạnh bên. |
| Bảng | Tỷ lệ đủ toàn bộ ô cần thiết, đúng ánh xạ hàng–cột, đơn vị, tập phương pháp và hướng so sánh. Dùng GriTS khi có nhãn cấu trúc. |
| Biểu đồ | Đúng ô, chuỗi, trục, dấu và đơn vị. Sai số tuyệt đối của điểm, độ ổn định của thứ hạng. |
| Sơ đồ | Đúng nhãn, vùng con và quan hệ giữa khối. Không dùng chỉ số sai số điểm của biểu đồ. |
| Hỏi đáp | Đúng và đủ bằng chứng trong hạn trên tổng số câu. Tách câu trả lời sai, từ chối nhầm, citation sai, lỗi và hủy. Báo thời gian theo vai trò. |

**Điều kiện ra quyết định.** Nếu vùng đúng nhưng dữ liệu sai, ưu tiên sửa trích xuất. Nếu dữ liệu đầy đủ nhưng kết quả sai, sửa giới hạn nhóm và phép tính. Nếu ngay cả bằng chứng chuẩn vẫn hết giờ, đo client và provider trước khi tăng ngân sách. Nếu bộ đọc mới tăng số câu công bố sai hoặc trích dẫn không mở đúng nguồn, chưa bật mặc định.
