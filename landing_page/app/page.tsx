import {
  ArrowDown, ArrowDownToLine, ArrowRight, ArrowUpRight, Check,
  ChevronDown, Code2, Command, Github, Globe2, Keyboard,
  Layers3, Monitor, MousePointer2, ShieldCheck, Sparkles, Zap,
  BellRing, CaseUpper, Clipboard, FileType2, Package, Power, SpellCheck, Undo2,
} from "lucide-react";
import { BookingCta, DownloadButton, InteractivePreview, MobileMenu, SpaceTour, TypingDemo } from "./components";

const repository = "https://github.com/trungthachdau/rustkey";

const amenities = [
  { icon: Keyboard, title: "Đủ kiểu gõ", text: "Telex, VNI, Simple Telex 1/2. Đặt dấu kiểu mới hoặc cũ, gõ tự do.", tone: "violet" },
  { icon: FileType2, title: "5 bảng mã", text: "Unicode, TCVN3 (ABC), VNI Windows, Unicode tổ hợp, CP1258.", tone: "pink" },
  { icon: SpellCheck, title: "Kiểm tra chính tả", text: "Tạm tắt chính tả hoặc bộ gõ nhanh bằng Ctrl/Alt khi cần.", tone: "cyan" },
  { icon: Undo2, title: "Tự khôi phục từ sai", text: "Gõ nhầm tiếng Anh? RustKey trả lại đúng chữ bạn định gõ.", tone: "lime" },
  { icon: CaseUpper, title: "Viết hoa đầu câu", text: "Tự viết hoa chữ đầu câu và tự viết hoa macro.", tone: "orange" },
  { icon: BellRing, title: "Phím tắt có âm báo", text: "Chuyển Việt/Anh tuỳ chỉnh, mặc định Ctrl + Shift.", tone: "violet" },
  { icon: Clipboard, title: "Gõ qua clipboard", text: "Cho ứng dụng Linux qua WSLg và RemoteApp.", tone: "pink" },
  { icon: Power, title: "Khởi động cùng Windows", text: "Nằm yên ở khay hệ thống, có menu nhanh.", tone: "cyan" },
  { icon: Package, title: "Một file .exe", text: "Self-contained, không cần VC++ Redistributable hay runtime.", tone: "lime" },
] as const;

const plans = [
  { name: "Cá nhân", text: "Tải một file, chạy là gõ. Dành cho học tập, làm việc hằng ngày.", perks: ["rustkey.exe self-contained", "Telex / VNI / Simple Telex", "Gõ tắt & kiểm tra chính tả", "Chuyển thông minh theo app"], cta: "Đặt chỗ", href: "#booking", featured: false },
  { name: "Power user", text: "Cho người gõ cả ngày trên nhiều app, terminal và WSLg.", perks: ["Mọi thứ trong gói Cá nhân", "Gõ qua IME (TSF) tuỳ chọn", "Gõ qua clipboard cho WSLg", "Phím dán tuỳ chỉnh cho terminal"], cta: "Đặt chỗ", href: "#booking", featured: true },
  { name: "Builder", text: "Tự build, đọc engine, mở issue và gửi pull request.", perks: ["Mã nguồn GPL-3.0-only", "Engine Rust không unsafe", "cargo build --release", "Góp ý & báo lỗi trên GitHub"], cta: "Vào GitHub", href: repository, featured: false },
] as const;

