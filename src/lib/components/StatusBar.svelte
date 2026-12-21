<script lang="ts">
	import { vs } from '../view.svelte';
	import { inventory } from '../inventory.svelte';
	import { bytes, sizeOf } from '../format';

	const selBytes = $derived.by(() => {
		inventory.version;
		return vs.selectedApps().reduce((s, a) => s + sizeOf(a), 0);
	});
	const deep = $derived(inventory.deep && !['done', 'unavailable'].includes(inventory.deep.phase) ? inventory.deep : null);
	const pct = $derived(deep && deep.total ? Math.round((deep.done / deep.total) * 100) : 0);
</script>

<footer class="num flex h-8 shrink-0 items-center gap-3 border-t border-border px-4 text-caption text-ink-muted">
	<span>{vs.rows.length.toLocaleString()} apps</span>
	{#if vs.selection.size}<span>· {vs.selection.size} selected · {bytes(selBytes)}</span>{/if}
	<span class="flex-1"></span>
	{#if inventory.elevation === 'declined'}<span class="text-warn">Admin declined: sizes estimated, last-used low confidence</span>{/if}
	{#if deep}
		<span>Deep scan {deep.phase} {pct}%</span>
		<span class="h-1 w-32 overflow-hidden rounded-pill bg-surface-sunken"><span class="block h-full bg-primary transition-all" style:width="{pct}%"></span></span>
	{:else if Object.values(inventory.tiers).some((t) => t.state === 'running')}
		<span>Scanning…</span>
	{/if}
</footer>
