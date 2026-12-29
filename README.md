# ZenPen v2.0

Phần mềm vẽ & chú thích màn hình tối giản, siêu nhẹ cho **Windows 11**, viết bằng **100% Rust thuần** (`tiny-skia` + Win32 native + GDI+), lấy cảm hứng từ **Epic Pen (Basic + Pro)**.

## Điểm nổi bật v2.0
- **Siêu nhẹ & tối ưu RAM/CPU:** Chạy 1 file `zenpen.exe` duy nhất (~1.1–1.2 MB), đã loại bỏ buffer scratch full-screen 9 MB, compositing theo **dirty-rect** thực thụ, `0%` CPU khi rảnh, **không đánh thức GPU rời RTX**.
- **Vòng sáng chuột 60–144 FPS DWM-VSync:** Chạy trên thread riêng đồng bộ `DwmFlush()` — **không bao giờ bị khựng hay đứng hình khi đang vẽ**, kèm 2 kiểu **Halo Ring** và **Màn tập trung Stage Dim** (chuột phải nút Vòng sáng để đổi nhanh).
- **Hình & Mũi tên Studio sắc nét:** Mũi tên đầu ngạnh (barbed) 4 điểm sắc gọn không bị thò nét tròn, hình chữ nhật bo góc mềm, chế độ **Viền/Phủ mờ**, **Nét liền/Đứt**, **Đánh số bước 1-2-3** (nằm gọn trong popout — không làm tràn thanh công cụ!).
- **Giao diện Cài đặt & Cá nhân hóa hoàn toàn mới:** 5 chủ đề (**Obsidian**, **Midnight**, **Light Glass**, **Nordic Slate**, **Warm Studio**), 8 màu nhấn tùy chỉnh, chỉnh độ mờ & kích thước thanh công cụ, xem trước trực tiếp (live preview), khởi động cùng Windows và tạo shortcut **Desktop & Start Menu**.
- **Tiện ích nhanh:** Giữ `Shift` khi vẽ bằng Bút/Dạ quang để kẻ đường thẳng chuẩn 15°; `Alt+1..6` đổi nhanh 6 màu đầu tiên; `Ctrl+Z`/`Ctrl+Y` hoàn tác không giới hạn (kể cả hoàn tác sau khi Xóa sạch & khôi phục số bước).

## Phím tắt mặc định (Tùy chỉnh trong Cài đặt)
| Chức năng | Phím tắt |
|---|---|
| Về Con trỏ xuyên thấu (an toàn) | `Esc` hoặc `Ctrl+Shift+C` |
| Bút vẽ (giữ `Shift` kẻ thẳng) | `Ctrl+1` |
| Bút dạ quang (không chồng màu đậm) | `Ctrl+2` |
| Tẩy nét thông minh | `Ctrl+3` |
| Hình & Mũi tên (bấm tiếp đổi hình) | `Ctrl+4` |
| Gõ chữ Tiếng Việt (EVKey/UniKey) | `Ctrl+5` |
| Bút laser tự mờ | `Ctrl+6` |
| Đổi nền Bảng (Trong suốt / Trắng / Đen) | `Ctrl+7` |
| Vòng sáng con trỏ chuột (60–144 FPS) | `Ctrl+8` |
| Đổi nhanh 6 màu đầu | `Alt+1` .. `Alt+6` |
| Hoàn tác / Làm lại | `Ctrl+Z` / `Ctrl+Y` (global: `Ctrl+Shift+Z`/`Y`) |
| Ẩn / Hiện mực | `Ctrl+Shift+H` |
| Xóa sạch màn hình | `Ctrl+Shift+X` |
| Chụp vùng / toàn màn hình | `Ctrl+Shift+S` |
| Ghost Mode (ẩn/hiện thanh) | `Ctrl+Shift+G` |
| Thoát khẩn cấp | `Ctrl+Alt+Shift+Q` |

## Cách chạy & Shortcut
- **Shortcut:** Mở từ **Desktop → ZenPen** hoặc **Start Menu → ZenPen** (tạo lại bất kỳ lúc nào qua `zenpen.exe --install-shortcuts` hoặc nút trong **Cài đặt → Hệ thống**).
- **Trực tiếp:** Nhấp đúp `launch_zenpen.bat` hoặc `target\release\zenpen.exe`.
