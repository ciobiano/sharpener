/** `static/robots.txt` and `static/sitemap.xml` repeat this origin. */
export const SITE_URL = 'https://sketch.rasmic.xyz';
export const VERSION = '0.1.3';
export const REPO_URL = 'https://github.com/ciobiano/sharpener';
// This release still ships the app under its former name.
export const DOWNLOAD_URL = `${REPO_URL}/releases/download/v${VERSION}/Sketch.dmg`;

/** The release DMG is a universal binary. */
export const ARCH = 'Apple Silicon and Intel';
export const MIN_MACOS = '11';

export const NAME = 'Sharpener';
export const TITLE = `${NAME}: a design and whiteboard app for Mac`;
export const DESCRIPTION =
	'Sketch a user flow, design the screens beside it, and save the whole project on your Mac. Sharpener is free and open source.';
export const OG_IMAGE = `${SITE_URL}/og.jpg`;
export const OG_IMAGE_ALT = `The ${NAME} icon and the words "Sketch it, then design it." beside the app in dark mode, with a phone screen design, sticky notes and a hand-drawn flow chart`;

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
export const JSON_LD = `<script type="application/ld+json">${JSON.stringify(app).replaceAll('<', '\\u003c')}</script>`;
