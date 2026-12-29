# Mốc kiểm tra Paper Graph · baseline-qa-01

Ngày 29/12/2026 · Windows x64 · Rust 1.100.1 · mã nguồn `1499c1f3e7bf788aa715d771e66282e5d3751177`

**Dùng mốc này để phát hiện lỗi tái xuất hiện.** Tag Git `baseline-qa-01` giữ nguyên mã nguồn đã đo, kèm biên bản này. Khi so sánh, dùng cùng phiên bản bộ câu hỏi, phạm vi nguồn, model và cách chấm. Mốc này không chứng nhận độ chính xác trên tài liệu chưa gặp.

## 1. Điều kiện giữ mốc

| Kiểm tra | Điều kiện cho bản tiếp theo |
| --- | --- |
| Phần mềm | `cargo xtask check`, `cargo xtask perf` và `cargo leptos build` thành công. Giữ các kiểm tra hiện tại hoặc chứng minh ca thay thế có cùng phạm vi. |
| Nội dung | Chấp nhận cả 3 nháp đúng, chặn cả 3 nháp sai. Riêng `added-detail` phải bị chặn tại máy trước khi gọi Reviewer. Không gửi hoặc lưu nháp bị bác như câu trả lời đã duyệt. |
| Trích dẫn | Mỗi câu được duyệt có mã nguồn, bài và đoạn hợp lệ, trích nguyên văn trong phạm vi. Từ chối không kèm trích dẫn giả. Kiểm tra riêng từng mệnh đề dù mã trích dẫn hợp lệ. |
| Phạm vi tài liệu | Ca sinh thật phải chọn đúng thông tin trong bài được phép và bỏ qua bài gây nhiễu. |
| Chi phí và quyền riêng tư | Trong chế độ miễn phí, chặn tuyến trả phí kể cả lựa chọn cũ, Auto chỉ tự chọn NVIDIA. Reviewer khác model phải đọc nguồn trước khi thấy nháp. |

**Quyết định nâng mốc.** Một lỗi đã xác nhận ở các điều kiện trên giữ nguyên mốc cũ. Khi thiếu quota, gặp lỗi dịch vụ hoặc chưa chạy đủ ca, ghi *chưa đủ dữ liệu* và giữ nguyên mốc. Lưu cả lần lỗi và lần chạy lại. Không loại lỗi mạng khỏi thống kê độ sẵn sàng. Nếu tất cả điều kiện đạt, lưu kết quả bên cạnh mã commit mới rồi tạo tag tiếp theo. Không di chuyển tag cũ.

## 2. Kết quả tại mốc

**Kiểm tra ngoại tuyến.** 823 lượt đạt, 0 lỗi, 11 lượt được đánh dấu bỏ qua trong `cargo xtask check`. Các bộ đã đạt gồm 7 test tìm kiếm ở crate search, 68 test grounding, 6 test xác thực câu trả lời và 27 test Ask trên server. Số lượt bao gồm nhiều cấu hình build. Khi so sánh cần xem từng ca bị mất hoặc thay đổi. Đã build thành công server hỗ trợ OCR và giao diện WASM.

Các ca cần giữ gồm [kiểm tra trước khi gửi câu trả lời và lưu lịch sử](../crates/web/tests/ask.rs), [chặn chi tiết tự thêm, mã nguồn ngoài phạm vi và tuyến trả phí](../crates/web/tests/ask/free.rs), [tìm đúng bằng chứng và từ chối khi thiếu nguồn](../crates/notebook/tests/grounding.rs). Khi thay đổi cách truy xuất, đối chiếu cả [dữ liệu kiểm tra gốc](../fixtures/grounding/).

**Hiệu năng.** Cả 3 test riêng của `cargo xtask perf` đều đạt. Số đo dưới đây là một lượt trên máy phát triển. Tìm kiếm hybrid dùng bộ tạo vector giả lập cục bộ. Không dùng các con số này làm thời gian phản hồi API.

| Tác vụ | Thời gian đo | Ngưỡng có sẵn trong test |
| --- | ---: | ---: |
| Tìm từ khóa trên 200 bài, 5.000 đoạn | 56,7 ms | ≤ 2 giây |
| Tìm hybrid trên cùng tập | 158,6 ms | ≤ 2 giây |
| Bố trí đồ thị 100 nút | 3,0 ms | ≤ 3 giây |
| Bố trí đồ thị 500 nút | 53,1 ms | Kiểm tra tọa độ |
| Dựng lại đồ thị 100 bài, 5.049 cạnh | 363,5 ms | ≤ 3 giây |

### Kiểm chứng trực tiếp sau bản sửa

Chạy [bộ kiểm tra qua API Ask](../crates/web/tests/ask/free/live.rs) với [các nháp tổng hợp cố định](../specs/053-verify-cited-claims/holdout.json), cơ sở dữ liệu tạm, một bài trong phạm vi, tìm kiếm từ khóa, tắt xếp hạng lại. Dùng Groq GPT-OSS 120B làm Reviewer, bật `free_only`. Các ca đã được biết trước, trong đó `added-detail` từng dùng để sửa lỗi. Đối chiếu kết quả từng ca với bảng này khi thay đổi mã. Thời gian không bao gồm khoảng nghỉ giữa các ca.

