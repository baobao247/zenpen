# ZenPen

Phần mềm vẽ & chú thích màn hình tối giản, siêu nhẹ cho **Windows 11**, viết bằng **100% Rust thuần** (`tiny-skia` + Win32 native + GDI+), lấy cảm hứng từ **Epic Pen (Basic + Pro)**.

## Điểm nổi bật
- **Siêu nhẹ & không tốn GPU rời:** Chạy 1 file `zenpen.exe` duy nhất, `0%` CPU khi rảnh, RAM thấp, không đánh thức GPU rời (RTX) trên laptop hybrid Optimus.
- **Click-Through mượt mà & Không cướp Focus:** Thanh công cụ nổi (`WS_EX_NOACTIVATE`) không làm mất focus PowerPoint/Chrome/Game.
- **Đầy đủ công cụ Basic + Pro miễn phí 100%:**
  - Con trỏ xuyên thấu (Click-Through)
  - Bút vẽ mượt (hỗ trợ lực nhấn bút Windows Ink + lăn chuột đổi cỡ nét)
  - Bút dạ quang trong suốt **không chồng màu đậm**
  - Tẩy nét thông minh (Smart Stroke Eraser)
  - Hình học & Mũi tên (Arrow, Line, Rect, Ellipse — giữ `Shift` khóa góc 45°/vuông/tròn)
  - Gõ chữ trực tiếp lên màn hình (hỗ trợ 100% **EVKey / UniKey Tiếng Việt**)
  - Bút laser tự mờ (Fading Ink)
  - Bảng trắng & Bảng đen (Whiteboard / Blackboard)
  - Vòng sáng con trỏ chuột (Cursor Spotlight Halo)
  - Chụp vùng / toàn màn hình kèm nét vẽ → tự động **copy Clipboard** + lưu PNG (`Pictures\ZenPen\`)
  - Ghost Mode (ẩn thanh công cụ, điều khiển 100% bằng phím tắt)
  - Undo / Redo không giới hạn (kể cả hoàn tác sau khi Xóa sạch)
  - Song ngữ **Tiếng Việt / English**

## Phím tắt mặc định (Tùy chỉnh được trong Cài đặt)
| Chức năng | Phím tắt |
|---|---|
| Về Con trỏ xuyên thấu (an toàn) | `Esc` hoặc `Ctrl+Shift+C` |
| Bút vẽ | `Ctrl+1` |
| Bút dạ quang | `Ctrl+2` |
| Tẩy nét | `Ctrl+3` |
| Hình & Mũi tên (bấm tiếp để đổi hình) | `Ctrl+4` |
| Gõ chữ Tiếng Việt | `Ctrl+5` |
| Bút laser tự mờ | `Ctrl+6` |
| Đổi nền Bảng (Trong suốt / Trắng / Đen) | `Ctrl+7` |
| Vòng sáng con trỏ chuột | `Ctrl+8` |
| Hoàn tác / Làm lại | `Ctrl+Z` / `Ctrl+Y` (hoặc `Ctrl+Shift+Z` / `Ctrl+Shift+Y`) |
| Ẩn / Hiện mực | `Ctrl+Shift+H` |
| Xóa sạch màn hình | `Ctrl+Shift+X` |
| Chụp màn hình | `Ctrl+Shift+S` |
| Ghost Mode (ẩn/hiện thanh) | `Ctrl+Shift+G` |
| Thoát khẩn cấp | `Ctrl+Alt+Shift+Q` |

## Cách chạy
- Nhấp đúp `launch_zenpen.bat` hoặc `target\release\zenpen.exe`.
- Build lại từ source:
  ```powershell
  cargo build --release
  cargo test
  ```
