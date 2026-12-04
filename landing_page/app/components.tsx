"use client";

import { useEffect, useId, useRef, useState } from "react";
import { ArrowDownToLine, ArrowRight, Check, Command, ExternalLink, Globe2, Keyboard, Menu, Monitor, Play, RotateCcw, Settings2, ShieldCheck, X, Zap } from "lucide-react";

const releaseUrl = "https://github.com/TrungThachDau/RustKey/releases/tag/0.3.2";
const downloadUrl = "https://github.com/TrungThachDau/RustKey/releases/download/0.3.2/rustkey.exe";

export function DownloadButton({ compact = false }: { compact?: boolean }) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  return (
    <>
      <button className={`button button-primary ${compact ? "button-compact" : ""}`} onClick={() => dialogRef.current?.showModal()}>
        <ArrowDownToLine size={compact ? 15 : 18} /> {compact ? "Tải RustKey" : "Tải cho Windows"} {!compact && <ArrowRight size={17} />}
      </button>
      <dialog ref={dialogRef} className="download-dialog" aria-labelledby={titleId} onKeyDown={(event) => { if (event.key === "Escape") dialogRef.current?.close(); }} onClick={(event) => { if (event.target === event.currentTarget) dialogRef.current?.close(); }}>
        <button className="dialog-close icon-button" aria-label="Đóng" onClick={() => dialogRef.current?.close()}><X size={20} /></button>
        <span className="dialog-icon"><Command size={30} /></span>
        <span className="eyebrow">RUSTKEY v0.3.2</span><h2 id={titleId}>Sẵn sàng gõ tiếng Việt.</h2>
        <p>Bản tải chính thức từ GitHub. Một file .exe, không cần cài thêm runtime.</p>
        <div className="dialog-requirements"><Monitor size={18} /> Windows 10 1809+ / Windows 11 · x64</div>
        <div className="download-warning"><ShieldCheck size={20} /><p>Ứng dụng chưa ký số. Windows SmartScreen có thể cảnh báo khi chạy lần đầu. Hãy kiểm tra nguồn tải trước khi tiếp tục.</p></div>
        <a href={downloadUrl} className="button button-primary" onClick={() => dialogRef.current?.close()}><ArrowDownToLine size={18} /> Tải rustkey.exe <ArrowRight size={17} /></a>
        <a href={releaseUrl} className="release-link" target="_blank" rel="noreferrer">Xem bản phát hành trên GitHub <ExternalLink size={13} /></a>
      </dialog>
    </>
  );
}

export function MobileMenu() {
  const [open, setOpen] = useState(false);
  return (
    <div className="mobile-menu">
      <button className="icon-button" aria-label={open ? "Đóng menu" : "Mở menu"} aria-expanded={open} aria-controls="mobile-navigation" onClick={() => setOpen(!open)}>{open ? <X size={23} /> : <Menu size={23} />}</button>
      {open && <nav id="mobile-navigation" aria-label="Điều hướng di động"><a href="#tour" onClick={() => setOpen(false)}>Tour</a><a href="#amenities" onClick={() => setOpen(false)}>Tiện ích</a><a href="#plans" onClick={() => setOpen(false)}>Gói thành viên</a><a href="#booking" onClick={() => setOpen(false)}>Đặt chỗ</a><a href="https://github.com/trungthachdau/rustkey" target="_blank" rel="noreferrer" onClick={() => setOpen(false)}>GitHub ↗</a></nav>}
    </div>
  );
}

