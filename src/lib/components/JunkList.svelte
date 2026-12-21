<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Delete02Icon, FolderOpenIcon, Refresh01Icon, BrushCleaningIcon, Building03Icon } from '@hugeicons/core-free-icons';
	import { invoke } from '@tauri-apps/api/core';
	import { SvelteSet } from 'svelte/reactivity';
	import Dialog from './Dialog.svelte';
	import { junk } from '../junk.svelte';
	import { policy } from '../policy.svelte';
	import { vs } from '../view.svelte';
	import { bytes, date } from '../format';
	import type { Cleaned, Junk } from '../types';

	const GROUPS: [Junk['group'], string, string][] = [
		['leftover', 'Left behind by uninstalled software', 'Folders no installed app uses. Review items need a look before removing.'],
		['temp', 'Temporary files', 'Files programs left in the temp folder.'],
		['crash', 'Crash dumps and error reports', 'Written when apps or Windows hit an error.'],
		['cache', 'Download caches', 'Package managers download into these again when needed.']
	];
	const SAFETY: Record<Junk['safety'], [string, string]> = {
		safe: ['Safe', 'text-primary'],
		review: ['Review', 'text-accent'],
		company: ['Company', 'text-protected']
	};

	let selected = new SvelteSet<string>();
	let dropped = new SvelteSet<string>();
	let confirming = $state(false);
	let cleaning = $state(false);
	let result = $state<Cleaned[] | null>(null);
	let freed = $state(0);
	let focus = $state<string | null>(null);

	const total = (l: Junk[]) => l.reduce((s, x) => s + x.size, 0);
	const rows = $derived.by(() => {
		const q = vs.search.trim().toLowerCase();
		return junk.shown.filter((x) => !q || x.name.toLowerCase().includes(q) || x.path.toLowerCase().includes(q));
	});
	const picked = $derived(rows.filter((x) => selected.has(x.path)));
	const safe = $derived(rows.filter((x) => x.safety === 'safe'));
	const hidden = $derived(junk.list.length - junk.shown.length);

	function selectSafe() {
		selected.clear();
		for (const x of junk.shown) if (x.safety === 'safe') selected.add(x.path);
	}
	async function scan() {
		result = null;
		await junk.scan();
		selectSafe();
	}
	$effect(() => {
		if (!junk.scanned && !junk.scanning) scan();
	});

	function toggle(x: Junk) {
		focus = x.path;
		if (x.safety === 'company') return; // never removable
		if (selected.has(x.path)) selected.delete(x.path);
		else selected.add(x.path);
	}
	async function clean() {
		const going = picked.filter((x) => !dropped.has(x.path));
		confirming = false;
		cleaning = true;
		const before = new Map(going.map((x) => [x.path, x.size]));
		try {
			result = await junk.clean(going.map((x) => x.path));
			freed = result.filter((r) => r.ok).reduce((s, r) => s + (before.get(r.path) ?? 0), 0);
			for (const r of result) if (r.ok) selected.delete(r.path);
		} finally {
			cleaning = false;
		}
	}
	const failed = $derived(result?.filter((r) => !r.ok) ?? []);
	const notes = $derived(result?.filter((r) => r.ok && r.msg) ?? []);
	const nameOf = (p: string) => p.slice(p.lastIndexOf('\\') + 1);
</script>

