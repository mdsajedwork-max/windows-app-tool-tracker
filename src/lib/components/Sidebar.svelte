<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		PackageIcon, Clock01Icon, HardDriveIcon, Rocket01Icon, SourceCodeIcon, Bookmark01Icon, StarIcon, Delete02Icon,
		ComputerIcon, AppStoreIcon, Layers01Icon, CommandLineIcon, ComputerTerminal01Icon, Folder01Icon, CloudIcon,
		PlusSignIcon, Cancel01Icon, Settings02Icon, FilterIcon, Download04Icon, Building03Icon, BrushCleaningIcon
	} from '@hugeicons/core-free-icons';
	import { vs, hiddenInBasic } from '../view.svelte';
	import { installers } from '../installers.svelte';
	import { policy } from '../policy.svelte';
	import { junk } from '../junk.svelte';
	import { inventory } from '../inventory.svelte';
	import Dialog from './Dialog.svelte';

	let askPro = $state(false);
	const hidden = $derived.by(() => {
		inventory.version;
		return hiddenInBasic();
	});
	import { prefs } from '../prefs.svelte';
	import { bytes, GROUP_LABEL } from '../format';
	import type { SourceGroup, View } from '../types';

	let { onSettings }: { onSettings: () => void } = $props();

	const views: [View, string, typeof PackageIcon][] = [
		['all', 'All apps', PackageIcon],
		['unused', 'Unused', Clock01Icon],
		['large', 'Large', HardDriveIcon],
		['recent', 'Recent', Rocket01Icon],
		['dev', 'Dev tools', SourceCodeIcon]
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

<nav class="flex w-sidebar shrink-0 flex-col overflow-y-auto px-3 pb-3" aria-label="Sidebar">
	<h2 class="sec">Views</h2>
	{#each views as [v, label, icon]}
		<button class="item" class:active={vs.view === v && !vs.source} onclick={() => vs.go(v, null)}>
			<HugeiconsIcon {icon} size={18} />
			<span class="flex-1 truncate">{label}</span>
			<span class="num text-caption text-ink-muted">{vs.counts.views[v] ?? 0}</span>
		</button>
	{/each}
	<button class="item" class:active={vs.view === 'installers'} onclick={() => vs.go('installers', null)}>
		<HugeiconsIcon icon={Download04Icon} size={18} />
		<span class="flex-1 truncate">Installers</span>
		<span class="num text-caption text-ink-muted">{installers.loaded ? installers.shown.length : ''}</span>
	</button>
	<button class="item" class:active={vs.view === 'cleaner'} onclick={() => vs.go('cleaner', null)}>
		<HugeiconsIcon icon={BrushCleaningIcon} size={18} />
		<span class="flex-1 truncate">Cleaner</span>
		<span class="num text-caption text-ink-muted">{junk.scanned ? junk.shown.length : ''}</span>
	</button>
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
	<h2 class="sec">Sources</h2>
	{#each groups as [g, icon]}
		{@const c = vs.counts.groups[g]}
		{#if c}
			<button class="item flex-col !items-stretch !gap-1 !py-2" class:active={vs.source === g} onclick={() => vs.go('all', g)}>
				<span class="flex items-center gap-3">
					<HugeiconsIcon {icon} size={18} />
					<span class="flex-1 truncate text-left">{GROUP_LABEL[g]}</span>
					<span class="num text-caption text-ink-muted">{c.n}</span>
				</span>
				<span class="ml-8 flex items-center gap-2">
					<span class="h-1 flex-1 overflow-hidden rounded-pill bg-surface-sunken">
						<span class="block h-full rounded-pill bg-primary" style:width="{(c.bytes / maxBytes) * 100}%"></span>
					</span>
					<span class="num w-14 text-right text-caption text-ink-muted">{bytes(c.bytes)}</span>
				</span>
			</button>
		{/if}
	{/each}

	<div class="divider"></div>
	<h2 class="sec">Sync</h2>
	<div class="item cursor-default text-ink-muted">
		<HugeiconsIcon icon={CloudIcon} size={18} />
		<span class="flex-1">Firebase sync</span>
		<span class="text-caption">soon</span>
	</div>

	<div class="divider"></div>
	<h2 class="sec flex items-center justify-between">
		Saved filters
		<button class="grid size-7 place-items-center rounded-tile hover:bg-surface-muted" aria-label="Save current filter" onclick={() => (naming = true)}>
			<HugeiconsIcon icon={PlusSignIcon} size={14} />
		</button>
	</h2>
	{#if naming}
		<!-- svelte-ignore a11y_autofocus -->
		<input
			class="mx-2 mb-1 rounded-tile border border-border bg-surface px-3 py-2 text-body outline-none"
			placeholder="Filter name"
			bind:value={newName}
			autofocus
			onkeydown={(e) => (e.key === 'Enter' ? save() : e.key === 'Escape' && (naming = false))}
			onblur={save}
		/>
	{/if}
	{#each prefs.saved as f (f.name)}
		<div class="item group">
			<HugeiconsIcon icon={FilterIcon} size={18} />
			<button class="flex-1 truncate text-left" onclick={() => { vs.go(f.view, f.source); vs.search = f.search; }}>{f.name}</button>
			<button class="opacity-0 group-hover:opacity-100 focus:opacity-100" aria-label="Delete saved filter {f.name}" onclick={() => prefs.removeSaved(f.name)}>
				<HugeiconsIcon icon={Cancel01Icon} size={14} />
			</button>
		</div>
	{/each}

	<div class="flex-1"></div>
	<div class="divider"></div>
	<h2 class="sec">Mode</h2>
	<div class="mx-2 flex rounded-pill bg-surface-muted p-1" role="radiogroup" aria-label="Mode">
		<button class="seg" class:on={!policy.pro} role="radio" aria-checked={!policy.pro} onclick={() => policy.setPro(false)}>Basic</button>
		<button class="seg" class:on={policy.pro} role="radio" aria-checked={policy.pro} onclick={() => !policy.pro && (askPro = true)}>Pro</button>
	</div>
	<p class="mx-3 mt-2 text-caption text-ink-muted">
		{#if policy.pro}Everything shown. Protected items can be unlocked.{:else}Only safe-to-remove items. {hidden} system and company item{hidden === 1 ? '' : 's'} hidden.{/if}
	</p>
	{#if policy.managedDevice}
		<p class="mx-3 mt-1 flex items-center gap-2 text-caption text-ink-muted" title="Apps your organization requires stay locked in every mode">
			<HugeiconsIcon icon={Building03Icon} size={14} /> Managed by {policy.org ?? 'your organization'}
		</p>
	{/if}
	<button class="item mt-2" onclick={onSettings}>
		<HugeiconsIcon icon={Settings02Icon} size={18} />
		<span>Settings</span>
	</button>
</nav>

{#if askPro}
	<Dialog title="Switch to Pro mode?" onClose={() => (askPro = false)}>
		<p>Pro shows everything: system components, runtimes, drivers and installer caches. You can unlock and remove them, which can break Windows or other apps.</p>
		<p class="text-ink-muted">Apps your organization requires stay locked in Pro too.</p>
		<div class="flex justify-end gap-2">
			<button class="btn-secondary" onclick={() => (askPro = false)}>Stay in Basic</button>
			<button class="btn-primary" onclick={() => { policy.setPro(true); askPro = false; }}>Switch to Pro</button>
		</div>
	</Dialog>
{/if}

<style>
	.seg {
		flex: 1;
		min-height: 36px;
		border-radius: var(--radius-pill);
		font-weight: 500;
		color: var(--color-ink-muted);
	}
	.seg.on {
		background: var(--color-surface);
		color: var(--color-primary);
		box-shadow: 0 1px 2px rgb(0 0 0 / 0.12);
	}
	.sec {
		padding: 14px 12px 6px;
		font-size: var(--text-caption);
		font-weight: 600;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		color: var(--color-ink-muted);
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
