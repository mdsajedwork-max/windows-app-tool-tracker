<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowDown01Icon, ArrowUp01Icon, ArrowRight01Icon, LockIcon, PackageIcon, Building03Icon } from '@hugeicons/core-free-icons';
	import { policy } from '../policy.svelte';
	import AppIcon from './AppIcon.svelte';
	import { vs, type Row } from '../view.svelte';
	import { prefs } from '../prefs.svelte';
	import { inventory } from '../inventory.svelte';
	import { ago, date, sizeText, sourceLabel } from '../format';
	import type { SortKey } from '../types';

	let { onDelete }: { onDelete: () => void } = $props();

	let el: HTMLDivElement;
	let scrollTop = $state(0);
	let height = $state(600);
	let width = $state(800);
	let rowH = $state(40);
	const OVERSCAN = 10;
	const TILE_W = 168;
	const TILE_H = 136;

	const grid = $derived(prefs.mode === 'grid');
	const cols = $derived(grid ? Math.max(1, Math.floor((width - 16) / TILE_W)) : 1);
	const lineH = $derived(grid ? TILE_H : rowH);
	const rows = $derived(vs.rows);
	const lines = $derived(Math.ceil(rows.length / cols));
	const first = $derived(Math.max(0, Math.floor(scrollTop / lineH) - OVERSCAN));
	const last = $derived(Math.min(lines, Math.ceil((scrollTop + height) / lineH) + OVERSCAN));
	const visible = $derived.by(() => {
		const out: { row: Row; i: number }[] = [];
		for (let i = first * cols; i < Math.min(rows.length, last * cols); i++) out.push({ row: rows[i], i });
		return out;
	});

	function readRowH() {
		rowH = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--row-h')) || 40;
	}

	// Keep the first visible item in place when rows change (scan results, density, sort).
	let anchorId: string | null = null;
	let anchorOffset = 0;
	function remember() {
		const idx = Math.floor(scrollTop / lineH) * cols;
		anchorId = rows[idx]?.app.id ?? null;
		anchorOffset = scrollTop - Math.floor(scrollTop / lineH) * lineH;
	}
	$effect(() => {
		rows;
		lineH;
		if (!el || !anchorId || el.scrollTop === 0) return;
		const i = rows.findIndex((r) => r.app.id === anchorId);
		if (i < 0) return;
		const target = Math.floor(i / cols) * lineH + Math.min(anchorOffset, lineH - 1);
		if (Math.abs(target - el.scrollTop) > 1) {
			el.scrollTop = target;
			scrollTop = target;
		}
	});

	$effect(() => {
		prefs.density;
		readRowH();
	});
	$effect(() => {
		readRowH();
		const ro = new ResizeObserver(() => {
			height = el.clientHeight;
			width = el.clientWidth;
		});
		ro.observe(el);
		return () => ro.disconnect();
	});

	function onScroll() {
		scrollTop = el.scrollTop;
		remember();
	}

	function focusIndex(i: number, e?: KeyboardEvent) {
		const r = rows[Math.max(0, Math.min(rows.length - 1, i))];
		if (!r) return;
		if (e?.shiftKey) vs.click(r.app.id, { ctrlKey: true, shiftKey: true });
		else vs.focused = r.app.id;
		const idx = rows.indexOf(r);
		const top = Math.floor(idx / cols) * lineH;
		if (top < el.scrollTop) el.scrollTop = top;
		else if (top + lineH > el.scrollTop + height) el.scrollTop = top + lineH - height;
	}

	function onKey(e: KeyboardEvent) {
		const cur = rows.findIndex((r) => r.app.id === vs.focused);
		const step = grid ? cols : 1;
		if (e.key === 'ArrowDown') focusIndex(cur + step, e);
		else if (e.key === 'ArrowUp') focusIndex(cur - step, e);
		else if (e.key === 'ArrowRight' && grid) focusIndex(cur + 1, e);
		else if (e.key === 'ArrowLeft' && grid) focusIndex(cur - 1, e);
		else if (e.key === 'Home') focusIndex(0);
		else if (e.key === 'End') focusIndex(rows.length - 1);
		else if (e.key === 'PageDown') focusIndex(cur + Math.floor(height / lineH) * step);
		else if (e.key === 'PageUp') focusIndex(cur - Math.floor(height / lineH) * step);
		else if (e.key === ' ' && vs.focused) {
			if (vs.selection.has(vs.focused)) vs.selection.delete(vs.focused);
			else vs.selection.add(vs.focused);
			vs.anchor = vs.focused;
		} else if (e.key === 'a' && e.ctrlKey) vs.selectAll();
		else if (e.key === 'Delete') {
			if (vs.selection.size === 0 && vs.focused) vs.selection.add(vs.focused);
			if (vs.selection.size) onDelete();
		} else if (e.key === 'Enter' && vs.focused) {
			if (vs.expanded.has(vs.focused)) vs.expanded.delete(vs.focused);
			else vs.expanded.add(vs.focused);
		} else if (e.key === 'Escape') vs.selection.clear();
		else return;
		e.preventDefault();
	}

	const cols4: [SortKey, string, string][] = [
		['name', 'Name', 'min-w-40 flex-3'],
		['publisher', 'Publisher', 'flex-2 @max-xl:hidden'],
		['version', 'Version', 'w-28 shrink-0'],
		['size', 'Size', 'w-24 shrink-0 justify-end'],
		['last_used', 'Last used', 'w-32 shrink-0'],
		['installed', 'Installed', 'w-28 shrink-0 @max-4xl:hidden'],
		['source', 'Source', 'w-24 shrink-0 @max-3xl:hidden']
	];
	const compactCols: [SortKey, string, string][] = [
		['name', 'Name', 'flex-1'],
		['size', 'Size', 'w-24 justify-end'],
		['last_used', 'Last used', 'w-32']
	];
	const columns = $derived(prefs.mode === 'compact' ? compactCols : cols4);
	const show = (k: SortKey) => columns.some((c) => c[0] === k);
	const iconSize = $derived(prefs.density === 'compact' ? 16 : 20);

	const dot = (c: string) => (c === 'High' ? 'bg-primary' : c === 'Low' ? 'bg-warn' : 'border border-ink-muted');
	const tagClass: Record<string, string> = { keep: 'text-primary', review: 'text-accent', remove: 'text-alert' };