export function InteractivePreview() {
  const [mode, setMode] = useState<"Telex" | "VNI">("Telex");
  const [vietnamese, setVietnamese] = useState(true);
  const [smart, setSmart] = useState(true);
  return (
    <div className="app-body">
      <aside className="app-sidebar"><span className="sidebar-active"><Keyboard size={17} /></span><span><Zap size={17} /></span><span><Settings2 size={17} /></span><span className="sidebar-bottom"><Command size={17} /></span></aside>
      <div className="app-content">
        <div className="app-title"><div><h2>Cứ gõ. RustKey lo.</h2><p>Bộ gõ của bạn, theo cách của bạn.</p></div><button className={`language-switch ${vietnamese ? "" : "is-english"}`} onClick={() => setVietnamese(!vietnamese)} aria-label="Chuyển ngôn ngữ xem trước" aria-pressed={vietnamese}><span>VI</span><span>EN</span></button></div>
        <div className="setting-label">KIỂU GÕ</div><div className="mode-selector">{(["Telex", "VNI"] as const).map((item) => <button key={item} className={mode === item ? "selected" : ""} onClick={() => setMode(item)} aria-pressed={mode === item}><Keyboard size={16} />{item}{mode === item && <span><Check size={12} /></span>}</button>)}</div>
        <div className="app-setting"><span><Globe2 size={16} /> Bảng mã</span><b>Unicode <span>⌄</span></b></div>
        <div className="app-setting"><span><Zap size={16} /> Chuyển thông minh</span><button className={`toggle ${smart ? "on" : ""}`} role="switch" aria-checked={smart} aria-label="Chuyển thông minh trong bản xem trước" onClick={() => setSmart(!smart)}><span /></button></div>
        <div className="preview-note"><span className="live-dot" /><span>{vietnamese ? "Sẵn sàng gõ tiếng Việt" : "Đang ở chế độ tiếng Anh"}</span><kbd>Ctrl</kbd><span>+</span><kbd>Shift</kbd></div>
        <div className="app-bottom"><span>GIAO DIỆN XEM TRƯỚC</span><span>{mode} · {smart ? "Thông minh" : "Thủ công"}</span></div>
      </div>
    </div>
  );
}

const examples = [
  { name: "Xin chào", result: "Xin chào, Việt Nam!", Telex: ["X", "i", "n", " ", "c", "h", "a", "o", "f", ",", " ", "V", "i", "e", "e", "t", "j", " ", "N", "a", "m", "!"], VNI: ["X", "i", "n", " ", "c", "h", "a", "o", "2", ",", " ", "V", "i", "e", "6", "t", "5", " ", "N", "a", "m", "!"] },
  { name: "Cảm hứng", result: "Cảm hứng từ những điều nhỏ.", Telex: ["C", "a", "m", "r", " ", "h", "u", "w", "n", "g", "s", " ", "t", "u", "w", "f", " ", "n", "h", "u", "w", "n", "g", "x", " ", "d", "d", "i", "e", "e", "u", "f", " ", "n", "h", "o", "r", "."], VNI: ["C", "a", "m", "3", " ", "h", "u", "7", "n", "g", "1", " ", "t", "u", "7", "2", " ", "n", "h", "u", "7", "n", "g", "4", " ", "d", "9", "i", "e", "6", "u", "2", " ", "n", "h", "o", "3", "."] },
  { name: "Tự do sáng tạo", result: "Tự do sáng tạo.", Telex: ["T", "u", "w", "j", " ", "d", "o", " ", "s", "a", "n", "g", "s", " ", "t", "a", "o", "j", "."], VNI: ["T", "u", "7", "5", " ", "d", "o", " ", "s", "a", "n", "g", "1", " ", "t", "a", "o", "5", "."] },
];

