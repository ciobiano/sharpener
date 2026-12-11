<!-- Layout and styles from the terminal-rs download page (github.com/michaelshimeles/terminal-rs, site/src/routes/+page.svelte). -->
<script lang="ts">
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import Footer from '#lib/Footer.svelte';
	import Logo from '#lib/Logo.svelte';
	import Nav from '#lib/Nav.svelte';
	import AgentCard from '#lib/cards/AgentCard.svelte';
	import AutoLayoutCard from '#lib/cards/AutoLayoutCard.svelte';
	import FilesCard from '#lib/cards/FilesCard.svelte';
	import HandDrawnCard from '#lib/cards/HandDrawnCard.svelte';
	import PenCard from '#lib/cards/PenCard.svelte';
	import StickiesCard from '#lib/cards/StickiesCard.svelte';
	import Showcase from '#lib/demo/Showcase.svelte';
	import { reveal } from '#lib/motion.svelte.js';
	import { detect, packageFor, type Package } from '#lib/platform.js';
	import {
		ARCH,
		DESCRIPTION,
		JSON_LD,
		MIN_MACOS,
		NAME,
		OG_IMAGE,
		OG_IMAGE_ALT,
		REPO_URL,
		SITE_URL,
		TITLE,
		VERSION
	} from '#lib/site.js';

	const url = `${SITE_URL}/`;

	// The page is prerendered for the Mac. On Windows or Linux the hero button switches to that
	// system's download once the browser says which it is.
	let other = $state<Package | null>(null);
	onMount(() => {
		detect().then((v) => {
			const p = packageFor(v);
			if (v.os !== 'mac' && p) other = p;
		});
	});

	const sections = [
		{
			id: 'design',
			title: 'Design the screen',
			cards: [
				{
					title: 'Make room for the next change',
					body: 'Add another item to a list and let auto layout handle the spacing. Turn a button into a component to update its copies from one place.',
					Visual: AutoLayoutCard
				},
				{
					title: 'Draw the details by hand',
					body: 'Draw and adjust curves with the pen. Join shapes or cut one out of another to make the outline, then fill it with a color, gradient, or image.',
					Visual: PenCard
				}
			]
		},
		{
			id: 'whiteboard',
			title: 'Work out the flow',
			cards: [
				{
					title: 'Move the boxes around',
					body: 'Connect the steps with arrows. When you move a box, its attached arrows move with it. Give the boxes a hand-drawn look.',
					Visual: HandDrawnCard
				},
				{
					title: 'Leave a note where it matters',
					body: 'Put an open question on a sticky note beside the screen. Draw over the part you want to revisit, or point it out with the laser pointer.',
					Visual: StickiesCard
				}
			]
		},
		{
			id: 'agents',
			title: 'Work with agents and local files',
			cards: [
				{
					title: 'Give your agent a place to draw',
					body: 'Connect Claude Code or Codex to Sharpener through its local MCP server. Your agent can turn HTML into layers you can edit and take screenshots of the canvas.',
					Visual: AgentCard
				},
				{
					title: 'Open your project as a folder',
					body: 'Sharpener saves your work to a folder on your Mac as you go. Start with an SVG or an Excalidraw board, then export your work as PNG, SVG, or PDF.',
					Visual: FilesCard
				}
			]
		}
	];

	const shortcuts = [
		{ keys: ['⌘', 'K'], label: 'Command palette' },
		{ keys: ['⌥', '⌘', 'G'], label: 'Wrap in frame' },
		{ keys: ['⇧', 'A'], label: 'Add auto layout' },
		{ keys: ['⌥', '⌘', 'K'], label: 'Create component' },
		{ keys: ['⌥', '⇧', 'U'], label: 'Union shapes' },
		{ keys: ['⌘', 'E'], label: 'Flatten to vector' },
		{ keys: ['⌥', '⌘', 'H'], label: 'Hand-drawn on or off' },
		{ keys: ['S'], label: 'Sticky note' },
		{ keys: ['K'], label: 'Laser pointer' },
		{ keys: ['⇧', '1'], label: 'Zoom to fit' },
		{ keys: ['⇧', '⌘', 'E'], label: 'Export PNG' },
		{ keys: ['?'], label: 'All shortcuts' }
	];
