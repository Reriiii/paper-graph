# Thử nghiệm truy hồi bằng chứng trên QASPER dev

Ngày chạy 20/12/2026. Mã nguồn ứng dụng ở commit 580f8dc. Phép đo độc lập với web app, sử dụng endpoint thật và dữ liệu công khai. Chưa chạy reader hay chấm Answer F1.

## Mẫu và phương pháp

Chọn năm paper đầu tiên theo ID tăng dần trên QASPER dev v0.3. Thứ tự p0–p4 là 1503.00841, 1601.02403, 1603.01514, 1603.01987, 1603.08594. Tập này có 419 đoạn sau khi lấy abstract, các đoạn trong full_text và khử trùng lặp chính xác trong từng paper. Có 20 câu hỏi. Chạy đủ 20 câu cho các dịch vụ. Khi tính điểm tìm đoạn chuẩn, loại p1 câu số 4 (đếm từ 0) do annotation duy nhất ghi unanswerable.

Mỗi truy vấn chỉ tìm trong paper tương ứng. Đo trùng khớp với hợp các đoạn có trong annotation và văn bản nguồn. Tổng 29 cặp câu hỏi–đoạn chuẩn trên 19 câu. Nhãn chỉ phục vụ chấm điểm ngoại tuyến. So sánh cosine trên các vector được chuẩn hóa. Gemini dùng tiền tố question answering cho câu hỏi và title, text cho tài liệu. Cohere dùng search_query và search_document. Cloudflare nhận văn bản gốc. Khác biệt về định dạng và kích thước vector là một phần của cấu hình được đo.

## Đọc kết quả

- `summary.csv` ghi tổng hợp. Các cột top1, top3, top5, top10 đếm số câu có ít nhất một đoạn chuẩn trong K đoạn đầu. gold_at5 và gold_at10 đếm số cặp câu hỏi–đoạn chuẩn tìm thấy. all_gold5 đếm số câu tìm được toàn bộ đoạn chuẩn trong top 5. Macro recall tính trung bình tỷ lệ tìm lại bằng chứng của từng câu. MRR@10 tính trung bình nghịch đảo vị trí đoạn chuẩn đầu tiên, cho 0 nếu không xuất hiện trong 10 đoạn đầu.
- `metrics.csv` ghi từng câu và cấu hình. hits1 đến hits10 là số đoạn chuẩn tìm thấy, có thể lớn hơn một. Cột gained5 và lost5 trong bảng tổng hợp so với RRF ba nguồn.
- `depth.csv` cho biết số đoạn chuẩn ở từng độ sâu của RRF trước rerank. union_hits dùng hợp top 10 từng nguồn, không cùng kích thước với top 10 RRF.

| Ký hiệu | Cấu hình |
| --- | --- |
| cf | Cloudflare @cf/baai/bge-m3, 1.024 chiều |
| co | Cohere embed-v5.0-pro, 512 chiều |
| gg | Google gemini-embedding-2, 512 chiều |
| cf_co, cf_gg, co_gg | Kết hợp hai bảng xếp hạng bằng RRF, phân tích thêm trên kết quả đã lưu |
| rrf | Cộng 1/(60 + thứ hạng từ 1) của cả ba nguồn |
| cfr | Cloudflare @cf/baai/bge-reranker-base trên top 10 RRF |
| cor | Cohere rerank-v5.0-pro trên đúng top 10 RRF đó |
| single | Cohere rerank-v5.0-pro trên top 10 BGE-M3, phép thử bổ sung |

## Hạn chế

Đây là thử nghiệm cấp đoạn văn trong một paper, chưa áp dụng chunking, FTS5, công cụ điều tra hay kiểm chứng câu trả lời của sản phẩm. Các câu trong cùng paper có thể phụ thuộc nhau. Một đoạn ngoài nhãn cũng có thể đúng. Kết quả chưa đủ để khẳng định độ ổn định hoặc chất lượng chung.

## Kết quả chính

| Cấu hình | Hit@1 | Hit@5 | Số đoạn chuẩn trong top 5 | MRR@10 |
| --- | ---: | ---: | ---: | ---: |
| BGE-M3 | 3/19 | 11/19 | 12/29 | 0,3352 |
| Embed 5 Pro | 5/19 | 10/19 | 11/29 | 0,3856 |
| Gemini Embedding 2 | 6/19 | 9/19 | 9/29 | 0,4234 |
| RRF ba nguồn | 4/19 | 13/19 | 14/29 | 0,3873 |
| RRF + Cloudflare reranker | 3/19 | 11/19 | 11/29 | 0,3289 |
| RRF + Cohere reranker | 10/19 | 13/19 | 17/29 | 0,5892 |
| BGE-M3 + Cohere reranker | 10/19 | 12/19 | 14/29 | 0,5697 |

Ưu tiên BGE-M3 + Cohere Rerank cho lượt thử tiếp theo với reader. RRF ba nguồn + Cohere thu hồi thêm 3 đoạn chuẩn trong top 5, nhưng chỉ tăng 1 câu có bằng chứng. Top 10 RRF chứa bằng chứng của 14 câu, top 20 chứa bằng chứng của 18 câu trước khi rerank. Bốn trong năm ca trượt top 10 thuộc p1. Chưa thử rerank 20 ứng viên.

Cloudflare xử lý 35 batch embedding và 20 yêu cầu rerank, tổng 126,41 Neurons theo metadata. Cohere xử lý 27 batch embedding và 40 yêu cầu rerank. Google xử lý 27 batch thành công, 4 lần HTTP 429 được chạy lại. Các con số này loại trừ lệnh thử bằng câu giả lập. Không lưu khóa trong báo cáo.
