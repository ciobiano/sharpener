import { SITE_URL } from '#lib/site.js';
import type { RequestHandler } from './$types';

export const prerender = true;

const PAGES = ['/', '/downloads'];

export const GET: RequestHandler = () =>
	new Response(
		`<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${PAGES.map((path) => `\t<url>\n\t\t<loc>${SITE_URL}${path}</loc>\n\t</url>`).join('\n')}
</urlset>
`,
		{ headers: { 'content-type': 'application/xml' } }
	);
