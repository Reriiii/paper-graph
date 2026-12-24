# Kiểm chứng 048 · 24/12/2026

## Kết quả tìm và đưa bằng chứng vào lượt đọc đầu

Mốc so sánh là 047 (669598a). Cả hai bản dùng FTS5, Cloudflare BGE-M3 và Cohere Rerank v5.0 Pro, tối đa 24 ứng viên trước rerank, 10 passage sau xếp hạng. Không tăng giới hạn 12 hoặc 32 excerpt trong prompt.

| Mẫu QASPER dev | Phạm vi | Hit@10 047 → 048 | MRR@10 | Recall@10 | Câu có bằng chứng trong prompt | Recall trong prompt |
|---|---|---:|---:|---:|---:|---:|
| 15 câu cũ | 6 bài | 8 → 11 | 0,364 → 0,435 | 46,1% → 59,4% | 7 → 10 | 44,4% → 55,6% |
| 15 câu cũ | 1 bài | 12 → 12 | 0,572 → 0,572 | 68,3% → 68,3% | 11 → 11 | 66,7% → 66,7% |
| 17 câu mới | 6 bài | 14 → 14 | 0,647 → 0,650 | 73,5% → 73,5% | 13 → 14 | 71,6% → 73,5% |
| 17 câu mới | 1 bài | 17 → 17 | 0,850 → 0,850 | 98,0% → 98,0% | 17 → 17 | 91,2% → 91,2% |

Với 6 bài, tổng số câu có ít nhất một đoạn bằng chứng trong prompt tăng từ 20/32 lên 24/32. Ở mẫu mới, hạng của một đoạn đúng tụt từ 7 xuống 10. Bản trộn thứ hạng đầu tiên làm mất đoạn này khỏi prompt. Khi có văn bản thường từ nhiều bài, bản cuối giữ nguyên ba passage đầu nếu đủ chỗ rồi chia số excerpt còn lại lần lượt cho các passage sau và trình bày lại theo thứ hạng. Trên một bài, chỉ dịch cửa sổ bị cắt khi tìm được nhiều từ khớp hơn. Không tự chuyển dịch nếu thiếu tín hiệu. Hàng bảng vẫn phải đầy đủ.

## Thời gian truy xuất

Mỗi ô là p50 / p90 tính bằng ms trên tổng thời gian embedding câu hỏi, xếp hạng cục bộ và rerank của từng lượt. Ba cột cuối là p50 riêng của từng bước trong 048.

| Mẫu | Phạm vi | 047 | 048 | Embedding | Cục bộ | Rerank |
|---|---|---:|---:|---:|---:|---:|
| Cũ | 6 bài | 2974 / 3646 | 3232 / 3975 | 2743 | 13,1 | 466 |
| Cũ | 1 bài | 2836 / 3056 | 2997 / 3639 | 2539 | 4,2 | 425 |
| Mới | 6 bài | 3117 / 3798 | 2803 / 3064 | 2302 | 7,1 | 460 |
| Mới | 1 bài | 2647 / 2970 | 3181 / 3498 | 2686 | 3,4 | 415 |

Chưa có bằng chứng giảm độ trễ ổn định. Phần lớn thời gian nằm ở bước gọi embedding qua adapter Cloudflare. Không tách riêng mạng, CLI và thời gian chạy model. Đo tuần tự một lượt, không xáo trộn. Không tính lập chỉ mục, kiểm tra Auto, đọc hay review.

## Cách đối chiếu

