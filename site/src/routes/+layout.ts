import { inject } from '@vercel/analytics';

// `@vercel/analytics/sveltekit` subscribes to `$app/stores`, which throws in SvelteKit 3.
if (import.meta.env.VERCEL) {
	inject({ mode: 'production', framework: 'sveltekit' });
}

export const prerender = true;
