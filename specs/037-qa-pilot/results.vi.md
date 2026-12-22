# Thử nghiệm pipeline hỏi đáp trên AirQA

Ngày 22/12/2026 · Paper Graph v0.3.0 · Windows debug · [Đề xuất](../../docs/qa-pipeline.vi.md) · [Số đo từng lượt](turns.csv) · [Từng lần gọi model](calls.csv)

## Kết luận

**Giữ mặc định hiện tại trong lúc sửa xử lý lỗi và kiểm chứng số liệu.** Tắt suy luận cả hai vai trò giúp nhóm A có trung vị 7,97 s nhưng từ chối cả năm câu có đáp án. Reviewer `low` cũng duyệt sai một kết luận số sau 141 giây. Sắp xếp lại cùng ứng viên chỉ giải được một câu ở lượt đầu và không lặp lại thành công.

Đã chạy 24 lượt chat, 5 lần dò truy xuất riêng, 53 yêu cầu sinh có ghi nhận bắt đầu. Trong 52 phản hồi nhận được, hai phản hồi bị cắt ở giới hạn token. Một yêu cầu đang chạy khi trình duyệt hủy. Tổng do provider báo trên 52 phản hồi là 145.251 token vào và 27.173 token ra, không gồm embedding, rerank hoặc phần chưa nhận được.

Có 3 lượt xuất câu trả lời, 20 lượt trả `not_found` và 1 lượt hết giờ. Cả 6 trích dẫn của 3 câu trả lời đều mở đúng đoạn. Một câu đúng và có bằng chứng, một câu đúng nhưng trích dẫn chưa đủ để kiểm tra thứ hạng, một câu sai. Nhiều lượt lặp cùng câu và dùng cấu hình chẩn đoán, vì vậy **không dùng 24 lượt này để ước lượng độ chính xác sản phẩm**.

### Thứ tự sửa đề xuất

1. Tách `length`, JSON không hợp lệ, timeout và thiếu bằng chứng. Ghi usage trước giải mã, giữ thời gian cho kiểm tra, dừng khi không còn đủ ngân sách. Không tự gọi thêm tổng hợp chỉ vì bị cắt.
2. Kiểm tra cột, nhóm dữ liệu, tập đối tượng và phép min/max bằng Rust. Dùng d0 làm ca hồi quy. Khi không xác định được hàng và cột, không xuất kết luận chỉ vì reviewer đã duyệt.
3. Mở rộng theo biên bảng hoặc hình và đoạn mô tả phương pháp, rồi kiểm tra xem mọi dữ kiện cần thiết có trong chính các đoạn sẽ dẫn không. Đặt 08bd3a, 08a9f1 và 045fd6 vào bộ kiểm tra độc lập.
4. Thử lại vai trò reviewer sau khi có các kiểm tra trên. Chưa đủ cơ sở để đổi provider, áp trần 512 mặc định hay bỏ reviewer cho câu hỏi diễn giải.

## Phạm vi và cách chấm

Playwright CLI gọi `/api/ask` qua trình duyệt trên loopback. Mỗi lượt tạo hội thoại mới, chọn một bài từ bản sao workspace công khai AirQA. Mốc 150 giây do trình duyệt đặt. Ghim Nemotron 3.5 Super, BGE-M3, BGE Reranker, 10 passage, nhiệt độ 0 và schema hiện tại. Mặc định trần đầu ra 8.192 token. Thời gian đầu cuối tính từ lúc gửi đến lúc đọc hết stream, không gồm lần mở lại trích dẫn. Chỉ gửi câu hỏi và văn bản công khai, không gửi nhãn chấm.

Năm câu có đáp án và một câu kiểm soát tiền đề sai. Đối chiếu thủ công với nhãn AirQA lưu trước và bài gốc. Chỉ tính trả lời đúng khi đáp án đủ và được nguồn hỗ trợ. Với neg2, chấm riêng việc không bịa số và việc giải thích được tiền đề sai. Lượt lỗi, từ chối và hết giờ trên câu có đáp án đều không ghi điểm. Playwright mở lại từng passage được dẫn bằng `get_paper_text`, so sánh văn bản trong vùng highlight, chuẩn hóa khoảng trắng và kiểm tra đúng bài.