1. Sắp xếp khóa QASPER dev v0.3. Mẫu cũ lấy 6 bài sau 5 bài đầu (138 passage, 15 câu, 29 đoạn nhãn theo câu). Mẫu mới lấy 6 bài kế tiếp từ 1605.03481 tới 1608.01084 (118 passage, 17 câu có nhãn văn bản trên 18 câu, 26 đoạn nhãn). Nạp abstract và full_text qua bộ chia đoạn của dự án, đối chiếu offset ký tự với văn bản nguồn. Tách riêng nhãn khỏi câu hỏi.
2. Dùng Playwright CLI gửi từng câu gốc qua /api/ask trong hội thoại mới, graph tắt, một lần chọn đúng bài và một lần chọn cả 6. Ghim BGE-M3 và Cohere. Dùng lại 30 lượt mốc 047 trên mẫu cũ, chạy thêm 34 lượt mốc 047 trên mẫu mới và 64 lượt 048. Không có lượt nào báo degraded. Tập ứng viên và thứ hạng FTS trùng khớp. Thứ hạng vector có dao động ở 9/64 cặp. Top 10 sau xếp hạng của cả 32 cặp một bài giống nhau.
3. Bản chẩn đoán Rust cục bộ ghi thứ hạng, passage và khoảng ký tự rồi dừng trước sinh câu trả lời. Phát lại 64 danh sách của 048 bằng hàm first_window cuối trên DB thử nghiệm. Đối chiếu toàn bộ offset excerpt và số excerpt trong prompt mỗi lượt. Mã đo tạm, DB và trace ở máy thử nghiệm, không đóng gói trong repo. Các phép thử Rust trong repo kiểm tra hành vi bằng dữ liệu giả lập.
4. Hit@10 đếm câu có ít nhất một passage đúng bài phủ từ 50% ký tự của một đoạn nhãn. MRR@10 tính nghịch đảo vị trí đầu tiên đạt ngưỡng, bằng 0 nếu thiếu. Recall tính tỷ lệ nhãn đạt ngưỡng từ hợp các khoảng ký tự, trung bình theo câu. Cột prompt chỉ dùng excerpt hiển thị cho reader.

Hai mẫu không trùng bài. Đã dùng kết quả mẫu mới để điều chỉnh cách chia prompt nên cần mẫu khác cho đánh giá độc lập. Các câu không nêu tên bài có thể mơ hồ khi chọn cả 6 bài. Chưa đo khả năng tổng hợp liên bài, OCR hoặc chất lượng trả lời toàn tập. Không coi các số này là điểm QASPER chính thức.

## Kiểm tra ứng dụng thật

Chạy `cargo xtask check` từ thư mục gốc. Gate hoàn tất với 801 lượt test đạt và 9 lượt được đánh dấu ignored, bao gồm nhiều cấu hình build. Trên Windows, dùng PowerShell để dựng cả giao diện và server.

```powershell
$env:PATH = "$PWD\.codex\bin;$env:PATH"
cargo leptos build
```

Bản build thành công. Trong workspace QASPER riêng bật `bge_cohere = true`, mở Chat settings bằng Playwright CLI. Xác nhận hai danh sách ưu tiên BGE-M3 và Cohere, chọn Off rồi Cancel vẫn giữ Auto. Hai câu sau chạy qua API thật với retrieval Auto, reader Nemotron 3.5 Super và reviewer cùng model. Activity lưu BGE-M3 và Cohere cho cả hai. Thời gian theo từng sự kiện, tính bằng giây.

| Câu | Phạm vi | Auto | Tìm đoạn | Đọc | Review tới hoàn tất | Tổng | Trích dẫn |
|---|---|---:|---:|---:|---:|---:|---:|
| Cách bỏ phiếu giữa các mô hình CNN và RNN | Bài 1605.07333 | 0,001 | 2,816 | 4,458 | 3,917 | 11,198 | 2 |
| Phương pháp phát hiện thiên kiến trong mô tả ảnh | Cả 6 bài mới | 6,382 | 3,888 | 7,914 | 23,637 | 41,828 | 4 |

Lượt đầu chạy sau khi mở menu kiểm tra model, có thể dùng kết quả kiểm tra đã lưu tạm. Câu trả lời nêu đúng cách bỏ phiếu và xử lý hòa. Lượt sau trích đúng bài 1605.06083, mô tả duyệt ảnh, gán nhãn từ loại và phân cụm Louvain. Một người gán nhãn còn nêu ví dụ cụ thể về tính từ chỉ em bé mà câu trả lời không đề cập. Hai lượt này chỉ kiểm tra luồng thật. Đo trong lúc máy cũng chạy kiểm thử Rust, chưa đủ để dự báo độ trễ thông thường.
