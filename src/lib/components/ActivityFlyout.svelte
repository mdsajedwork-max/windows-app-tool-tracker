<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Tick02Icon, Alert02Icon, Loading03Icon, Clock01Icon, Cancel01Icon } from '@hugeicons/core-free-icons';
	import { invoke } from '@tauri-apps/api/core';
	import { inventory } from '../inventory.svelte';
	import { vs } from '../view.svelte';

	let { onClose, onHistory }: { onClose: () => void; onHistory: () => void } = $props();
	const TIER = ['', 'Installed programs', 'Store, WSL & shortcuts', 'Dev tools', 'Deep scan'];
	const queueActive = $derived(inventory.queue.some((q) => ['waiting', 'running', 'input'].includes(q.state)));
	const stateText: Record<string, string> = { waiting: 'Waiting', running: 'Running', input: 'Needs your input', done: 'Done', failed: 'Failed', skipped: 'Skipped' };
	const stateColor: Record<string, string> = { input: 'text-warn', done: 'text-primary', failed: 'text-alert', skipped: 'text-ink-muted' };
	const leftoverApps = $derived(Object.values(inventory.leftovers));
</script>

<div class="glass-solid absolute right-3 top-titlebar z-30 flex max-h-flyout w-96 flex-col overflow-y-auto rounded-tile p-4 shadow-xl" role="dialog" aria-label="Activity">
	<div class="mb-2 flex items-center justify-between">
		<h2 class="text-section font-semibold">Activity</h2>
		<button class="grid size-11 place-items-center rounded-pill hover:bg-surface-muted" aria-label="Close" onclick={onClose}><HugeiconsIcon icon={Cancel01Icon} size={16} /></button>
	</div>

	<h3 class="h">Scan</h3>
	{#each [1, 2, 3] as t}
		{@const s = inventory.tiers[t]}
		<div class="flex items-center gap-2 py-1">
			{#if !s}<HugeiconsIcon icon={Clock01Icon} size={16} class="text-ink-muted" />
			{:else if s.state === 'running'}<span class="animate-spin"><HugeiconsIcon icon={Loading03Icon} size={16} /></span>
			{:else if s.state === 'done'}<HugeiconsIcon icon={Tick02Icon} size={16} class="text-primary" />
			{:else}<HugeiconsIcon icon={Alert02Icon} size={16} class="text-warn" />{/if}
			<span class="flex-1">{TIER[t]}</span>
			{#if s?.state === 'done'}<span class="num text-caption text-ink-muted">{s.count} · {s.ms} ms</span>{/if}
		</div>
	{/each}
	<div class="flex items-center gap-2 py-1">
		{#if inventory.deep && !['done', 'unavailable'].includes(inventory.deep.phase)}
			<span class="animate-spin"><HugeiconsIcon icon={Loading03Icon} size={16} /></span>
			<span class="flex-1">Deep scan {inventory.deep.phase}</span>
			<span class="num text-caption text-ink-muted">{inventory.deep.total ? Math.round((inventory.deep.done / inventory.deep.total) * 100) : 0}%</span>
		{:else if inventory.deep?.phase === 'done'}
			<HugeiconsIcon icon={Tick02Icon} size={16} class="text-primary" /><span class="flex-1">Deep scan</span>
			{#if inventory.tiers[4]}<span class="num text-caption text-ink-muted">{(inventory.tiers[4].ms / 1000).toFixed(1)} s</span>{/if}
		{:else}
			<HugeiconsIcon icon={Clock01Icon} size={16} class="text-ink-muted" /><span class="flex-1 text-ink-muted">Deep scan {inventory.elevation === 'declined' ? '(admin declined: reduced depth)' : 'not run'}</span>
		{/if}
	</div>

	{#if inventory.errors.length}
		<h3 class="h">Problems</h3>
		{#each inventory.errors.slice(-8) as e}
			<p class="py-1 text-caption"><span class="font-semibold">{e.source}</span> <span class="text-ink-muted">{e.msg}</span></p>
		{/each}
	{/if}

	{#if inventory.queue.length}
		<h3 class="h flex items-center justify-between">
			Uninstall queue
			{#if queueActive}
				<button class="text-caption font-semibold normal-case text-alert" onclick={() => invoke('uninstall_cancel')}>Cancel the rest</button>
			{:else}
				<button class="text-caption font-semibold normal-case text-primary" onclick={() => inventory.clearFinishedQueue()}>Clear</button>
			{/if}
		</h3>
		{#each inventory.queue as q (q.id)}
			<button class="flex w-full items-center gap-2 rounded-tile py-1 text-left hover:bg-surface-muted" onclick={() => (vs.focused = q.id)}>
				<span class="flex-1 truncate">{q.name}</span>
				<span class="text-caption font-semibold {stateColor[q.state] ?? ''}">{stateText[q.state] ?? q.state}{q.msg ? ` · ${q.msg}` : ''}</span>
			</button>
		{/each}
	{/if}

	{#if leftoverApps.length}
		<h3 class="h">Leftovers found</h3>
		{#each leftoverApps as l (l.app.id)}
			<button class="flex w-full justify-between rounded-tile py-1 text-left hover:bg-surface-muted" onclick={() => (vs.focused = l.app.id)}>
				<span class="truncate">{l.app.name}</span><span class="text-caption text-ink-muted">{l.folders.length} folder(s)</span>
			</button>
		{/each}
	{/if}

	<button class="btn-secondary mt-3" onclick={onHistory}>Uninstall history</button>
</div>

<style>
	.h {
		margin-top: 12px;
		padding-bottom: 4px;
		font-size: var(--text-caption);
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--color-ink-muted);
	}
</style>