<div class="@container flex min-h-0 flex-1 flex-col">
	<div class="flex h-14 shrink-0 items-center gap-2 border-b border-border px-3">
		<span class="px-2 text-body">
			{#if junk.scanned}<span class="font-semibold">{rows.length}</span> items · <span class="num font-semibold">{bytes(total(rows))}</span>{/if}
		</span>
		<div class="flex-1"></div>
		{#if picked.length}<span class="text-caption text-ink-muted">{picked.length} selected · {bytes(total(picked))}</span>{/if}
		<button class="act" disabled={!focus} onclick={() => focus && invoke('reveal', { path: focus })}>
			<HugeiconsIcon icon={FolderOpenIcon} size={18} /> Show in folder
		</button>
		<button class="act" disabled={junk.scanning || cleaning} onclick={scan}>
			<span class:spin={junk.scanning}><HugeiconsIcon icon={Refresh01Icon} size={18} /></span>
			{junk.scanning ? 'Scanning…' : 'Scan again'}
		</button>
		<button class="btn-primary !min-h-10" disabled={picked.length === 0 || cleaning} onclick={() => { dropped.clear(); confirming = true; }}>
			<HugeiconsIcon icon={Delete02Icon} size={18} /> {cleaning ? 'Cleaning…' : 'Clean selected'}
		</button>
	</div>

	{#if junk.scanned && safe.length && !result}
		<div class="flex flex-wrap items-center gap-3 border-b border-border bg-surface-muted px-4 py-2">
			<span class="flex-1 text-body">
				<span class="font-semibold">{safe.length} safe item{safe.length === 1 ? '' : 's'}</span> · <span class="num font-semibold">{bytes(total(safe))}</span>
				<span class="text-caption text-ink-muted"> · Review items stay unticked until you check them</span>
			</span>
			<button class="chip" onclick={selectSafe}>Select safe only</button>
		</div>
	{/if}

	{#if result}
		<div class="flex flex-col gap-1 border-b border-border bg-surface-muted px-4 py-2 text-caption">
			<div class="flex items-center gap-3">
				<span class="flex-1">
					<span class="font-semibold">{result.length - failed.length} cleaned</span> · {bytes(freed)} moved to the Recycle Bin. Empty it to free the space.
				</span>
				<button class="text-primary" onclick={() => (result = null)}>Dismiss</button>
			</div>
			{#each notes as r (r.path)}<span class="text-ink-muted">{nameOf(r.path)}: {r.msg}</span>{/each}
			{#each failed as r (r.path)}<span class="text-alert">{nameOf(r.path)}: {r.msg}</span>{/each}
		</div>
	{/if}

	<div class="min-h-0 flex-1 overflow-y-auto" role="list" aria-label="Junk">
		{#if !junk.scanned}
			<div class="flex h-full flex-col items-center justify-center gap-2 text-ink-muted">
				<span class="spin"><HugeiconsIcon icon={Refresh01Icon} size={32} /></span>
				<p>Looking for junk…</p>
			</div>
		{:else if rows.length === 0}
			<div class="flex h-full flex-col items-center justify-center gap-2 text-ink-muted">
				<HugeiconsIcon icon={BrushCleaningIcon} size={40} strokeWidth={1.2} />
				<p>No junk found.</p>
			</div>
		{:else}
			{#each GROUPS as [g, title, hint]}
				{@const items = rows.filter((x) => x.group === g)}
				{#if items.length}
					<section>
						<header class="sticky top-0 z-10 flex items-baseline gap-3 border-b border-border bg-surface px-4 py-2">
							<h2 class="font-semibold">{title}</h2>
							<span class="num text-caption text-ink-muted">{items.length} · {bytes(total(items))}</span>
							<span class="truncate text-caption text-ink-muted @max-3xl:hidden">{hint}</span>
						</header>
						{#each items as x (x.path)}
							{@const off = x.safety === 'company'}
							<label class="row flex items-center gap-3 px-4" class:sel={focus === x.path} style:min-height="var(--row-h)" title={x.path}>
								<input type="checkbox" class="size-4 shrink-0 accent-primary" checked={selected.has(x.path)} disabled={off} onchange={() => toggle(x)} onfocus={() => (focus = x.path)} />
								<span class="flex w-20 shrink-0 items-center gap-1 text-caption font-semibold {SAFETY[x.safety][1]}">
									{#if off}<HugeiconsIcon icon={Building03Icon} size={13} />{/if}{SAFETY[x.safety][0]}
								</span>
								<span class="flex min-w-40 flex-2 flex-col truncate py-1">
									<span class="truncate font-medium">{x.name}</span>
									<span class="truncate text-caption text-ink-muted">{x.reason}</span>
								</span>
								<span class="num w-24 shrink-0 text-right text-caption text-ink-muted @max-3xl:hidden">{x.files.toLocaleString()} file{x.files === 1 ? '' : 's'}</span>
								<span class="num w-24 shrink-0 text-right">{bytes(x.size)}</span>
								<span class="num w-28 shrink-0 text-ink-muted @max-3xl:hidden">{x.modified ? date(x.modified) : ''}</span>
								<span class="flex-2 truncate text-caption text-ink-muted @max-2xl:hidden">{x.path}</span>
								<button class="grid size-9 shrink-0 place-items-center rounded-tile text-ink-muted hover:bg-surface" aria-label="Show {x.name} in Explorer" onclick={(e) => { e.preventDefault(); invoke('reveal', { path: x.path }); }}>
									<HugeiconsIcon icon={FolderOpenIcon} size={16} />
								</button>
							</label>
						{/each}
					</section>
				{/if}
			{/each}
			{#if hidden}
				<p class="px-4 py-3 text-caption text-ink-muted">{hidden} machine-wide or company item{hidden === 1 ? '' : 's'} hidden in Basic mode.</p>
			{/if}
		{/if}
	</div>
</div>

{#if confirming}
	{@const going = picked.filter((x) => !dropped.has(x.path))}
	<Dialog title="Clean {going.length} item{going.length === 1 ? '' : 's'}?" onClose={() => (confirming = false)}>
		<p class="text-ink-muted">{bytes(total(going))} moves to the Recycle Bin, so you can restore it. Untick anything to keep it.</p>
		{#if going.some((x) => x.safety === 'review')}
			<p class="text-accent">Some are marked Review. Check them in Explorer first: they may hold programs, documents or recent data.</p>
		{/if}
		{#if going.some((x) => x.machine)}
			<p class="text-accent">Machine-wide folders need administrator permission.</p>
		{/if}
		{#if going.some((x) => x.size > 1 << 30)}
			<p class="text-alert">Items over 1 GB may be too big for the Recycle Bin; Windows then deletes them for good.</p>
		{/if}
		<ul class="flex max-h-64 flex-col gap-1 overflow-y-auto text-caption">
			{#each picked as x (x.path)}
				<li>
					<label class="flex items-center gap-2" title={x.path}>
						<input type="checkbox" checked={!dropped.has(x.path)} onchange={(e) => (e.currentTarget.checked ? dropped.delete(x.path) : dropped.add(x.path))} />
						<span class="truncate">{x.name}</span>
						<span class="shrink-0 font-semibold {SAFETY[x.safety][1]}">{SAFETY[x.safety][0]}</span>
						<span class="num shrink-0 text-ink-muted">{bytes(x.size)}</span>
					</label>
				</li>
			{/each}
		</ul>
		<div class="flex justify-end gap-2">
			<button class="btn-secondary" onclick={() => (confirming = false)}>Cancel</button>
			<button class="btn-primary !bg-alert" disabled={going.length === 0} onclick={clean}>Move to Recycle Bin</button>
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
		background: color-mix(in srgb, var(--color-primary) 10%, transparent);
	}
	.chip {
		display: inline-flex;
		align-items: center;
		height: 32px;
		padding: 0 12px;
		border-radius: var(--radius-pill);
		font-weight: 500;
		background: var(--color-surface);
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