</script>

<svelte:head>
	<title>{TITLE}</title>
	<meta name="description" content={DESCRIPTION} />
	<link rel="canonical" href={url} />
	<meta property="og:type" content="website" />
	<meta property="og:site_name" content={NAME} />
	<meta property="og:locale" content="en_US" />
	<meta property="og:url" content={url} />
	<meta property="og:title" content={TITLE} />
	<meta property="og:description" content={DESCRIPTION} />
	<meta property="og:image" content={OG_IMAGE} />
	<meta property="og:image:type" content="image/jpeg" />
	<meta property="og:image:width" content="1200" />
	<meta property="og:image:height" content="630" />
	<meta property="og:image:alt" content={OG_IMAGE_ALT} />
	<meta name="twitter:card" content="summary_large_image" />
	<meta name="twitter:title" content={TITLE} />
	<meta name="twitter:description" content={DESCRIPTION} />
	<meta name="twitter:image" content={OG_IMAGE} />
	<meta name="twitter:image:alt" content={OG_IMAGE_ALT} />
	<!-- eslint-disable-next-line svelte/no-at-html-tags -->
	{@html JSON_LD}
</svelte:head>

{#snippet apple()}
	<svg viewBox="0 0 17 21" aria-hidden="true">
		<path
			d="M11.2 4.3c.6-.8 1-1.8.9-2.8-.9 0-2 .6-2.6 1.4-.6.7-1.1 1.7-.9 2.7 1 .1 2-.5 2.6-1.3zM12.1 5.8c-1.4-.1-2.7.8-3.3.8-.7 0-1.7-.8-2.9-.8C4.4 5.9 3 6.8 2.2 8.1c-1.6 2.7-.4 6.8 1.1 9 .8 1.1 1.7 2.3 2.8 2.3 1.1 0 1.6-.7 2.9-.7 1.4 0 1.8.7 2.9.7 1.2 0 2-1.1 2.7-2.2.9-1.3 1.2-2.5 1.2-2.6 0 0-2.4-.9-2.4-3.6 0-2.2 1.8-3.3 1.9-3.4-1-1.5-2.6-1.7-3.2-1.7z"
		/>
	</svg>
{/snippet}

{#snippet mac()}
	<a class="download" href={resolve('/download')} data-sveltekit-reload>
		{@render apple()}
		Download for macOS
	</a>
{/snippet}

<!-- The hero's button: the Mac download, or this computer's on Windows or Linux. -->
{#snippet download()}
	{#if other}
		<a class="download" href={other.href}>
			{@render arrow()}
			{other.label}
		</a>
	{:else}
		{@render mac()}
	{/if}
{/snippet}

{#snippet arrow()}
	<svg class="arrow" viewBox="0 0 16 16" aria-hidden="true">
		<path d="M8 2.5v8.5M4.5 7.5 8 11l3.5-3.5M3 13.5h10" />
	</svg>
{/snippet}

<Nav />

<main id="top">
	<header class="hero">
		<div class="logo"><Logo size={112} /></div>
		<h1>Keep the rough work in view.</h1>
		<p class="lede">
			Sharpener is a design and whiteboard app for Mac. Map out a flow, leave yourself notes, and build
			the screens right beside them.
		</p>
		<div class="cta">
			{@render download()}
			<p class="meta">
				{#if other}
					Free · Version {VERSION} · {other.system}, {other.kind.toLowerCase()}
				{:else}
					Free · Version {VERSION} · {ARCH} · macOS {MIN_MACOS} or later
				{/if}
			</p>
			<p class="meta">
				<a class="link" href={resolve('/downloads')}>
					{other ? 'Other computers and help installing' : 'Also for Windows and Linux'}
				</a>
			</p>
		</div>
	</header>

	<section class="showcase" aria-label="Demo">
		<Showcase />
	</section>

	<div id="features">
		{#each sections as section (section.id)}
			<section class="section" aria-labelledby="{section.id}-title">
				<h2 id="{section.id}-title" {@attach reveal}>{section.title}</h2>
				<div class="cards">
					{#each section.cards as item, i (item.title)}
						<article class="card" style:--delay="{i * 90}ms" {@attach reveal}>
							<item.Visual />
							<div class="caption">
								<h3>{item.title}</h3>
								<p>{item.body}</p>
							</div>
						</article>
					{/each}
				</div>
			</section>
		{/each}
	</div>

	<section id="shortcuts" class="section split" aria-labelledby="shortcuts-title">
		<div class="intro" {@attach reveal}>
			<h2 id="shortcuts-title">Shortcuts</h2>
			<p>Press ⌘K to find an action, tool, page, or layer. Press ? to see the full shortcut list.</p>
		</div>
		<ul class="shortcuts" {@attach reveal}>
			{#each shortcuts as shortcut (shortcut.label)}
				<li>
					<span class="keys">
						{#each shortcut.keys as key (key)}<kbd>{key}</kbd>{/each}
					</span>
					<span class="label">{shortcut.label}</span>
				</li>
			{/each}
		</ul>
	</section>

	<section id="install" class="section" aria-labelledby="install-title">
		<div class="intro" {@attach reveal}>
			<h2 id="install-title">Get Sharpener for Mac</h2>
			<p>Free and open source. The download works on {ARCH} Macs running macOS {MIN_MACOS} or later.</p>
			{@render mac()}
			<p class="other">
				Also for Windows and Linux. <a href={resolve('/downloads')}>All downloads and how to install</a>
			</p>
			<p><a class="link" href={`${REPO_URL}#build-and-run`}>Build from source</a></p>
		</div>
	</section>
</main>

<Footer />

<style>

	.link {
		display: flex;
		align-items: center;
		gap: 7px;
		color: var(--muted);
		font-size: 14px;
		text-decoration: none;
		transition: color 0.15s;
	}

	.link:hover {
		color: var(--fg);
	}

	.hero {
		display: flex;
		flex-direction: column;
		align-items: center;
		max-width: 900px;
		margin: 0 auto;
		padding: 72px 24px 48px;
		text-align: center;
	}

	.hero > * {
		animation: rise 0.9s cubic-bezier(0.2, 0.7, 0.2, 1) both;
	}

	.hero > :nth-child(2) {
		animation-delay: 0.08s;
	}

	.hero > :nth-child(3) {
		animation-delay: 0.16s;
	}

	.hero > :nth-child(4) {
		animation-delay: 0.24s;
	}

	.logo {
		filter: drop-shadow(0 18px 40px rgba(0, 0, 0, 0.55)) drop-shadow(0 0 40px rgba(110, 155, 255, 0.16));
		animation-name: pop;
	}

	:global(:root[data-theme='light']) .logo {
		filter: drop-shadow(0 18px 32px rgba(0, 0, 0, 0.2)) drop-shadow(0 0 40px rgba(110, 155, 255, 0.12));
	}

	h1 {
		margin: 32px 0 0;
		font: 700 58px/1.05 var(--display);
		letter-spacing: -0.035em;
		text-wrap: balance;
	}

	.lede {
		max-width: 580px;
		margin: 20px 0 0;
		color: var(--muted);
		font-size: 18px;
		line-height: 29px;
		text-wrap: pretty;
	}

	.cta {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 16px;
		margin-top: 32px;
	}

	.download {
		display: inline-flex;
		align-items: center;
		align-self: center;
		gap: 9px;
		padding: 13px 22px 13px 20px;
		border-radius: var(--radius-card);
		background: var(--solid);
		box-shadow: 0 10px 30px rgba(255, 255, 255, 0.07);
		color: var(--on-solid);
		font: 600 15px/18px var(--sans);
		text-decoration: none;
		transition:
			scale 0.2s,
			background-color 0.2s;
	}

	:global(:root[data-theme='light']) .download {
		box-shadow: 0 10px 30px rgba(0, 0, 0, 0.14);
	}

	.download:hover {
		background: var(--solid-hover);
		scale: 1.03;
	}

	.download svg {
		width: 15px;
		height: 18px;
		fill: currentColor;
	}

	.download .arrow {
		width: 16px;
		height: 16px;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.6;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.meta {
		margin: 0;
		color: var(--muted);
		font-size: 13px;
	}

	.showcase {
		max-width: 1248px;
		margin: 0 auto;
		padding: 8px 24px 72px;
		animation: rise 1s 0.32s cubic-bezier(0.2, 0.7, 0.2, 1) both;
	}

	.section {
		max-width: 1080px;
		margin: 0 auto;
		padding: 56px 24px;
		border-top: 1px solid var(--line);
	}

	h2 {
		margin: 0 0 24px;
		font: 600 22px/28px var(--display);
		letter-spacing: -0.02em;
	}

	.cards {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 20px;
	}

	.card {
		display: flex;
		flex-direction: column;
		overflow: hidden;
		border-radius: var(--radius-panel);
		background: var(--card);
		box-shadow: var(--card-edge);
	}

	.caption {
		padding: 20px 22px 24px;
	}

	h3 {
		margin: 0;
		font: 600 16px/20px var(--sans);
		letter-spacing: -0.01em;
	}

	.caption p {
		margin: 6px 0 0;
		color: var(--muted);
		font-size: 14px;
		line-height: 22px;
	}

	.split {
		display: grid;
		grid-template-columns: 300px minmax(0, 1fr);
		gap: 40px;
	}

	.intro {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
	}

	.intro h2 {
		margin-bottom: 10px;
	}

	.intro p {
		max-width: 270px;
		margin: 0;
		color: var(--muted);
		font-size: 14px;
		line-height: 22px;
	}

	.intro .download {
		align-self: flex-start;
		margin-top: 22px;
	}

	.intro .other + p {
		margin-top: 12px;
	}

	.intro .other {
		margin-top: 16px;
		font-size: 13px;
		line-height: 20px;
	}

	.intro .other a {
		color: var(--fg);
		text-decoration: underline;
		text-decoration-color: var(--muted);
		text-underline-offset: 2px;
	}

	.shortcuts {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0 32px;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.shortcuts li {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 9px 0;
	}

	.keys {
		display: flex;
		flex-shrink: 0;
		gap: 4px;
		width: 84px;
	}

	kbd {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-width: 24px;
		height: 24px;
		padding: 0 6px;
		border-radius: var(--radius-control);
		background: linear-gradient(#2c2c2f, #222225);
		box-shadow:
			inset 0 1px 0 rgba(255, 255, 255, 0.1),
			0 1px 0 #000;
		color: #d1d1d6;
		font: 12px/14px var(--sans);
	}

	:global(:root[data-theme='light']) kbd {
		background: linear-gradient(#fff, #f2f2f4);
		box-shadow:
			inset 0 0 0 0.5px rgba(0, 0, 0, 0.12),
			0 1px 0 rgba(0, 0, 0, 0.16);
		color: #3a3a3c;
	}

	.label {
		color: var(--muted);
		font-size: 14px;
		line-height: 18px;
	}

	@keyframes rise {
		from {
			opacity: 0;
			translate: 0 16px;
		}
	}

	@keyframes pop {
		from {
			opacity: 0;
			scale: 0.86;
		}
	}

	@media (max-width: 860px) {
		.cards,
		.split {
			grid-template-columns: minmax(0, 1fr);
		}

		.split {
			gap: 28px;
		}

		.intro p {
			max-width: none;
		}
	}

	@media (max-width: 640px) {
		.hero {
			padding-top: 48px;
		}

		h1 {
			font-size: 40px;
		}

		.lede {
			font-size: 16px;
			line-height: 25px;
		}

		.showcase {
			padding-inline: 16px;
		}

		.section {
			padding-inline: 16px;
		}

		.shortcuts {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
