/** Set in `vite.config.ts` from the `SITE_URL` or Vercel build environment. */
export const SITE_URL: string = import.meta.env.SITE_URL;
export const VERSION = '1.1.0';
export const REPO_URL = 'https://github.com/ciobiano/sharpener';
export const DOWNLOAD_URL = `${REPO_URL}/releases/download/v${VERSION}/Sharpener.dmg`;

/** The Windows and Linux packages that .github/workflows/desktop.yml attaches to each release. */
const pkg = (suffix: string) =>
	`${REPO_URL}/releases/download/v${VERSION}/Sharpener-${VERSION}-${suffix}`;
export const WINDOWS_X64_URL = pkg('windows-x64.zip');
export const WINDOWS_ARM64_URL = pkg('windows-arm64.zip');
export const LINUX_X86_64_URL = pkg('linux-x86_64.tar.gz');
export const LINUX_ARM64_URL = pkg('linux-arm64.tar.gz');

/** The release DMG is a universal binary. */
export const ARCH = 'Apple Silicon and Intel';
export const MIN_MACOS = '11';

export const NAME = 'Sharpener';
export const TITLE = `${NAME}: a design and whiteboard app for Mac`;
export const DESCRIPTION =
	'Sharpener is a free design and whiteboard app for Mac. Keep user flows, notes, and editable screens on one canvas, with projects saved on your Mac.';
export const OG_IMAGE = `${SITE_URL}/og.jpg`;
export const OG_IMAGE_ALT = `The ${NAME} icon and the words "Keep the rough work in view." beside the app in dark mode, with a trail app screen, sticky notes and freehand marks`;

const app = {
	'@context': 'https://schema.org',
	'@type': 'SoftwareApplication',
	name: NAME,
	description: DESCRIPTION,
	url: `${SITE_URL}/`,
	image: OG_IMAGE,
	operatingSystem: 'macOS, Windows, Linux',
	applicationCategory: 'DesignApplication',
	softwareVersion: VERSION,
	downloadUrl: `${SITE_URL}/download`,
	offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' }
};

// Escaping < keeps the JSON from ever closing the script element it's inlined in.
export const JSON_LD = `<script type="application/ld+json">${JSON.stringify(app).replaceAll('<', '\\u003c')}</script>`;
