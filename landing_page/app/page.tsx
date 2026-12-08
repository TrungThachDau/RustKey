import {
  ArrowDown, ArrowDownToLine, ArrowRight, ArrowUpRight, Check,
  ChevronDown, Command, Globe2, Heart, Keyboard,
  Layers3, Monitor, MousePointer2, ShieldCheck, Sparkles, Zap,
  BellRing, CaseUpper, Clipboard, Package, Power, SpellCheck, Undo2,
} from "lucide-react";
import { DownloadButton, FeatureTour, InteractivePreview, MobileMenu, TypingDemo } from "./components";

const repository = "https://github.com/trungthachdau/rustkey";

const amenities = [
  { icon: Keyboard, title: "Đủ kiểu gõ", text: "Telex, VNI và các kiểu gõ quen thuộc. Chọn cách đặt dấu phù hợp với bạn.", tone: "violet" },
  { icon: SpellCheck, title: "Kiểm tra chính tả", text: "Tạm tắt kiểm tra chính tả hoặc bộ gõ bằng Ctrl/Alt khi cần.", tone: "cyan" },
  { icon: Undo2, title: "Tự khôi phục từ sai", text: "Gõ nhầm tiếng Anh? RustKey trả lại đúng chữ bạn định gõ.", tone: "lime" },
  { icon: CaseUpper, title: "Viết hoa đầu câu", text: "Tự viết hoa chữ đầu câu và nội dung gõ tắt.", tone: "orange" },
  { icon: BellRing, title: "Phím tắt có âm báo", text: "Chuyển Việt/Anh tuỳ chỉnh, mặc định Ctrl + Shift.", tone: "violet" },
  { icon: Clipboard, title: "Gõ trong ứng dụng WSL", text: "Hỗ trợ ứng dụng Linux có cửa sổ trên Windows (WSL), bằng cách dán chữ đã gõ.", tone: "pink" },
  { icon: Power, title: "Khởi động cùng Windows", text: "Nằm yên ở khay hệ thống, có menu nhanh.", tone: "cyan" },
  { icon: Package, title: "Tải là dùng", text: "Chỉ một tệp tải về, không cần cài thêm phần mềm đi kèm.", tone: "lime" },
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
          <a href="#tour">Khám phá</a>
          <a href="#amenities">Tiện ích</a>
          <a href="#experience">Gõ thử</a>
          <a href="#start">Cách dùng</a>
          <a href={repository} target="_blank" rel="noreferrer">Dự án <ArrowUpRight size={13} /></a>
        </nav>
        <div className="header-actions"><DownloadButton compact /><MobileMenu /></div>
      </header>

      <main>
        <section className="hero section-shell">
          <div className="hero-copy">
            <a className="release-pill" href={`${repository}/            releases/tag/0.4.2`} target="_blank" rel="noreferrer">
                          <span className="live-dot" /> RUSTKEY v0.4.2 <span className="pill-divider" /> Nhỏ gọn. Sẵn sàng. <ArrowUpRight size={13} />
            </a>
            <h1>Gõ tiếng Việt.<br />Mượt từng<br /><span className="highlight">chạm phím<svg viewBox="0 0 450 20" preserveAspectRatio="none" aria-hidden="true"><path d="M4 13 Q200 -4 446 9" /></svg></span><span className="purple-dot">.</span></h1>
            <p className="hero-description">Ý tưởng cứ tuôn. Câu chữ cứ mượt.<br />Bộ gõ tiếng Việt viết bằng Rust — nhẹ nhàng,<br className="desktop-break" /> dễ dùng và dành riêng cho Windows.</p>
            <div className="hero-buttons">
              <DownloadButton />
            </div>
            <div className="download-note"><Monitor size={13} /> Windows 10 / 11 <span>·</span> Hoàn toàn miễn phí <span>·</span> Không tài khoản. Không đăng ký. <span>·</span> Không ghi log (keylogger)</div>
            <div className="hero-proof">
              <div className="proof-icons"><span><Heart size={18} /></span><span><Keyboard size={18} /></span><span><Command size={18} /></span></div>
              <div><strong>Cho người yêu tiếng Việt.</strong><span>Được xây dựng bởi cộng đồng, vì cộng đồng.</span></div>
            </div>
          </div>
          <div className="hero-art">
            <div className="art-orbit orbit-one" /><div className="art-orbit orbit-two" />
            <div className="floating-label label-rust"><span className="mini-logo"><Command size={17} /></span> Viết bằng Rust <Sparkles size={15} /></div>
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
          <div className="section-shell trust-inner"><span>MỘT BỘ GÕ NHỎ.<br /><strong>NHIỀU ĐIỀU KHÁC BIỆT.</strong></span><div><Zap size={19} /> Viết bằng Rust</div><div><ShieldCheck size={19} /> Hoàn toàn miễn phí</div><div><Monitor size={19} /> Dành cho Windows</div><div><Globe2 size={19} /> Tiếng Việt trọn vẹn</div></div>
        </section>

        <section id="tour" className="tour vibrant-band">
          <div className="section-shell section-pad">
            <div className="section-heading on-dark"><div><span className="eyebrow"><span /> LÀM QUEN VỚI RUSTKEY</span><h2>Gõ dễ hơn.<br /><span>Mỗi ngày.</span></h2></div><p>Từ chọn kiểu gõ đến những câu dùng hằng ngày,<br />khám phá các tiện ích giúp bạn bớt thao tác.</p></div>
            <FeatureTour />
          </div>
        </section>

        <section id="features" className="features section-shell section-pad">
          <div className="section-heading"><div><span className="eyebrow"><span /> NHỎ MÀ CÓ VÕ</span><h2>Mọi thứ bạn cần.<br /><span>Không gì thừa thãi.</span></h2></div><p>Tập trung vào điều quan trọng nhất:<br />một trải nghiệm gõ tiếng Việt thật dễ chịu.</p></div>
          <div className="feature-grid">
            <article className="feature-card feature-telex"><span className="feature-icon"><Keyboard size={23} /></span><h3>Quen tay. Đúng ý.</h3><p>Thích Telex hay VNI? Chọn kiểu gõ quen thuộc, RustKey lo phần còn lại.</p><div className="key-visual"><kbd>a</kbd><kbd>a</kbd><span>→</span><kbd className="result-key">â<span>đúng chất Việt</span></kbd><span className="key-sparkle">✳</span></div><div className="feature-tag">KIỂU GÕ QUEN THUỘC</div></article>
            <article className="feature-card feature-smart"><span className="feature-icon"><Layers3 size={23} /></span><h3>Mỗi ứng dụng, một thói quen.</h3><p>Tự nhớ ngôn ngữ theo ứng dụng. Chuyển cửa sổ, không cần chuyển tay.</p><div className="apps-visual"><div><span className="app-square code-square"><Globe2 size={19} /></span><span>Học tiếng Anh</span><b>EN</b></div><div><span className="app-square word-square">W</span><span>Soạn văn bản</span><b className="vi-badge">VI</b></div></div></article>
            <article className="feature-card feature-macro"><span className="feature-icon"><Zap size={23} /></span><h3>Ít phím hơn. Nhiều ý hơn.</h3><p>Gõ tắt thông minh, tự viết hoa. Những câu quen thuộc, chỉ cách bạn vài phím.</p><div className="macro-visual"><kbd>camon</kbd><ArrowDown size={17} /><span>Cảm ơn bạn rất nhiều! <Sparkles size={14} /></span></div></article>
            <article className="feature-card feature-native"><span className="feature-icon"><MousePointer2 size={23} /></span><div><h3>Hòa vào Windows.</h3><p>Biểu tượng nằm gọn ở góc màn hình. Nhấn đúp để mở cài đặt, chọn kiểu gõ và tiếp tục công việc.</p></div><span className="native-visual"><Monitor size={38} /><span className="mini-logo"><Command size={17} /></span></span></article>
            <article className="feature-card feature-open"><span className="feature-icon"><Heart size={23} /></span><div><h3>Miễn phí. Mã nguồn mở.</h3><p>Không cần đăng ký hay trả phí. Ai cũng có thể xem, đóng góp và cùng làm RustKey tốt hơn.</p></div><a href={repository} target="_blank" rel="noreferrer" aria-label="Khám phá dự án RustKey"><ArrowUpRight size={25} /></a></article>
          </div>
        </section>

        <section id="amenities" className="amenities section-shell section-pad">
          <div className="section-heading"><div><span className="eyebrow"><span /> TIỆN ÍCH ĐI KÈM</span><h2>Những điều nhỏ.<br /><span>Giúp bạn gõ dễ hơn.</span></h2></div><p>Từ kiểm tra chính tả đến gõ tắt,<br />mọi tiện ích đều có sẵn, hoàn toàn miễn phí.</p></div>
          <div className="amenity-grid">
            {amenities.map(({ icon: Icon, title, text, tone }) => <article key={title} className={`amenity-card glass tone-${tone}`}><span className="amenity-icon"><Icon size={20} /></span><h3>{title}</h3><p>{text}</p></article>)}
          </div>
        </section>

        <section id="experience" className="experience section-shell">
          <div className="experience-copy"><span className="eyebrow"><span /> CHẠM THỬ MỘT CHÚT</span><h2>Từ phím gõ,<br />đến <span>tiếng Việt.</span></h2><p>Một dấu sắc, một dấu huyền.<br />Gõ theo cách quen thuộc, viết điều bạn muốn.</p><a className="text-link" href="#start">Xem cách bắt đầu dùng RustKey <ArrowRight size={16} /></a></div>
          <TypingDemo />
        </section>

        <section id="start" className="section-shell section-pad getting-started">
          <div className="section-heading"><div><span className="eyebrow"><span /> VÀO VIỆC THÔI</span><h2>Ba bước nhỏ.<br /><span>Sẵn sàng gõ.</span></h2></div><p>Không tài khoản. Không đăng ký.<br />Chỉ bạn và những câu chữ.</p></div>
          <div className="steps"><article><span className="step-number">01</span><ArrowDownToLine size={24} /><h3>Tải RustKey</h3><p>Tải về rồi mở trên máy tính Windows 10 1809 trở lên hoặc Windows 11, bản 64-bit.</p></article><article><span className="step-number">02</span><Keyboard size={24} /><h3>Chọn kiểu gõ của bạn</h3><p>Mở cài đặt, chọn Telex hoặc VNI và phím tắt phù hợp với thói quen.</p></article><article><span className="step-number">03</span><Sparkles size={24} /><h3>Để câu chữ tuôn chảy</h3><p>Gõ như bạn vẫn gõ. Dùng Ctrl + Shift để chuyển nhanh giữa tiếng Việt và tiếng Anh.</p></article></div>
        </section>

        <section className="faq section-shell"><div><span className="eyebrow"><span /> CÓ THỂ BẠN MUỐN BIẾT</span><h2>Một vài câu hỏi nhỏ.</h2></div><div className="faq-list">
          <details><summary>RustKey có miễn phí không? <ChevronDown size={18} /></summary><p>Có. Mọi tính năng đều miễn phí. Bạn không cần tạo tài khoản, đăng ký hay mua thêm bất kỳ gói nào.</p></details>
          <details><summary>Máy tính của tôi có dùng được không? <ChevronDown size={18} /></summary><p>RustKey dành cho Windows 10 phiên bản 1809 trở lên và Windows 11, bản 64-bit. Hiện chưa có bản dành cho các máy tính khác.</p></details>
          <details><summary>Vì sao Windows cảnh báo khi mở tệp? <ChevronDown size={18} /></summary><p>Windows có thể cảnh báo vì chưa xác thực được nhà phát hành. Chỉ tải từ trang phát hành chính thức của RustKey và kiểm tra nguồn trước khi chạy.</p></details>
          <details><summary>Làm sao chuyển giữa tiếng Việt và tiếng Anh? <ChevronDown size={18} /></summary><p>Nhấn Ctrl + Shift để chuyển nhanh. Bạn cũng có thể chọn Việt/Anh trong cài đặt hoặc đổi sang phím tắt khác phù hợp với mình.</p></details>
        </div></section>

        <section id="download" className="cta section-shell"><span className="eyebrow"><span /> BẮT ĐẦU NGAY</span><h2>Viết điều bạn muốn.<br />Gõ theo cách của bạn.</h2><p>Tải RustKey miễn phí và bắt đầu gõ tiếng Việt.</p><DownloadButton /><div className="cta-note">Không tài khoản. Không đăng ký. Không trả phí. Không ghi log (keylogger).</div></section>
      </main>
      <footer className="site-footer section-shell"><div><a className="brand" href="#"><span className="brand-mark"><Command size={21} strokeWidth={2.6} /></span>rustkey<span className="brand-dot">.</span></a><p>Một bộ gõ nhỏ. Một tình yêu tiếng Việt lớn.</p></div><div className="footer-links"><a href={repository} target="_blank" rel="noreferrer">Dự án RustKey <ArrowUpRight size={13} /></a><a href={`${repository}/issues`} target="_blank" rel="noreferrer">Góp ý & báo lỗi</a><a href={`${repository}#giấy-phép`} target="_blank" rel="noreferrer">Giấy phép</a></div><span className="footer-credit">Làm bằng cả tình yêu tiếng Việt <span>♥</span></span></footer>
    </>
  );
}
