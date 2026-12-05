# RustKey landing page

Vietnamese Next.js landing page for [RustKey](https://github.com/trungthachdau/rustkey), an open-source Vietnamese input method for Windows.

## Development

```sh
bun install
bun run dev
```

Open http://localhost:3000.

## Validation and production

```sh
bun run lint
bun run typecheck
bun run build
bun run start
```

`bun run build` exports the site to `out/`. `bun run start` previews those
static assets locally with Wrangler at http://localhost:3000; build first.
The site does not require a Next.js server or the OpenNext adapter.

## Cloudflare Workers deployment

Configure Workers Builds with:

- Root directory: `landing_page`
- Build command: `bun run build`
- Deploy command: `bun run deploy` (or `npx wrangler deploy`)

`wrangler.jsonc` deploys `out/` as Workers Static Assets under the Worker name
`rustkey` and serves the exported `404.html` for unknown routes. Do not deploy
`.next/`: it is Next.js's intermediate build output, not the exported site.
If the Cloudflare Worker has a different name, update `name` in `wrangler.jsonc`
to match it.

For manual deployment from this directory:

```sh
bun install --frozen-lockfile
bun run build
bun run deploy
```

Manual deployment requires Cloudflare authentication (`bunx wrangler login`).
Keep credentials outside the repository. SSR, API routes, and server actions
are not supported by this static deployment.

The page uses a coworking-space style: an interactive "space tour" of RustKey areas (tray, settings, macros, IME, WSLg), a glassmorphism amenities grid, membership plans (all free, GPL-3.0), and a booking CTA that builds a config "ticket" before opening the download dialog. It also includes an interactive settings preview, guided Telex/VNI examples, and FAQs. The browser examples are illustrative and do not execute RustKey's Rust engine. No account, payment, or backend service is required.

Download links target the official v0.3.2 release. Update the release URLs in `app/components.tsx` and the release badge in `app/page.tsx` when publishing a new version. Product details are based on the upstream README; Windows support is x64, Windows 10 1809 or later. The unsigned executable may trigger Windows SmartScreen.
