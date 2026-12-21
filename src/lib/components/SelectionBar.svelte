<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Delete02Icon, Tag01Icon, Cancel01Icon } from '@hugeicons/core-free-icons';
	import { vs } from '../view.svelte';
	import { inventory } from '../inventory.svelte';
	import { bytes, sizeOf } from '../format';

	let { onUninstall, onTag }: { onUninstall: () => void; onTag: (t: string | null) => void } = $props();
	const total = $derived.by(() => {
		inventory.version;
		return vs.selectedApps().reduce((s, a) => s + sizeOf(a), 0);
	});
	let tagOpen = $state(false);
</script>

{#if vs.selection.size > 0}
	<div class="glass absolute bottom-6 left-1/2 z-10 flex -translate-x-1/2 items-center gap-1 rounded-pill p-1 pl-5 text-ink" role="toolbar" aria-label="Selection">
		<span class="num whitespace-nowrap font-semibold">{vs.selection.size} selected</span>
		<span class="num whitespace-nowrap pr-2 text-ink-muted">· {bytes(total)}</span>
		<div class="relative">
			<button class="pill" onclick={() => (tagOpen = !tagOpen)} aria-expanded={tagOpen}><HugeiconsIcon icon={Tag01Icon} size={18} /> Tag</button>
			{#if tagOpen}
				<div class="glass-solid absolute bottom-14 left-0 flex w-36 flex-col rounded-tile p-1" role="menu">
					{#each [['keep', 'Keep'], ['review', 'Review'], ['remove', 'Remove'], [null, 'Clear tag']] as [t, l]}
						<button class="rounded-tile px-3 py-2 text-left hover:bg-surface-muted" role="menuitem" onclick={() => { onTag(t); tagOpen = false; }}>{l}</button>
					{/each}
				</div>
			{/if}
		</div>
		<button class="pill bg-primary text-primary-ink" onclick={onUninstall}><HugeiconsIcon icon={Delete02Icon} size={18} /> Uninstall</button>
		<button class="grid size-11 place-items-center rounded-pill hover:bg-surface-muted" aria-label="Clear selection" onclick={() => vs.selection.clear()}><HugeiconsIcon icon={Cancel01Icon} size={16} /></button>
	</div>
{/if}

<style>
	.pill {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		height: 44px;
		padding: 0 18px;
		border-radius: var(--radius-pill);
		font-weight: 600;
	}
	.pill:not(.bg-primary):hover {
		background: var(--color-surface-muted);
	}
</style>
