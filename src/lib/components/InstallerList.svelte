<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowDown01Icon, ArrowUp01Icon, Delete02Icon, FolderOpenIcon, Refresh01Icon, Download04Icon } from '@hugeicons/core-free-icons';
	import { invoke } from '@tauri-apps/api/core';
	import { SvelteSet } from 'svelte/reactivity';
	import Dialog from './Dialog.svelte';
	import { installers } from '../installers.svelte';
	import { vs } from '../view.svelte';
	import { bytes, date } from '../format';
	import type { Advice, Installer, InstallStatus } from '../types';

	type Key = 'status' | 'advice' | 'name' | 'version' | 'size' | 'modified' | 'path';
	const LABEL: Record<InstallStatus, string> = { installed: 'Installed', other: 'Other version', none: 'Not installed' };
	const COLOR: Record<InstallStatus, string> = { installed: 'text-primary', other: 'text-accent', none: 'text-ink-muted' };
	const ADVICE: Record<Advice, [string, string]> = {
		keep: ['Keep', 'text-primary'],
		delete: ['Delete', 'text-alert'],
		review: ['Review', 'text-accent'],
		system: ['System', 'text-ink-muted'],
		company: ['Company', 'text-protected']
	};
	const ORDER: Record<Advice, number> = { delete: 0, review: 1, keep: 2, system: 3, company: 4 };

	let filter = $state<InstallStatus | null>(null);
	let onlySuggested = $state(false);
	let dropped = new SvelteSet<string>();
	const suggested = $derived(installers.shown.filter((x) => x.advice === 'delete'));
	const total = (l: Installer[]) => l.reduce((s, x) => s + x.size, 0);
	let sort = $state<Key>('name');
	let desc = $state(false);
	let selected = new SvelteSet<string>();
	let anchor: string | null = null;
	let confirming = $state(false);
	let failed = $state<string[]>([]);

	$effect(() => {
		// Fresh tags against the current inventory at once, then walk the drives.
		installers.load().then(() => installers.load(true));
	});

	const folder = (p: string) => p.slice(0, p.lastIndexOf('\\'));
	const counts = $derived.by(() => {
		const c = { installed: 0, other: 0, none: 0 };
		for (const x of installers.shown) c[x.status]++;
		return c;
	});
	const rows = $derived.by(() => {
		const q = vs.search.trim().toLowerCase();
		const out = installers.shown.filter(
			(x) => (!filter || x.status === filter) && (!onlySuggested || x.advice === 'delete') && (!q || x.name.toLowerCase().includes(q) || x.path.toLowerCase().includes(q) || (x.publisher ?? '').toLowerCase().includes(q))
		);
		const s = desc ? -1 : 1;
		const by: Record<Key, (a: Installer, b: Installer) => number> = {
			status: (a, b) => a.status.localeCompare(b.status),
			advice: (a, b) => ORDER[a.advice] - ORDER[b.advice],
			name: (a, b) => a.name.localeCompare(b.name),
			version: (a, b) => (a.version ?? '').localeCompare(b.version ?? '', undefined, { numeric: true }),
			size: (a, b) => a.size - b.size,
			modified: (a, b) => a.modified - b.modified,
			path: (a, b) => a.path.localeCompare(b.path)
		};
		return out.sort((a, b) => s * by[sort](a, b) || a.name.localeCompare(b.name));
	});
	const locked = $derived(new Set(installers.shown.filter((x) => x.advice === 'company').map((x) => x.path)));
	const picked = $derived(rows.filter((x) => selected.has(x.path)));

	function setSort(k: Key) {
		if (sort === k) desc = !desc;
		else {
			sort = k;
			desc = k === 'size' || k === 'modified';
		}
	}
	function click(path: string, e: MouseEvent) {
		if (e.shiftKey && anchor) {
			const ids = rows.map((r) => r.path);
			const [i, j] = [ids.indexOf(anchor), ids.indexOf(path)].sort((x, y) => x - y);
			if (!e.ctrlKey) selected.clear();
			if (i >= 0) for (const p of ids.slice(i, j + 1)) if (!locked.has(p)) selected.add(p);
			return;
		}
		if (!e.ctrlKey) selected.clear();
		if (locked.has(path)) return; // company-managed: never selectable
		if (selected.has(path)) selected.delete(path);
		else selected.add(path);
		anchor = path;
	}
	async function recycle() {
		const paths = picked.filter((x) => !dropped.has(x.path)).map((x) => x.path);
		confirming = false;
		failed = await installers.recycle(paths);
		selected.clear();
	}
	function confirm() {
		dropped.clear();
		confirming = true;
	}
	function selectSuggested() {
		filter = null;
		selected.clear();
		for (const x of suggested) selected.add(x.path);
	}

	const cols: [Key, string, string][] = [
		['status', 'Status', 'w-32 shrink-0'],
		['advice', 'Advice', 'w-64 shrink-0 @max-3xl:w-20'],
		['name', 'Name', 'min-w-40 flex-3'],
		['version', 'Version', 'w-36 shrink-0'],
		['size', 'Size', 'w-24 shrink-0 justify-end'],
		['modified', 'Date', 'w-28 shrink-0 @max-3xl:hidden'],
		['path', 'Location', 'flex-3 @max-2xl:hidden']
	];
