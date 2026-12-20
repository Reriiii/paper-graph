# Paper Graph đang mất chất lượng ở đâu?

**Đánh giá ngày 20/12/2026.** Giữ cấu hình người dùng hiện có. Ưu tiên sửa
phép đo, sau đó tách thí nghiệm về bằng chứng, đọc hiểu và kiểm chứng. Chưa
có lý do để đổi provider, bật thêm model mặc định hay viết lại toàn bộ agent.

[Phụ lục kiểm toán](replay-audit.md) · [53 kết quả theo câu](replay-audit.csv) ·
[Log tổng hợp và phiên bản chạy](results.md) · [Thiết kế ban đầu](../../docs/nvidia-qa-design.md)

## Phạm vi và độ tin cậy

Đọc mã tại `c0a38a0` trên nhánh 028, so với `main` tại `43a6ef7`. Dữ liệu
đến từ ba binary cũ ghi trong báo cáo 028. Không chạy lại model. Các thay
đổi về fallback và kiểm tra checkpoint sau đó chỉ có kiểm thử offline.
Phân biệt lỗi có thể tái hiện, quan sát từ mẫu nhỏ và đề xuất cần thí nghiệm.

Ưu tiên bài đã qua phản biện có trang nhà xuất bản hoặc kỷ yếu, mã từ nhóm
tác giả, bộ chấm đi kèm dữ liệu và tài liệu gốc của nhà cung cấp. Các liên kết
mã bên dưới ghim commit đã đọc. Không chạy phần mềm bên ngoài. Tài liệu hãng
chỉ dùng để xác nhận giao diện hoặc cách triển khai. Không chuyển điểm công
bố trên model, dữ liệu hoặc tác vụ khác thành kỳ vọng cho Paper Graph.

### Ba kết luận cần đính chính

1. **Chưa thể gọi Adaptive v2 là lựa chọn tốt nhất.** Trên [43 câu](../025-qa-performance/adaptive2.md)
   Standard đạt 59.81 Answer F1 và v2 đạt 57.19. Trên nhóm 21 câu tiếp theo,
   kết quả là 48.44 và 54.82. [Nhóm 19](../026-evidence-recovery/paired-19.md)
   nằm trong nhóm 21, không phải lần xác nhận độc lập. Điều kiện phục vụ và
   lỗi kỹ thuật cũng thay đổi.
2. **Chưa có bằng chứng rerank gây mất ròng trên hai nhóm đối chứng.**
   So với danh sách hybrid cùng K, số đoạn tham chiếu có giao tăng từ 34
   lên 38 ở nhóm 19, giữ 21 ở nhóm 8. Chỉ so toàn bộ ứng viên với top K
   không tách được ảnh hưởng của việc cắt danh sách.
3. **Không thể gán mức thay đổi của Directed cho Decision.** Tám dự đoán
   hoàn thành đều đi qua draft và audit của Super. Hai lượt điều tra trên cùng một câu đều gọi thành công Decision
   và Lightning, sau đó gặp lỗi ở bước khác.

## A. Các lỗi và rủi ro đã xác định

### P0 · Đánh giá đang trộn thông tin khác nhau