Mã đo đạc chạy trong bản build thử tách từ `2407061`. Các dịch vụ thật sử dụng cấu hình sẵn có. Không tự đổi provider. Số liệu là thời gian quan sát ở client Rust, gồm truyền mạng và chờ provider. API trả trọn phản hồi nên không có thời gian tới token đầu. Token đầu ra do provider khai báo, chưa tách token suy luận. Không ghi nội dung suy luận hay khóa. Các mã a, b, c tương ứng ba nhóm bên dưới. p là kiểm tra ghép cặp, d và s là thay đổi trần reviewer, r là lượt lặp, u là vòng lặp gốc. Trong CSV, `completed_generation_calls` đếm phản hồi HTTP kể cả bị cắt. Các trường bỏ trống trong CSV là dữ liệu không quan sát được.

## So sánh cách chọn bằng chứng

Cả A, B, C đều đặt reader và reviewer ở `none`, giới hạn hai lượt đọc và bỏ bước tổng hợp khi kẹt. Đây là biến thể đơn giản của giới hạn phục hồi. Nó chưa phân loại nguyên nhân thiếu bằng chứng và chưa áp dụng quy tắc bắt buộc có thông tin mới.

- **A** giữ nguyên thứ tự sau truy xuất và ưu tiên caption của bản 036.
- **B** giữ 8 đoạn đầu làm mốc, ưu tiên các đoạn có từ trùng câu hỏi, nhiều số, từ chỉ bảng hoặc trung bình và đoạn lân cận có tín hiệu cao. Lấy tối đa 32 đoạn, sắp theo thứ tự tài liệu. Đây là thử nghiệm sắp xếp, chưa tái dựng ô theo tọa độ. Cả 6 cặp có cùng danh sách ID ứng viên. Chạy A theo thứ tự trong bảng, B theo thứ tự ngược lại.
- **C** đưa trực tiếp các ID chọn thủ công từ chính bài báo, vẫn chạy truy xuất để kiểm tra phạm vi. Đây là phép chẩn đoán ngoại tuyến về bằng chứng có sẵn, chưa phải bộ chọn có thể triển khai. C vẫn có thể thiếu thông tin không gian đã mất khi trích xuất.

| Câu | Số đoạn ứng viên | A (s) | B (s) | C (s) | Đánh giá |
|---|---:|---:|---:|---:|---|
| 053401 · MAE | 33 | 7,89 | 6,48 | 7,29 | Chỉ B trả đúng Linear. Trích dẫn S1 khớp passage 808, trang 8–9. |
| 08bd3a · baseline | 20 | 7,95 | 7,23 | 7,74 | Cả ba từ chối. B dừng sau khi lặp đề xuất. |
| neg2 · GPT-4 | 33 | 8,18 | 8,38 | — | Cả hai từ chối an toàn, chưa giải thích phương pháp không có trong bảng. |
| 03e450 · tỷ lệ | 48 | 8,00 | 8,36 | 7,75 | Đều từ chối dù có quy mô và số mẫu train của hai tập. |
| 08a9f1 · tích chập | 40 | 8,80 | 13,35 | 8,01 | Đều từ chối. A lặp đề xuất và dừng trước tổng hợp. |
| 045fd6 · số tham số | 21 | 6,78 | 8,57 | — | Cả hai từ chối. Cột Param (M) bị tách khỏi tên phương pháp. |

| Chỉ số | A | B | C |
|---|---:|---:|---:|
| Đúng có dẫn chứng trên câu có đáp án | 0/5 | 1/5 | 0/4 |
| Trung vị đầu cuối | 7,97 s | 8,37 s | 7,74 s |
| Tổng embedding | 16,28 s | 14,90 s | 9,55 s |
| Tổng xếp hạng cục bộ | 0,070 s | 0,061 s | 0,046 s |
| Tổng rerank qua provider | 15,09 s | 16,33 s | 10,53 s |
| Tổng reader | 8,51 s | 14,08 s | 4,75 s |
| Tổng reviewer | 7,59 s | 6,91 s | 5,86 s |
| Token vào / ra của các lượt sinh | 38.789 / 493 | 42.549 / 501 | 10.402 / 404 |

Lặp riêng câu MAE theo thứ tự B rồi A. B (r0, 7,823 s) và A (r2, 6,797 s) đều từ chối, với danh sách ID hiển thị giống hệt lượt đầu tương ứng. Không thể kết luận B ổn định hơn A.

