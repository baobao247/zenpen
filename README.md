# ZenPen (`betatest002`)

[![Release](https://img.shields.io/badge/release-betatest002-38bdf8?style=flat-square)](https://github.com/baobao247/zenpen/releases/tag/betatest002)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0f172a?style=flat-square)](https://github.com/baobao247/zenpen)
[![Built with Rust](https://img.shields.io/badge/built%20with-100%25%20Pure%20Rust-f97316?style=flat-square)](https://www.rust-lang.org/)

Phần mềm vẽ, đánh dấu & thuyết trình trực tiếp trên màn hình **Windows 10/11**, tối giản, siêu nhẹ (**~1.4 MB**), viết bằng **100% Rust thuần** (`tiny-skia` + Win32 native + GDI+), lấy cảm hứng từ **Epic Pen (Basic + Pro)** và **ppInk / ScreenBrush**.

> **[Tải ngay ZenPen `betatest002` tại GitHub Releases](https://github.com/baobao247/zenpen/releases/tag/betatest002)**

---

## Cài đặt dễ dàng (Không cần quyền Admin)

### Cách 1 — Chạy ngay (Portable 1 file duy nhất)
1. Tải `ZenPen.exe` từ trang [Releases](https://github.com/baobao247/zenpen/releases/tag/betatest002).
2. Nhấp đúp `ZenPen.exe` là dùng ngay (icon đã nhúng sẵn trong `.exe`, không cần DLL hay Visual C++).

### Cách 2 — Cài đặt chuẩn kèm Shortcut Desktop & Start Menu
1. Tải `ZenPen-betatest002-Windows-x64.zip` và giải nén.
2. Chạy **`Install_ZenPen.bat`** — tự cài vào `%LOCALAPPDATA%\ZenPen\`, tạo shortcut **Desktop & Start Menu** và mở app ngay!
3. Muốn gỡ? Chạy **`Uninstall_ZenPen.bat`**.

---

## Điểm mới nổi bật trong `betatest002`

- **Công cụ Gõ chữ Studio hoàn toàn mới (`Ctrl+5`):** Thay thế hoàn toàn ô nhập ẩn cũ bằng **cửa sổ editor nổi bo góc Windows 11** riêng biệt — tương thích **100% EVKey / UniKey Tiếng Việt**, con trỏ nhấp nháy rõ nét, kéo di chuyển trước khi dán, tự giãn kích thước theo nội dung, hỗ trợ **nhiều dòng (`Shift+Enter`)**, **In đậm (`Ctrl+B`)**, **Nền tag pill frosted (`Ctrl+P`)**, **lăn chuột đổi cỡ chữ (`14–72px`)** và đổ bóng chống chìm chữ trên mọi nền!
- **Chế độ Vẽ tự phai dần toàn năng (`Ctrl+Shift+F`):** Bật 1 lần là **MỌI công cụ** (Bút vẽ, Dạ quang, Mũi tên, Hình chữ nhật/Ellipse, Số bước 1-2-3, Gõ chữ) đều tự giữ nét rõ ràng theo thời gian tùy chỉnh (`0.4s–8s`) rồi **tan mờ mượt mà** — có nút chip **`Phai`** ngay trong Popout, chấm vàng báo hiệu trên icon công cụ & thanh trạng thái gọn!
- **Bút Laser đuôi sao chổi thời gian thực (`Ctrl+6`):** Nét laser mờ dần **ngay trong lúc đang kéo chuột** (giảm dần cả độ mờ lẫn độ dày theo tuổi từng điểm).
- **Nét bút tự nhiên theo tốc độ chuột (Natural Velocity Pen):** Vẽ chậm nét đậm, quẹt nhanh nét thon mượt như **ScreenBrush** (tự ưu tiên lực nhấn bút cứng Windows Ink khi dùng bảng vẽ).
- **Vòng tròn xem trước cọ & tẩy + Xử lý đổi màn hình (`WM_DISPLAYCHANGE`):** Di chuột thấy chính xác kích thước đầu bút / bán kính tẩy trước khi bấm; tự thích ứng khi cắm/rút màn hình phụ!

---

## Phím tắt mặc định (Đổi tùy ý trong Cài đặt)

| Chức năng | Phím tắt |
|---|---|
| Con trỏ xuyên thấu (thoát vẽ an toàn) | `Esc` hoặc `Ctrl+Shift+C` |
| Bút vẽ mượt (giữ `Shift` kẻ thẳng 15°) | `Ctrl+1` |
| Bút dạ quang (không chồng màu) | `Ctrl+2` |
| Tẩy nét thông minh (vòng tròn xem trước) | `Ctrl+3` |
| Hình & Mũi tên (bấm tiếp đổi hình) | `Ctrl+4` |
| Gõ chữ Studio (EVKey/UniKey, nhiều dòng) | `Ctrl+5` |
| Bút laser sao chổi thời gian thực | `Ctrl+6` |
| **Chế độ tự phai dần (MỌI công cụ)** | **`Ctrl+Shift+F`** |
| Đổi nền Bảng (Trong suốt / Trắng / Đen) | `Ctrl+7` |
| Vòng sáng / Kính lúp chuột (60–144 FPS) | `Ctrl+8` |
| Đổi nhanh 6 màu đầu | `Alt+1` .. `Alt+6` |
| Chuyển 3 trang vẽ độc lập | `Ctrl+Alt+←` / `Ctrl+Alt+→` |
| Đồng hồ thuyết trình (Bật / Tạm dừng) | `Ctrl+Shift+T` |
| Đặt lại / Ẩn đồng hồ | `Ctrl+Alt+Shift+T` |
| Hoàn tác / Làm lại | `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`/`Y` global) |
| Ẩn / Hiện mực | `Ctrl+Shift+H` |
| Xóa sạch trang hiện tại (hoàn tác được!) | `Ctrl+Shift+X` |
| Chụp vùng / toàn màn hình | `Ctrl+Shift+S` |
| Ghost Mode (ẩn/hiện thanh) | `Ctrl+Shift+G` |
| Thoát khẩn cấp | `Ctrl+Alt+Shift+Q` |
