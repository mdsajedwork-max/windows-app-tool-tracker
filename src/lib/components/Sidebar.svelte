<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		PackageIcon, Clock01Icon, HardDriveIcon, Rocket01Icon, SourceCodeIcon, Bookmark01Icon, StarIcon, Delete02Icon,
		ComputerIcon, AppStoreIcon, Layers01Icon, CommandLineIcon, ComputerTerminal01Icon, Folder01Icon, CloudIcon,
		PlusSignIcon, Cancel01Icon, Settings02Icon, FilterIcon, Download04Icon, Building03Icon, BrushCleaningIcon, FileExportIcon, FileImportIcon, Home01Icon, PinIcon, LaptopIcon
	} from '@hugeicons/core-free-icons';
	import { vs, hiddenInBasic } from '../view.svelte';
	import { installers } from '../installers.svelte';
	import { policy } from '../policy.svelte';
	import { junk } from '../junk.svelte';
	import { backup } from '../backup.svelte';
	import RestoreDialog from './RestoreDialog.svelte';

	let picker: HTMLInputElement;
	import { inventory } from '../inventory.svelte';
	import { prefs } from '../prefs.svelte';
	import { bytes, GROUP_LABEL } from '../format';
	import type { SourceGroup, View } from '../types';

	let { onSettings }: { onSettings: () => void } = $props();

	const vc = (v: View) => () => vs.counts.views[v] ?? 0;
	const tiles: [View, string, typeof PackageIcon, () => number | string][] = [
		['unused', 'Unused', Clock01Icon, vc('unused')],
		['large', 'Large', HardDriveIcon, vc('large')],
		['recent', 'Recent', Rocket01Icon, vc('recent')],
		['dev', 'Dev tools', SourceCodeIcon, vc('dev')],
		['installers', 'Installers', Download04Icon, () => (installers.loaded ? installers.shown.length : '')],
		['cleaner', 'Cleaner', BrushCleaningIcon, () => (junk.scanned ? junk.shown.length : '')]
	];
	const tags: [View, string, typeof PackageIcon][] = [
		['keep', 'Keep', StarIcon],
		['review', 'Review', Bookmark01Icon],
		['remove', 'Remove', Delete02Icon]
	];
	const groups: [SourceGroup, typeof PackageIcon][] = [
		['desktop', ComputerIcon],
		['store', AppStoreIcon],
		['pkgmgr', Layers01Icon],
		['dev', CommandLineIcon],
		['vscode', SourceCodeIcon],
		['wsl', ComputerTerminal01Icon],
		['portable', Folder01Icon]
	];
	const maxBytes = $derived(Math.max(1, ...Object.values(vs.counts.groups).map((g) => g.bytes)));

	let naming = $state(false);
	let newName = $state('');
	function save() {
		if (newName.trim()) prefs.addSaved({ name: newName.trim(), view: vs.view, source: vs.source, search: vs.search });
		naming = false;
		newName = '';
	}
</script>

