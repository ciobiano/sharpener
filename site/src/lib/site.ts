export const SITE_URL = (import.meta.env.VITE_SHARPENER_SITE_URL ?? '').replace(/\/+$/, '');
export const VERSION = '1.0.1';
export const REPO_URL = 'https://github.com/ciobiano/sharpener';
export const UPSTREAM_URL = 'https://github.com/michaelshimeles/sketch';
/** The universal app that `scripts/release-macos.sh` builds; every release must include it. */
export const DOWNLOAD_URL = `${REPO_URL}/releases/download/v${VERSION}/Sharpener.dmg`;

/** The release DMG is a universal binary. */
export const ARCH = 'Apple Silicon and Intel';
export const MIN_MACOS = '11';

export const NAME = 'Sharpener';
export const TITLE = `${NAME}: design and prototype on the Mac`;
export const DESCRIPTION =
	'Draw ideas, design screens, and play through clickable prototypes. Sharpener keeps your projects in folders on your Mac.';
export const OG_IMAGE = `${SITE_URL}/og.jpg`;
export const OG_IMAGE_ALT = `The ${NAME} icon and the words "From rough idea to clickable prototype." beside the app in dark mode, with a phone screen design, sticky notes and a hand-drawn flow chart`;

const app = {
	'@context': 'https://schema.org',
	'@type': 'SoftwareApplication',
	name: NAME,
	description: DESCRIPTION,
	url: `${SITE_URL}/`,
	image: OG_IMAGE,
	operatingSystem: 'macOS',
	applicationCategory: 'DesignApplication',
	softwareVersion: VERSION,
	downloadUrl: `${SITE_URL}/download`,
	offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' }
};

// Escaping < keeps the JSON from ever closing the script element it's inlined in.
export const JSON_LD = SITE_URL ? `<script type="application/ld+json">${JSON.stringify(app).replaceAll('<', '\\u003c')}</script>` : '';
