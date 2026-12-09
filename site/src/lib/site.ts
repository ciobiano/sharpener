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
	operatingSystem: 'macOS',
	applicationCategory: 'DesignApplication',
	softwareVersion: VERSION,
	downloadUrl: `${SITE_URL}/download`,
	offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' }
};

// Escaping < keeps the JSON from ever closing the script element it's inlined in.
export const JSON_LD = `<script type="application/ld+json">${JSON.stringify(app).replaceAll('<', '\\u003c')}</script>`;
