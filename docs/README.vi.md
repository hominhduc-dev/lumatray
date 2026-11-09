# LumaTray

Ứng dụng desktop Windows điều chỉnh **độ sáng phần cứng** của màn hình ngoài bằng DDC/CI và màn hình laptop bằng WMI. Backend Rust, giao diện React + TypeScript, đóng gói bằng Tauri 2.

## Tính năng v0.2

- Phát hiện màn hình, đọc độ sáng thật, slider riêng từng màn hình.
- VCP `0x10`, dự phòng bằng Windows high-level brightness API.
- Cache khả năng DDC/CI theo device interface và physical index; một lần đọc lỗi không làm mất capability đã biết. Cache trong RAM hết hạn sau 30 phút và giới hạn 256 mục.
- Retry giới hạn chỉ khi giao tiếp lỗi; tự mở lại kết nối nếu lỗi lặp lại. Không dùng giá trị số của physical handle để kết luận màn hình không hỗ trợ.
- Tên thân thiện và phân loại màn hình từ `QueryDisplayConfig`, có xử lý topology thay đổi giữa các lần gọi API.
- Backend WMI cho màn hình tích hợp. Ghép chính xác InstanceName giữa các lớp WMI, rồi ghép với device interface của màn hình; từ chối ghép mơ hồ. UI hiển thị phương thức WMI/DDC và trạng thái dùng giá trị cache.
- Quy đổi khoảng độ sáng phần cứng về 0–100%; kiểm tra lại sau khi ghi.
- Global hotkey do người dùng đặt: tăng, giảm hoặc đặt mức sáng cố định.
- Chọn một màn hình, tất cả màn hình hỗ trợ hoặc màn hình có con trỏ.
- Kiểm tra phím trùng, báo lỗi nếu phím bị chiếm và thử khôi phục hotkey cũ khi lưu thất bại.
- Lưu cấu hình vào `%APPDATA%\dev.minhduc.easyadjustbrightness\settings.json` (đường dẫn do Tauri quản lý).
- Giao diện compact 360 × 420, 3 tab Màn hình / Phím tắt / Cài đặt.
- Chạy nền trong system tray; chỉ một instance. Menu tray có Ban đêm 25%, Làm việc 60%, Tối đa 100%, Phím tắt, Cài đặt và Quét lại.
- OSD trong suốt chỉ có mặt trời và thanh sáng; tâm và tia sáng lớn dần theo độ sáng. Hiệu ứng fade/slide và thanh chuyển mượt; không chiếm focus hoặc chặn chuột. Hiển thị mức sáng màn hình đích (trung bình nếu nhiều màn hình).
- Tùy chọn khởi động cùng Windows, tự chạy ẩn ở tray qua `--background`. Mở thủ công vẫn hiện giao diện.
- Kiểm tra thay đổi kết nối bằng Win32 mỗi 2 giây khi rảnh; chỉ mở lại physical handles khi cần hoặc khi bấm **Quét lại**.

## Chạy dự án

Yêu cầu Windows 10/11, Node.js LTS, Rust stable >= 1.90, Visual Studio Build Tools với **Desktop development with C++** và Windows SDK, Microsoft Edge WebView2 Runtime.

Trong PowerShell:

```powershell
cd lumatray
npm ci
npm run desktop
```

Dùng Rust có trong PATH hoặc chạy `tools/setup-rust.ps1` để cài toolchain riêng tại `.tools/`. Các lệnh npm tự phát hiện toolchain riêng khi có.

```powershell
npm run build          # TypeScript + frontend production
npm test               # Regression tests cho ghi nhận hotkey (Node.js 24+)
npm run rust:check     # Kiểm tra Rust
npm run rust:test      # Unit tests
npm run desktop:build # Build executable và NSIS installer
```

File executable: `src-tauri\target\release\easyadjustbrightness.exe`.

