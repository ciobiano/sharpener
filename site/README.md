# Sharpener site

The download page for [Sharpener](https://github.com/ciobiano/sharpener): two prerendered
SvelteKit pages, the home page and `/downloads`, built for Vercel. It self-hosts its font and loads no scripts
from other sites.

The page counts visits with [Vercel Web Analytics](https://vercel.com/docs/analytics), which
sets no cookies and collects no personal data. `src/routes/+layout.ts` injects it. In production
the script and its events go to `/_vercel/insights` on the site's own domain; `npm run dev`
loads Vercel's debug script instead, which logs events to the console and sends nothing. Turn
Web Analytics on in the Vercel project's Analytics tab, or the script returns 404 and Vercel
records nothing.

`/download` is a Vercel function that answers with a 302 to
`https://github.com/ciobiano/sharpener/releases/latest/download/Sharpener.dmg`, the
universal app that `scripts/release-macos.sh` builds, so the button works once the newest
published Sharpener release includes `Sharpener.dmg`.

`/downloads` lists the Mac, Windows and Linux downloads with steps for opening each the first
time. In the browser, `src/lib/platform.ts` works out the visitor's system and processor, marks
that card and leads with the matching build; the home page's hero button switches to the Windows
or Linux download the same way. Without JavaScript, both pages still work and lead with the
standard builds.

## Develop

Node 22.17 or later, below 25 (Vercel builds on 24).

```sh
npm install
npm run dev       # http://localhost:5173
npm run check     # svelte-check
npm run build     # writes .vercel/output
npm run preview   # serves the build, including /download
```

## Copy and version

- Headline, features, shortcuts and install section: `src/routes/+page.svelte`
- The downloads page and its install steps: `src/routes/downloads/+page.svelte`
- The top bar and footer on both pages: `src/lib/Nav.svelte` and `src/lib/Footer.svelte`
- The demo under the hero: a recording of the app in `static/demo/`, played by
  `src/lib/demo/Showcase.svelte`. Its storyboard is
  `scripts/screenshots/src/bin/demo/script.rs`; see Video below.
- The feature cards: `src/lib/cards/`, one looping animation per card.
- Version, name, title, description and URLs: `src/lib/site.ts`. When a release ships, update `VERSION` and match the DMG filename in `DOWNLOAD_URL` to the published asset. Check that `/download` redirects to the asset and that GitHub serves it.
- `src/routes/robots.txt` and `src/routes/sitemap.xml` build from `SITE_URL`.

## Images

Everything in `static/` comes from two scripts:

```sh
npm run shots    # renders scripts/screenshots/out/og.png with the app itself
npm run images   # favicons, the touch icon and og.jpg into static/
```

`npm run shots` builds `scripts/screenshots`, a small Rust program that links the app library
from the root of this repository. It builds the board through the app's MCP tools and renders it
with the app's own renderer in dark mode, at 2160 × 1350, framed for the part of the window the
Open Graph card shows. Rerun it when the app's look changes. Its Cargo target directory defaults to
`~/.cache/sharpener-site-shots`; set `CARGO_TARGET_DIR` to change it.

`npm run images` needs Google Chrome to render the Open Graph card from
`scripts/brand/og.html`; set `CHROME` to use another binary, such as Brave or Chromium. The app
icon, the Cut mark, is drawn in `scripts/brand/icon.svg`, with `icon-dark.svg` for dark
backgrounds and `icon-small.svg`, a simpler version with a wider cut, for favicons and small sizes.
`glyph.svg` is a single-color version. `src/lib/Logo.svelte` draws the mark inline with the light or
dark colors to match the page theme. The favicons come from `icon-small.svg`, because its light
tile keeps the mark visible on dark tab bars.

## Video

```sh
npm run video    # records the hero demo with the app, in light and dark
```

`npm run video` runs the `demo` binary in `scripts/screenshots`. It opens a project in the app
library, drives the real interface with scripted pointer and key events, has an agent work
through the app's MCP tools, and encodes each frame with AVFoundation, so it needs a Mac. The
script, `src/bin/demo/script.rs`, sketches the home page of a portfolio site, adds a sticky note,
designs the page with the kainé portfolio images in `scripts/screenshots/assets/kaine/`, asks
Claude Code for a Projects page and exports the frame. The command writes `static/demo/light.mp4`
and `dark.mp4`, a WebP poster for each, and `src/lib/demo/chapters.json`, the chapter start times
the player shows. The page loads only the video for the current theme. Rerun it when the app's
look changes.

`demo --probe OUT` renders a few states and prints every control the accessibility tree reports,
with its position, which helps when a script step can't find a button.

## Deploy

Import this repository as a Vercel project and set its Root Directory to `site`; the
framework preset is SvelteKit and needs no other settings. Vercel builds every push to the
repository, including commits that only touch the app, unless the project has an Ignored Build
Step.

The canonical URL, the social card URLs, `robots.txt` and `sitemap.xml` all use one origin,
worked out in `vite.config.ts` when the site builds:

1. The `SITE_URL` environment variable, if the Vercel project sets it (for a custom domain,
   such as `https://sharpener.example.com`).
2. Otherwise the project's production address that Vercel passes to every build
   (`VERCEL_PROJECT_PRODUCTION_URL`), so previews point at production too.
3. Otherwise `http://localhost:4173`, for local builds.
