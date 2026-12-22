# Kiểm chứng chat 041 trên PDF khác và trên giao diện Auto

22/12/2026 · Windows, bản debug `a1ee23f` · [Các ca đã dùng để sửa lỗi](results.vi.md)

**Kết luận.** Trong 18 lượt với cấu hình cố định, 10 lượt có câu trả lời, 5 lượt từ chối đúng và 3 lượt lỗi. Trong bốn câu trên PDF vừa nhập, chỉ một câu khớp chuỗi đáp án, hai câu đúng về ý nghĩa nếu tính khác biệt gạch nối. Mẫu chọn có chủ đích và nhỏ. Chưa thể dùng các tỷ lệ này để xếp hạng AirQA hoặc so sánh với NotebookLM.

## Thiết kế

Chạy Playwright CLI trên localhost với bản sao workspace AirQA. Giữ nguyên mã và model suốt thử nghiệm. Nhập thêm bốn bài công khai theo ID câu hỏi dưới đây. Cả bốn xử lý xong. Một PDF cũ đã ở trạng thái lỗi từ trước, không thuộc mẫu. Các bài mới chỉ mới đối với bản sao 041, chưa xác minh độc lập chúng chưa từng được dùng trong quá trình phát triển.

Trong trình duyệt, gửi 18 lượt qua API chat, mỗi câu chọn một PDF và tạo hội thoại mới. Ghim NVIDIA Nemotron 3.5 Super, BGE-M3, BGE Reranker và 10 đoạn. Giới hạn 150 giây từ lúc gửi đến khi đọc hết stream. Giữ lỗi trong mẫu số. Một số yêu cầu chạy chồng thời gian, tối đa ba câu, và hai câu diễn đạt lại chạy trong lúc nhập tài liệu. Đây là trải nghiệm trong phiên thử, chưa đo độ trễ khi chỉ có một người dùng và máy rảnh. Thử riêng bốn lượt qua các nút trên giao diện Auto.

## Bốn câu AirQA trên tài liệu vừa nhập

Giữ nguyên câu và yêu cầu định dạng của AirQA. Đối chiếu trường `evaluator.eval_kwargs.gold` sau khi loại marker trích dẫn, cắt khoảng trắng đầu cuối và so không phân biệt hoa thường. Không sửa dấu gạch nối. Báo riêng ý nghĩa và chất lượng bằng chứng. Không dùng mô hình chấm thay thế.

| Câu | Loại | Kết quả | Nhận xét |
|---|---|---|---|
| 13c85a | Văn bản | IMDB | Khớp. Đoạn ở trang 2–3 nêu cả tên cơ sở dữ liệu và điều kiện chọn 250 phim. |
| 13a0a5 | Bảng | OpenCLIP-VIT-H/14 | Khác nhãn OpenCLIP-VITH/14 một gạch nối. Chuỗi trả về xuất hiện trong văn bản trích xuất trang 5 và đúng model theo nghĩa. Đoạn dẫn có số nhưng thiếu tiêu đề cột để tự kiểm tra thứ hạng. |
| 0b1cad | Bảng | Hết giới hạn đầu ra | Nhãn Italian. Thông tin phân biệt 13B với 7B phụ thuộc màu nền dòng. Văn bản trang 4 còn chú thích về màu nhưng tên ngôn ngữ và số liệu tách rời. |
| 14ec99 | Hình | Hết 150 giây khi duyệt | Nhãn Error#3. Reader dùng 5.422 token đầu ra. Khi trình duyệt hủy, Reviewer vẫn đang chờ header. Không có câu trả lời đã duyệt. |

## Đối chứng và thay đổi cách hỏi

- Chín câu có đường xử lý cục bộ đều như dự kiến, mất 5–10 ms. Năm câu trả TRS-ODEN, Llama-7B, Linear, LatentODE trên Pendulum và chú thích Figure 2 khi hỏi bằng tiếng Việt. Bốn câu từ chối đúng khi sai số thành viên, sai tập model, thiếu hàng hoặc không tồn tại hình. Câu riêng về HODEN trên Copper Moon cũng bị từ chối trong 5 ms. Cả năm lượt từ chối đều không gắn trích dẫn.
- Đổi cách hỏi Damped Spring sang tiếng Việt, đáp án đúng nhưng chỉ dẫn hàng số. Đoạn xác định thành viên nhóm bị thiếu. Hỏi Figure 2 theo cách khác vẫn ra Llama-7B, dùng tám trích dẫn cho bốn đoạn vì các chuỗi số bị tách đôi. Cả hai câu đi qua Reader và Reviewer.
- Hỏi tiếng Việt về cơ sở dữ liệu phim cũng trả IMDB và dẫn đúng đoạn như câu gốc tiếng Anh. Đây là một cặp đối chứng, chưa đo năng lực song ngữ tổng thể.
- Sơ đồ Monarch Mixer (08a9f1, từng lỗi ở 040) vẫn hết giờ ở Reader. Server ghi nhận đã tìm 10 đoạn, hủy khi còn chờ HTTP header sau 144,41 giây. Hội thoại lưu trạng thái lỗi và không có trích dẫn. Không có kết quả VLM cục bộ được xác nhận.

## Thời gian theo giai đoạn

Đơn vị giây. Cột truy xuất lấy mốc vào Reader. Các cột sau dùng trace của model và thời gian trình duyệt, có làm tròn.

