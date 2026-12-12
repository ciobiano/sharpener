import adapter from '@sveltejs/adapter-vercel';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

// The canonical origin. Set SITE_URL in the Vercel project to use a custom domain; without it,
// Vercel builds use the project's production address, and local builds use the preview server.
const vercelHost = process.env.VERCEL_PROJECT_PRODUCTION_URL;
const siteUrl = (
	process.env.SITE_URL || (vercelHost ? `https://${vercelHost}` : 'http://localhost:4173')
).replace(/\/+$/, '');

export default defineConfig({
	define: {
		'import.meta.env.VERCEL': JSON.stringify(process.env.VERCEL === '1'),
		'import.meta.env.SITE_URL': JSON.stringify(siteUrl)
	},
	plugins: [
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			adapter: adapter({ runtime: 'nodejs24.x' })
		})
	]
});
