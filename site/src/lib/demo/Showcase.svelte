<!-- The controls follow the terminal-rs download page (github.com/michaelshimeles/terminal-rs, site/src/lib/demo/Showcase.svelte). -->
<script lang="ts">
	import { asset } from '$app/paths';
	import type { Attachment } from 'svelte/attachments';
	import { span } from '#lib/ease.js';
	import { onFrame } from '#lib/frame.js';
	import { reducedMotion, watchVisibility } from '#lib/motion.svelte.js';
	import { theme } from '#lib/theme.svelte.js';
	import data from './chapters.json';

	// The video is a recording of the app, made by `npm run video`. chapters.json comes with it.
	const duration = data.duration;
	const chapters = data.chapters.map((c, i) => ({
		label: c.label,
		t: c.t,
		end: data.chapters[i + 1]?.t ?? duration
	}));
	const sources = { light: asset('demo/light.mp4'), dark: asset('demo/dark.mp4') };

	let video = $state<HTMLVideoElement>();
	/** Set after hydration, so a visitor downloads only the video for their theme. */
	let ready = $state(false);
	let visible = $state(false);
	/** False once the visitor pauses. */
	let wanted = $state(true);
	/** True once the visitor starts or seeks the video themselves. */
	let touched = $state(false);
	let playing = $state(false);
	let t = $state(0);

	const src = $derived(ready ? sources[theme.current] : undefined);
	const run = $derived(visible && wanted && (touched || !reducedMotion.current));

	$effect(() => {
		ready = true;
	});

	$effect(() => {
		if (!video || !src) return;
		if (run) video.play().catch(() => (playing = false));
		else video.pause();
	});

	// Follow the playhead every frame while it moves, so the chapter bars fill smoothly.
	$effect(() => {
		if (!playing || !video) return;
		const v = video;
		return onFrame(() => {
			// Right after a theme switch the new source has no metadata yet and reads 0; keep
			// the old time so it can resume there.
			if (v.readyState > 0) t = v.currentTime * 1000;
		});
	});

	const observe: Attachment<HTMLElement> = (node) => watchVisibility(node, (v) => (visible = v));

	function toggle() {
		touched = true;
		wanted = !playing;
	}

	function seek(ms: number) {
		touched = true;
		wanted = true;
		t = ms;
		if (video) video.currentTime = ms / 1000;
	}
</script>

<div class="showcase">
	<div class="frame" {@attach observe}>
		<!-- Until the video plays, a still of how it ends. Inline, so the URL resolves against the
		     page; the browser skips the background of the one that is hidden. -->
		<div class="poster light" style:background-image="url({asset('demo/light.webp')})"></div>
		<div class="poster dark" style:background-image="url({asset('demo/dark.webp')})"></div>
		<video
			bind:this={video}
			{src}
			muted
			loop
			playsinline
			preload="none"
			disablepictureinpicture
			aria-label="Sharpener demo: sketching a portfolio home page with the pencil, leaving a sticky note, designing the page with a frame, a big wordmark and project images, asking Claude Code to build the Projects page in the same style, and exporting the page as a PNG."
			onplay={() => (playing = true)}
			onpause={() => (playing = false)}
			onloadedmetadata={() => {
				// A theme switch swaps the source; carry on from the same moment.
				if (video && t > 0) video.currentTime = t / 1000;
			}}
		></video>
	</div>

	<div class="controls">
		<button type="button" class="icon" aria-label={playing ? 'Pause' : 'Play'} onclick={toggle}>
			{#if playing}
				<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 3h2.4v10H4.5zM9.1 3h2.4v10H9.1z" /></svg>
			{:else}
				<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5 3.2v9.6L12.6 8z" /></svg>
			{/if}
		</button>
		<button type="button" class="icon" aria-label="Replay" onclick={() => seek(0)}>
			<svg viewBox="0 0 16 16" aria-hidden="true" class="stroke">
				<path d="M3.2 8a4.8 4.8 0 1 0 1.5-3.5" />
				<path d="M3 2.6v2.6h2.6" />
			</svg>
		</button>
		<ol class="chapters">
			{#each chapters as c, i (c.label)}
				{@const p = span(t, c.t, c.end)}
				<li style:flex-grow={c.end - c.t}>
					<button
						type="button"
						class={{ active: p > 0 && p < 1 }}
						aria-label="Chapter {i + 1}: {c.label}"
						onclick={() => seek(c.t)}
					>
						<span class="track"><span class="fill" style:transform="scaleX({p})"></span></span>
						<span class="label"><span class="num">{i + 1}</span>{c.label}</span>
					</button>
				</li>
			{/each}
		</ol>
	</div>
</div>

<style>
	.showcase {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 14px;
		width: 100%;
	}

	/* The recording is the whole app window, traffic lights included. */
	.frame {
		position: relative;
		width: 100%;
		max-width: 1200px;
		aspect-ratio: 16 / 10;
		overflow: hidden;
		border-radius: var(--radius-panel);
		background: #1e1e1e;
		box-shadow:
			0 0 0 1px rgba(255, 255, 255, 0.09),
			0 40px 120px -20px rgba(0, 0, 0, 0.8);
	}

	:global(:root[data-theme='light']) .frame {
		background: #f5f5f7;
		box-shadow:
			0 0 0 1px rgba(0, 0, 0, 0.08),
			0 40px 100px -24px rgba(0, 0, 0, 0.35);
	}

	.poster {
		position: absolute;
		inset: 0;
		background: center / cover no-repeat;
	}

	.poster.light,
	:global(:root[data-theme='light']) .poster.dark {
		display: none;
	}

	:global(:root[data-theme='light']) .poster.light {
		display: block;
	}

	video {
		position: relative;
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.controls {
		display: flex;
		align-items: flex-start;
		gap: 8px;
		width: 100%;
		max-width: 1200px;
	}

	.icon {
		display: flex;
		flex-shrink: 0;
		align-items: center;
		justify-content: center;
		width: 30px;
		height: 30px;
		border: 0;
		border-radius: var(--radius-control);
		background: color-mix(in srgb, var(--fg) 7%, transparent);
		color: var(--fg);
		cursor: pointer;
		transition: background 0.15s;
	}

	.icon:hover {
		background: color-mix(in srgb, var(--fg) 12%, transparent);
	}

	.controls svg {
		width: 14px;
		height: 14px;
		fill: currentColor;
	}

	.controls svg.stroke {
		fill: none;
		stroke: currentColor;
		stroke-width: 1.5;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.chapters {
		display: flex;
		flex: 1;
		gap: 4px;
		min-width: 0;
		margin: 0 0 0 8px;
		padding: 0;
		list-style: none;
	}

	.chapters li {
		flex-basis: 0;
		min-width: 0;
	}

	.chapters button {
		display: flex;
		flex-direction: column;
		gap: 8px;
		width: 100%;
		padding: 13px 0 0;
		border: 0;
		background: none;
		color: var(--muted);
		font: 12px var(--sans);
		text-align: left;
		cursor: pointer;
	}

	.track {
		display: block;
		height: 4px;
		overflow: hidden;
		border-radius: 2px;
		background: color-mix(in srgb, var(--fg) 12%, transparent);
	}

	.chapters .fill {
		display: block;
		height: 100%;
		background: var(--fg);
		transform-origin: 0 50%;
	}

	.label {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.num {
		margin-right: 6px;
		font-family: var(--mono);
		font-size: 11px;
	}

	.chapters button.active,
	.chapters button:hover {
		color: var(--fg);
	}

	@media (max-width: 640px) {
		.label {
			display: none;
		}
	}
</style>
