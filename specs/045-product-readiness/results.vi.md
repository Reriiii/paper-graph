# Thực nghiệm Paper Graph 045 ngày 23/12/2026

Bản Windows x64 từ nhánh 045-product-readiness tại 300ffef. ZIP SHA-256 `588B72A2BC8CCC0B6861E9D40033510F4982B92AA7D29E9EAE88474047144310`. Chạy bản giải nén bằng Playwright CLI trên máy phát triển. Dùng UI để nhập tài liệu, API chat qua trình duyệt để đo 8 câu và đối chiếu lại hội thoại đã lưu. Thời gian chat tính từ lúc gửi đến khi nhận hết stream, chưa gồm thao tác giao diện và lập chỉ mục.

**Kết luận** — Phù hợp để thử nghiệm có người đối chiếu nguồn. Trong 8 câu có sẵn đáp án, 5 câu trả đúng, nhưng chỉ 3 câu có thể kiểm chứng trực tiếp bằng các trích dẫn đi kèm theo tiêu chí chặt dưới đây. Cả 8 lượt thực tế dùng tìm kiếm từ khóa và tắt reranking. Chưa đo được hiệu quả của cấu hình hybrid.

## Thiết kế

Lấy dữ liệu AirQA có sẵn trên máy, chỉ dùng PDF công khai. Lọc câu single, một anchor, PDF > 4096 byte, loại tài liệu có trong manifest chạy thử, tên tệp trùng SHA-256 trong các workspace eval, release-040 và các thư mục files đã quét thuộc benchmarks. Trong 180 câu còn lại, lấy loại objective có hàm exact match chuỗi, số nguyên, số thực hoặc boolean. Loại mã câu có sáu ký tự đầu xuất hiện trong các tài liệu specs hoặc docs đã theo dõi. Sắp theo SHA-256 rồi UUID, chọn hai vòng theo thứ tự dưới đây, mỗi PDF một lần. Chốt ID trước khi xem đáp án. Cách lọc chỉ kiểm soát dấu vết có sẵn trên máy.

| STT | Nhóm | UUID câu | UUID PDF |
| ---: | --- | --- | --- |
| 1 | text | a07a5196-cd2b-53e9-885c-3f59ea6b1ac2 | 05d2139e-f095-5458-a2fb-889dc2cd9410 |
| 2 | table | c9e10791-b93c-5047-8b3e-08b5bba1962c | e8a7f4d2-b82b-59f6-a5fe-d64f18a91e2d |
| 3 | image | bf7fe85f-b409-5a58-ac9e-ba738e5390c7 | 3e92cc84-5991-5ac2-aa13-f92ccbfcb03b |
| 4 | metadata | 44ec0a10-6bba-59fe-836f-1079442d6e3b | a9828d07-00f6-519f-89f8-c34cc72bbc4b |
| 5 | text | 82692ec9-8ee0-59c0-950d-460dc8fcc820 | 400f0139-e370-5839-944e-c14b36713a4a |
| 6 | table | ef0d91b0-8648-519f-9181-ca56496723b6 | 7e26b1a7-5536-5b8d-b5cd-068508c15c2e |
| 7 | image | 8c147d46-63fc-5c50-beae-64bf4cc920ec | 045fcd5a-a908-5797-9b67-91f44e629468 |
| 8 | metadata | 3514253a-3c30-5f1c-8990-d7a16bb1d7d6 | 9bea15c2-a96b-5d97-9d10-5268616acf52 |

Mỗi câu mở một hội thoại mới, chọn đúng một bài trong cùng topic, giữ nguyên câu hỏi và yêu cầu định dạng gốc. Ghim `nvidia/nemotron-3.5-super-vl-120b-a12b` cho Chat. Auto cho embedding và reranking, giới hạn 10 đoạn. Chạy tuần tự, mỗi câu một lần, dừng phía trình duyệt sau 150 giây. Tính mọi lượt lỗi, từ chối hoặc quá hạn là trượt. Không gửi nhãn cho model. Không chạy giám khảo trả phí.

Mẫu đã biết trước bài chứa câu trả lời, không đo tìm đúng bài trong thư viện. Không kiểm tra tổng hợp liên bài hoặc công thức. Hai câu mỗi nhóm chỉ giúp tìm lỗi. Không suy rộng ra toàn bộ AirQA hoặc so điểm với NotebookLM. Chỉ sử dụng kết quả cho đánh giá nội bộ.

## Kết quả trên 8 câu đã chốt

So thủ công với nhãn AirQA và quy tắc của từng câu sau khi bỏ ký hiệu trích dẫn. Hai câu Yes/No bỏ qua hoa thường. Số thực so theo chữ số thập phân yêu cầu (1, 2 và 3 lần lượt cho câu 2, 3 và 6). Kiểm tra riêng xem các đoạn được trích dẫn khi đọc cùng nhau có đủ để xác nhận đúng đối tượng và quan hệ trong câu hỏi hay không. Đây là nhận định của một người chấm, chưa có đánh giá độc lập thứ hai.