</script>

<div class="@container flex min-h-0 flex-1 flex-col">
	<div class="flex h-14 shrink-0 items-center gap-2 border-b border-border px-3">
		<div class="flex rounded-pill bg-surface-muted p-1" role="radiogroup" aria-label="Filter by status">
			{#each [[null, 'All', installers.shown.length], ['installed', 'Installed', counts.installed], ['other', 'Other version', counts.other], ['none', 'Not installed', counts.none]] as [f, label, n]}
				<button class="chip" class:on={filter === f} role="radio" aria-checked={filter === f} onclick={() => { filter = f as InstallStatus | null; selected.clear(); }}>
					{label} <span class="num text-caption text-ink-muted">{n}</span>
				</button>
			{/each}
		</div>
		<div class="flex-1"></div>
		{#if picked.length}<span class="text-caption text-ink-muted">{picked.length} selected · {bytes(picked.reduce((s, x) => s + x.size, 0))}</span>{/if}
		<button class="act" disabled={picked.length !== 1} onclick={() => invoke('reveal', { path: picked[0].path })}>
			<HugeiconsIcon icon={FolderOpenIcon} size={18} /> Show in folder
		</button>
		<button class="act" disabled={picked.length === 0} onclick={confirm}>
			<HugeiconsIcon icon={Delete02Icon} size={18} /> Recycle
		</button>
		<button class="act" disabled={installers.scanning} onclick={() => installers.load(true)} title="Search all drives again">
			<span class:spin={installers.scanning}><HugeiconsIcon icon={Refresh01Icon} size={18} /></span>
			{installers.scanning ? 'Scanning…' : 'Rescan'}
		</button>
	</div>

	{#if suggested.length}
		<div class="flex flex-wrap items-center gap-3 border-b border-border bg-surface-muted px-4 py-2">
			<span class="flex-1 text-body">
				<span class="font-semibold">Cleanup helper:</span>
				{suggested.length} older or duplicate setup{suggested.length === 1 ? '' : 's'} can go · <span class="num font-semibold">{bytes(total(suggested))}</span>
				<span class="text-caption text-ink-muted"> · keeps the newest setup of each app and everything Windows uses</span>
			</span>
			<button class="chip" class:on={onlySuggested} aria-pressed={onlySuggested} onclick={() => (onlySuggested = !onlySuggested)}>Show only these</button>
			<button class="btn-primary" onclick={selectSuggested}>Select suggested</button>
		</div>
	{/if}

	{#if failed.length}
		<div class="flex items-center gap-3 border-b border-border bg-surface-muted px-4 py-2 text-caption">
			<span class="flex-1 text-alert">{failed.length} file{failed.length === 1 ? '' : 's'} could not be moved (in use or needs admin).</span>
			<button class="text-primary" onclick={() => (failed = [])}>Dismiss</button>
		</div>
	{/if}

	<div class="flex h-9 shrink-0 items-center gap-3 border-b border-border px-4 text-caption font-semibold text-ink-muted" role="row">
		{#each cols as [k, label, cls]}
			<button class="flex items-center gap-1 hover:text-ink {cls}" class:text-ink={sort === k} onclick={() => setSort(k)} role="columnheader" aria-sort={sort === k ? (desc ? 'descending' : 'ascending') : 'none'}>
				{label}
				{#if sort === k}<HugeiconsIcon icon={desc ? ArrowDown01Icon : ArrowUp01Icon} size={12} />{/if}
			</button>
		{/each}
	</div>

	<!-- ponytail: plain list, no virtualisation; a few thousand rows render fine. Virtualise like AppList if it grows. -->
	<div class="min-h-0 flex-1 overflow-y-auto" role="listbox" aria-multiselectable="true" aria-label="Installer files">
		{#if !installers.loaded || (installers.scanning && installers.shown.length === 0)}
			<div class="flex h-full flex-col items-center justify-center gap-2 text-ink-muted">
				<span class="spin"><HugeiconsIcon icon={Refresh01Icon} size={32} /></span>
				<p>Searching all drives for installer files…</p>
			</div>
		{:else if rows.length === 0}
			<div class="flex h-full flex-col items-center justify-center gap-2 text-ink-muted">
				<HugeiconsIcon icon={Download04Icon} size={40} strokeWidth={1.2} />
				<p>No installer files match.</p>
			</div>
		{:else}
			{#each rows as x (x.path)}
				<div
					class="row flex items-center gap-3 px-4"
					class:sel={selected.has(x.path)}
					style:height="var(--row-h)"
					role="option"
					aria-selected={selected.has(x.path)}
					tabindex="-1"
					onclick={(e) => click(x.path, e)}
					ondblclick={() => invoke('reveal', { path: x.path })}
					onkeydown={() => {}}
					title={x.path}
				>
					<span class="w-32 shrink-0 text-caption font-semibold {COLOR[x.status]}">{LABEL[x.status]}</span>
					<span class="flex w-64 shrink-0 items-baseline gap-2 truncate @max-3xl:w-20" title={x.reason}>
						<span class="text-caption font-semibold {ADVICE[x.advice][1]}">{ADVICE[x.advice][0]}</span>
						<span class="truncate text-caption text-ink-muted @max-3xl:hidden">{x.reason}</span>
					</span>
					<span class="flex min-w-40 flex-3 items-center gap-2 truncate">
						<span class="w-10 shrink-0 text-caption uppercase text-ink-muted">{x.kind}</span>
						<span class="truncate font-medium">{x.name}</span>
						{#if x.publisher}<span class="truncate text-caption text-ink-muted @max-4xl:hidden">{x.publisher}</span>{/if}
					</span>
					<span class="num w-36 shrink-0 truncate">
						{x.version ?? ''}
						{#if x.status === 'other'}<span class="block truncate text-caption text-accent">installed {x.app_version ?? '?'}</span>{/if}
					</span>
					<span class="num w-24 shrink-0 text-right">{bytes(x.size)}</span>
					<span class="num w-28 shrink-0 text-ink-muted @max-3xl:hidden">{date(x.modified)}</span>
					<span class="flex-3 truncate text-caption text-ink-muted @max-2xl:hidden">{folder(x.path)}</span>
				</div>
			{/each}
		{/if}
	</div>
</div>

{#if confirming}
	{@const going = picked.filter((x) => !dropped.has(x.path))}
	<Dialog title="Move {going.length} installer{going.length === 1 ? '' : 's'} to the Recycle Bin?" onClose={() => (confirming = false)}>
		<p class="text-ink-muted">{bytes(total(going))} in total. You can restore them from the Recycle Bin. Untick any file to keep it.</p>
		{#if going.some((x) => x.advice === 'system')}
			<p class="text-alert">Some are installer caches. Windows and apps use them to repair, update or uninstall; removing them can break that.</p>
		{/if}
		{#if going.some((x) => x.advice === 'keep')}
			<p class="text-accent">Some are marked Keep (the newest setup of an app).</p>
		{/if}
		<ul class="flex max-h-64 flex-col gap-1 overflow-y-auto text-caption">
			{#each picked as x (x.path)}
				<li>
					<label class="flex items-center gap-2" title={x.path}>
						<input type="checkbox" checked={!dropped.has(x.path)} onchange={(e) => (e.currentTarget.checked ? dropped.delete(x.path) : dropped.add(x.path))} />
						<span class="truncate">{x.name} {x.version ?? ''}</span>
						<span class="shrink-0 font-semibold {ADVICE[x.advice][1]}">{ADVICE[x.advice][0]}</span>
						<span class="truncate text-ink-muted">{x.reason}</span>
					</label>
				</li>
			{/each}
		</ul>
		<div class="flex justify-end gap-2">
			<button class="btn-secondary" onclick={() => (confirming = false)}>Cancel</button>
			<button class="btn-primary !bg-alert" disabled={going.length === 0} onclick={recycle}>Move to Recycle Bin</button>
		</div>
	</Dialog>
{/if}

<style>
	.row {
		cursor: default;
	}
	.row:hover {
		background: var(--color-surface-muted);
	}
	.row.sel {
		background: color-mix(in srgb, var(--color-primary) 14%, transparent);
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 32px;
		padding: 0 12px;
		border-radius: var(--radius-pill);
		font-weight: 500;
		white-space: nowrap;
	}
	.chip.on {
		background: var(--color-surface);
		color: var(--color-primary);
		box-shadow: 0 1px 2px rgb(0 0 0 / 0.12);
	}
	.act {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		height: 40px;
		padding: 0 12px;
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
	.spin {
		display: inline-grid;
		animation: spin 1s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.spin {
			animation: none;
		}
	}
</style>