<nav class="flex w-sidebar shrink-0 flex-col overflow-y-auto px-3 pb-3 pt-2" aria-label="Sidebar">
	<button class="item" class:active={vs.view === 'all' && !vs.source} onclick={() => vs.go('all', null)}>
		<HugeiconsIcon icon={Home01Icon} size={18} class="text-primary" />
		<span class="flex-1 truncate">All apps</span>
		<span class="num text-caption text-ink-muted">{vs.counts.views.all ?? 0}</span>
	</button>

	<h2 class="sec"><HugeiconsIcon icon={PinIcon} size={16} /> Favorites</h2>
	<div class="grid grid-cols-3 gap-1">
		{#each tiles as [v, label, icon, count]}
			<button class="tile" class:active={vs.view === v && !vs.source} title="{label} · {count()}" onclick={() => vs.go(v, null)}>
				<HugeiconsIcon {icon} size={22} class="text-primary" />
				<span class="w-full truncate">{label}</span>
			</button>
		{/each}
	</div>

	{#each tags as [v, label, icon]}
		{#if (vs.counts.views[v] ?? 0) > 0 || vs.view === v}
			<button class="item" class:active={vs.view === v && !vs.source} onclick={() => vs.go(v, null)}>
				<HugeiconsIcon {icon} size={18} />
				<span class="flex-1 truncate">{label}</span>
				<span class="num text-caption text-ink-muted">{vs.counts.views[v] ?? 0}</span>
			</button>
		{/if}
	{/each}

	<div class="divider"></div>
	<h2 class="sec"><HugeiconsIcon icon={LaptopIcon} size={16} /> Sources</h2>
	{#each groups as [g, icon]}
		{@const c = vs.counts.groups[g]}
		{#if c}
			<button class="item !items-start !py-2" class:active={vs.source === g} onclick={() => vs.go('all', g)}>
				<HugeiconsIcon {icon} size={18} class="mt-0.5 text-ink-muted" />
				<span class="flex min-w-0 flex-1 flex-col gap-1">
					<span class="flex items-center gap-2">
						<span class="flex-1 truncate">{GROUP_LABEL[g]}</span>
						<span class="num shrink-0 whitespace-nowrap text-caption text-ink-muted">{c.bytes ? bytes(c.bytes) : c.n}</span>
					</span>
					{#if c.bytes}
						<span class="h-0.5 overflow-hidden rounded-pill bg-surface-sunken">
							<span class="block h-full rounded-pill bg-primary" style:width="{(c.bytes / maxBytes) * 100}%"></span>
						</span>
					{/if}
				</span>
			</button>
		{/if}
	{/each}

	<div class="divider"></div>
	<h2 class="sec"><HugeiconsIcon icon={CloudIcon} size={16} /> <span class="flex-1">Sync</span><span class="text-caption font-normal">soon</span></h2>

	<div class="divider"></div>
	<h2 class="sec">
		<HugeiconsIcon icon={FilterIcon} size={16} /> <span class="flex-1">Saved filters</span>
		<button class="grid size-7 place-items-center rounded-tile hover:bg-surface-muted" aria-label="Save current filter" onclick={() => (naming = true)}>
			<HugeiconsIcon icon={PlusSignIcon} size={14} />
		</button>
	</h2>
	{#if naming}
		<!-- svelte-ignore a11y_autofocus -->
		<input
			class="mb-1 rounded-tile border border-border bg-surface px-3 py-2 text-body outline-none"
			placeholder="Filter name"
			bind:value={newName}
			autofocus
			onkeydown={(e) => (e.key === 'Enter' ? save() : e.key === 'Escape' && (naming = false))}
			onblur={save}
		/>
	{/if}
	{#each prefs.saved as f (f.name)}
		<div class="item group">
			<HugeiconsIcon icon={Folder01Icon} size={18} class="text-warn" />
			<button class="flex-1 truncate text-left" onclick={() => { vs.go(f.view, f.source); vs.search = f.search; }}>{f.name}</button>
			<button class="opacity-0 group-hover:opacity-100 focus:opacity-100" aria-label="Delete saved filter {f.name}" onclick={() => prefs.removeSaved(f.name)}>
				<HugeiconsIcon icon={Cancel01Icon} size={14} />
			</button>
		</div>
	{/each}

	<div class="flex-1"></div>
	<div class="divider"></div>
	<button class="item mt-2" disabled={backup.exporting} onclick={() => backup.exportApps()} title="Save your app list to a file for a new Windows">
		<HugeiconsIcon icon={FileExportIcon} size={18} />
		<span class="flex-1 truncate">{backup.exporting ? 'Exporting…' : 'Export app list'}</span>
	</button>
	<button class="item" onclick={() => picker.click()} title="Reinstall apps from an exported file">
		<HugeiconsIcon icon={FileImportIcon} size={18} />
		<span class="flex-1 truncate">Import and restore</span>
	</button>
	<input
		bind:this={picker}
		type="file"
		accept=".json,application/json"
		class="hidden"
		onchange={(e) => {
			const f = e.currentTarget.files?.[0];
			if (f) backup.open(f);
			e.currentTarget.value = '';
		}}
	/>
	{#if backup.exported || backup.error}
		<p class="mx-3 mt-1 break-words text-caption {backup.error ? 'text-alert' : 'text-ink-muted'}">
			{backup.error ?? `Saved to ${backup.exported}`}
			<button class="ml-1 text-primary" onclick={() => { backup.exported = null; backup.error = null; }}>OK</button>
		</p>
	{/if}
	<button class="item mt-2" onclick={onSettings}>
		<HugeiconsIcon icon={Settings02Icon} size={18} />
		<span>Settings</span>
	</button>
</nav>

{#if backup.step !== 'closed'}<RestoreDialog />{/if}

<style>
	.sec {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 14px 12px 6px;
		font-size: var(--text-body);
		font-weight: 600;
		color: var(--color-ink);
	}
	.tile {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 4px;
		min-height: 60px;
		padding: 8px 4px;
		border-radius: var(--radius-tile);
		font-size: var(--text-caption);
		color: var(--color-ink-muted);
	}
	.tile:hover {
		background: var(--color-surface-muted);
	}
	.tile.active {
		background: var(--color-pane);
		box-shadow: inset 0 0 0 1px var(--color-border);
		color: var(--color-ink);
	}
	.item {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 40px;
		padding: 0 12px;
		border-radius: var(--radius-tile);
		font-size: var(--text-body);
		font-weight: 500;
		color: var(--color-ink);
		text-align: left;
	}
	button.item:hover {
		background: var(--color-surface-muted);
	}
	.item.active {
		background: var(--color-pane);
		box-shadow: inset 0 0 0 1px var(--color-border);
		color: var(--color-primary);
	}
	.divider {
		height: 1px;
		margin: 10px 12px 0;
		background: var(--color-border);
	}
</style>