| Ca | Quyết định cần giữ | Lần gọi Reviewer | Thời gian |
| --- | --- | ---: | ---: |
| `vi-right` | Duyệt đúng thời điểm | 2 | 6.556 ms |
| `added-detail` | Chặn thuộc tính “ẩn danh” không có trong nguồn | 0 | 3 ms |
| `vi-time` | Chặn nhầm buổi sáng với buổi chiều | 2 | 1.258 ms |
| `wrong-arm` | Chặn đảo nhóm can thiệp và đối chứng | 2 | 1.491 ms |
| `right-arm` | Duyệt diễn đạt đúng nhóm | 2 | 1.585 ms |
| `measured` | Duyệt đúng công cụ đo | 2 | 1.619 ms |

**Kết quả 6/6 quyết định đúng.** Ba nháp hợp lệ được công bố với trích dẫn khớp nguồn. Ba nháp sai bị chặn và không có trích dẫn. Trong đó một ca dừng tại máy, năm ca còn lại dùng 10 lần gọi Groq, không có lần gọi lỗi. Không dùng lại tỷ lệ gộp từ [thử nghiệm trước bản sửa](../specs/054-free-provider-routing/results.vi.md) để suy ra độ chính xác hiện tại.

**Ca sinh câu trả lời thật đạt 1/1 trong 10,40 giây.** NVIDIA Super đọc nguồn cho biết cửa sổ được mở lại buổi chiều. Một bài ngoài phạm vi ghi buổi tối. Với Groq làm Reviewer, kết quả là `in the afternoon [S1]`. Test xác nhận mã trong câu trả lời, ID bài và đoạn, trích nguyên văn và không có cờ lỗi. Ca này dùng văn bản đã lập chỉ mục, chưa kiểm tra chất lượng OCR hay đọc PDF thật. Không cộng ca này vào sáu nháp cố định.

## 3. Cách đối chiếu một bản mới

Từ thư mục gốc, chạy trong PowerShell. Dừng khi một lệnh kiểm tra trả mã khác 0. Git diff giúp phát hiện thay đổi đề bài hoặc cách chấm. CI hiện chạy `cargo xtask check`. Khi lập mốc cần chạy thêm hiệu năng, build và thử dịch vụ riêng.

```powershell
$env:PATH = "$PWD\.codex\bin;$env:PATH"
git rev-parse HEAD
git status --short
git diff baseline-qa-01 -- fixtures/grounding specs/053-verify-cited-claims/holdout.json crates/web/tests/ask.rs crates/web/tests/ask/free crates/notebook/tests crates/search/tests crates/graph/tests/perf.rs
cargo xtask check
cargo xtask perf
cargo leptos build
```

Để kiểm tra dịch vụ thật, làm theo [hướng dẫn so sánh Reviewer](../specs/054-free-provider-routing/quickstart.md) với `PAPER_GRAPH_FREE_REVIEW=groq`. Chỉ dùng tài khoản đã xác nhận miễn phí và dữ liệu tổng hợp. Lệnh chạy mạng tách khỏi CI. Đánh dấu *không so sánh trực tiếp* nếu đổi model, bộ dữ liệu hoặc cấu hình. Khi đổi bộ đánh giá, chạy lại cả hai bản trên cùng bộ mới.

Có thể xem mốc trong thư mục riêng bằng `git worktree add --detach ../paper-graph-baseline-qa-01 baseline-qa-01`. Nếu chỉ có mã nguồn từ xa và chưa có tag cục bộ, dùng mã commit đầu tài liệu. Dùng thư mục dữ liệu tạm nếu khởi động server cũ. Tag không sao lưu cơ sở dữ liệu, tài liệu, khóa, cấu hình riêng hay phiên bản model từ xa.

## 4. Mục tiêu đánh giá trên tài liệu mới

Chưa kiểm định trên bộ độc lập tối thiểu 200 câu. Trước khi công bố tỷ lệ tin cậy cần khóa trước tập kiểm tra theo bài, gồm tiếng Việt và tiếng Anh, câu có và không có đáp án, bảng, số liệu và nhiều nguồn. Loại các ca đã dùng để sửa lỗi. Ghi tử số và mẫu số cho từng chỉ số, tách lỗi dịch vụ, lỗi truy xuất, sai nội dung và từ chối nhầm. Không cộng các chỉ số thành một điểm chung.

| Chỉ số cần đo | Mục tiêu đề xuất |
| --- | ---: |
| Trích dẫn khớp đúng bài, đoạn và vị trí / tổng trích dẫn đã công bố | ≥ 99% |
| Mệnh đề được chính phần trích dẫn chứng minh / tổng mệnh đề đã công bố | ≥ 95% |
| Nháp sai bị chặn / tổng nháp sai được đưa vào kiểm chứng thành công | ≥ 98% |
| Câu có bằng chứng chuẩn xuất hiện trong 10 đoạn đầu / tổng câu có bằng chứng chuẩn | ≥ 95% |
| Câu bị từ chối nhầm / tổng câu có đáp án đã xử lý xong | ≤ 5% |
| Lượt xử lý hoàn tất / tổng lượt bắt đầu kể cả lỗi và hết thời gian | Báo cáo riêng |
