# 058 · Kiểm tra từng phần của câu hỏi

## Thay đổi

Trước đây Chat có thể duyệt một câu trả lời thiếu ý vì chỉ hỏi mô hình kiểm tra một quyết định chung. Ca kiểm thử hồi quy cho thấy bản 057 chấp nhận hai nhận định về cảm biến dù câu hỏi còn yêu cầu địa điểm.

- [Bộ tách câu](../../crates/search/src/hybrid/adaptive.rs) dùng lại các mệnh đề đã tách cho tìm kiếm. Có thêm một số mẫu tiếng Việt sau dấu hỏi. Phân biệt mệnh đề dẫn nhập và yêu cầu định dạng ngăn cách bằng dấu chấm phẩy.
- [Chat](../../crates/notebook/src/agent.rs) đưa các phần vào dữ liệu JSON cùng câu hỏi gốc. Nếu bản nháp thiếu nhận định có trích dẫn riêng, dùng lượt đọc còn lại để sửa. Khi còn chỗ trong cửa sổ đầu tiên, bổ sung trích đoạn khớp từng phần từ chính bài người dùng chọn. Không thêm giai đoạn gọi dịch vụ.
- [Bước duyệt](../../crates/notebook/src/agent/evidence.rs) kiểm tra ánh xạ từng phần tới nhận định đã kiểm tra trích dẫn. Không chấp nhận quyết định duyệt chung, chỉ mục thừa, thiếu, sai phạm vi hoặc nội dung trùng sau khi chuyển về chữ thường. Hai ý có thể trích cùng một đoạn nguồn.
- [Bộ chọn đoạn](../../crates/notebook/src/agent/coverage.rs) ưu tiên mô tả phương pháp do tác giả sử dụng khi câu hỏi nhiều phần yêu cầu liệt kê. Dành chỗ cho các đoạn chính trước văn bản liền kề. Giữ nguyên tối đa 32 trích đoạn và hai lượt đọc.
- [Kiểm tra chi tiết trong ngoặc](../../crates/notebook/src/agent/evidence.rs#L813) tìm các cặp từ đi liền nhau trong bài nhưng vắng trong trích dẫn của nhận định chứa chúng. Tối đa tám cặp, mỗi từ dài ít nhất bốn byte. Nếu phát hiện thì yêu cầu sửa hoặc từ chối khi hết lượt. Không tự gắn đoạn vừa tìm được vào câu trả lời.

Nguồn và câu hỏi luôn là dữ liệu. Không chèn nội dung nguồn vào chỉ thị, không tin ID do mô hình tự tạo, không thêm đích gửi dữ liệu. Không thay đổi lưu trữ, API hay phụ thuộc. Đã kiểm tra đường đi từ phạm vi bài, trích đoạn được phép tới từng nhận định. Không kiểm tra lại bộ tải URL hoặc trình phân tích PDF trong đợt này.

## Kiểm thử

`cargo xtask check` hoàn tất với 851 lượt đạt, 12 lượt bỏ qua theo cấu hình. Định dạng, Clippy, SSR và WASM đều đạt. Trong đó có 89/89 kiểm thử về trích dẫn và bằng chứng. Bổ sung chín ca Chat và một ca tách câu. Các ca mới kiểm tra cả trường hợp hai nhận định dùng chung một đoạn, trích nhầm đặc tính của nhóm đối chứng, trùng nội dung, ánh xạ sai và mô hình kiểm tra từ chối.

## Đo cục bộ

Dùng cùng bộ QASPER dev v0.3 offset 600–799 và phép đo của [057](../057-answer-coverage/results.vi.md). Trong 200 câu có 189 câu có nhãn vị trí. Mô hình giả từ chối để ghi nhận cửa sổ bằng chứng đầu tiên. Không dùng nhãn để quyết định truy xuất.

| Phép đo | 057 | 058 |
| --- | ---: | ---: |
| Câu thấy ít nhất một đoạn chuẩn ở lượt đọc đầu, từ khóa | 150/189 | 151/189 |
| Câu thấy ít nhất một đoạn chuẩn ở lượt đọc đầu, cục bộ | 149/189 | 149/189 |
| Số đoạn chuẩn thấy được theo từng câu, từ khóa | 275 | 277 |
| Số đoạn chuẩn thấy được theo từng câu, cục bộ | 282 | 283 |
| Câu có đoạn chuẩn trong 10 kết quả đầu, từ khóa | 160/189 | 160/189 |
| Câu có đoạn chuẩn trong 10 kết quả đầu, cục bộ | 161/189 | 161/189 |

Tìm kiếm cục bộ vẫn ở 85,19% trong 10 kết quả đầu, dưới [mục tiêu 95%](../../docs/stability-baseline.vi.md). Chỉ số này đo vị trí đoạn văn. Không suy ra độ chính xác câu trả lời từ số đoạn khớp.

## Đối chiếu trực tiếp

Dùng đúng câu 721, cùng bài 1910.03634, cùng ID câu hỏi, 10 đoạn, local-sparse, local-terms, phép chiếu trimmed, Nemotron Super qua NVIDIA miễn phí và giới hạn 180 giây. Đo thời gian xử lý câu hỏi gồm truy xuất và xếp hạng cục bộ, đọc và duyệt. Không tính lập chỉ mục. Ghi nhận một lượt đầu cho mỗi phiên bản và một lượt lặp riêng cho bản cuối. Điểm F1 trên thang 0–100, bao gồm toàn bộ câu trả lời nhiều dòng.

| Phiên bản | Answer F1 | Evidence F1 | Giây | Đối chiếu thủ công |
| --- | ---: | ---: | ---: | --- |
| 057 | 0 | 0 | 60,00 | Gộp hai phần, thêm global attention dù đoạn dẫn không nêu. |
| 058 tách phần | 0 | 0 | 23,93 | Hai nhận định riêng. Đoạn thứ hai xác nhận global attention. Thiếu mô tả actor-critic. |
| 058 thêm đoạn phương pháp | 4,08 | 25,00 | 103,95 | Có sửa bản nháp thiếu phần. Trích được đoạn chuẩn, vẫn thêm global attention mà không dẫn đúng đoạn. |
| 058 cuối | 0 | 25,00 | 25,93 | Dẫn đúng mô tả CNN, LSTM, global attention và so sánh với local attention. Vẫn bỏ qua actor-critic dù đoạn chuẩn đã hiển thị. |
| 058 cuối, chạy lặp | 3,64 | 0 | 30,36 | Trích dẫn đủ cho chi tiết về global attention nhưng cả hai đoạn chuẩn đã thấy đều không được chọn. Vẫn thiếu actor-critic. |

Cặp đầu của 057 và bản cuối có 1/1 câu hoàn tất ở mỗi bản, không có lỗi dịch vụ, hết hạn, lỗi ánh xạ hoặc từ chối. Không có dòng thiếu. Chênh lệch Answer F1 bằng 0 và Evidence F1 tăng 25 điểm trong cặp này. Lượt lặp không được tính vào cặp. Bỏ bài duy nhất thì không còn mẫu. Không thể kết luận bản mới nhanh hơn hoặc tốt hơn một cách ổn định. Các thư mục cục bộ có tiền tố `dev-721-1-` và hậu tố theo thứ tự bảng là `1798604995999407300`, `1798605176786079300`, `1798605316939738600`, `1798605735801435600` và `1798605801721493000`.

Đáp án chuẩn nêu kiến trúc actor-critic và các loại mô hình sequence to sequence. Ở lượt đầu của bản cuối, đoạn về actor-critic nằm trong đầu vào nhưng AI không dẫn. Một đoạn chuẩn khác nằm ngoài tập ứng viên, một đoạn bị loại khỏi cửa sổ đọc, một đoạn được dẫn. Bộ chấm giữ đủ hai phần trả lời. Cách tính F1 loại dấu gạch nối, nên “sequence-to-sequence” thành một từ và không khớp cụm tách rời. Đây là một yếu tố của điểm thấp bên cạnh việc thiếu ý. Không thay đổi bộ chấm.

## Giới hạn và quyết định

Chỉ bật kiểm tra ánh xạ trong Chat trên một bài được chọn rõ ràng và có toàn văn trong giới hạn xử lý, trừ luồng xác định nguồn gốc bộ dữ liệu. Bộ tách dùng chung nhận tối đa ba phần trong 1.600 ký tự đầu và một số mẫu câu tiếng Anh, tiếng Việt. Những câu hỏi ngầm nhiều ý và danh sách dài vẫn có thể bị bỏ sót. Quy tắc chọn cụm trong ngoặc có thể bỏ sót diễn đạt lại hoặc từ chối một bản dịch đúng. Một ánh xạ hợp lệ chưa đủ chứng minh mô hình đã hiểu đúng yêu cầu.

Giữ nguyên mốc hiện tại. Ưu tiên kiểm tra danh sách ý bắt buộc trên tập độc lập, gồm cả các câu mà nhận định được dẫn đúng nhưng bỏ sót phương pháp chính. Đo thêm tỷ lệ từ chối nhầm và chi phí đọc lại. Xem [lệnh tái hiện](quickstart.md).
