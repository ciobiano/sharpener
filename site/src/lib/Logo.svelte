<script lang="ts">
	import icon from '../../scripts/brand/icon-small.svg?url';

	let { size }: { size: number } = $props();
</script>

<img src={icon} width={size} height={size} alt="" />