export function TypingDemo() {
  const [mode, setMode] = useState<"Telex" | "VNI">("Telex");
  const [exampleIndex, setExampleIndex] = useState(0);
  const [progress, setProgress] = useState(0);
  const [running, setRunning] = useState(false);
  const example = examples[exampleIndex];
  const keys = example[mode];
  const finished = progress === keys.length;

  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => setProgress((current) => {
      if (current >= keys.length) return current;
      return current + 1;
    }), 80);
    return () => clearInterval(timer);
  }, [running, keys.length]);

  useEffect(() => {
    if (!running || !finished) return;
    const timer = setTimeout(() => setRunning(false), 0);
    return () => clearTimeout(timer);
  }, [running, finished]);

  function reset() { setRunning(false); setProgress(0); }

  return (
    <div className="demo-card">
      <div className="demo-toolbar"><span><span className="live-dot" /> Sân chơi câu chữ</span><div className="demo-tabs">{(["Telex", "VNI"] as const).map((item) => <button className={mode === item ? "active" : ""} key={item} aria-pressed={mode === item} onClick={() => { reset(); setMode(item); }}>{item}</button>)}</div></div>
      <div className="demo-result" aria-live="polite">{finished ? example.result : "Một ý tưởng đang thành hình…"}<span className="demo-caret" /></div>
      <div className="demo-keys" aria-label="Chuỗi phím minh họa">{keys.map((key, index) => <kbd key={index} className={index < progress ? "typed" : ""}>{key === " " ? "␣" : key}</kbd>)}</div>
      <div className="demo-examples">{examples.map((item, index) => <button key={item.name} className={index === exampleIndex ? "active" : ""} aria-pressed={index === exampleIndex} onClick={() => { reset(); setExampleIndex(index); }}>{item.name}</button>)}</div>
      <div className="demo-bottom"><span>Minh họa kiểu gõ · Không chạy engine Rust</span><button className="demo-play" onClick={() => { if (finished || running) reset(); else setRunning(true); }}>{finished ? <RotateCcw size={14} /> : running ? <X size={14} /> : <Play size={13} fill="currentColor" />}{finished ? "Thử lại" : running ? "Dừng" : "Gõ thử"}</button></div>
    </div>
  );
}

const tourStops = [
  { id: "tray", label: "Khay hệ thống", title: "Sảnh chính: luôn ở góc màn hình.", text: "RustKey chạy gọn trong khay hệ thống, có menu nhanh và tự khởi động cùng Windows. Nhấn đúp biểu tượng để mở lại cài đặt.", rows: [["Tiếng Việt", "Ctrl + Shift"], ["Khởi động cùng Windows", "Bật"], ["Mở cài đặt", "Nhấn đúp"]] },
  { id: "settings", label: "Phòng cài đặt", title: "Một màn hình WinUI 3, đủ mọi thứ.", text: "Cửa sổ cài đặt rộng 700px với nút gạt Việt/Anh. Lưu là áp dụng ngay, đổi bằng phím tắt thì cửa sổ cũng tự cập nhật.", rows: [["Kiểu gõ", "Telex · VNI · Simple Telex"], ["Đặt dấu", "Kiểu mới / cũ"], ["Kiểm tra chính tả", "Bật"]] },
  { id: "macro", label: "Góc gõ tắt", title: "Gõ ít phím, ra nguyên câu.", text: "Macro lưu tại macros.txt, cùng định dạng với OpenKey. Có tự viết hoa macro và viết hoa chữ đầu câu.", rows: [["camon", "Cảm ơn bạn rất nhiều!"], ["hn", "Hà Nội"], ["tphcm", "TP. Hồ Chí Minh"]] },
  { id: "ime", label: "Phòng IME", title: "Cài như một bàn phím thật.", text: "Tuỳ chọn gõ qua IME (TSF) với rustkey_tsf.dll, chọn trong Win + Space. Ứng dụng khác vẫn gõ qua hook như cũ.", rows: [["Cách gõ", "IME (TSF) / Hook"], ["Chọn bàn phím", "Win + Space"], ["Hiệu lực", "Ngay lập tức"]] },
  { id: "wslg", label: "Cổng WSLg", title: "Gõ tiếng Việt cả trong app Linux.", text: "Chế độ gõ qua clipboard cho WSLg và RemoteApp. Clipboard cũ được khôi phục, chữ dán không vào lịch sử clipboard.", rows: [["Chế độ", "Tự động (msrdc.exe)"], ["Phím dán", "Ctrl+V · Ctrl+Shift+V · Shift+Insert"], ["Lịch sử clipboard", "Không lưu"]] },
] as const;

