import type { Metadata } from "next";
import "./globals.css";

const siteUrl = "https://rust-key.android17x.dev";
const title = "RustKey — Gõ tiếng Việt. Mượt từng chạm phím.";
const description =
  "Bộ gõ tiếng Việt viết bằng Rust cho Windows. Kiểu gõ quen thuộc, gõ tắt và hỗ trợ ứng dụng WSL. Miễn phí, mã nguồn mở, không cần đăng ký.";

export const metadata: Metadata = {
  metadataBase: new URL(siteUrl),
  title,
  description,
  keywords: ["RustKey", "bộ gõ tiếng Việt", "Vietnamese IME", "Telex", "VNI", "Windows", "Rust", "gõ tiếng Việt"],
  alternates: { canonical: "/" },
  robots: { index: true, follow: true },
  openGraph: { type: "website", url: siteUrl, siteName: "RustKey", title, description, locale: "vi_VN" },
  twitter: { card: "summary", title, description },
};

const jsonLd = {
  "@context": "https://schema.org",
  "@type": "SoftwareApplication",
  name: "RustKey",
  url: siteUrl,
  description,
  applicationCategory: "UtilitiesApplication",
  operatingSystem: "Windows",
  inLanguage: "vi",
  offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
  sameAs: ["https://github.com/TrungThachDau/RustKey"],
};

export default function RootLayout({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="vi">
      <body>
        <script type="application/ld+json" dangerouslySetInnerHTML={{ __html: JSON.stringify(jsonLd) }} />
        {children}
      </body>
    </html>
  );
}
