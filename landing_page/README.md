# RustKey landing page

Vietnamese Next.js landing page for [RustKey](https://github.com/trungthachdau/rustkey), an open-source Vietnamese input method for Windows.

## Development

```sh
npm install
npm run dev
```

Open http://localhost:3000.

## Validation and production

```sh
npm run lint
npm run typecheck
npm run build
npm start
```

The page uses a coworking-space style: an interactive "space tour" of RustKey areas (tray, settings, macros, IME, WSLg), a glassmorphism amenities grid, membership plans (all free, GPL-3.0), and a booking CTA that builds a config "ticket" before opening the download dialog. It also includes an interactive settings preview, guided Telex/VNI examples, and FAQs. The browser examples are illustrative and do not execute RustKey's Rust engine. No account, payment, or backend service is required.

Download links target the official v0.3.2 release. Update the release URLs in `app/components.tsx` and the release badge in `app/page.tsx` when publishing a new version. Product details are based on the upstream README; Windows support is x64, Windows 10 1809 or later. The unsigned executable may trigger Windows SmartScreen.