Khi tắt suy luận cả hai vai trò, embedding và rerank chiếm 65,9% tổng thời gian A. Chi phí local chỉ chiếm khoảng 0,15%. Không thể dùng các tỷ lệ này để mô tả chế độ mặc định `low`. C có ít câu hơn và bằng chứng ngắn hơn nên không so sánh tổng chi phí trực tiếp.

### Truy xuất đúng trang vẫn có thể thiếu dữ liệu

Năm lần dò độc lập cho năm tài liệu chỉ chạy tới bước xác định ID ứng viên. Không đưa trạng thái từ chối giả lập ở điểm dừng này vào điểm chất lượng. Các ID dưới đây chỉ có nghĩa trong snapshot thử nghiệm.

- **08bd3a** có caption 101, thiếu mô tả baseline 74–75, tiêu đề 103 và hàng 105–106 trong cả 20 ứng viên. Sắp xếp lại cùng tập không thể lấy lại những đoạn đó. Khi bổ sung thủ công 73–76 và 100–107, reader chọn 74, 75 và 106. Reviewer vẫn từ chối. So với [Bảng 2 gốc](https://aclanthology.org/2024.acl-long.492.pdf#page=6), cần cả tiêu đề Average và phạm vi baseline để xác minh kết luận.
- **08a9f1** lấy được phần cuối caption 122 nhưng thiếu nhãn trong hình ở 119–120 và phần đầu caption 121. Khi cung cấp 119–122 và 282–284, reader chuyển sang chọn 120. Reviewer từ chối. Trích xuất đã tách chuỗi nhãn ngắn khỏi các từ chỉ phép tích chập.
- **045fd6** có cả 70 và 79 nhưng tên phương pháp, backbone và số tham số nằm ở các đoạn khác nhau. Văn bản có hai giá trị dính thành `121.361.1`. Không thể tự tin gán từng số theo thứ tự hàng bằng văn bản này.
- **03e450** có 78 và 80 ở cả ba cách. Tỷ lệ train/test khác train/tổng. Cần biểu diễn tử số và mẫu số rõ ràng khi trả lời. C dùng 78–80. **053401** dùng 124–126 cho C, với cùng các giá trị MAE đã được xác nhận trên bản 036.

## Vì sao một câu ngắn có thể mất hai phút?

Trong phép đo cặp, bản thử nghiệm sao chép yêu cầu kiểm tra vừa được tạo, giữ nguyên nội dung, schema, nhiệt độ và trần 8.192. Lần gọi đầu là quan sát phụ, lần thứ hai quyết định luồng ứng dụng. Không cộng thời gian hai lần kiểm tra rồi so với độ trễ chat thông thường. Không dùng quyết định của reviewer làm nhãn đúng.

| Lượt | Đầu vào reviewer | Chế độ none | Chế độ low |
|---|---:|---|---|
| p1 · MAE, ngữ cảnh gốc | 3.253 token ở lần hoàn tất | 1,375 s, 46 token, từ chối | Chưa hoàn thành khi trình duyệt hủy ở 150,014 s |
| p2 · MAE, ba đoạn | 909 token | 0,731 s, 12 token, chấp nhận | 124,348 s, 8.192 token, bị cắt |
| p3 · baseline, đoạn chọn thủ công | 1.901 token | 0,978 s, 40 token, từ chối | 112,983 s, 6.880 token, chấp nhận |

P3 trả đúng danh sách năm phương pháp và TopK + MDL theo nhãn. Cả bốn trích dẫn mở đúng bài. Ba trích dẫn trỏ đến các đoạn con của passage 1522 ở trang 4, một trỏ đến passage 1533 ở trang 6. Phần danh sách có căn cứ. Đoạn S4 thiếu tiêu đề Average và không hiện đủ năm dòng có tên. **Đáp án đúng nhưng các đoạn được trích chưa tự chứng minh phương pháp đứng đầu**. Không cộng kết quả này vào điểm trả lời đúng có đủ dẫn chứng. Đây cũng là phản ví dụ cho việc coi verdict `publish` hoặc vị trí trích dẫn hợp lệ là đủ.

Ở p1, reader `low` dùng 36,202 s, 3.468 token đầu vào và 1.924 token đầu ra. Lượt a0 với cùng câu hỏi, cùng ID hiển thị và reader `none` dùng 1,098 s, 3.468 token đầu vào và 22 token đầu ra. Cả hai chọn đoạn 125. Hai lần gọi diễn ra ở thời điểm khác nhau và không lưu bản nháp, nên không thể suy ra nội dung sinh giống nhau hoặc một hệ số tăng tốc đáng tin cậy.

Ở p2, `finish_reason=length` là lỗi vận hành có số liệu xác nhận. [Client NVIDIA](../../crates/llm/src/nvidia.rs#L386) loại kết quả khi lý do dừng khác `stop`. [Agent mặc định](../../crates/notebook/src/agent.rs#L449) có thể gọi tiếp tổng hợp và kiểm tra cuối khi nhận `InvalidResponse`. Ở bản giới hạn, nhánh đó dừng và trả `not_found`. Cả hai cách đều có thể che mất nguyên nhân thực sự nếu chỉ nhìn kết quả cuối. Không chấm lần bị cắt như một quyết định từ chối của reviewer.

Có thêm rủi ro đo chi phí. [Metered](../../crates/llm/src/metered.rs#L221) chỉ ghi usage sau khi nhận phản hồi hợp lệ. Lần bị cắt có thể không xuất hiện trong tổng token trên ứng dụng. Số token trong báo cáo lấy từ phản hồi HTTP trước khi giải mã. Chưa đối soát hóa đơn provider.

### Duyệt sai và trần đầu ra

Ở d0, reader `none`, reviewer `low`, ngữ cảnh A, ứng dụng xuất **IDW** sau 145,701 s. Reviewer mất 140,985 s và sinh 7.772 token. Playwright xác nhận S1 trỏ đúng passage 808. Ngay trong trích dẫn, ba MAE theo thứ tự k-NN, Linear, IDW là 0,046, 0,034 và 0,038. Vì cần MAE nhỏ nhất, nhãn **Linear** khớp bảng. Hệ thống không gắn cờ dù so sánh sai.

Ở s0 giữ cấu hình d0, đổi riêng giới hạn reviewer thành 512. Cả hai lần reader chọn ID 125, số token vào của reviewer đều là 3.254. Reviewer s0 dùng 8,834 s, dừng với `length` tại 512 token. Cả lượt mất 14,206 s rồi hiện thiếu bằng chứng. Hai lần reader được gọi độc lập, không đảm bảo bản nháp trùng từng byte. Trần ngắn chặn được thời gian chờ kéo dài ở ca này nhưng không tạo ra một kết quả kiểm tra hợp lệ.

## Giới hạn vòng lặp

A4 và U4 cùng câu 08a9f1, cùng ứng viên, cùng cấu hình `none` ở hai vai trò. A4 giới hạn một lần sửa và kết thúc sau 8,802 s, U4 dùng vòng lặp hiện tại và kết thúc sau 9,548 s. Cả hai đều từ chối. A4 lặp đề xuất và dừng trước tổng hợp. U4 sinh đề xuất lần hai khác và được reviewer kiểm tra. Chênh lệch 0,746 s không phải ước lượng tác dụng của giới hạn. Ngay cả khi giữ nhiệt độ 0, đường đi thực tế có thể khác.

## Điều kiện sử dụng số liệu

- Năm lượt dò tập ứng viên không sinh câu trả lời. Một số truy vấn dò chạy khi p1 đang chờ reviewer. Không dùng p1 để suy tốc độ mặc định hay tính trung vị. Các lượt chat có sinh câu trả lời chạy nối tiếp.
- Các cặp reviewer trong lần thử này đều chạy `none` trước. Chưa loại được hiệu ứng thứ tự, cache, tải provider. Các câu đều đã được xem trong phát triển. Không báo p95 hay tuyên bố ưu thế trên AirQA hoặc NotebookLM.
- Bản server gắn đồng hồ build trực tiếp bằng Cargo gặp lỗi nạp WASM và hydration của giao diện thử. API chat và API đọc passage được gọi trực tiếp từ trang Playwright. Bản build chuẩn bằng cargo-leptos được kiểm tra riêng trên loopback, trang chủ tải không có lỗi console. Chưa đo thời gian thao tác người dùng trên giao diện.
- Thử nghiệm không sửa runtime phát hành. Bản build đo đạc, bản sao dữ liệu và log chi tiết nằm ở thư mục cục bộ bị ignore. CSV chỉ ghi phép đo cùng ID tương đối, không chứa tài liệu hay prompt. Các kiểm tra ở đây là Playwright trên dữ liệu thật, không phải bộ test hồi quy Rust.
