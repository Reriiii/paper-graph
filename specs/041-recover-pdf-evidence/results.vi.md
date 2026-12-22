# 041 · Khôi phục bằng chứng từ bảng và biểu đồ PDF

Ngày 22/12/2026. Xem [chẩn đoán trước khi sửa](../../docs/qa-tables-figures.vi.md) và [phạm vi triển khai](spec.md).

Xem thêm [kiểm chứng trên bốn PDF khác và thời gian chờ của Auto](validation.vi.md).

## Đo lại hai ca lỗi

Hai câu đã được dùng để thiết kế bản sửa. Kết quả đo khả năng khắc phục lỗi đã biết, chưa dùng để ước lượng độ chính xác trên bài mới hoặc xếp hạng AirQA.

| Câu | Bản 040 | Kết quả 041 qua chat | Thời gian 5 lượt (ms) | Trung vị |
|---|---|---|---|---|
| b91a8c, Damped Spring | Hết hạn 150 giây khi chờ Reader | TRS-ODEN, 2 trích dẫn trang 4 | 41, 8, 6, 7, 7 | 7 ms |
| ba924c, MMLU AA | Hết hạn 150 giây khi chờ Reader | Llama-7B, 4 trích dẫn trang 4 | 9, 8, 7, 7, 7 | 7 ms |

Dùng bản debug trên localhost, Playwright CLI, bản sao workspace công khai và hai PDF đã xử lý lại. Mỗi lượt mở hội thoại mới, chọn một bài và gửi nguyên câu kèm chỉ dẫn định dạng. Giữ cấu hình NVIDIA Nemotron 3.5 Super VL, BGE cho embedding và reranking, 10 đoạn. Đo từ khi gửi yêu cầu chat đến khi đọc hết luồng trả lời. Thời gian không gồm nhập PDF, lập chỉ mục, mở trích dẫn hoặc vẽ giao diện. So tên trả lời sau khi tách ký hiệu trích dẫn. Không dùng giám khảo LLM.

Trace cả 10 lượt đi qua tìm kiếm và tính toán cục bộ. Bản mới đọc các đoạn của bài đã chọn trong giới hạn 512 đoạn và 512 KiB rồi kiểm chứng trực tiếp. Không phát sinh yêu cầu embedding, rerank hay sinh câu trả lời trong các lượt này. Khi xử lý lại PDF, các bước metadata và embedding vẫn có thể gọi dịch vụ đã cấu hình và tốn hạn mức.

## Bằng chứng kiểm tra được

- **Bảng.** Trang 4 có một lưới nhưng đường cũ không tạo được hàng. Tọa độ chữ khôi phục bốn hàng. Đoạn định nghĩa nhóm chỉ liệt kê LatentODE, HODEN và TRS-ODEN. Trên Damped Spring, MSE lần lượt là 3,3419, 8,7950 và 1,7595 theo thang in trong bảng. TANGO có giá trị 0,5944 nhưng nằm ngoài nhóm. Hai trích dẫn chứa định nghĩa và hàng kèm tiêu đề. Bản thử đầu dẫn thêm bốn đoạn không cần thiết.
- **Biểu đồ.** Trang 4 có bốn ô, mỗi ô gồm bốn đường với bảy điểm. Trung bình không trọng số của 28 điểm mỗi ô lần lượt là GPT-3.5 −0,28, GPT-4 −5,89, Llama-7B −13,38 và Mistral-7B +6,07. Đây là cách diễn giải từ “overall” do nhóm triển khai chọn. Ba cách tổng hợp đã đối chiếu trong chẩn đoán ban đầu cùng chọn Llama-7B.
- **Kiểm tra chéo.** Ghép 16 điểm cuối L = 6 với giá trị trung tâm cùng model và tác vụ ở Table 2 bằng Playwright. Sau làm tròn hai chữ số thập phân, 15 cặp khớp. Mistral-7B trên Gigaword là −22,64 so với −22,56. Sai số tuyệt đối trung bình 0,005 và lớn nhất 0,08 theo đơn vị trên trục. Chưa có nhãn độc lập cho 96 điểm còn lại.
- **Kiểm tra biến thể.** Forced Spring trả HODEN (16 ms). Hỏi trung bình cao nhất và thấp nhất ở Figure 2 lần lượt trả Mistral-7B (8 ms) và Llama-7B (7 ms). Hỏi hàng không tồn tại hoặc thay một model bằng tên ngoài biểu đồ đều trả thiếu bằng chứng, không dẫn nguồn (8 ms và 7 ms).
- **Trích dẫn.** Trong 15 lượt gồm 10 lượt đo và 5 biến thể, 40/40 trích dẫn chứa nội dung khớp vùng đánh dấu sau chuẩn hóa khoảng trắng. Trên giao diện, mở S1 của Llama-7B hiển thị đoạn giá trị trung bình và mở bản xem trước đúng trang 4. Khi xử lý lại PDF biểu đồ, bốn trích dẫn của hội thoại cũ giữ nguyên nội dung và trang, mất liên kết đến ID đoạn cũ theo cơ chế lưu bản chụp.

## Phạm vi áp dụng

`cargo leptos build` và `cargo xtask check` đều thành công. Tổng cộng 716 lượt kiểm thử qua các cấu hình workspace và SSR đã đạt. Có 7 lượt bỏ qua theo cấu hình cho hiệu năng, phát lại benchmark và máy chủ thử nghiệm. Clippy đã kiểm tra cả WASM.

1. Với PDF đã có trong thư viện, dùng **Reprocess** cho từng bài cần cập nhật. Không thay đổi hàng loạt dữ liệu cá nhân. Không đổi schema, thêm model hoặc chuyển ảnh đến dịch vụ mới.
2. Đường tính trực tiếp hỗ trợ một số cách hỏi tiếng Anh về nhóm có định nghĩa rõ và biểu đồ có cùng thang tuyến tính, điểm cách đều, tên ô và chú giải màu. Kiểm tra ngoại tuyến gồm hàng thiếu, sai vị trí, nhiều định nghĩa, trục đảo hoặc phi tuyến, mất chú giải, thiếu ô và chênh lệch dưới 0,1. Ngưỡng 0,1 là quy tắc thận trọng, chưa được hiệu chuẩn cho mọi loại biểu đồ.
3. Sơ đồ có thể được định vị qua một cụm tên trong chú thích duy nhất, kể cả chú thích bị ngắt đoạn trên cùng trang. Chỉ dùng bộ đọc thị giác cục bộ đã cấu hình và cần hai lần đọc khớp nhau. Đã kiểm tra định tuyến bằng dữ liệu tổng hợp. Chưa chạy model thị giác thật với 08a9f1, chưa kiểm chứng quan hệ mũi tên, ảnh raster, bảng có ô gộp hay biểu đồ nhiều trục.
4. Bật debug cho `extract::subprocess`, `llm::nvidia` và `llm::metered` khi cần chẩn đoán. Log ghi số lượng đối tượng, cờ loại lưới, kích thước đầu vào, từng lần gọi HTTP, thời gian chờ header, thời gian hoàn tất, parse, retry và giai đoạn khi hủy. Thời điểm nhận header không cho biết thời điểm có token đầu. Chưa tái hiện lần hủy thực tế của bản 040 với trace mới.
