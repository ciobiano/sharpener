<!-- Every download, with the one for the visitor's computer marked, and how to open each the first time. -->
<script lang="ts">
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import Footer from '#lib/Footer.svelte';
	import Nav from '#lib/Nav.svelte';
	import { LINUX, MAC, WINDOWS, detect, type Os, type Visitor } from '#lib/platform.js';
	import { MIN_MACOS, NAME, OG_IMAGE, OG_IMAGE_ALT, REPO_URL, SITE_URL, VERSION } from '#lib/site.js';

	const url = `${SITE_URL}/downloads`;
	const title = `Download ${NAME} for Mac, Windows and Linux`;
	const description = `Download ${NAME}, a free design and whiteboard app, for Mac, Windows or Linux, and see how to open it the first time.`;

	// Prerendered without a visitor: every card shows, the standard builds lead, and nothing is
	// marked until the browser says which computer this is.
	let visitor = $state<Visitor | null>(null);
	onMount(() => {
		detect().then((v) => (visitor = v));
	});

	const arch = $derived(visitor?.arm ? 'arm' : 'x64');
	const other = $derived(visitor?.arm ? 'x64' : 'arm');
	const yours = (os: Os) => visitor?.os === os;
</script>

<svelte:head>
	<title>{title}</title>
	<meta name="description" content={description} />
	<link rel="canonical" href={url} />
	<meta property="og:type" content="website" />
	<meta property="og:site_name" content={NAME} />
	<meta property="og:url" content={url} />
	<meta property="og:title" content={title} />
	<meta property="og:description" content={description} />
	<meta property="og:image" content={OG_IMAGE} />
	<meta property="og:image:alt" content={OG_IMAGE_ALT} />
	<meta name="twitter:card" content="summary_large_image" />
</svelte:head>

