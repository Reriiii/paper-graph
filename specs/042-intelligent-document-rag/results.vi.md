# 042 · Kiểm chứng hỏi đáp từ PDF ngày 22/12/2026

Đối chiếu [041](../041-recover-pdf-evidence/validation.vi.md) với [mẫu đã chọn trước](evaluation.md). Thử trên bản sao dữ liệu công khai, không thay đổi kho tài liệu của người dùng. Playwright CLI gửi từng câu trong hội thoại mới, chọn đúng một bài, đo từ khi gửi đến hết stream và đọc lại hội thoại. Với từng trích dẫn, mở vùng đánh dấu, kiểm tra đúng bài và kiểm tra chuỗi sau chuẩn hóa khoảng trắng. Không dùng đáp án chuẩn trong prompt.

## Ba PDF giữ riêng

Ghim NVIDIA Nemotron 3.5 Super, BGE-M3 và BGE Reranker như ở 041, lấy 10 đoạn. Tối đa hai lượt đồng thời trong lúc máy cũng chạy kiểm tra Rust. Giới hạn 150 giây mỗi lượt. Các thời lượng bên dưới tính theo giây. Token chỉ tính Reader và Reviewer, loại trừ nhập tài liệu và tìm kiếm.

| AirQA | Kết quả sau khi tách ký hiệu trích dẫn | Truy xuất | Reader | Reviewer | Tổng | Token vào / ra |
|---|---|---:|---:|---:|---:|---:|
| 12a70e | ['VE', 'VR'] | 11,33 | 29,45 | 33,63 | 74,44 | 7.938 / 3.530 |
| 16e480 | the second stage (fine-tuning stage) | 4,26 | 6,83 | 4,71 | 15,81 | 6.541 / 514 |
| 179702 | Open | 4,90 | 49,21 | 34,53 | 88,65 | 7.362 / 2.788 |

Cả ba câu khớp nghĩa khi đối chiếu thủ công. Câu thứ nhất khớp danh sách bỏ qua thứ tự, câu thứ ba khớp chuỗi bỏ qua hoa thường. Câu thứ hai dùng tham chiếu của AirQA để đọc đối chiếu, chưa chấm bằng LLM giám khảo. Không quy đổi thành điểm AirQA hoặc xếp hạng.

Cả 7 trích dẫn đều mở được đúng văn bản. Độ đủ của bằng chứng thấp hơn.

- **12a70e** có kết luận vượt CCLM trừ retrieval và định nghĩa VE, VR. Thiếu phần bảng thể hiện toàn bộ nhiệm vụ và điều kiện zero-shot.
- **16e480** có câu trực tiếp xác nhận sử dụng dữ liệu gán nhãn ở giai đoạn fine-tuning.
- **179702** có quy tắc phân loại câu hỏi bắt đầu bằng “how” và thứ tự xét. Trích dẫn liệt kê một phần các ngoại lệ, nên người đọc chưa loại trừ được toàn bộ ngoại lệ chỉ bằng đoạn dẫn.

Mỗi lượt có một lần truy xuất, một lần đọc và một lần kiểm duyệt. Không thấy vòng sửa câu trả lời. Hai bước sinh văn bản chiếm 158,36 trong 178,90 giây cộng dồn của ba lượt, khoảng 88,5%. Xếp hạng nội bộ mất 15–51 ms mỗi lượt. Phần còn lại chủ yếu là embedding và reranking từ xa. Thời gian gọi provider bao gồm mạng và thời gian chờ, không thể tách riêng suy luận. Không có đối chứng 041 trên ba bài này để kết luận độ chính xác tăng.

## Hồi quy trên tài liệu đã dùng trong phát triển

Với Auto, năm lượt gồm Damped Spring tiếng Anh và tiếng Việt, hai cách hỏi biểu đồ và Shallow Water trả lần lượt TRS-ODEN, TRS-ODEN, Llama-7B, Llama-7B và Linear trong 13, 10, 9, 11 và 8 ms. Hai câu yêu cầu nhóm sai số lượng hoặc chú thích Hình 9876 đều trả thiếu bằng chứng sau 8 ms. Trên giao diện, bấm gửi đến lúc thấy trích dẫn Damped Spring mất 108 ms. Bấm S2 mở đúng hàng trang 4. Ở 041, một lượt sau khi cache Auto hết hạn mất 9.142 ms. Đây là các lần đo đơn lẻ.

