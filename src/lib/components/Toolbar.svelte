<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowRight01Icon, Delete02Icon, Tag01Icon, Radar01Icon, LeftToRightListBulletIcon, Menu01Icon, GridViewIcon, SidebarRight01Icon, ViewIcon } from '@hugeicons/core-free-icons';
	import { invoke } from '@tauri-apps/api/core';
	import { vs } from '../view.svelte';
	import { prefs } from '../prefs.svelte';
	import { inventory } from '../inventory.svelte';
	import { GROUP_LABEL } from '../format';
	import type { ViewMode } from '../types';

	let { onUninstall, onTag }: { onUninstall: () => void; onTag: (t: string | null) => void } = $props();

	const VIEW_LABEL: Record<string, string> = { all: 'All apps', unused: 'Unused', large: 'Large', recent: 'Recent', dev: 'Dev tools', keep: 'Keep', review: 'Review', remove: 'Remove' };
	const crumbs = $derived(vs.source ? ['Sources', GROUP_LABEL[vs.source]] : ['Views', VIEW_LABEL[vs.view]]);
	const modes: [ViewMode, string, typeof GridViewIcon][] = [
		['details', 'Details view', LeftToRightListBulletIcon],
		['compact', 'Compact view', Menu01Icon],
		['grid', 'Grid view', GridViewIcon]
	];
	let tagOpen = $state(false);
	const deepRunning = $derived(inventory.deep !== null && !['done', 'unavailable'].includes(inventory.deep.phase));
</script>

<div class="flex h-14 shrink-0 items-center gap-2 border-b border-border px-3">
	<div class="flex min-w-0 flex-1 items-center gap-1 rounded-pill bg-surface-muted px-4 py-2 text-body">
		{#each crumbs as c, i}
			{#if i > 0}<HugeiconsIcon icon={ArrowRight01Icon} size={14} class="text-ink-muted" />{/if}
			<span class="truncate" class:font-semibold={i === crumbs.length - 1} class:text-ink-muted={i < crumbs.length - 1}>{c}</span>
		{/each}
		{#if vs.search}
			<HugeiconsIcon icon={ArrowRight01Icon} size={14} class="text-ink-muted" />
			<span class="truncate font-semibold">"{vs.search}"</span>
		{/if}
	</div>

	<button class="act" disabled={vs.selection.size === 0} onclick={onUninstall}>
		<HugeiconsIcon icon={Delete02Icon} size={18} /> Uninstall
	</button>
	<div class="relative">
		<button class="act" disabled={vs.selection.size === 0} onclick={() => (tagOpen = !tagOpen)} aria-expanded={tagOpen}>
			<HugeiconsIcon icon={Tag01Icon} size={18} /> Tag
		</button>
		{#if tagOpen}
			<div class="glass-solid absolute right-0 top-12 z-20 flex w-40 flex-col rounded-tile p-1 shadow-lg" role="menu">
				{#each [['keep', 'Keep'], ['review', 'Review'], ['remove', 'Remove'], [null, 'Clear tag']] as [t, l]}
					<button class="rounded-tile px-3 py-2 text-left hover:bg-surface-muted" role="menuitem" onclick={() => { onTag(t); tagOpen = false; }}>{l}</button>
				{/each}
			</div>
		{/if}
	</div>
	<button class="act" disabled={deepRunning} onclick={() => invoke('deep_scan')} title="Real sizes, portable tools, accurate last-used (asks for admin once)">
		<HugeiconsIcon icon={Radar01Icon} size={18} /> {deepRunning ? 'Scanning…' : 'Deep scan'}
	</button>

	<div class="mx-1 h-6 w-px bg-border"></div>
	<div class="flex rounded-pill bg-surface-muted p-1" role="radiogroup" aria-label="View mode">
		{#each modes as [m, label, icon]}
			<button class="seg" class:on={prefs.mode === m} role="radio" aria-checked={prefs.mode === m} aria-label={label} onclick={() => prefs.setMode(m)}>
				<HugeiconsIcon {icon} size={16} />
			</button>
		{/each}
	</div>
	<button class="seg2" class:on={prefs.preview} aria-label="Toggle preview pane" aria-pressed={prefs.preview} onclick={() => prefs.setPreview(!prefs.preview)}>
		<HugeiconsIcon icon={prefs.preview ? SidebarRight01Icon : ViewIcon} size={18} />
	</button>
</div>

<style>
	.act {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		height: 44px;
		padding: 0 14px;
		border-radius: var(--radius-pill);
		font-weight: 500;
		white-space: nowrap;
	}
	.act:hover:not(:disabled) {
		background: var(--color-surface-muted);
	}
	.act:disabled {
		opacity: 0.4;
	}
	.seg {
		display: grid;
		place-items: center;
		width: 36px;
		height: 32px;
		border-radius: var(--radius-pill);
		color: var(--color-ink-muted);
	}
	.seg.on {
		background: var(--color-surface);
		color: var(--color-primary);
		box-shadow: 0 1px 2px rgb(0 0 0 / 0.12);
	}
	.seg2 {
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		border-radius: var(--radius-pill);
		color: var(--color-ink-muted);
	}
	.seg2.on {
		color: var(--color-primary);
	}
	.seg2:hover {
		background: var(--color-surface-muted);
	}
</style>