</script>

<div class="@container flex min-h-0 min-w-0 flex-1 flex-col">
	{#if !grid}
		<div class="flex h-9 shrink-0 items-center gap-3 border-b border-border px-4 text-caption font-semibold text-ink-muted" role="row">
			{#each columns as [k, label, cls]}
				<button class="flex items-center gap-1 hover:text-ink {cls}" class:text-ink={vs.sort === k} onclick={() => vs.setSort(k)} role="columnheader" aria-sort={vs.sort === k ? (vs.desc ? 'descending' : 'ascending') : 'none'}>
					{label}
					{#if vs.sort === k}<HugeiconsIcon icon={vs.desc ? ArrowDown01Icon : ArrowUp01Icon} size={12} />{/if}
				</button>
			{/each}
		</div>
	{/if}

	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<div
		bind:this={el}
		class="relative min-h-0 flex-1 overflow-y-auto outline-none"
		tabindex="0"
		role={grid ? 'grid' : 'listbox'}
		aria-multiselectable="true"
		aria-label="Apps"
		onscroll={onScroll}
		onkeydown={onKey}
	>
		{#if !inventory.loaded && rows.length === 0}
			{#each Array(12) as _, i}
				<div class="flex items-center gap-3 px-4" style:height="{rowH}px">
					<span class="skeleton size-icon-row rounded-md"></span>
					<span class="skeleton h-3 rounded-pill" style:width="{30 + ((i * 37) % 40)}%"></span>
				</div>
			{/each}
		{:else if rows.length === 0}
			<div class="flex h-full flex-col items-center justify-center gap-2 text-ink-muted">
				<HugeiconsIcon icon={PackageIcon} size={40} strokeWidth={1.2} />
				<p>No apps match this view.</p>
			</div>
		{:else}
			<div style:height="{lines * lineH}px" class="relative">
				{#each visible as { row, i } (row.app.id)}
					{@const a = row.app}
					{@const sel = vs.selection.has(a.id)}
					{@const foc = vs.focused === a.id}
					{#if grid}
						<button
							class="tile absolute flex flex-col items-center gap-2 rounded-tile p-3 text-center"
							class:sel
							class:foc
							style:top="{Math.floor(i / cols) * TILE_H}px"
							style:left="{8 + (i % cols) * TILE_W}px"
							style:width="{TILE_W - 8}px"
							style:height="{TILE_H - 8}px"
							role="gridcell"
							aria-selected={sel}
							onclick={(e) => vs.click(a.id, e)}
						>
							<AppIcon app={a} size={44} />
							<span class="line-clamp-2 text-body font-medium">{a.name}</span>
							<span class="num text-caption text-ink-muted">{sizeText(a)}</span>
						</button>
					{:else}
						<div
							class="row absolute inset-x-0 flex items-center gap-3 px-4"
							class:sel
							class:foc
							style:top="{i * rowH}px"
							style:height="{rowH}px"
							role="option"
							aria-selected={sel}
							tabindex="-1"
							onclick={(e) => vs.click(a.id, e)}
							onkeydown={() => {}}
						>
							<span class="flex min-w-0 items-center gap-2 {columns[0][2]}" style:padding-left="{row.depth * 28}px">
								{#if row.hasChildren}
									<button
										class="grid size-6 shrink-0 place-items-center rounded-md text-ink-muted hover:bg-surface-muted"
										aria-label={vs.expanded.has(a.id) ? 'Collapse' : 'Expand'}
										aria-expanded={vs.expanded.has(a.id)}
										onclick={(e) => { e.stopPropagation(); if (vs.expanded.has(a.id)) vs.expanded.delete(a.id); else vs.expanded.add(a.id); }}
									>
										<span class="transition-transform" class:rotate-90={vs.expanded.has(a.id)}><HugeiconsIcon icon={ArrowRight01Icon} size={14} /></span>
									</button>
								{:else if row.depth === 0}
									<span class="w-6 shrink-0"></span>
								{/if}
								<AppIcon app={a} size={iconSize} />
								<span class="truncate font-medium">{a.name}</span>
								{#if a.flags.managed}<span class="flex shrink-0 items-center gap-1 text-caption font-semibold text-protected" title={policy.block(a) ?? ''}><HugeiconsIcon icon={Building03Icon} size={13} />Company</span>
								{:else if a.flags.protected && !a.unlocked}<span class="shrink-0 text-protected" title="Protected"><HugeiconsIcon icon={LockIcon} size={13} /></span>{/if}
								{#if a.tag}<span class="shrink-0 text-caption font-semibold capitalize {tagClass[a.tag] ?? ''}">{a.tag}</span>{/if}
							</span>
							{#if show('publisher')}<span class="flex-2 truncate text-ink-muted @max-xl:hidden">{a.publisher ?? ''}</span>{/if}
							{#if show('version')}<span class="num w-28 shrink-0 truncate text-ink-muted">{a.version ?? ''}</span>{/if}
							<span class="num w-24 shrink-0 text-right" class:text-ink-muted={a.size.t !== 'Measured'}>{sizeText(a)}</span>
							<span class="flex w-32 shrink-0 items-center gap-2" title="Confidence: {a.last_used.confidence}">
								<span class="size-2 shrink-0 rounded-pill {dot(a.last_used.confidence)}"></span>
								<span class="num truncate" class:text-ink-muted={!a.last_used.at}>{ago(a.last_used.at)}</span>
							</span>
							{#if show('installed')}<span class="num w-28 shrink-0 text-ink-muted @max-4xl:hidden">{date(a.installed)}</span>{/if}
							{#if show('source')}<span class="w-24 shrink-0 truncate text-caption text-ink-muted @max-3xl:hidden">{sourceLabel(a)}</span>{/if}
						</div>
					{/if}
				{/each}
			</div>
		{/if}
	</div>
</div>

<style>
	.row,
	.tile {
		cursor: default;
	}
	.row:hover,
	.tile:hover {
		background: var(--color-surface-muted);
	}
	.row.sel,
	.tile.sel {
		background: color-mix(in srgb, var(--color-primary) 14%, transparent);
	}
	.row.foc,
	.tile.foc {
		box-shadow: inset 2px 0 0 var(--color-primary);
	}
	.tile.foc {
		box-shadow: inset 0 0 0 2px var(--color-primary);
	}
</style>