Sau xử lý lại, **0b1cad** trả Italian trong 6 ms. Ba đoạn ở trang 4 cùng thuộc một hàng, cho thấy điều kiện 13B có nền, Base tương ứng không loại bỏ, Spanish 16.351, Italian 13.694 và Portuguese 13.667. Bản 041 dùng hết giới hạn đầu ra sau 129,23 giây. Sáu lượt dương tính trên có 17/17 trích dẫn đúng vị trí. Không có yêu cầu model do tám lượt Auto này tạo ra. Nhập tài liệu vẫn dùng provider riêng.

Trên bản build cuối sau khi sửa xử lý dấu câu và tổng quát hóa nhãn biểu đồ, chạy lại tám ca Auto và thêm một lần cố ý chọn sai PDF. Sáu câu trả đúng trong 6–14 ms với 17/17 trích dẫn khớp nguồn. Cả ba câu âm tính đều từ chối đúng, không có trích dẫn. Lặp ngay Damped Spring và 0b1cad mất 9 và 6 ms. Log có một lượt HTTP khi khởi động, không có lượt gọi model mới khi hỏi. Không chạy lại ba câu giữ riêng để tránh sử dụng thêm hạn mức.

**13a0a5** là ca hồi quy chưa đạt khi ghim model. Dù đã phục hồi 12 hàng với tiêu đề nhiều tầng, câu hỏi chung về teacher tốt nhất vẫn đi qua Reader. Truy xuất mất 6,77 giây, Reader dùng 4.613 token vào và 5.327 token ra trong 132,77 giây. Sau 10,46 giây chờ Reviewer, trình duyệt hủy ở mốc 150 giây. Hội thoại lưu lỗi và không có trích dẫn. 041 từng trả lời đúng về nghĩa trong 71,15 giây. Chưa thể kết luận bố cục mới cải thiện chất lượng trả lời trên ca này.

## Phạm vi triển khai và kiểm tra

- `cargo xtask check` đạt fmt, Clippy, test workspace, SSR và WASM. Tổng các dòng kết quả có 723 lượt test đạt và 7 lượt được đánh dấu bỏ qua. `cargo leptos build` thành công với OCR. Test offline bao gồm thay đổi phạm vi, quota, hủy, bảng thiếu ô, đồng hạng, nhãn nhiều tầng, công thức có số và tái sử dụng phê duyệt.
- Câu so sánh cần khớp dạng hỗ trợ và có đủ dữ liệu trong một bài. Độ tin cậy dựa vào điều kiện kiểm tra bố cục, nhãn và độ tách biệt của giá trị. Không có xác suất hiệu chuẩn cho từng ô. Không suy diễn mọi loại hình từ chú thích. Giữ OCR và ảnh trang hiện có. Chưa chạy lại 14ec99 và 08a9f1.
- PDF cũ cần xử lý lại để có hàng mới. Chỉ tái sử dụng vector có định danh model khi nội dung giống hệt trong cùng bài. Không tự động xử lý lại toàn kho. Trên năm PDF thử, riêng các lượt sinh metadata đã tốn khoảng 17–99 giây mỗi lượt.
- Auto của chat thường chỉ kiểm tra model khi cần. Luồng so sánh cặp từ đồ thị vẫn lựa chọn trước. Lượt sinh mới vẫn cần kiểm duyệt. Chỉ dùng lại một phê duyệt trong 60 giây nếu trùng đầy đủ yêu cầu, schema và phiên bản nguồn. Cache nằm trong bộ nhớ và được dọn khi kiểm tra tiếp, thay thế hoặc tắt tiến trình.
- Kaggle Vision chỉ bật khi cấu hình riêng trong môi trường server. Chưa kiểm chứng suy luận với endpoint thật. Chưa có cơ sở để công bố mức chất lượng chung, so sánh với NotebookLM hoặc phát hành dựa trên mẫu này.
