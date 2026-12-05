"use client";

import { useEffect, useId, useRef, useState } from "react";
import { ArrowDownToLine, ArrowRight, Check, Command, ExternalLink, Keyboard, Menu, Monitor, Play, RotateCcw, Settings2, ShieldCheck, X, Zap } from "lucide-react";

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
        <p>Bản tải chính thức của RustKey. Tải về rồi mở, không cần cài thêm phần mềm đi kèm.</p>
        <div className="dialog-requirements"><Monitor size={18} /> Windows 10 1809+ / Windows 11 · 64-bit</div>
        <div className="download-warning"><ShieldCheck size={20} /><p>Windows có thể cảnh báo vì chưa xác thực được nhà phát hành. Hãy kiểm tra nguồn tải trước khi tiếp tục.</p></div>
        <a href={downloadUrl} className="button button-primary" onClick={() => dialogRef.current?.close()}><ArrowDownToLine size={18} /> Tải RustKey <ArrowRight size={17} /></a>
        <a href={releaseUrl} className="release-link" target="_blank" rel="noreferrer">Xem bản phát hành chính thức <ExternalLink size={13} /></a>
      </dialog>
    </>
  );
}

export function MobileMenu() {
  const [open, setOpen] = useState(false);
  return (
    <div className="mobile-menu">
      <button className="icon-button" aria-label={open ? "Đóng menu" : "Mở menu"} aria-expanded={open} aria-controls="mobile-navigation" onClick={() => setOpen(!open)}>{open ? <X size={23} /> : <Menu size={23} />}</button>
      {open && <nav id="mobile-navigation" aria-label="Điều hướng di động"><a href="#tour" onClick={() => setOpen(false)}>Khám phá</a><a href="#amenities" onClick={() => setOpen(false)}>Tiện ích</a><a href="#experience" onClick={() => setOpen(false)}>Gõ thử</a><a href="#start" onClick={() => setOpen(false)}>Cách dùng</a><a href="https://github.com/trungthachdau/rustkey" target="_blank" rel="noreferrer" onClick={() => setOpen(false)}>Dự án ↗</a></nav>}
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
      <div className="demo-bottom"><span>Ví dụ minh họa · Tải ứng dụng để gõ thật</span><button className="demo-play" onClick={() => { if (finished || running) reset(); else setRunning(true); }}>{finished ? <RotateCcw size={14} /> : running ? <X size={14} /> : <Play size={13} fill="currentColor" />}{finished ? "Thử lại" : running ? "Dừng" : "Gõ thử"}</button></div>
    </div>
  );
}

const tourStops = [
  { id: "tray", label: "Luôn sẵn sàng", title: "Nằm gọn ở góc màn hình.", text: "RustKey luôn ở đó khi bạn cần. Nhấn đúp biểu tượng để mở cài đặt, hoặc chọn tự mở cùng Windows để không phải bật lại mỗi ngày.", rows: [["Chuyển Việt/Anh", "Ctrl + Shift"], ["Mở cùng Windows", "Tuỳ chọn"], ["Mở cài đặt", "Nhấn đúp biểu tượng"]] },
  { id: "settings", label: "Chọn kiểu gõ", title: "Quen cách nào, gõ cách đó.", text: "Chọn Telex hoặc VNI, cách đặt dấu và kiểm tra chính tả trong cùng một cửa sổ. Thay đổi được áp dụng ngay để bạn tiếp tục gõ.", rows: [["Kiểu gõ", "Telex · VNI"], ["Đặt dấu", "Kiểu mới / cũ"], ["Kiểm tra chính tả", "Tuỳ chọn"]] },
  { id: "macro", label: "Gõ tắt", title: "Ít phím hơn, đủ cả câu.", text: "Đặt tên ngắn cho những câu bạn hay dùng. Lần sau chỉ cần gõ vài chữ, RustKey sẽ viết đầy đủ giúp bạn.", rows: [["camon", "Cảm ơn bạn rất nhiều!"], ["hn", "Hà Nội"], ["tphcm", "TP. Hồ Chí Minh"]] },
  { id: "smart", label: "Nhớ ngôn ngữ", title: "Đổi cửa sổ, giữ đúng thói quen.", text: "Bật chuyển thông minh để RustKey nhớ bạn dùng tiếng Việt hay tiếng Anh trong từng ứng dụng. Khi quay lại, ngôn ngữ được chọn lại cho bạn.", rows: [["Soạn văn bản", "Tiếng Việt"], ["Học tiếng Anh", "Tiếng Anh"], ["Chuyển thông minh", "Tuỳ chọn"]] },
  { id: "wsl", label: "Gõ trong WSL", title: "Dùng ứng dụng Linux, vẫn gõ tiếng Việt.", text: "RustKey hỗ trợ các ứng dụng Linux có cửa sổ trên Windows qua WSL. Chữ được dán vào ứng dụng, rồi nội dung bạn đã sao chép trước đó được khôi phục.", rows: [["Cách đưa chữ vào", "Dán chữ đã gõ"], ["Phím dán", "Ctrl+V · Ctrl+Shift+V · Shift+Insert"], ["Nội dung đã sao chép", "Được khôi phục"]] },
] as const;

export function FeatureTour() {
  const [active, setActive] = useState(0);
  const stop = tourStops[active];
  return (
    <div className="tour-layout">
      <div className="tour-tabs" role="tablist" aria-label="Tính năng RustKey">
        {tourStops.map((item, index) => <button key={item.id} role="tab" id={`tour-tab-${item.id}`} aria-selected={index === active} aria-controls="tour-panel" className={index === active ? "active" : ""} onClick={() => setActive(index)}><span>{String(index + 1).padStart(2, "0")}</span>{item.label}<ArrowRight size={15} /></button>)}
      </div>
      <div className="tour-stage glass" role="tabpanel" id="tour-panel" aria-labelledby={`tour-tab-${stop.id}`}>
        <div className="tour-chrome"><span /><span /><span /><b>RustKey · {stop.label}</b></div>
        <div className="tour-body">
          <span className="tour-badge"><span className="live-dot" /> Tính năng {active + 1}/{tourStops.length}</span>
          <h3>{stop.title}</h3>
          <p>{stop.text}</p>
          <ul>{stop.rows.map(([key, value]) => <li key={key}><span>{key}</span><b>{value}</b></li>)}</ul>
        </div>
        <div className="tour-progress">{tourStops.map((item, index) => <span key={item.id} className={index <= active ? "done" : ""} />)}</div>
        <button className="tour-next" onClick={() => setActive((active + 1) % tourStops.length)}>{active === tourStops.length - 1 ? "Xem lại từ đầu" : "Xem tiếp"} <ArrowRight size={15} /></button>
      </div>
    </div>
  );
}