| # | Nội dung | Đáp án chuẩn | Kết quả | Bằng chứng trực tiếp | Giây |
| ---: | --- | --- | --- | --- | ---: |
| 1 | Phân phối riêng tư và active learning | No | No | Một phần | 17,883 |
| 2 | Mức tăng trên DeepCoder | 18 | 18.0 | Có, trong lời mô tả | 71,338 |
| 3 | Chênh lệch lớn nhất trên biểu đồ FewRel | 1.88 | Từ chối | — | 13,709 |
| 4 | Số tác giả | 4 | Hủy khi hết thời gian | — | 150,004 |
| 5 | Dữ liệu gốc của ViLCo | Ego4D | Ego4D | Gián tiếp | 8,196 |
| 6 | Mức tăng tối đa trong bảng | 0.033 | Từ chối | — | 9,832 |
| 7 | FlexLoRA làm giảm hiệu năng | No | No | Có, trong lời mô tả | 18,237 |
| 8 | URL mã nguồn L-GATr | https://github.com/heidelberg-hepml/lorentz-gatr | Khớp URL | Có | 19,064 |

- 5/8 đúng (62,5%). Hai câu bị từ chối dù PDF có đáp án. Câu quá hạn vẫn được tính trong mẫu. Cả năm câu trả lời đều khớp nhãn, nhưng mẫu quá nhỏ để ước lượng tỷ lệ trả lời sai khi sử dụng rộng rãi.
- 8/8 lượt trích dẫn nằm trong bài đã chọn và khớp chữ ở vùng đánh dấu sau khi chuẩn hóa khoảng trắng. Một số trích dẫn dùng chung đoạn. 3/5 câu trả lời có đủ bằng chứng trực tiếp, tương ứng 3/8 lượt hỏi (37,5%). Nếu chấp nhận suy luận ở câu 1, tỷ lệ này là 4/8.
- Hai lượt chẩn đoán chọn sau khi xem kết quả, loại khỏi mẫu chính. Hỏi lại câu 1 được No cùng đoạn 54 sau 19,284 giây. Câu 3 tiếp tục bị từ chối sau 16,001 giây. Chưa đo độ ổn định trên toàn mẫu.

### Đối chiếu nguồn

1. Trang 10, đoạn 54 khuyến nghị active learning và nêu hạn chế của phân phối. Đoạn này chưa so sánh trực tiếp độ chính xác như câu hỏi yêu cầu.
2. Đoạn 157, trang 6–7 nêu rõ +18% trên DeepCoder trong văn bản. Giá trị hiển thị làm tròn trên hình không cho đúng 18 khi trừ trực tiếp. Điểm đúng ở đây phản ánh khả năng tìm câu nhận xét của tác giả.
3. Hình 4 trang 8 cho chênh lệch lớn nhất ở điểm cuối, 4,82 − 2,94 = 1,88. Phần chữ trích xuất trên trang có chú thích nhưng thiếu cả hai giá trị. Trace chưa đủ để xác định model đã nhận ảnh nào.
4. Trang đầu và danh sách nguồn cùng cho thấy bốn tác giả. Chat vẫn chuyển sang Reader. Trình duyệt chủ động hủy ở ngưỡng đặt trước, lịch sử ghi nhận yêu cầu bị hủy.
5. Đoạn 410 trang 3 nói về EgoVLP, một công trình trước đó. Đoạn 401 trang 2 có tên dữ liệu lẫn trong nhãn hình. Trong bài có câu mô tả rõ việc sử dụng Ego4D ở phần sau. Cần ưu tiên đoạn liên kết đúng công trình với bộ dữ liệu.
6. Trang 12, bảng 3a cho mức tăng lớn nhất ở CSQA, 0,802 − 0,769 = 0,033. Chữ trích xuất có số nhưng lẫn hai bảng 3a và 3b đặt cạnh nhau. Chưa xác định được bước nào làm mất liên kết hàng và cột trong ngữ cảnh gửi đi.
7. Đoạn 655 trang 9 nêu thẳng kết luận FlexLoRA. Nhãn image của câu 7 và table của câu 2 không đủ để chứng minh khả năng đọc điểm trên biểu đồ hay ô trong bảng.
8. Đoạn 768 trang 2 có URL mã nguồn bị ngắt dòng. Chat nối lại đúng URL.

### Độ trễ của Chat

Trung vị 18,06 giây cho cả 8 lượt tính cả thời gian chờ đến lúc hủy. 6/8 lượt kết thúc trong 20 giây, gồm 4 câu đúng và 2 câu từ chối. Có 2 lượt kéo dài hơn một phút.

| # | Trước Reader (ms) | Reader (ms) | Review đến khi kết thúc (ms) |
| ---: | ---: | ---: | ---: |
| 1 | 6 | 4724 | 13149 |
| 2 | 6 | 12234 | 59095 |
| 3 | 6 | 13700 | — |
| 4 | 6 | 149999 | — |
| 5 | 5 | 4016 | 4170 |
| 6 | 5 | 9822 | — |
| 7 | 6 | 6949 | 11279 |
| 8 | 6 | 13965 | 5090 |