**Tách dữ liệu.** [Runner](../../crates/notebook/examples/agentic_eval.rs#L486)
và [scorer](../../crates/notebook/examples/agentic_score.rs#L314) cố định
`qasper-test-v0.3.json`. README của [gói test v0.3 chính thức](https://qasper-dataset.s3.us-west-2.amazonaws.com/qasper-test-and-evaluator-v0.3.tgz)
dành tập này để đánh giá model đã chốt. Dự án đã dùng các trường hợp trong
test để phân tích lỗi, sửa prompt và lựa chọn chiến lược. Chẳng hạn
[witness.rs](../../crates/notebook/src/agent/witness.rs#L8) nhắc đến phân
biệt sử dụng thực tế và nghiên cứu đo thời gian, rất sát `95af7a`.
Đây là nguy cơ điều chỉnh theo test. Không thấy trường đáp án chuẩn được
truyền cho model trong [kiểu Question](../../crates/notebook/examples/agentic_eval.rs#L122).
Hai việc này khác nhau. Chuyển phát triển sang train/dev theo paper.
Dùng tài liệu mới khóa trước cho xác nhận. Giữ 27 câu làm ca hồi quy công khai.

**Nguồn trích và điểm số.** [QASPER, NAACL 2021](https://aclanthology.org/2021.naacl-main.365/)
và [mã AllenAI](https://github.com/allenai/qasper-led-baseline/blob/afd0fb96bf78ce8cd8157639c6f6a6995e4f9089/scripts/evaluator.py#L99-L132) lấy cực đại
độc lập cho đáp án và evidence. [Scorer Rust](../../crates/notebook/examples/agentic_score.rs#L71)
cũng làm vậy. 4/27 câu đối chứng không có một nhãn nào cùng đạt cả hai cực đại.
Với `863d8d`, một nhãn từ chối và một nhãn có đáp án. Từ chối có thể đạt
điểm tuyệt đối. Giữ phép chấm tương thích và báo cáo riêng bất đồng nhãn.

Sai lệch cần sửa trước ở [bộ xuất evidence](../../crates/notebook/examples/agentic_eval.rs#L315).
Nó mở rộng quote sang passage cha. Trong 27 câu đối chứng, 37/105 đoạn xuất
không giao quote nào và 5 đoạn chạm quote lại bị bỏ qua. Trên 8 câu, nếu
giữ nguyên câu trả lời và chỉ lấy đoạn giao quote, thứ tự hai cấu hình đảo
chiều. [Bảng độ nhạy](replay-audit.md#1-độ-nhạy-của-evidence-f1) ghi đầy
đủ các ngưỡng. Cần kiểm tra bằng tay ánh xạ đoạn gốc trước khi đổi phép xuất.
Không dùng điểm cao nhất trong bảng làm điểm mới.

**Mất dữ liệu ở lượt lỗi.** [Nhánh lỗi](../../crates/notebook/examples/agentic_eval.rs#L379)
của `route-*` giữ timing trên stderr nhưng không lưu chuỗi quyết định như lượt
thành công. Vì vậy rất khó biết router đã chọn gì ở đúng hai ca cần điều tra.
Bổ sung bản ghi theo attempt gồm ID thao tác, số đoạn mới đã đưa vào prompt,
lý do dừng, trạng thái dịch vụ và mã phiên bản. Tách hoàn toàn khỏi file dự
đoán và không ghi văn bản người dùng. Báo cáo cả lượt đầu và lượt sau retry.

### P0 · Context có liên quan nhưng có thể thiếu dữ kiện

[Hybrid search](../../crates/search/src/hybrid.rs#L568) giữ thứ tự ban đầu
khi rerank lỗi. [Chia excerpt](../../crates/notebook/src/agent/evidence.rs#L47)
cắt gần 300 ký tự rồi nối tuần tự theo passage. [Agent](../../crates/notebook/src/agent.rs#L519)
lấy 32 excerpt đầu. Trên nhóm 19, không mất thêm đoạn có giao ở bước này.
Trên nhóm 8, số đoạn giảm từ 21 xuống 17. Riêng `afad38` mất 3 đoạn.
Một lần tìm lại chọn trúng 5/6 nhưng cửa sổ tiếp theo vẫn là 0/6. Câu trả
lời vẫn được duyệt. Có thể có nguồn thay thế ngoài nhãn.

Chia đều giữa passage có đánh đổi. Với trần ký tự gốc, luân phiên đưa nhóm
19 từ 38 xuống 34 và nhóm 8 từ 17 lên 18. Đoạn được tìm thấy chỉ cần chạm
một ký tự. Không coi những số này là phần trăm câu đủ thông tin.

- [Sufficient Context, ICLR 2025](https://proceedings.iclr.cc/paper_files/paper/2025/file/33dffa2e3d2ab74a783d1a8c292f66d9-Paper-Conference.pdf)
  và [hướng dẫn chấm của tác giả](https://github.com/hljoren/sufficientcontext/blob/801b465eb3be5bf5216fbe3301e61daee85ff99c/README.md#L100-L155)
  giúp tách context có đủ để trả lời khỏi model có sử dụng đúng context.
  Kho này cung cấp prompt và tài liệu, không có đầy đủ mã thực nghiệm.
- [Lost in the Middle, TACL 2024](https://aclanthology.org/2024.tacl-1.9/)
  và [cách thay đổi vị trí bằng chứng](https://github.com/nelson-liu/lost-in-the-middle/blob/29b8a6d042ce29abccee3db1a73171a107d7e6af/scripts/make_qa_data_from_retrieval_results.py#L32-L86)
  gợi ý thử giữ nguyên nội dung, đổi vị trí. Trong `afad38` dữ kiện đã bị
  cắt khỏi prompt. Đây chưa phải bằng chứng Nemotron bị thiên lệch vị trí.
- [QASPER-MP, Findings EMNLP 2026](https://aclanthology.org/2026.findings-emnlp.2222/)
  cho thấy cần phân biệt tìm được một phần và đủ tập bằng chứng, đặc biệt
  khi có nhiều tài liệu. [Mã chấm QASPER-MP](https://github.com/debobanerjee/LC-EBG/blob/2c7ba814daeee2d7cda2627096db1166c54f8a5c/multidocument_qa/qasper_mp/run_baseline.py#L125-L173)
  ánh xạ ID đoạn và vẫn báo hai F1 riêng. Không gán chỉ số joint của các
  thí nghiệm khác trong bài cho tệp này.

### P0 · Reviewer có thể chấp nhận suy luận vượt bằng chứng

[Proposal](../../crates/notebook/src/agent/evidence.rs#L126) xác thực ID
hiện diện rồi nối các marker cuối đáp án. [Audit](../../crates/notebook/src/agent.rs#L165)
nhận xét toàn bộ đáp án. Không có ánh xạ bền vững từ từng khẳng định tới
cụm nguồn tương ứng. Đây là giới hạn về khả năng kiểm tra, dù mô hình có
thể suy luận đúng trong nhiều trường hợp.

| Ca | Quan sát | Cách kiểm tra tốt hơn |
| --- | --- | --- |
| `de346d` | Hai nhãn đều từ chối. Super trả lời English và audit chấp nhận. Quote chỉ giới thiệu chủ đề nghiên cứu. | Tách ngôn ngữ văn bản đang đọc khỏi ngôn ngữ công bố của công trình được nhắc tới. |
| `95af7a` | Cả ba nhãn chọn Yes. Model trích mô tả thử nghiệm thực tế và cải thiện định tính nhưng trả lời No. | Hỏi riêng có triển khai thực tế, có đo thời gian và có xác nhận đối tượng tham gia hay không. Bằng chứng định tính chưa tự chứng minh phép đo định lượng. |
| `4d824b` | Mức cải thiện bị thay bằng ký hiệu công thức trong đoạn trích. | Kiểm tra tồn tại của nguồn chứa số liệu trước khi truy vấn lại. Không tự điền phần trăm. |
| `bfd55a` | Mô tả dài thay cho danh sách tên, mất 0.744 token F1 trên riêng câu đó. | Chấm riêng độ đúng của tập tên, nội dung bổ sung và độ gọn. Điểm thấp chưa đủ kết luận diễn giải sai. |

[ALCE, EMNLP 2023](https://aclanthology.org/2023.emnlp-main.398/) kiểm tra
độ hỗ trợ của nhóm trích dẫn và đóng góp từng nguồn trong [compute_autoais](https://github.com/princeton-nlp/ALCE/blob/246c476a4edfc564266b7346b6e29ef4861ae937/eval.py#L350-L427).
[LAB, EMNLP 2024](https://aclanthology.org/2024.emnlp-main.463/) có
[bộ đo unanswerable](https://github.com/UKPLab/arxiv2024-attribute-or-abstain/blob/6c663ed61521dd0032ca41af3dc503e7c2e13dac/evaluation/metrics.py#L453-L526) và
[đánh giá attribution](https://github.com/UKPLab/arxiv2024-attribute-or-abstain/blob/6c663ed61521dd0032ca41af3dc503e7c2e13dac/evaluation/metrics.py#L742-L803).
Áp dụng ý tưởng đo riêng. Không cho một model NLI chưa hiệu chuẩn quyền
phê duyệt tự động, nhất là với số, phủ định và bảng.

[CoVe, Findings ACL 2024](https://aclanthology.org/2024.findings-acl.212/)
tạo câu hỏi xác minh rồi trả lời độc lập. [Witness](../../crates/notebook/src/agent/witness.rs#L47)
đọc lại cùng câu gốc và cùng nhóm bằng chứng bằng Super. Trong 18 cặp hoàn
thành, 7 câu thật sự có blind read giữ nguyên chuỗi đáp án đối chứng. Chưa
thử một quy trình CoVe đầy đủ. Nếu có tranh chấp, thử hỏi về quan hệ cụ thể
và lấy bằng chứng bổ sung có mục đích. Đo cả số lỗi được sửa và lỗi mới.

### P1 · Agent đo số ID mới thay cho mức giải quyết câu hỏi

[Điều kiện reset](../../crates/notebook/src/agent.rs#L576) dùng số ID đã thấy.
[Phản hồi tìm kiếm](../../crates/notebook/src/agent.rs#L730) tính số mới trước
khi cắt còn 16 cho search thường. Ở `afad38`, log báo 20 excerpt mới,
cửa sổ sau chỉ hiện 16 mới. Ở `faffcc`, hai số lần lượt là 23 và 16.
ID mới cũng có thể là phần lặp từ chunk chồng lấn. Điều này giải thích vì
sao hệ thống có thể tiếp tục dù chưa bổ sung dữ kiện.

[IRCoT, ACL 2023](https://aclanthology.org/2023.acl-long.557/) gắn truy vấn
với bước suy luận hiện tại. [Mã truy hồi](https://github.com/StonyBrookNLP/ircot/blob/3c1820f698eea5eeddb4fba3c56b64c961e063e4/commaqa/inference/ircot.py#L464-L491)
kiểm tra đoạn gần trùng. [OpenScholar, Nature](https://www.nature.com/articles/s41586-025-10072-4)
cung cấp [mã phản hồi và tìm bổ sung](https://github.com/AkariAsai/OpenScholar/blob/0e9b8fb912273d3dae39e593da86e4f6d3bf8de1/src/open_scholar.py#L639-L697)
cùng [đánh giá citation riêng](https://github.com/AkariAsai/ScholarQABench/blob/95e6fc52b0a8a0ce0a74956029991e3bb00c38b9/scripts/citation_correctness_eval.py#L324-L430).
OpenScholar tập trung tổng hợp nhiều bài, khác câu ngắn QASPER.

Thử lưu yêu cầu còn thiếu, giả thuyết đang kiểm tra, ID nguồn đã xem, phần
bằng chứng mới và kết quả sau hành động. Phân biệt phát hiện mới, phản chứng,
thay đổi phạm vi và không tiến triển. Để LLM quyết định ý nghĩa khoa học.
Rust kiểm soát phép toán, quyền truy cập, nguồn, lỗi, deadline và lặp thao tác.
Không cắt reasoning theo số bước cố định chỉ để giảm thời gian.

### P1 · Cần tách tải dịch vụ và chi phí do luồng điều tra

Ở đối chứng 19, 8 lượt điều tra chiếm 777/993 giây. Backoff của cả 19 lượt
chiếm khoảng 372 giây, nằm trong thời gian trên. Ba lượt kết thúc bằng từ
chối chiếm 504 giây. Trong lượt Witness cô lập cuối của `c316d7`, model
lập kế hoạch 8 lần, tìm lại 7 lần và hết 300 giây dù backoff chỉ khoảng
8 giây. Đây là quan sát từ timing, không xác định được phần chờ máy chủ
so với tính toán thực tế. Mã 429 chưa cho biết tài khoản hết quota.

[Client](../../crates/llm/src/nvidia.rs#L158) đã đọc Retry-After dạng giây và
thử lại tối đa bốn lần cho một số lỗi. [Deadline của turn](../../crates/notebook/src/ask.rs#L552)
vẫn thắng nếu hết giờ. Thử một ngân sách retry dùng chung, điều tiết theo
provider, thêm jitter khi không có Retry-After và dành thời gian cho kiểm
chứng cuối. Theo [AWS Builders’ Library](https://aws.amazon.com/builders-library/timeouts-retries-and-backoff-with-jitter/),
backoff và jitter giảm nguy cơ các client cùng thử lại một lúc. Hiệu quả ở
đây phải đo riêng bằng mô phỏng 429, 503 và timeout, sau đó chạy tuần tự
trên dịch vụ thật.

### P1 · Phân vai model và đường chạy thực tế

- [Decision làm reviewer](../027-decision-reviewer/routing-study.md) giảm
  Super từ 50 xuống 44 nhưng thêm 19 lần Decision so với v2 trên nhóm 19.
  Trong [router hiện tại](../../crates/notebook/src/agent/lookup.rs#L24),
  ba lựa chọn là grep, section và search. Cả hai trạng thái thử độc lập cũng
  cho cùng lựa chọn search với Lightning. Cỡ mẫu này chưa đo được lợi ích.
- [Adaptive-RAG, NAACL 2024](https://aclanthology.org/2024.naacl-long.389/)
  phân loại mức truy hồi. [Mã ghép kết quả](https://github.com/starsuzi/Adaptive-RAG/blob/0c88670af8707667eb5c1163151bb5ce61b14acb/classifier/postprocess/predict_complexity_on_classification_results.py)
  chọn giữa các chiến lược đã chạy. Nên đo chi phí và lợi ích theo trạng
  thái trước khi bật router. Không dùng đường trả lời thiếu nguồn trong ứng
  dụng này. [NVIDIA Decision](https://build.nvidia.com/nvidia/nemotron-3.5-decision-8b/modelcard)
  hỗ trợ chọn công cụ. [NVIDIA RAG Blueprint](https://github.com/NVIDIA-AI-Blueprints/rag/blob/7406dc7dedd6a2405d10a70b1fd401e0318e1495/src/nvidia_rag/rag_server/reflection.py#L292-L344)
  tách relevance và groundedness. Hai tài liệu này không chứng minh hiệu
  quả trên Paper Graph.
- [Benchmark](../../crates/notebook/examples/agentic_eval.rs#L271) luôn
  truyền một paper. Với scope động rỗng, [agent](../../crates/notebook/src/agent.rs#L460)
  đặt partial và bỏ qua [đường nhanh](../../crates/notebook/src/agent.rs#L511).
  Ngay trên nhánh 028, tốc độ quick path không đại diện cho hỏi toàn thư viện.
  [Web 028](../../crates/web/src/main.rs#L326) cấu hình chế độ Audited và
  [AskService](../../crates/notebook/src/ask.rs#L516) không bật router.
  [Main tại thời điểm kiểm tra](https://github.com/Reriiii/paper-graph/blob/43a6ef7/crates/web/src/main.rs#L326)
  chưa có cấu hình Audited này. Chưa kiểm tra máy chủ triển khai thực tế.
- [Thử ảnh 028](results.md#public-visual-probe) gặp lỗi kỹ thuật ở cả hai
  nhánh trên một ảnh. Không thể đánh giá độ đúng của Parse hay suy rộng lỗi
  placeholder trong QASPER sang PDF người dùng. [MMLongBench-Doc, NeurIPS
  2024](https://proceedings.neurips.cc/paper_files/paper/2024/hash/ae0e43289bffea0c1fa34633fc608e92-Abstract-Datasets_and_Benchmarks_Track.html)
  và [bộ chấm theo loại đáp án](https://github.com/mayubo2333/MMLongBench-Doc/blob/d73f0dc0be7e0a2ff6a403d5fe65fcd96461f384/eval/eval_score.py#L115-L162)
  phù hợp để kiểm tra riêng ảnh, bảng, trang và phép tính.
  [Lượt cũ trên 135 PDF](../018-ocr-throughput/full-benchmark.md) dùng Qwen
  và OCR khác, không thay thế baseline NVIDIA.

## B. Thí nghiệm nên làm trước khi đổi kiến trúc

| Thứ tự | Biến thay đổi | Giữ cố định và cách ra quyết định |
| --- | --- | --- |
| 1. Kiểm tra phép đo | Ánh xạ quote, passage, đoạn nguồn | Giữ câu trả lời cố định. Tạo fixture tổng hợp cho quote qua hai đoạn, overlap, Unicode, nhiều nhãn bất đồng, từ chối và lỗi dịch vụ. Kiểm tra tay trước khi khóa metric. |
| 2. Tách tìm kiếm và đọc hiểu | Context hiện tại, đoạn đủ do người kiểm tra chọn, toàn văn nếu vừa | Cùng model, prompt và câu hỏi trên dev. Nhánh bằng chứng chuẩn chỉ dùng chẩn đoán ngoại tuyến có kiểm soát, tách khỏi đường inference thông thường. Chỉ đưa đoạn nguồn, không đưa đáp án. Nếu đủ bằng chứng mà vẫn sai, ưu tiên đọc hiểu và audit. |
| 3. Tách xếp hạng và đóng gói | Hybrid cùng K, rerank, phân bổ theo phần câu hỏi và đoạn lân cận | Giữ danh sách ứng viên và ngân sách token. Đo đủ dữ kiện theo từng yêu cầu, đảo vị trí có kiểm soát, kiểm tra cả phản chứng. |
| 4. Kiểm chứng | Audit hiện tại so với câu hỏi xác minh có mục tiêu | Cố định draft và context. Đánh giá mù theo claim, gồm kết luận thiếu căn cứ được duyệt, câu đúng bị bác và phần bị bỏ sót. |
| 5. Điều tra và routing | Super, Lightning, Decision rồi Lightning | Phát lại cùng trạng thái thiếu thông tin, thực thi công cụ trong cùng snapshot. Đo bằng chứng mới hữu ích, số claim giải quyết được, tổng calls và lỗi trên mọi attempt. |
| 6. Xác nhận sản phẩm | Một nguồn, nhiều nguồn, toàn topic, hội thoại, ảnh và câu không đủ dữ kiện | Dùng paper chưa tham gia phát triển, khóa chỉ số trước, chấm mù, tách lỗi kỹ thuật. Không gộp bản chạy lại vào tỷ lệ hoàn thành lượt đầu. |

Đề xuất chỉ số chính của sản phẩm là tỷ lệ yêu cầu được xử lý đúng và có
hỗ trợ đầy đủ trên tổng yêu cầu, gồm từ chối đúng khi cần. Báo riêng độ phủ
trả lời, tỷ lệ khẳng định không được hỗ trợ, từ chối sai, lỗi kỹ thuật,
thời gian và chi phí. Giữ hai F1 cho đối chiếu benchmark. Với cùng paper
có nhiều câu, so cặp và lấy mẫu lại theo paper khi đủ nhóm độc lập, theo
[nguyên tắc chọn kiểm định](https://aclanthology.org/P18-1128/) và
[quy tắc release của dự án](../../docs/qa-architecture.md#migration-and-release-checks). Hai paper
pilot không đủ để chốt hiệu quả.

## C. Phạm vi rà soát mã

Các đề xuất kiểm thử Rust theo `test-integration-dir`, `test-descriptive-names`
và `async-select-racing`. Kiểm tra tĩnh [kênh prompt](../../crates/notebook/src/agent.rs#L132),
[ID citation](../../crates/notebook/src/agent/evidence.rs#L155) và [kiểm tra
ảnh](../../crates/notebook/src/visual.rs#L109) cho thấy dữ liệu tách khỏi chỉ
thị hệ thống, ID phải nằm trong tập nhìn thấy và gợi ý Parse không đi vào
lượt đối chiếu pixel thứ hai. Không phát hiện đường xuất đáp án thiếu ID ở
hàm tạo proposal được rà soát. Chưa kiểm thử tấn công prompt, chưa kiểm
toán toàn bộ ingestion, chưa chấm mù thủ công toàn bộ claim và chưa đo
lại bản sửa mới trên endpoint NVIDIA.
