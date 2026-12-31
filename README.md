# RustKey

**Tiếng Việt** | [English](README.en.md)

Bộ gõ tiếng Việt viết bằng Rust cho Windows, có giao diện cài đặt WinUI 3
(xây dựng trên [`windows-reactor`](https://docs.rs/windows-reactor)).

## Ưu điểm

- **Nhanh và nhẹ**: viết bằng Rust, không runtime nặng, chạy ngầm ở khay hệ thống
  với mức dùng CPU/RAM rất thấp.
- **Gọn, không cần cài đặt**: chỉ một file `rustkey.exe` tự chứa mọi thứ (CRT
  liên kết tĩnh, Windows App Runtime được nhúng sẵn). Chép sang máy Windows 10
  1809+ (x64) là chạy.
- **An toàn bộ nhớ**: engine gõ không phụ thuộc hệ điều hành và không dùng
  `unsafe`, có kiểm thử đi kèm.
- **Nhiều kiểu gõ**: Telex, VNI, Simple Telex 1/2; đặt dấu kiểu mới/cũ; bỏ dấu tự do.
- **Gõ chính xác hơn**: kiểm tra chính tả, tự khôi phục từ sai, tạm tắt kiểm tra
  chính tả hoặc bộ gõ bằng Ctrl/Alt.
- **Gõ tắt tiện lợi**: macro, macro tự viết hoa, tự viết hoa đầu câu.
- **Hai cách gõ**: qua IME thật của Windows (TSF, văn bản đang gõ được sửa trực
  tiếp, không phát lại phím bằng `SendInput`) hoặc qua keyboard hook; ứng dụng
  nào không dùng IME vẫn gõ bình thường bằng hook.
- **Tương thích ứng dụng Linux qua WSLg/RemoteApp**: chế độ gõ qua clipboard, tự
  khôi phục nội dung clipboard và không để lại trong lịch sử clipboard của Windows.
- **Thông minh**: nhớ ngôn ngữ riêng cho từng ứng dụng; phím tắt chuyển Việt/Anh
  tuỳ chỉnh (mặc định Ctrl + Shift) kèm âm báo.
- **Giao diện hiện đại**: cửa sổ cài đặt WinUI 3 theo giao diện sáng/tối của hệ
  thống, biểu tượng khay hiển thị trạng thái Việt/Anh, tự khởi động cùng Windows.
- **Mã nguồn mở**: giấy phép GPL-3.0-only.

## Tính năng

- Kiểu gõ Telex, VNI, Simple Telex 1/2; đặt dấu mới/cũ; bỏ dấu tự do.
- Kiểm tra chính tả, tự khôi phục từ không hợp lệ, tạm tắt bằng Ctrl/Alt.
- Gõ tắt (macro), macro tự viết hoa, viết hoa chữ cái đầu câu.
- Phím tắt chuyển Việt/Anh tuỳ chỉnh, có âm báo.
- Chuyển thông minh: nhớ ngôn ngữ theo từng ứng dụng.
- Loại trừ ứng dụng trong **Tuỳ chỉnh → Loại trừ ứng dụng**: chọn từ danh sách
  ứng dụng đang chạy hoặc lối tắt menu Start, hoặc chọn tệp `.exe`. RustKey bỏ
  qua các phím trong ứng dụng đã chọn, ở cả chế độ hook và IME. Danh sách lưu
  theo đường dẫn tệp thực thi, không chỉ theo tên tệp.
- Gõ qua clipboard cho ứng dụng Linux chạy qua WSLg (và RemoteApp); phím dán
  cấu hình được (Ctrl+V, Ctrl+Shift+V cho terminal, Shift+Insert).
- Biểu tượng khay hệ thống với menu nhanh; khởi động cùng Windows.
- Gõ qua IME (TSF), tuỳ chọn: cài RustKey như một bàn phím thật của Windows
  (`rustkey_tsf.dll`, chọn bằng `Win + Space`).

## Cấu trúc

```
crates/
  rustkey-engine/    Engine gõ độc lập nền tảng (không phụ thuộc OS, không unsafe)
  rustkey-windows/   Ứng dụng Windows: keyboard hook, khay hệ thống, giao diện WinUI 3
  rustkey-tsf/       Text service TSF (IME): rustkey_tsf.dll
```

Cài đặt lưu tại `%APPDATA%\RustKey\settings.json`, macro tại
`%APPDATA%\RustKey\macros.txt`.

## Build và chạy

Yêu cầu: Rust stable (edition 2024) với toolchain MSVC. Lần build đầu,
`windows-reactor-setup` sẽ tải gói NuGet Windows App Runtime.

```powershell
cargo build --release
.\target\release\rustkey.exe            # chạy bộ gõ
.\target\release\rustkey.exe --settings # mở cài đặt
cargo test --workspace
```

### Gõ qua IME (TSF)

1. Đặt `rustkey_tsf.dll` cạnh `rustkey.exe`.
2. Chuột phải biểu tượng khay → **Install RustKey IME…** (hoặc
   `rustkey.exe --install-ime`), cần quyền Administrator.
3. Chọn bàn phím **RustKey** dưới **English (US)** trên thanh ngôn ngữ
   (`Win + Space`). Gỡ bằng
   **Uninstall RustKey IME…** hoặc `rustkey.exe --uninstall-ime`.

Khi khởi động ở chế độ IME hoặc khi bật lại chế độ này, RustKey kiểm tra DLL đã
cài. Nếu DLL bị thiếu hoặc khác DLL đi kèm, RustKey hỏi trước khi cập nhật.
Sau khi cập nhật IME, hãy đóng hẳn rồi mở lại các ứng dụng đang dùng IME để
nạp DLL mới.

RustKey tự dùng Hook trong Windows Terminal và cửa sổ console Windows (CMD,
PowerShell mở riêng), cũng như WSLg/RemoteApp. Việc này không đổi chế độ gõ
của các ứng dụng khác. RustKey không chèn ký tự đệm của tùy chọn tương thích
trình duyệt trong console. Terminal tích hợp trong VS Code không thuộc quy tắc này.

Enter, Tab, phím điều hướng và phím tắt vẫn được chuyển nguyên gốc cho ứng
dụng sau khi IME chốt từ. Nếu ứng dụng từ chối thao tác sửa văn bản của TSF
trước khi ghi được chữ, ứng dụng vẫn nhận phím gốc.

Chi tiết và các hạn chế xem [README.en.md](README.en.md).

> Do UIPI, muốn gõ vào cửa sổ chạy với quyền Administrator thì RustKey cũng phải
> chạy với quyền Administrator.

## Giấy phép

GPL-3.0-only. Xem file [LICENSE](LICENSE).
