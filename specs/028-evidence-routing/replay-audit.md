# Kiểm toán các lượt QASPER đã lưu

Ngày 20 tháng 12 năm 2026 · Nhánh `028-evidence-routing` · Mốc đọc mã `c0a38a0`

[CSV từng câu](replay-audit.csv) gồm 53 dự đoán đã lưu cho 27 câu khác nhau.
Hai tập đối chứng lần lượt có 19 câu từ 6 paper và 8 câu từ 2 paper.
Witness có 18 dự đoán. Directed có 8. Xem [kết quả từng lượt](results.md)
để biết bản thực thi, số lỗi, thời gian chạy và các lần thử lại.
Phân tích này chỉ đọc dữ liệu đã lưu bằng Rust, không chạy inference mới.
Không dùng các câu đã xem để xác nhận cải tiến trên dữ liệu độc lập.

## 1. Độ nhạy của Evidence F1

Giữ nguyên câu trả lời, thứ tự, ID và trích dẫn. Chỉ thay tập đoạn văn đưa vào
[hàm score](../../crates/notebook/examples/agentic_score.rs#L71).
Đơn vị của bảng là điểm trên thang 100. Trong CSV, F1 nằm trong khoảng 0 đến 1.

| Nhóm | Số dự đoán | Xuất hiện tại | Giao dương | ≥ 10% | ≥ 25% | ≥ 50% | ≥ 75% |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Đối chứng 19 | 19 | 38.74 | 46.46 | 46.46 | 46.81 | 48.84 | 53.60 |
| Witness | 18 | 36.27 | 42.86 | 42.86 | 43.79 | 47.23 | 49.01 |
| Đối chứng 8 | 8 | 32.74 | 44.35 | 44.35 | 44.35 | 51.67 | 45.83 |
| Directed | 8 | 38.99 | 42.26 | 42.26 | 42.26 | 47.50 | 42.50 |

Mỗi hàng dùng các lượt hoàn thành, gồm câu từ chối. Hàng Witness loại một
timeout nên chỉ so sánh các cột trong hàng. Điểm chính thức của lần chạy
Witness khi tính timeout bằng 0 là 34.36 theo phép xuất cũ.

- Cột hiện tại dùng trường `predicted_evidence`. [Bộ chuyển đổi](../../crates/notebook/examples/agentic_eval.rs#L315)
  lấy cả passage cha. Một đoạn được chọn khi phần giao chiếm ít nhất nửa
  độ dài của phần ngắn hơn giữa passage và đoạn.
- Các cột sau dùng khoảng ký tự của từng quote trong cửa sổ đã ghi. Với mỗi
  cặp quote và đoạn, tính độ dài giao chia cho độ dài ngắn hơn. Giữ đoạn nếu
  có ít nhất một quote đạt ngưỡng. Cột giao dương chỉ đòi hỏi một ký tự.
  Mỗi tập được khử trùng theo nguyên văn trước khi chấm.
- Kiểm tra trực tiếp cả 158 quote bằng cặp passage ID và văn bản, sau đó đối
  chiếu lại khoảng ký tự với bản dựng từ paper. Hai nhóm đối chứng có 77 quote.
  Trong 105 cặp câu hỏi và đoạn mà bộ chuyển đổi xuất ra, 37 không giao với
  quote nào. Chiều ngược lại có 5 đoạn giao với quote nhưng bị bỏ qua. Tập
  đoạn khác nhau ở 16/27 câu. Đây là sai khác về phạm vi văn bản. Phép đo này
  không phán quyết tính đúng sai của từng nguồn.
- `baaa6a` trong Directed có hai quote, cả hai đều không chạm đoạn tham chiếu
  nào. Bộ chuyển đổi xuất ba đoạn và nhận 0.50 Evidence F1. Trên cả 8 câu,
  ưu thế +6.25 điểm của Directed chuyển thành −2.08 điểm khi dùng giao dương.
  Tất cả các ngưỡng đã thử trên quote đều đảo chiều so sánh này.
- Không chọn ngưỡng bằng bảng trên. Nên lưu ID đoạn nguồn ngay từ lúc chia
  văn bản, phân biệt đoạn dùng làm ngữ cảnh và đoạn được trích. Giữ phép chấm
  lịch sử và báo cáo song song phép ánh xạ đã được kiểm tra thủ công.

## 2. Bằng chứng mất ở bước nào?

| Nhóm | Tham chiếu ánh xạ được | Hybrid tất cả | Hybrid cùng K | Đã chọn | Cửa sổ đầu | Hợp mọi cửa sổ | Quote cuối |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Đối chứng 19 | 49 | 41 | 34 | 38 | 38 | 38 | 18 |
| Đối chứng 8 | 25 | 25 | 21 | 21 | 17 | 17 | 11 |
| Witness 18 | 49 | 41 | 34 | 37 | 36 | 36 | 18 |
| Directed 8 | 25 | 25 | 21 | 24 | 18 | 18 | 11 |

Các số đếm là cặp câu hỏi và đoạn tham chiếu có phần giao dương, cộng theo
câu. Chỉ tính những đoạn đã ánh xạ được. Nhiều người gán nhãn có thể chọn
những đoạn thay thế nhau. Riêng `6c9b3b` đóng góp 19/49 đoạn của nhóm đầu.
Không diễn giải tổng số này như số sự kiện khoa học bắt buộc phải tìm đủ.
Quote cuối bao gồm các lượt từ chối với tập quote rỗng.

**Độ rộng của một hit.** Trên 27 câu đối chứng, cửa sổ đầu chạm 55/74
đoạn nhưng chỉ phủ trọn 11/74 đoạn (9 ở nhóm đầu và 2 ở nhóm sau). Để
kiểm tra, lấy hợp các khoảng ký tự của excerpt sau khi cắt mỗi khoảng
theo biên của đoạn tham chiếu, rồi so độ dài hợp với độ dài đoạn. Phủ đủ
cả đoạn là điều kiện rất chặt. Một câu duy nhất trong đoạn có thể đã đủ
để trả lời. Cả hai phép đo đều cần đối chiếu với dữ kiện thực sự được hỏi.

**Kiểm tra lại kết luận về rerank.** So sánh toàn bộ ứng viên với top K
sau rerank trộn ảnh hưởng của thứ tự với cắt danh sách. Với cùng K ở
đối chứng 19, số đoạn tăng ở 3 câu và giảm ở 1 câu. Trên 8 câu đối chứng
con số không đổi ở mọi câu. K bằng số passage thực tế được chọn cho từng
câu. Cột đã chọn cũng bao gồm các lượt fallback. Đây là phép so sánh thứ
tự trên cùng trace, chưa phải thử nghiệm tắt rerank cho toàn hệ thống.

**Kiểm tra một phương án thay thế.** Duyệt luân phiên theo thứ tự passage,
lấy excerpt thứ nhất của mỗi passage trước khi lấy excerpt thứ hai, rồi
tiếp tục cho tới số excerpt của cửa sổ gốc. Tính thêm biến thể chỉ giữ các
excerpt vừa với tổng ký tự quote gốc, bỏ qua phần tử vượt phần còn lại.
Đây là giới hạn ký tự, chưa cân bằng số token hay metadata.

| Nhóm đối chứng | Hiện tại | Luân phiên | Luân phiên giới hạn ký tự |
| --- | ---: | ---: | ---: |
| 19 | 38/49 | 35/49 | 34/49 |
| 8 | 17/25 | 18/25 | 18/25 |

Biến thể giới hạn ký tự lấy lại 3 đoạn ở `afad38`, mất 2 ở `faffcc`,
3 ở `6c9b3b` và 1 ở `3614c1`. Không có đáp án mới cho các cửa sổ giả lập.
Chưa có lý do chuyển sang chia đều toàn bộ.

**Kiểm tra giá trị của tìm bổ sung.** Trong hai nhóm đối chứng, hợp các
cửa sổ ghi được không chạm thêm đoạn tham chiếu nào so với cửa sổ đầu.
Ở `faffcc` có thêm ký tự trong một đoạn đã thấy. Kết quả không loại trừ
việc phát hiện phản chứng hay nguồn thay thế ngoài nhãn.

## 3. Quy trình tái lập và từ điển CSV

1. Từ thư mục gốc, làm theo [hướng dẫn chấm offline](quickstart.md).
   Dùng bốn JSONL hoàn thành ở dưới. Các tệp `.first` là ảnh chụp trước retry.
   Không cộng các lượt retry như các câu hỏi độc lập. Đối chiếu ID và câu hỏi
   với QASPER v0.3 theo [protocol](protocol.md). Không dùng nhãn khi dựng cửa sổ.
2. Dựng văn bản theo [adapter](../../crates/notebook/examples/agentic_eval.rs#L176).
   Nối tiêu đề Abstract, tóm tắt, tiêu đề mục và các đoạn đã trim, bỏ phần rỗng,
   phân cách bằng hai ký tự xuống dòng. Mọi offset là chỉ số Unicode scalar,
   khoảng nửa mở [start, end). Dùng [hàm chia excerpt](../../crates/notebook/src/agent/evidence.rs#L47)
   trên từng passage đã chọn. Đối chiếu thứ tự passage, khoảng và toàn bộ
   quote của cửa sổ đầu với trace. Cả 53 lượt đều khớp.
3. Với mỗi câu, hợp các đoạn evidence từ các nhãn có đáp án, khử trùng theo
   nguyên văn, giữ những đoạn có trong `trace.paragraphs`. Tính các cột bằng
   giao khoảng trên trang văn bản tổng hợp số 1, theo [replay](../../crates/notebook/examples/agentic_score/replay.rs#L21).
   Phép kiểm này không đo bằng chứng ảnh hoặc đoạn không ánh xạ được.
4. Khi chấm F1 dùng toàn bộ nhãn gốc của câu. Dòng CSV có khóa `arm` và
   `id_prefix` (6 ký tự đầu, duy nhất trong mỗi nhóm). Các cột từ `refs`
   đến `cited_hits` theo bảng 2, thêm hai biến thể luân phiên. `quotes` đếm
   trích dẫn, `exported` đếm đoạn xuất, `outside_quotes` và `unexported` là hai
   hiệu tập hợp ở mục 1. `refs_expanded` đếm đoạn tham chiếu có thêm ký tự
   được thấy sau lần đầu. `ev_export`, `ev_quote_any`, `ev_quote_half` là ba
   cách xuất trước khi chấm. `split_max` là true khi không có một nhãn nào
   đồng thời cho cả hai cực đại Answer F1 và Evidence F1 của phép xuất cũ.
   Điều này xảy ra ở 4/27 câu đối chứng.

### Dấu vân tay dữ liệu cục bộ

JSONL nằm trong `data/benchmarks/028-eval/`. Các file này chứa văn bản và
bản nháp nên không đưa lên Git. File CSV chỉ chứa số liệu dẫn xuất.

| JSONL | SHA-256 |
| --- | --- |
| route-control-43-6 | `4AEC32A797347EDE3BA407E29A3FEBCC29B35A9D50170DEDC1321657B26F9027` |
| route-control-250-2 | `D9E5F0D383DC48D888C9A8FE0BCF11C52F6B1C3B37AB427BC36847B554F1CF49` |
| route-witness-43-6 | `67F66CC5EDA253997AB20D156821DCDE8B7FDCF5273306126A77C6B2FD5009FC` |
| route-directed-250-2 | `76EC363F95C8A6673524F53312DCABCB0961484C43697D37A773A13B8B6CE288` |

Các cột luân phiên và độ nhạy được tính riêng trong phân tích này. CLI
`agentic_score` hiện chỉ in kết quả chấm cũ và replay tiêu chuẩn.