Installer: `src-tauri\target\release\bundle\nsis\`.

`npm run dev` chỉ xem trước UI trong trình duyệt, không có quyền truy cập DDC/CI/hotkey. Không hiển thị dữ liệu màn hình giả.

## Thiết lập hotkey

1. Mở tab **Phím tắt** → **Thêm phím tắt**.
2. Bấm ô **Tổ hợp phím**, nhấn ví dụ `Ctrl + Alt + ↑`.
3. Chọn hành động, màn hình đích và bước điều chỉnh, ví dụ 5%.
4. Bấm **Lưu phím tắt**. Hotkey có hiệu lực toàn hệ thống khi app đang chạy.

Mặc định chưa chiếm hotkey nào. Trong lúc ô ghi phím có focus, hotkey của ứng dụng được tạm ngừng để bạn nhập tổ hợp đang sử dụng. Đóng cửa sổ chính để giữ app chạy nền. Chuột phải icon tray → **Thoát** để kết thúc.

## Khởi động cùng Windows

Mở **Cài đặt** → bật **Khởi động cùng Windows**. Khi đăng nhập Windows, app chạy với `--background`, giữ cửa sổ chính ẩn ngay từ lúc tạo; hotkey và tray vẫn sẵn sàng. Nhấn icon tray để mở giao diện, chuột phải để dùng preset nhanh. Tắt công tắc để bỏ đăng ký tự chạy.

Nên bật tùy chọn trên bản đã cài đặt để đường dẫn executable ổn định. Có thể tự chạy ẩn bằng `easyadjustbrightness.exe --background`.

## Cấu trúc

```text
src/                         React UI, capture shortcut, slider queue, OSD
src-tauri/src/main.rs         Tauri commands, tray, single instance, settings/hotkeys
src-tauri/src/display.rs      Win32 FFI, DDC/CI, RAII physical handles
src-tauri/src/worker.rs       Dedicated thread, sequential monitor operations
src-tauri/src/model.rs        DTOs, brightness conversions, tests
src-tauri/src/display_config.rs  QueryDisplayConfig metadata
src-tauri/src/ddc_cache.rs     Bounded retry + session capability cache
src-tauri/src/monitor_identity.rs Device interface / WMI identity matching
src-tauri/src/wmi.rs           Thread-bound COM, WMI laptop brightness
tools/                       Local Rust toolchain launchers
```

DDC handle chỉ được tạo/sử dụng/hủy trên worker thread. UI gom các thay đổi slider đang chờ; mỗi lần chỉ gửi một lệnh backend. Mọi thao tác phần cứng và hotkey được tuần tự hóa qua cùng worker. Lệnh Windows DDC/CI đồng bộ có thể chậm theo driver; bản này chưa cô lập worker bằng process riêng để ngắt driver bị treo.

Hotkey dùng độ sáng/range đã cache, gộp các lệnh đang chờ thành một lần ghi cho mỗi màn hình. Không đọc trước mỗi lần ghi, không có sleep cố định 90 ms. Đọc xác nhận sau khi ngừng nhập 250 ms và đồng bộ giá trị ngoài app mỗi 30 giây khi rảnh. Animation chỉ chạy ở UI, không phát sinh thêm lệnh DDC/CI. Trước khi xác nhận, UI/OSD hiển thị giá trị đã yêu cầu; nếu màn hình không áp dụng, readback cập nhật giá trị thực và báo lỗi.

## Giới hạn hiện tại

- Màn hình ngoài phải bật DDC/CI trong menu OSD. Dock/KVM/adapter có thể không truyền được DDC/CI.
- WMI cần driver cung cấp WmiMonitorBrightness/WmiMonitorBrightnessMethods. Chưa hỗ trợ Linux/macOS hoặc software dimming.
- HDR hoặc một số preset hình ảnh có thể khóa điều chỉnh độ sáng.
- Màn hình được nhận dạng bằng device interface Windows và physical index. Đổi cổng kết nối có thể cần chọn lại màn hình trong hotkey.
- Kiểm tra kết nối bằng polling khi worker rảnh, chưa lắng nghe sự kiện hotplug trực tiếp.
- Chưa có chỉnh contrast, đổi tên màn hình hoặc lịch điều chỉnh.
- Installer chưa được code-sign.

## Tham khảo

- [Monitorian](https://github.com/emoacht/Monitorian): tham khảo thiết kế backend DDC/CI, high-level brightness và cách chuẩn hóa giá trị. Đây là triển khai Rust độc lập, không fork C#.
- [Windows Monitor Configuration](https://learn.microsoft.com/en-us/windows/win32/api/_monitor/)
- [Tauri Global Shortcut](https://v2.tauri.app/plugin/global-shortcut/)
- [Universal Monitor Brightness Control](https://github.com/PriyanshuGeTRekT/Universal-Monitor-Brightness-control): tham khảo cache DDC, QueryDisplayConfig và WMI; xem `THIRD_PARTY_NOTICES.md` (MIT).

## Kiểm tra phần cứng

Các test phần cứng được bỏ qua mặc định. Chạy rõ tên khi cần:

```powershell
node tools/cargo.mjs test attached_monitor_read_and_rescan -- --ignored --nocapture
node tools/cargo.mjs test attached_ddc_write_and_restore -- --ignored --nocapture
```

Test thứ hai thay đổi từng màn hình ngoài 1% rồi khôi phục mức ban đầu trước khi kiểm tra kết quả. WMI cần được kiểm chứng thêm trên laptop thật; test định danh không thay thế kiểm tra driver.
