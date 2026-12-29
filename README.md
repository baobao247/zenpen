# ZenPen (`betatest001`)

[![Release](https://img.shields.io/badge/release-betatest001-38bdf8?style=flat-square)](https://github.com/baobao247/zenpen/releases/tag/betatest001)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0f172a?style=flat-square)](https://github.com/baobao247/zenpen)
[![Built with Rust](https://img.shields.io/badge/built%20with-100%25%20Pure%20Rust-f97316?style=flat-square)](https://www.rust-lang.org/)

Phần mềm vẽ, đánh dấu & thuyết trình trực tiếp trên màn hình **Windows 10/11**, tối giản, siêu nhẹ (**~1.4 MB**), viết bằng **100% Rust thuần** (`tiny-skia` + Win32 native + GDI+), lấy cảm hứng từ **Epic Pen (Basic + Pro)**.

> **[Tải ngay ZenPen `betatest001` tại GitHub Releases](https://github.com/baobao247/zenpen/releases/tag/betatest001)**

---

## Cài đặt dễ dàng (Không cần quyền Admin)

### Cách 1 — Chạy ngay (Portable 1 file duy nhất)
1. Tải `ZenPen.exe` từ trang [Releases](https://github.com/baobao247/zenpen/releases/tag/betatest001).
2. Nhấp đúp `ZenPen.exe` là dùng ngay (icon đã nhúng sẵn trong `.exe`, không cần cài thêm DLL hay Visual C++).

### Cách 2 — Cài đặt chuẩn kèm Shortcut Desktop & Start Menu
1. Tải `ZenPen-betatest001-Windows-x64.zip` và giải nén.
2. Chạy **`Install_ZenPen.bat`** — tự cài vào `%LOCALAPPDATA%\ZenPen\`, tạo shortcut **Desktop & Start Menu** và mở app ngay!
3. Muốn gỡ? Chạy **`Uninstall_ZenPen.bat`**.

---

## Tính năng nổi bật (`betatest001`)

- **Siêu nhẹ & tối ưu GPU hybrid:** Single portable `.exe`, dirty-rect compositing thực thụ, `0%` CPU khi rảnh, **không đánh thức GPU rời RTX** trên laptop Optimus.
- **Vòng sáng & Kính lúp 60–144 FPS DWM-VSync:** Chạy trên thread riêng đồng bộ `DwmFlush()` (không đứng hình khi vẽ!). Chuột phải nút Vòng sáng để đổi qua 3 chế độ:
  1. **Halo Ring** — vòng glow mềm quanh chuột
  2. **Stage Dim** — màn tập trung làm tối nền xung quanh
  3. **Kính lúp Magnifier (`2.2×`)** — soi phóng to trực tiếp dưới con trỏ (chống lặp vô cực bằng `WDA_EXCLUDEFROMCAPTURE`!)
- **3 Trang vẽ độc lập (Multi-Page Scratchpad):** Chuyển nhanh `Ctrl+Alt+←/→` giữa 3 trang, mỗi trang giữ riêng nét vẽ, Undo/Redo và bộ đếm số bước.
- **Đồng hồ đếm ngược thuyết trình (`Ctrl+Shift+T`):** Thanh pill nổi gọn trên đỉnh màn hình, tự đổi màu cảnh báo 30 giây cuối.
- **Hình & Mũi tên Studio sắc nét:** Mũi tên đầu ngạnh 4 điểm (không thò nét tròn), hình chữ nhật bo góc mềm, chế độ **Viền/Phủ mờ**, **Liền/Nét đứt**, **Đánh số bước 1-2-3** (để gọn trong Popout — không làm tràn thanh công cụ!).
- **Đầy đủ công cụ Epic Pen Basic + Pro:** Con trỏ xuyên thấu (`Esc`), Bút vẽ mượt (giữ `Shift` kẻ thẳng 15°, lực nhấn bút Windows Ink, lăn chuột đổi cỡ), Bút dạ quang **không chồng màu đậm**, Tẩy nét thông minh, Gõ chữ Tiếng Việt chuẩn **EVKey/UniKey**, Bút laser tự mờ, Bảng trắng/đen, Chụp vùng màn hình (tự Copy Clipboard + lưu PNG).
- **Cài đặt & Cá nhân hóa live:** 5 chủ đề (**Obsidian**, **Midnight**, **Light Glass**, **Nordic Slate**, **Warm Studio**), 8 màu nhấn, chỉnh độ mờ & kích thước thanh, song ngữ **Tiếng Việt / English**, bật/tắt **Khởi động cùng Windows**.

---

## Phím tắt mặc định (Đổi tùy ý trong Cài đặt)

| Chức năng | Phím tắt |
|---|---|
| Con trỏ xuyên thấu (thoát vẽ an toàn) | `Esc` hoặc `Ctrl+Shift+C` |
| Bút vẽ (giữ `Shift` kẻ thẳng 15°) | `Ctrl+1` |
| Bút dạ quang (không chồng màu) | `Ctrl+2` |
| Tẩy nét thông minh | `Ctrl+3` |
| Hình & Mũi tên (bấm tiếp đổi hình) | `Ctrl+4` |
| Gõ chữ Tiếng Việt (EVKey/UniKey) | `Ctrl+5` |
| Bút laser tự mờ | `Ctrl+6` |
| Đổi nền Bảng (Trong suốt / Trắng / Đen) | `Ctrl+7` |
| Vòng sáng / Kính lúp chuột (60–144 FPS) | `Ctrl+8` |
| Đổi nhanh 6 màu đầu | `Alt+1` .. `Alt+6` |
| Chuyển trang vẽ (1 / 2 / 3) | `Ctrl+Alt+←` / `Ctrl+Alt+→` |
| Đồng hồ thuyết trình (Bật / Tạm dừng) | `Ctrl+Shift+T` |
| Đặt lại / Ẩn đồng hồ | `Ctrl+Alt+Shift+T` |
| Hoàn tác / Làm lại | `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`/`Y` toàn cục) |
| Ẩn / Hiện mực | `Ctrl+Shift+H` |
| Xóa sạch trang hiện tại (hoàn tác được!) | `Ctrl+Shift+X` |
| Chụp vùng / toàn màn hình | `Ctrl+Shift+S` |
| Ghost Mode (ẩn/hiện thanh) | `Ctrl+Shift+G` |
| Thoát khẩn cấp | `Ctrl+Alt+Shift+Q` |

---

## Tự build từ source (Rust GNU)
```powershell
rustup default stable-x86_64-pc-windows-gnu
cargo test
cargo build --release
```
*(Bản build sẽ tự nhúng `assets/zenpen.ico` vào `.exe` nếu có `windres`.)*
