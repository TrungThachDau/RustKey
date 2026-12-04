import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "RustKey — Gõ tiếng Việt. Mượt từng chạm phím.",
  description:
    "Bộ gõ tiếng Việt mã nguồn mở viết bằng Rust cho Windows. Telex, VNI, chuyển ngôn ngữ thông minh và giao diện WinUI 3. Tải RustKey miễn phí.",
};

export default function RootLayout({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="vi">
      <body>{children}</body>
    </html>
  );
}