export default function Home() {
  return (
    <>
      <header className="site-header">
        <a className="brand" href="#" aria-label="RustKey — trang chủ">
          <span className="brand-mark"><Command size={23} strokeWidth={2.6} /></span>
          rustkey<span className="brand-dot">.</span>
        </a>
        <nav className="desktop-nav" aria-label="Điều hướng chính">
          <a href="#tour">Tour</a>
          <a href="#amenities">Tiện ích</a>
          <a href="#plans">Gói thành viên</a>
          <a href="#booking">Đặt chỗ</a>
          <a href={repository} target="_blank" rel="noreferrer">GitHub <ArrowUpRight size={13} /></a>
        </nav>
        <div className="header-actions"><DownloadButton compact /><MobileMenu /></div>
      </header>

      <main>
        <section className="hero section-shell">
          <div className="hero-copy">
            <a className="release-pill" href={`${repository}/releases/tag/0.3.2`} target="_blank" rel="noreferrer">
              <span className="live-dot" /> RUSTKEY v0.3.2 <span className="pill-divider" /> Nhỏ gọn. Sẵn sàng. <ArrowUpRight size={13} />
            </a>
            <h1>Gõ tiếng Việt.<br />Mượt từng<br /><span className="highlight">chạm phím<svg viewBox="0 0 450 20" preserveAspectRatio="none" aria-hidden="true"><path d="M4 13 Q200 -4 446 9" /></svg></span><span className="purple-dot">.</span></h1>
            <p className="hero-description">Ý tưởng cứ tuôn. Câu chữ cứ mượt.<br />Bộ gõ tiếng Việt viết bằng Rust — nhẹ nhàng,<br className="desktop-break" /> thông minh và dành riêng cho Windows.</p>
            <div className="hero-buttons">
              <DownloadButton />
              <a className="button button-outline" href="#experience"><span className="play-triangle" /> Thử trải nghiệm</a>
            </div>
            <div className="download-note"><Monitor size={13} /> Windows 10 / 11 <span>·</span> Miễn phí & mã nguồn mở</div>
            <div className="hero-proof">
              <div className="proof-icons"><span><Code2 size={18} /></span><span><Keyboard size={18} /></span><span><Command size={18} /></span></div>
              <div><strong>Cho người yêu tiếng Việt.</strong><span>Được xây dựng bởi cộng đồng, vì cộng đồng.</span></div>
            </div>
          </div>
          <div className="hero-art">
            <div className="art-orbit orbit-one" /><div className="art-orbit orbit-two" />
            <div className="floating-label label-rust"><span className="rust-symbol">R</span> Built with Rust <Sparkles size={15} /></div>
            <div className="app-window">
              <div className="window-chrome"><span className="mini-logo"><Command size={15} /></span><span>RustKey</span><div className="window-controls"><span>−</span><span>□</span><span>×</span></div></div>
              <InteractivePreview />
            </div>
            <div className="floating-typing"><div className="floating-heading"><span className="live-dot" /> Ý tưởng của bạn, không gián đoạn.<span className="little-vi">VI</span></div><p>Xin chào, thế giới<span className="typing-caret">!</span></p><div><kbd>xin</kbd><kbd>chaof</kbd><ArrowRight size={14} /><strong>xin chào</strong><span className="typing-check"><Check size={14} /></span></div></div>
            <div className="floating-label label-love"><span>✳</span> Gõ tự nhiên. Nghĩ tự do.</div>
            <span className="decor-plus plus-one">+</span><span className="decor-plus plus-two">+</span>
          </div>
        </section>

        <section className="trust-strip" aria-label="Ưu điểm RustKey">
          <div className="section-shell trust-inner"><span>MỘT BỘ GÕ NHỎ.<br /><strong>NHIỀU ĐIỀU KHÁC BIỆT.</strong></span><div><Zap size={19} /> Engine Rust</div><div><ShieldCheck size={19} /> Mã nguồn mở</div><div><Monitor size={19} /> WinUI 3 native</div><div><Globe2 size={19} /> Tiếng Việt trọn vẹn</div></div>
        </section>

        <section id="tour" className="tour vibrant-band">
          <div className="section-shell section-pad">
            <div className="section-heading on-dark"><div><span className="eyebrow"><span /> TOUR KHÔNG GIAN</span><h2>Coworking cho<br /><span>mười ngón tay.</span></h2></div><p>Dạo một vòng các “phòng” bên trong RustKey<br />trước khi chọn chỗ ngồi cho bàn phím của bạn.</p></div>
            <SpaceTour />
          </div>
        </section>

        <section id="features" className="features section-shell section-pad">
          <div className="section-heading"><div><span className="eyebrow"><span /> NHỎ MÀ CÓ VÕ</span><h2>Mọi thứ bạn cần.<br /><span>Không gì thừa thãi.</span></h2></div><p>Tập trung vào điều quan trọng nhất:<br />một trải nghiệm gõ tiếng Việt thật dễ chịu.</p></div>
          <div className="feature-grid">
            <article className="feature-card feature-telex"><span className="feature-icon"><Keyboard size={23} /></span><h3>Quen tay. Đúng ý.</h3><p>Telex, VNI hay Simple Telex. Chọn kiểu gõ bạn yêu thích, RustKey lo phần còn lại.</p><div className="key-visual"><kbd>a</kbd><kbd>a</kbd><span>→</span><kbd className="result-key">â<span>đúng chất Việt</span></kbd><span className="key-sparkle">✳</span></div><div className="feature-tag">TELEX · VNI · SIMPLE TELEX</div></article>
            <article className="feature-card feature-smart"><span className="feature-icon"><Layers3 size={23} /></span><h3>Mỗi ứng dụng, một thói quen.</h3><p>Tự nhớ ngôn ngữ và bảng mã theo ứng dụng. Chuyển cửa sổ, không cần chuyển tay.</p><div className="apps-visual"><div><span className="app-square code-square"><Code2 size={19} /></span><span>Code editor</span><b>EN</b></div><div><span className="app-square word-square">W</span><span>Soạn văn bản</span><b className="vi-badge">VI</b></div></div></article>
            <article className="feature-card feature-macro"><span className="feature-icon"><Zap size={23} /></span><h3>Ít phím hơn. Nhiều ý hơn.</h3><p>Gõ tắt thông minh, tự viết hoa. Những câu quen thuộc, chỉ cách bạn vài phím.</p><div className="macro-visual"><kbd>camon</kbd><ArrowDown size={17} /><span>Cảm ơn bạn rất nhiều! <Sparkles size={14} /></span></div></article>
            <article className="feature-card feature-native"><span className="feature-icon"><MousePointer2 size={23} /></span><div><h3>Hòa vào Windows.</h3><p>Giao diện WinUI 3, biểu tượng khay hệ thống và IME (TSF) tùy chọn. Nhỏ gọn, đúng nơi bạn cần.</p></div><span className="native-visual"><Monitor size={38} /><span className="mini-logo"><Command size={17} /></span></span></article>
            <article className="feature-card feature-open"><span className="feature-icon"><Github size={23} /></span><div><h3>Mở mã nguồn. Mở khả năng.</h3><p>Engine độc lập nền tảng, viết bằng Rust. Tự do khám phá, đóng góp và cùng làm tốt hơn.</p></div><a href={repository} target="_blank" rel="noreferrer" aria-label="Khám phá mã nguồn RustKey"><ArrowUpRight size={25} /></a></article>
          </div>
        </section>

        <section id="amenities" className="amenities section-shell section-pad">
          <div className="section-heading"><div><span className="eyebrow"><span /> TIỆN ÍCH ĐI KÈM</span><h2>Tiện nghi đầy đủ.<br /><span>Không phụ phí.</span></h2></div><p>Mọi tiện ích dưới đây có sẵn trong bản miễn phí,<br />lấy từ danh sách tính năng chính thức của RustKey.</p></div>
          <div className="amenity-grid">
            {amenities.map(({ icon: Icon, title, text, tone }) => <article key={title} className={`amenity-card glass tone-${tone}`}><span className="amenity-icon"><Icon size={20} /></span><h3>{title}</h3><p>{text}</p></article>)}
          </div>
        </section>

        <section id="experience" className="experience section-shell">
          <div className="experience-copy"><span className="eyebrow"><span /> CHẠM THỬ MỘT CHÚT</span><h2>Từ phím gõ,<br />đến <span>tiếng Việt.</span></h2><p>Một dấu sắc, một dấu huyền.<br />Một chút công nghệ, để câu chữ gần bạn hơn.</p><a className="text-link" href={`${repository}#tính-năng`} target="_blank" rel="noreferrer">Khám phá cách RustKey hoạt động <ArrowUpRight size={16} /></a></div>
          <TypingDemo />
        </section>

        <section id="plans" className="plans vibrant-band">
          <div className="section-shell section-pad">
            <div className="section-heading on-dark"><div><span className="eyebrow"><span /> GÓI THÀNH VIÊN</span><h2>Chọn gói của bạn.<br /><span>Gói nào cũng 0đ.</span></h2></div><p>RustKey miễn phí, mã nguồn mở theo GPL-3.0.<br />Khác nhau chỉ ở cách bạn muốn dùng.</p></div>
            <div className="plan-grid">
              {plans.map((plan) => <article key={plan.name} className={`plan-card glass ${plan.featured ? "featured" : ""}`}>
                {plan.featured && <span className="plan-flag">Được chọn nhiều</span>}
                <span className="plan-name">{plan.name}</span>
                <div className="plan-price"><b>0đ</b><span>/ mãi mãi</span></div>
                <p>{plan.text}</p>
                <ul>{plan.perks.map((perk) => <li key={perk}><Check size={14} /> {perk}</li>)}</ul>
                <a className={`button ${plan.featured ? "button-primary" : "button-glass"}`} href={plan.href} target={plan.href.startsWith("http") ? "_blank" : undefined} rel={plan.href.startsWith("http") ? "noreferrer" : undefined}>{plan.cta} <ArrowRight size={16} /></a>
              </article>)}
            </div>
          </div>
        </section>

        <section id="start" className="section-shell section-pad getting-started">
          <div className="section-heading"><div><span className="eyebrow"><span /> VÀO VIỆC THÔI</span><h2>Ba bước nhỏ.<br /><span>Sẵn sàng gõ.</span></h2></div><p>Không tài khoản. Không đăng ký.<br />Chỉ bạn và những câu chữ.</p></div>
          <div className="steps"><article><span className="step-number">01</span><ArrowDownToLine size={24} /><h3>Tải RustKey</h3><p>Một file .exe cho Windows 10 1809 trở lên (x64). Không cần cài thêm runtime.</p></article><article><span className="step-number">02</span><Keyboard size={24} /><h3>Chọn kiểu gõ của bạn</h3><p>Mở cài đặt, chọn Telex hoặc VNI, bảng mã và phím tắt phù hợp với thói quen.</p></article><article><span className="step-number">03</span><Sparkles size={24} /><h3>Để câu chữ tuôn chảy</h3><p>Gõ như bạn vẫn gõ. Dùng Ctrl + Shift để chuyển nhanh giữa tiếng Việt và tiếng Anh.</p></article></div>
        </section>

        <section className="faq section-shell"><div><span className="eyebrow"><span /> CÓ THỂ BẠN MUỐN BIẾT</span><h2>Một vài câu hỏi nhỏ.</h2></div><div className="faq-list">
          <details><summary>RustKey có miễn phí không? <ChevronDown size={18} /></summary><p>Có. RustKey là phần mềm miễn phí, mã nguồn mở theo giấy phép GPL-3.0-only. Bạn có thể xem mã nguồn và đóng góp trên GitHub.</p></details>
          <details><summary>RustKey chạy trên hệ điều hành nào? <ChevronDown size={18} /></summary><p>Ứng dụng hiện hỗ trợ Windows 10 phiên bản 1809 trở lên và Windows 11, kiến trúc x64. Engine Rust độc lập nền tảng, nhưng chưa có ứng dụng chính thức cho macOS hoặc Linux.</p></details>
          <details><summary>Vì sao Windows cảnh báo khi mở file? <ChevronDown size={18} /></summary><p>File .exe hiện chưa được ký số nên Windows SmartScreen có thể cảnh báo. Chỉ tải từ trang Releases chính thức; kiểm tra nguồn tải trước khi chọn chạy ứng dụng.</p></details>
          <details><summary>Có thể gõ trong ứng dụng WSLg không? <ChevronDown size={18} /></summary><p>Có chế độ gõ qua clipboard cho WSLg và RemoteApp, với phím dán tùy chọn. Chế độ Tự động chỉ bật cho cửa sổ msrdc.exe. Xem README để biết cách cấu hình và giới hạn của IME.</p></details>
        </div></section>

        <section id="booking" className="booking section-shell"><div className="booking-head"><span className="eyebrow"><span /> ĐẶT CHỖ NGAY</span><h2>Giữ một chỗ cho<br /><span>tiếng Việt của bạn.</span></h2><p>Chọn kiểu gõ, bảng mã và cách gõ. Nhận vé, tải RustKey, vào việc.</p></div><BookingCta /></section>
      </main>
      <footer className="site-footer section-shell"><div><a className="brand" href="#"><span className="brand-mark"><Command size={21} strokeWidth={2.6} /></span>rustkey<span className="brand-dot">.</span></a><p>Một bộ gõ nhỏ. Một tình yêu tiếng Việt lớn.</p></div><div className="footer-links"><a href={repository} target="_blank" rel="noreferrer">GitHub <ArrowUpRight size={13} /></a><a href={`${repository}/issues`} target="_blank" rel="noreferrer">Góp ý & báo lỗi</a><a href={`${repository}#giấy-phép`} target="_blank" rel="noreferrer">GPL-3.0</a></div><span className="footer-credit">Made with Rust & a little <span>♥</span></span></footer>
    </>
  );
}