export function SpaceTour() {
  const [active, setActive] = useState(0);
  const stop = tourStops[active];
  return (
    <div className="tour-layout">
      <div className="tour-tabs" role="tablist" aria-label="Các khu vực trong RustKey">
        {tourStops.map((item, index) => <button key={item.id} role="tab" id={`tour-tab-${item.id}`} aria-selected={index === active} aria-controls="tour-panel" className={index === active ? "active" : ""} onClick={() => setActive(index)}><span>{String(index + 1).padStart(2, "0")}</span>{item.label}<ArrowRight size={15} /></button>)}
      </div>
      <div className="tour-stage glass" role="tabpanel" id="tour-panel" aria-labelledby={`tour-tab-${stop.id}`}>
        <div className="tour-chrome"><span /><span /><span /><b>RustKey · {stop.label}</b></div>
        <div className="tour-body">
          <span className="tour-badge"><span className="live-dot" /> Điểm dừng {active + 1}/{tourStops.length}</span>
          <h3>{stop.title}</h3>
          <p>{stop.text}</p>
          <ul>{stop.rows.map(([key, value]) => <li key={key}><span>{key}</span><b>{value}</b></li>)}</ul>
        </div>
        <div className="tour-progress">{tourStops.map((item, index) => <span key={item.id} className={index <= active ? "done" : ""} />)}</div>
        <button className="tour-next" onClick={() => setActive((active + 1) % tourStops.length)}>{active === tourStops.length - 1 ? "Xem lại từ đầu" : "Điểm tiếp theo"} <ArrowRight size={15} /></button>
      </div>
    </div>
  );
}

const bookingOptions = {
  method: ["Telex", "VNI", "Simple Telex"],
  charset: ["Unicode", "TCVN3 (ABC)", "VNI Windows", "Unicode tổ hợp", "CP1258"],
  mode: ["Hook bàn phím", "IME (TSF)"],
} as const;

export function BookingCta() {
  const [method, setMethod] = useState<string>(bookingOptions.method[0]);
  const [charset, setCharset] = useState<string>(bookingOptions.charset[0]);
  const [mode, setMode] = useState<string>(bookingOptions.mode[0]);
  const groups = [
    { label: "Kiểu gõ", values: bookingOptions.method, value: method, set: setMethod },
    { label: "Bảng mã", values: bookingOptions.charset, value: charset, set: setCharset },
    { label: "Cách gõ", values: bookingOptions.mode, value: mode, set: setMode },
  ];
  return (
    <div className="booking-grid">
      <div className="booking-form glass">
        {groups.map((group) => <fieldset key={group.label}><legend>{group.label}</legend><div>{group.values.map((value) => <button type="button" key={value} aria-pressed={group.value === value} className={group.value === value ? "selected" : ""} onClick={() => group.set(value)}>{value}</button>)}</div></fieldset>)}
      </div>
      <div className="booking-ticket">
        <span className="ticket-label">VÉ VÀO CỬA · MIỄN PHÍ</span>
        <h3>Chỗ ngồi của bạn<br />đã sẵn sàng.</h3>
        <dl><div><dt>Kiểu gõ</dt><dd>{method}</dd></div><div><dt>Bảng mã</dt><dd>{charset}</dd></div><div><dt>Cách gõ</dt><dd>{mode}</dd></div><div><dt>Chuyển Việt/Anh</dt><dd>Ctrl + Shift</dd></div></dl>
        <DownloadButton />
        <p>Cấu hình chọn ở đây là gợi ý; bạn đặt lại trong cửa sổ cài đặt sau khi tải.{mode === "IME (TSF)" && " IME cần thêm rustkey_tsf.dll và quyền Administrator."}</p>
      </div>
    </div>
  );
}
