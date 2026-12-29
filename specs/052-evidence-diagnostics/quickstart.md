# 052 · Chẩn đoán QASPER dev

Từ thư mục gốc trong PowerShell. Chế độ mặc định của `--chat` chỉ dùng văn bản. Cần `data/benchmarks/qasper/qasper-dev-v0.3.json` gốc, phiên đăng nhập `cf`, `NVIDIA_API_KEY` và `COHERE_API_KEY` trong môi trường hoặc `.env`. Lệnh live gửi nội dung QASPER công khai đến các provider. Công cụ không đọc thư viện cá nhân. Nếu chỉ dùng NVIDIA, xem [hướng dẫn chạy với `--free-nvidia`](../054-free-provider-routing/quickstart.md).

## Chạy có giới hạn

Chọn **một** lệnh. Cả hai đều dùng quota. Hai ví dụ cùng lấy hai câu đầu của bài 1707.05236.

```powershell
cargo run --locked -p notebook --example agentic_eval -- --chat --offset 190 --limit 2 --timeout 180
```

```powershell
cargo run --locked -p notebook --example agentic_eval -- --chat --offset 190 --limit 2 --timeout 180 --visuals
```

Offset bắt đầu từ 0 theo thứ tự ID bài rồi đến thứ tự câu hỏi gốc. Giới hạn 1–50 câu. Timeout 1–300 giây áp dụng riêng cho xử lý ảnh của một bài, lập chỉ mục một bài và mỗi câu. Đây là các thời hạn riêng biệt. Mỗi lượt dùng cơ sở dữ liệu trong bộ nhớ. Khi có timeout, lỗi hoặc trích dẫn không ánh xạ được, runner lưu log và trả mã khác 0.

`--visuals` kiểm tra trước các file cần dùng trong `data/benchmarks/qasper/train_dev_figures_and_tables/dev/<paper>/`. Dùng đúng thư mục dev trong [gói ảnh chính thức](https://qasper-dataset.s3.us-west-2.amazonaws.com/train_dev_figures_and_tables.tgz). SHA-256 của gói đã kiểm tra là `e0c81f3bf3cfad1f2af88b44426d59e4856ab08e86fc6b17f5d62fc966023883`. Ảnh không nằm trong Git.

Mỗi ảnh của bài được chọn có thể phát sinh **hai lần gọi NVIDIA bổ sung** để chép và xác minh, dù câu hỏi có nhắc tên bảng hay không. Ví dụ trên có ba ảnh, tối đa sáu lượt bổ sung. Mỗi bài chỉ được xử lý một lần trong một run. Bản chép được xác minh mới vào chỉ mục và đi qua embedding, reranking và reader như văn bản. Ảnh bị từ chối bị bỏ qua và có thể kiểm tra qua danh sách file đã xác minh. Timeout hay lỗi dịch vụ ở bước ảnh đánh dấu lỗi lập chỉ mục cho các câu liên quan. Thí nghiệm đo hiệu quả bổ sung văn bản được xác minh từ PNG. Nó không đo khả năng tách bảng từ PDF.

## Đọc log

Terminal hiện thanh tiến trình, trạng thái, hai F1 và số lượt trả lời, từ chối, timeout, lỗi. Thư mục riêng nằm trong `data/benchmarks/qasper/runs/`. Trong cửa sổ khác có thể theo dõi file của lượt vừa bắt đầu.

```powershell
$run = Get-ChildItem data/benchmarks/qasper/runs -Directory | Sort-Object CreationTime -Descending | Select-Object -First 1
Get-Content (Join-Path $run.FullName 'events.jsonl') -Wait -Encoding UTF8
```

`results.jsonl` lưu từng câu và `summary.json` lưu số liệu cộng dồn. Xem [hợp đồng log](contracts/cli.md) trước khi diễn giải kết quả.

## So hai phiên bản không dùng API

Đặt hai biến là đường dẫn đến **thư mục** chứa log của từng lượt. Hai lượt phải cùng ID, deadline và nhãn. Có thể so text với visuals hoặc hai bản code khác nhau. Dùng `--limit 50` với offset 190 và timeout 180 nếu muốn tạo lượt mới cùng mẫu 051 cũ.

```powershell
$old = 'data/benchmarks/qasper/runs/<control>'
$new = 'data/benchmarks/qasper/runs/<candidate>'
cargo run --locked -p notebook --example agentic_eval -- --compare $old $new
```

Kết quả JSON in ra stdout. Dùng `| Set-Content -Encoding UTF8 comparison.json` để lưu trong thư mục log mong muốn. Delta bằng candidate trừ control. Tăng F1 là tốt, tăng thời gian là chậm hơn. So sánh Evidence F1 sau khi trim trên cả hai phiên bản để tránh nhầm khác biệt về cách xuất đoạn với cải thiện chất lượng.
