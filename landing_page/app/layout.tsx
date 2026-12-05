import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "RustKey — Gõ tiếng Việt. Mượt từng chạm phím.",
  description:
    "Bộ gõ tiếng Việt viết bằng Rust cho Windows. Kiểu gõ quen thuộc, gõ tắt và hỗ trợ ứng dụng WSL. Miễn phí, mã nguồn mở, không cần đăng ký.",
};

export default function RootLayout({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="vi">
      <body>{children}</body>
    </html>
  );
}