| Câu | Truy xuất | Reader | Reviewer | Toàn lượt |
|---|---:|---:|---:|---:|
| Damped Spring tiếng Việt | 5,54 | 5,66 | 15,41 | 26,61 |
| Figure 2 đổi cách hỏi | 5,19 | 11,40 | 11,13 | 27,73 |
| 13c85a | 5,25 | 2,61 | 2,66 | 10,53 |
| Câu phim tiếng Việt | 4,67 | 3,38 | 3,50 | 11,55 |
| 13a0a5 | 4,66 | 29,39 | 37,09 | 71,15 |
| 0b1cad | 5,34 | 123,88 | — | 129,23 |
| 08a9f1 | 5,60 | 144,41 | — | 150,01 |
| 14ec99 | 5,27 | 121,59 | 23,15 (hủy) | 150,01 |

Với 0b1cad, Reader nhận 4.112 token và dùng hết 8.192 token đầu ra trước khi trả được JSON hợp lệ dù câu hỏi đòi một từ. Đây là trần đầu ra của lượt gọi. Log không cho thấy tài khoản hết hạn mức. Với 08a9f1, không có số token đầu ra. Không thể tách thời gian xếp hàng khỏi thời gian suy luận khi đang chờ header.

## Giao diện Auto

Dùng cùng câu hỏi Damped Spring, lần đầu chọn nhầm nguồn có chủ đích. Hệ thống từ chối đúng sau 7.396 ms theo Resource Timing của trình duyệt. Đổi sang bài TANGO khi cache còn hiệu lực, trả đúng trong 14 ms cho yêu cầu HTTP. Sau khi cache hết hạn, cùng bài và câu hỏi mất 8.574 ms qua HTTP, 9.142 ms từ thao tác gửi đến khi thấy trích dẫn. Lặp ngay mất 13 ms qua HTTP, 141 ms tới khi thấy trích dẫn. Activity của cả bốn lượt đều ghi 3 ms.

[API chat](../../crates/web/src/api/ask.rs#L138) kiểm tra embedding, reranker và Reader trước khi gọi dịch vụ chat. [Cache kiểm tra](../../crates/web/src/api/health.rs#L177) có hạn 60 giây. Trong cả hai lượt chậm, reranker NVIDIA trả HTTP 400 với trạng thái DEGRADED, sau đó Auto vẫn hoàn thành. [Đồng hồ Activity](../../crates/notebook/src/ask.rs#L630) bắt đầu muộn hơn. Thời gian chờ kiểm tra model chưa được hiển thị trong bản ghi cuối cùng.

## Định vị và trích xuất

Trong 18 lượt cấu hình cố định, 23/23 trích dẫn đúng bài và khớp nội dung vùng đánh dấu sau chuẩn hóa khoảng trắng. Cả hai lượt bị hủy đều lưu trạng thái lỗi với 0 trích dẫn. Thử bấm trích dẫn S2 của TANGO trên giao diện Auto đã mở đúng hàng Damped Spring. Trích dẫn khớp văn bản chưa đảm bảo chứng minh đủ mọi điều kiện của câu hỏi.

Thử riêng chức năng tìm kiếm từ khóa, giới hạn một bài và 10 kết quả. Dùng các cụm “13B perplexity removal”, “teacher Table 1”, “250 series”, “StrategyQA error”. Với bốn bài mới, kết quả đầu tiên lần lượt trỏ tới các trang 4, 5, 2 và 5, đều là trang cần xem. Bảy truy vấn từ khóa gồm cả ba bài cũ đều không trả đoạn ngoài phạm vi. Đây là phép thử chức năng tìm kiếm riêng. Trace chat chỉ ghi số đoạn được chọn nên chưa thể kết luận về khả năng lấy đúng các ô của bộ truy xuất hybrid.

Trên hai bài có câu bảng mới, không có khối `TableRow`. Bài có câu hình mới không có `ChartSeries`. Việc tìm đúng trang vẫn để lại bài toán ghép hàng, cột, ký hiệu và màu sắc. Chú thích Figure 6 ở trang 5 mô tả tỷ lệ các loại lỗi, văn bản trích xuất giữ nhãn nhưng chưa có tỷ lệ theo từng model và tập dữ liệu.

## Thứ tự cải tiến đề xuất

1. Đưa bước tính trên nguồn đã được kiểm tra quyền và phiên bản lên trước khi kiểm tra provider nếu có thể hoàn tất cục bộ. Đo toàn bộ khoảng chờ từ đầu yêu cầu, hiển thị cả kiểm tra model trong Activity. Kiểm lại với cache trống, cache còn hạn và provider suy giảm.
2. Khi thiếu cấu trúc, kiểm tra trước xem bằng chứng có đủ để so sánh hay không. Ưu tiên bảo toàn nền dòng, tiêu đề nhiều tầng và ánh xạ chú giải. Nếu cần đọc hình, dùng vùng PDF xác định được với bộ đọc đã cấu hình. Giới hạn thời gian Reader và trả lý do cụ thể khi thiếu dữ liệu.
3. Kiểm tra đủ căn cứ cho từng điều kiện, nhất là thành viên nhóm và tiêu đề cột. Dùng cùng yêu cầu bằng chứng ở cả tiếng Việt và tiếng Anh. Đo lại trên PDF khác trước khi công bố chất lượng.