{#snippet arrow()}
	<svg viewBox="0 0 16 16" aria-hidden="true">
		<path d="M8 2.5v8.5M4.5 7.5 8 11l3.5-3.5M3 13.5h10" />
	</svg>
{/snippet}

{#snippet badge(os: Os)}
	{#if yours(os)}<span class="badge">Your computer</span>{/if}
{/snippet}

<Nav />

<main>
	<header class="head">
		<h1>Download {NAME}</h1>
		<p class="lede">Free for Mac, Windows and Linux. Version {VERSION}.</p>
		{#if visitor?.os === 'mobile'}
			<p class="notice">
				{NAME} runs on computers, not phones or tablets. Open this page on your Mac or PC to download it.
			</p>
		{/if}
	</header>

	<ul class="systems">
		<li class="system" class:yours={yours('mac')}>
			{@render badge('mac')}
			<h2>Mac</h2>
			<p class="fit">macOS {MIN_MACOS} or later, on Apple Silicon and Intel.</p>
			<a class="button" href={resolve('/download')} data-sveltekit-reload>
				{@render arrow()}
				{MAC.label}
			</a>
			<p class="file">{MAC.file}</p>
			<p class="small">One download for every Mac. It updates itself.</p>
			<a class="help" href="#mac">How to install</a>
		</li>

		<li class="system" class:yours={yours('windows')}>
			{@render badge('windows')}
			<h2>Windows</h2>
			<p class="fit">For Windows PCs.</p>
			<a class="button" href={WINDOWS[arch].href}>
				{@render arrow()}
				{WINDOWS[arch].label}
			</a>
			<p class="file">{WINDOWS[arch].file}</p>
			<p class="small">
				The other version: <a href={WINDOWS[other].href}>{WINDOWS[other].kind}</a>.
				<a href="#which">Which do I need?</a>
			</p>
			<a class="help" href="#windows">How to install</a>
		</li>

		<li class="system" class:yours={yours('linux')}>
			{@render badge('linux')}
			<h2>Linux</h2>
			<p class="fit">Ubuntu 22.04, Debian 12, Fedora 36 or newer.</p>
			<a class="button" href={LINUX[arch].href}>
				{@render arrow()}
				{LINUX[arch].label}
			</a>
			<p class="file">{LINUX[arch].file}</p>
			<p class="small">
				The other version: <a href={LINUX[other].href}>{LINUX[other].kind}</a>.
				<a href="#which">Which do I need?</a>
			</p>
			<a class="help" href="#linux">How to install</a>
		</li>
	</ul>

	<section class="section" aria-labelledby="install-title">
		<h2 id="install-title">How to install</h2>
		<div class="steps">
			<article id="mac">
				<h3>Mac</h3>
				<ol>
					<li>Open <b>{MAC.file}</b> from your Downloads folder and drag {NAME} into Applications.</li>
					<li>Open {NAME} from Applications.</li>
					<li>
						The first time, macOS stops it, because the app isn't notarized by Apple yet. Open System
						Settings › Privacy & Security, scroll down and click <b>Open Anyway</b> next to the note about
						{NAME}. On macOS 14 or earlier, Control-click {NAME} in Applications and choose <b>Open</b>.
					</li>
				</ol>
			</article>
			<article id="windows">
				<h3>Windows</h3>
				<ol>
					<li>Open the zip file from your Downloads folder, click <b>Extract all</b>, then <b>Extract</b>.</li>
					<li>
						In the folder that opens, double-click <b>sharpener</b>. Keep the files in that folder
						together.
					</li>
					<li>
						If Windows says it protected your PC, click <b>More info</b>, then <b>Run anyway</b>. It only
						asks the first time.
					</li>
					<li>To find {NAME} again later, right-click <b>sharpener</b> and choose <b>Pin to Start</b>.</li>
				</ol>
			</article>
			<article id="linux">
				<h3>Linux</h3>
				<ol>
					<li>Unpack the download into a folder where it can stay, such as <code>~/.local/opt</code>.</li>
					<li>In that folder, run <code>./sharpener</code>.</li>
					<li>
						To add {NAME} to your app launcher, run <code>scripts/install-linux-desktop.sh</code> once
						from the same folder.
					</li>
				</ol>
			</article>
		</div>
	</section>

	<section id="which" class="section" aria-labelledby="which-title">
		<h2 id="which-title">Which version do I need?</h2>
		<div class="notes">
			<p>
				<b>Mac:</b> there's only one. It runs on every Mac with macOS {MIN_MACOS} or later.
			</p>
			<p>
				<b>Windows:</b> almost every PC needs the standard version. Open Settings › System › About and
				look at System type: if it says <i>ARM-based processor</i>, as on Snapdragon laptops, get the Arm
				version instead.
			</p>
			<p>
				<b>Linux:</b> run <code>uname -m</code>. <code>x86_64</code> needs the standard version and
				<code>aarch64</code> the Arm version.
			</p>
			<p>
				The Windows and Linux versions don't update themselves, so come back here for new versions.
				Exporting video needs a Mac.
			</p>
			<p>
				<a href={`${REPO_URL}/releases`}>Older versions and release notes</a> ·
				<a href={`${REPO_URL}#build-and-run`}>Build from source</a>
			</p>
		</div>
	</section>
</main>

<Footer />

<style>
	main {
		max-width: 1080px;
		margin: 0 auto;
		padding: 0 24px;
	}

	.head {
		display: flex;
		flex-direction: column;
		align-items: center;
		padding: 64px 0 40px;
		text-align: center;
	}

	h1 {
		margin: 0;
		font: 700 48px/1.05 var(--display);
		letter-spacing: -0.035em;
		text-wrap: balance;
	}

	.lede {
		margin: 16px 0 0;
		color: var(--muted);
		font-size: 18px;
		line-height: 28px;
	}

	.notice {
		max-width: 460px;
		margin: 20px 0 0;
		padding: 12px 16px;
		border-radius: var(--radius-card);
		background: var(--card);
		box-shadow: var(--card-edge);
		font-size: 14px;
		line-height: 22px;
	}

	.systems {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 20px;
		margin: 0 0 64px;
		padding: 0;
		list-style: none;
	}

	.system {
		position: relative;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		padding: 24px 24px 22px;
		border-radius: var(--radius-panel);
		background: var(--card);
		box-shadow: var(--card-edge);
		transition: box-shadow 0.2s;
	}

	.system.yours {
		box-shadow:
			var(--card-edge),
			0 0 0 2px var(--blue);
	}

	.badge {
		position: absolute;
		top: 22px;
		right: 22px;
		padding: 3px 8px;
		border-radius: var(--radius-control);
		background: color-mix(in srgb, var(--blue) 16%, transparent);
		color: var(--blue);
		font: 600 12px/16px var(--sans);
	}

	h2 {
		margin: 0;
		font: 600 22px/28px var(--display);
		letter-spacing: -0.02em;
	}

	.fit {
		margin: 6px 0 0;
		color: var(--muted);
		font-size: 14px;
		line-height: 22px;
	}

	.button {
		display: inline-flex;
		align-items: center;
		gap: 9px;
		margin-top: 20px;
		padding: 12px 20px 12px 18px;
		border-radius: var(--radius-card);
		background: var(--solid);
		color: var(--on-solid);
		font: 600 15px/18px var(--sans);
		text-decoration: none;
		transition:
			scale 0.2s,
			background-color 0.2s;
	}

	.button:hover {
		background: var(--solid-hover);
		scale: 1.03;
	}

	.button svg {
		flex-shrink: 0;
		width: 16px;
		height: 16px;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.6;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.file {
		margin: 10px 0 0;
		color: var(--muted);
		font: 12px/18px var(--mono);
		overflow-wrap: anywhere;
	}

	.small {
		flex: 1;
		margin: 14px 0 0;
		color: var(--muted);
		font-size: 13px;
		line-height: 20px;
	}

	.small a,
	.notes a {
		color: var(--fg);
		text-decoration: underline;
		text-decoration-color: var(--muted);
		text-underline-offset: 2px;
	}

	.help {
		margin-top: 18px;
		color: var(--fg);
		font: 500 14px var(--sans);
		text-decoration: none;
	}

	.help::after {
		content: ' ↓';
		color: var(--muted);
	}

	.help:hover {
		text-decoration: underline;
		text-underline-offset: 2px;
	}

	.section {
		padding: 48px 0;
		border-top: 1px solid var(--line);
	}

	.section h2 {
		margin-bottom: 24px;
	}

	.steps {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 32px;
	}

	article {
		scroll-margin-top: 88px;
	}

	h3 {
		margin: 0 0 12px;
		font: 600 16px/20px var(--sans);
	}

	ol {
		margin: 0;
		padding: 0;
		list-style: none;
		counter-reset: step;
	}

	ol li {
		position: relative;
		padding: 0 0 14px 32px;
		color: var(--muted);
		font-size: 14px;
		line-height: 22px;
		counter-increment: step;
	}

	ol li::before {
		content: counter(step);
		position: absolute;
		top: 1px;
		left: 0;
		display: grid;
		place-items: center;
		width: 20px;
		height: 20px;
		border-radius: 50%;
		background: var(--card);
		box-shadow: var(--card-edge);
		color: var(--fg);
		font: 600 12px/1 var(--sans);
	}

	b {
		color: var(--fg);
		font-weight: 600;
	}

	code {
		padding: 1px 5px;
		border-radius: var(--radius-control);
		background: color-mix(in srgb, var(--fg) 8%, transparent);
		color: var(--fg);
		font: 12.5px var(--mono);
		overflow-wrap: anywhere;
	}

	#which {
		scroll-margin-top: 72px;
	}

	.notes {
		max-width: 640px;
	}

	.notes p {
		margin: 0 0 14px;
		color: var(--muted);
		font-size: 14px;
		line-height: 22px;
	}

	@media (max-width: 860px) {
		.systems,
		.steps {
			grid-template-columns: minmax(0, 1fr);
		}
	}

	@media (max-width: 640px) {
		main {
			padding-inline: 16px;
		}

		.head {
			padding-top: 40px;
		}

		h1 {
			font-size: 36px;
		}

		.lede {
			font-size: 16px;
		}
	}
</style>
