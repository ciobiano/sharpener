<script lang="ts">
	/**
	 * The Cut mark, cropped to its tile: scripts/brand/icon.svg, with icon-small.svg's simpler
	 * drawing below 48 px. The dark theme uses icon-dark.svg's colors. A click slides the two
	 * pieces apart along the blade; the drawing at rest is always the finished logo.
	 */
	import { reducedMotion } from './motion.svelte.js';

	let { size }: { size: number } = $props();
	const id = $props.id();

	const small = $derived(size < 48);
	// How far each piece sits from the cut, in the mark's 512-unit grid. icon-small.svg doubles it.
	const gap = $derived(small ? [6.55, 28.09] : [3.28, 14.04]);

	const LEFT = 'M304 128H152A56 56 0 0 0 96 184V328A56 56 0 0 0 152 384H208Z';
	const RIGHT = 'M304 128H360A56 56 0 0 1 416 184V328A56 56 0 0 1 360 384H208Z';

	function slice(svg: SVGSVGElement) {
		const play = () => {
			if (reducedMotion.current) return;
			const [dx, dy] = gap;
			svg.querySelectorAll<SVGPathElement>('path[data-piece]').forEach((piece, i) => {
				const s = i === 0 ? -1 : 1;
				piece.animate(
					[{ transform: 'translate(0px, 0px)' }, { transform: `translate(${s * dx}px, ${s * dy}px)` }],
					{ duration: 380, easing: 'cubic-bezier(0.77, 0, 0.175, 1)' }
				);
			});
		};
		svg.addEventListener('click', play);
		return () => svg.removeEventListener('click', play);
	}
</script>

<svg
	width={size}
	height={size}
	viewBox={small ? '49 49 414 414' : '50 50 412 412'}
	aria-hidden="true"
	{@attach slice}
>
	<defs>
		<linearGradient id="{id}-face" x1="0" y1="0" x2="0" y2="1">
			<stop offset="0" class="face-top" />
			<stop offset="1" class="face-bottom" />
		</linearGradient>
		{#if !small}
			<pattern id="{id}-dots" width="32" height="32" patternUnits="userSpaceOnUse" x="8" y="8">
				<circle cx="16" cy="16" r="3" class="dot" />
			</pattern>
		{/if}
	</defs>
	<rect x="50" y="50" width="412" height="412" rx="93" fill="url(#{id}-face)" />
	{#if !small}
		<rect x="50" y="50" width="412" height="412" rx="93" fill="url(#{id}-dots)" />
	{/if}
	<rect x="50.5" y="50.5" width="411" height="411" rx="92.5" fill="none" class="edge" />
	<g transform="translate(50 50) scale(0.8046875)">
		<path data-piece class="ink" transform="translate({-gap[0]} {-gap[1]})" d={LEFT} />
		<path data-piece class="blue" transform="translate({gap[0]} {gap[1]})" d={RIGHT} />
	</g>
</svg>

<style>
	/* icon-dark.svg; the page is dark unless the visitor picks light. */
	.face-top {
		stop-color: #383838;
	}
	.face-bottom {
		stop-color: #242424;
	}
	.dot {
		fill: #444;
	}
	.edge {
		stroke: #fff;
		stroke-opacity: 0.08;
	}
	.ink {
		fill: #e6e6e6;
	}
	.blue {
		fill: #2b7fff;
	}

	/* icon.svg and icon-small.svg. */
	:global(:root[data-theme='light']) .face-top {
		stop-color: #fff;
	}
	:global(:root[data-theme='light']) .face-bottom {
		stop-color: #e9e9ef;
	}
	:global(:root[data-theme='light']) .dot {
		fill: #cfcfd8;
	}
	:global(:root[data-theme='light']) .edge {
		stroke: #000;
	}
	:global(:root[data-theme='light']) .ink {
		fill: #1d1d1f;
	}
	:global(:root[data-theme='light']) .blue {
		fill: #1447e6;
	}
</style>
