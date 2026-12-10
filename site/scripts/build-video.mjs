// Records the hero demo with the app and copies the results where the page reads them.
//
//   npm run video    renders the demo in light and dark with scripts/screenshots (bin "demo"),
//                    then writes static/demo/*.mp4, the posters and src/lib/demo/chapters.json

import { execFileSync } from 'node:child_process';
import { copyFile, mkdir } from 'node:fs/promises';
import { homedir } from 'node:os';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import sharp from 'sharp';

const root = fileURLToPath(new URL('..', import.meta.url));
const at = (...p) => path.join(root, ...p);
const raw = at('scripts', 'screenshots', 'out', 'demo');
const out = at('static', 'demo');

await mkdir(raw, { recursive: true });
await mkdir(out, { recursive: true });

const env = {
	...process.env,
	CARGO_TARGET_DIR: process.env.CARGO_TARGET_DIR ?? path.join(homedir(), '.cache', 'sharpener-site-shots')
};
const manifest = at('scripts', 'screenshots', 'Cargo.toml');
for (const flags of [[], ['--dark']]) {
	execFileSync(
		'cargo',
		['run', '--release', '--manifest-path', manifest, '--bin', 'demo', '--', ...flags, raw],
		{ env, stdio: 'inherit' }
	);
}

for (const theme of ['light', 'dark']) {
	await copyFile(path.join(raw, `demo-${theme}.mp4`), path.join(out, `${theme}.mp4`));
	await sharp(path.join(raw, `demo-${theme}.png`))
		.resize(1600)
		.webp({ quality: 82 })
		.toFile(path.join(out, `${theme}.webp`));
}
// Both themes run the same script, so either run's chapter times will do.
await copyFile(path.join(raw, 'chapters.json'), at('src', 'lib', 'demo', 'chapters.json'));