Tính bằng hiệu các mốc trace phía ứng dụng. Dấu gạch ngang nghĩa là không thấy bước Review. Mốc cuối có thể lệch vài ms so với đồng hồ trình duyệt. Mọi lượt đều ghi nhận 10 đoạn khớp trước Reader. Câu 2 mất 59,1 giây trong Review, chiếm khoảng 83% tổng thời gian. Câu 4 chờ gần 150 giây tại Reader. Các khoảng này gồm cả thời gian ứng dụng, mạng và dịch vụ. Không có số đo máy chủ để quy toàn bộ cho provider. Dữ liệu chỉ cho thấy truy xuất từ khóa cục bộ rất nhanh trong cấu hình đã chạy.

## Chuẩn bị tài liệu

Hai workspace mới, cùng 8 file, cùng bản build và đường dẫn OCR. Lần có cấu hình provider chạy trước. Lần bỏ khóa chạy sau, có thể hưởng cache hệ điều hành. Đo bằng đồng hồ trình duyệt đến lần quan sát Ready đầu tiên, độ phân giải hai phép đo khác nhau.

| Chỉ số | Provider đã cấu hình | Bỏ khóa, không nạp .env |
| --- | ---: | ---: |
| Tất cả sẵn sàng | khoảng 329 giây | 1,31–1,47 giây |
| Tiêu đề khớp dữ liệu AirQA sau khi bỏ dấu câu, khoảng trắng và phân biệt hoa thường | 5/8 | 1/8 |
| Có ít nhất một tên tác giả | 7/8 | 0/8 |

Ở giây 279, sáu bài chờ chia đoạn và hai bài còn ở bước metadata. Bảy bài Ready ở giây 282. Bài còn lại hiển thị metadata ở giây 311. Cả tám tài liệu đều ghi nhận lỗi HTTP 400 ở bước embedding NVIDIA (DEGRADED), ứng dụng vẫn cho phép tìm kiếm từ khóa. Không có bằng chứng tài khoản hết token. Trạng thái hiển thị gồm cả chờ hàng đợi, không đo riêng thời gian máy chủ NVIDIA.

## Kiểm soát ngoài mẫu

- Trên bản sao chỉ mục 043, phát lại 12 câu với Auto, không nạp khóa. Cả 12 giữ nguyên nội dung, kết quả và trích dẫn so với lượt cũ. Tám câu trả lời, bốn từ chối, trung vị API 3 ms, khoảng 2–7 ms. Sau khi bổ sung thư mục extracted còn thiếu vào bản sao thử nghiệm, 37/37 đoạn khớp vùng đánh dấu. Đây là kiểm tra hồi quy, không tính vào điểm mới.
- Trên PDF first-answer.pdf không dùng khóa, câu hỏi chú thích Hình 3 thất bại ở bước chọn model khi dùng All sources dù topic chỉ có một tài liệu. Chọn trực tiếp tài liệu và bấm Try again gửi đúng một yêu cầu và trả lời trong 51 ms tính đến khi có trích dẫn. Bản nháp được giữ khi lỗi. Khi đã chọn rõ bài, cả tiếng Anh và tiếng Việt đều trả đúng Hình 3 và từ chối Hình 8 không tồn tại.
- Tìm kiếm Keyword trong từng bài, dùng nguyên câu hỏi chưa ghép yêu cầu định dạng, lấy 5 kết quả. Bảy câu có kết quả sau nới điều kiện, câu đếm tác giả không có kết quả. Không có kết quả sai mã bài trong 35 đoạn. Đây là kiểm tra Search riêng, không dùng danh sách này để suy đoán recall của Chat.

## Ưu tiên tiếp theo

1. Xác định nguyên nhân HTTP 400 khi lập chỉ mục và hiển thị rõ chế độ đang dùng. Đo riêng thời gian xếp hàng, lấy metadata và embedding. Cho phép tra cứu từ khóa sớm khi văn bản đã sẵn sàng. Sau khi sửa, chạy đối chứng Keyword và hybrid với cùng PDF, câu hỏi, model và giới hạn thời gian.
2. Kiểm tra trích dẫn có nói đúng công trình và quan hệ được hỏi. Dùng câu 1 và 5 làm ca hồi quy. Với một nguồn duy nhất, tận dụng metadata đã xác nhận trên trang đầu cho câu đếm tác giả. Kiểm tra lại luồng All sources khi chỉ có một tài liệu.
3. Kiểm tra ảnh thực sự được gửi cho Reader, bổ sung phép đo đọc số từ biểu đồ và phân tách bảng cạnh nhau. Dùng câu 3 và 6 để sửa lỗi rồi đánh giá trên tập mới, có thêm câu không có đáp án và câu nhiều nguồn. Chỉ so sánh sản phẩm khi chạy cùng tài liệu, cùng câu hỏi, cùng tiêu chí và ngân sách.
