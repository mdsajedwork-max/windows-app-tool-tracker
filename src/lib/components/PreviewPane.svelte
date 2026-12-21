<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { LockIcon, SquareUnlock01Icon, Delete02Icon, Folder01Icon, PackageIcon, Alert02Icon, Building03Icon } from '@hugeicons/core-free-icons';
	import { policy } from '../policy.svelte';
	import { invoke } from '@tauri-apps/api/core';
	import AppIcon from './AppIcon.svelte';
	import { inventory } from '../inventory.svelte';
	import { vs } from '../view.svelte';
	import { ago, bytes, date, dur, rate, sizeText, sourceLabel } from '../format';
	import type { Link, UsageReport } from '../types';

	let { onUninstall }: { onUninstall: (ids: string[]) => void } = $props();

	const app = $derived.by(() => {
		inventory.version;
		return vs.focused ? inventory.get(vs.focused) : undefined;
	});
	const removed = $derived(!!app && !inventory.map.has(app.id));
	const left = $derived(app ? inventory.leftovers[app.id] : undefined);
	const blocked = $derived(!!app && policy.block(app) !== null);
	const machineWide = $derived(app?.source.kind === 'Registry' && app.source.hive !== 'HKCU');
	let confirmUnlock = $state(false);
	let leftoverMsg = $state<Record<string, string>>({});

	const tags = [
		['keep', 'Keep'],
		['review', 'Review'],
		['remove', 'Remove']
	] as const;

	function setTag(t: string | null) {
		if (app) invoke('set_tag', { ids: [app.id], tag: app.tag === t ? null : t });
	}

	async function deleteLeftover(path: string) {
		try {
			await invoke('delete_leftover', { path });
			leftoverMsg[path] = 'Moved to Recycle Bin';
		} catch (e) {
			leftoverMsg[path] = String(e);
		}
	}
	const confLabel: Record<string, string> = { High: 'high confidence', Low: 'low confidence', Unknown: 'no data' };

	// Usage and links: fetched for the selected app, refreshed every 10 s so new launches show.
	const appId = $derived(app?.id);
	let usage = $state<UsageReport | null>(null);
	let showAll = $state(false);
	$effect(() => {
		const id = appId;
		usage = null;
		showAll = false;
		if (!id) return;
		const load = () => invoke<UsageReport>('get_usage', { id }).then((u) => { if (appId === id) usage = u; }).catch(() => {});
		load();
		const t = setInterval(load, 10_000);
		return () => clearInterval(t);
	});
	const peak = $derived(Math.max(1, ...(usage?.weeks.map(([d, i]) => d + i) ?? [1])));
	const pct = (n: number) => `${(n / peak) * 100}%`;
	const times = (n: number) => (n === 1 ? 'once' : `${n.toLocaleString()} times`);
	const LIMIT = 6;
</script>

{#snippet links(list: Link[], all: boolean)}
	{#each all ? list : list.slice(0, LIMIT) as l (l.id)}
		<button class="flex w-full flex-col rounded-tile px-2 py-1 text-left hover:bg-surface-muted" onclick={() => (vs.focused = l.id)}>
			<span class="truncate font-medium">{l.name}</span>
			<span class="text-caption text-ink-muted">{l.why}</span>
		</button>
	{/each}
{/snippet}

<aside class="flex w-preview shrink-0 flex-col overflow-y-auto border-l border-border" aria-label="Details">
	{#if !app}
		<div class="flex flex-1 flex-col items-center justify-center gap-2 p-6 text-center text-ink-muted">
			<HugeiconsIcon icon={PackageIcon} size={40} strokeWidth={1.2} />
			<p>Select an app to see its details.</p>
		</div>
	{:else}
		<div class="flex flex-col items-center gap-2 px-5 pb-4 pt-6 text-center">
			<AppIcon {app} size={56} />
			<h2 class="text-section font-semibold leading-tight">{app.name}</h2>
			<p class="text-caption text-ink-muted">{app.publisher ?? 'Unknown publisher'}{app.version ? ` · ${app.version}` : ''}</p>
			{#if removed}<span class="rounded-pill bg-surface-muted px-3 py-1 text-caption font-semibold">Uninstalled</span>{/if}
		</div>

		<dl class="facts">
			<dt>Size</dt>
			<dd class="num">{sizeText(app)} <span class="text-ink-muted">{app.size.t === 'Measured' ? 'measured' : app.size.t === 'Estimated' ? 'estimated' : ''}</span></dd>
			<dt>Installed</dt>
			<dd class="num">{date(app.installed)}</dd>
			<dt>Source</dt>
			<dd>{sourceLabel(app)}</dd>
			{#if app.install_dir}
				<dt>Folder</dt>
				<dd><button class="break-all text-left text-primary hover:underline" onclick={() => invoke('reveal', { path: app.install_dir })}>{app.install_dir}</button></dd>
			{/if}
		</dl>

		<section class="sec">
			<h3>Last used</h3>
			<p class="num text-body font-semibold">{ago(app.last_used.at)} <span class="font-normal text-ink-muted">· {confLabel[app.last_used.confidence]}</span></p>
			{#each app.last_used.signals as s}
				<p class="num flex justify-between text-caption text-ink-muted"><span>{s.kind}</span><span>{date(s.at)}</span></p>
			{/each}
			{#if app.last_used.confidence === 'Unknown'}
				<p class="text-caption text-ink-muted">Not seen running. Command-line tools often show no data; run Deep scan for more.</p>
			{/if}
		</section>

		<section class="sec">
			<h3>Use</h3>
			{#if !usage}
				<div class="skeleton h-24 rounded-tile"></div>
			{:else}
				<div>
					<p class="num text-body font-semibold">{usage.rate === null ? 'Not enough data yet' : `Used ${rate(usage.rate)}`}</p>
					<p class="text-caption text-ink-muted">{usage.rate === null ? 'Toolshed records from now on' : `Based on ${usage.basis}`}</p>
				</div>
				<div class="num grid grid-cols-3 gap-y-1 text-caption">
					<span></span><span class="flex items-center justify-end gap-1 text-ink-muted"><i class="key bg-primary"></i>Direct</span><span class="flex items-center justify-end gap-1 text-ink-muted"><i class="key bg-accent"></i>Indirect</span>
					<span class="text-ink-muted">7 days</span><span class="text-right font-semibold">{usage.d7}</span><span class="text-right font-semibold">{usage.i7}</span>
					<span class="text-ink-muted">30 days</span><span class="text-right font-semibold">{usage.d30}</span><span class="text-right font-semibold">{usage.i30}</span>
				</div>
				<div class="flex h-10 items-end gap-1" role="img" aria-label="Launches per week over the last 12 weeks">
					{#each usage.weeks as [d, i]}
						<div class="flex h-full flex-1 flex-col justify-end bg-surface-muted" title="{d} direct, {i} indirect">
							<span class="bg-accent" style:height={pct(i)}></span>
							<span class="bg-primary" style:height={pct(d)}></span>
						</div>
					{/each}
				</div>
				<p class="text-caption text-ink-muted">Direct: you started it (Start, Explorer, taskbar, a terminal). Indirect: another app started it.</p>
				{#if usage.secs30}
					<p class="num flex justify-between text-caption"><span class="text-ink-muted">Running, 30 days</span><span>{dur(usage.secs30)}</span></p>
				{/if}
				{#if usage.launchers.length}
					<p class="text-caption font-semibold">Started by</p>
					{#each usage.launchers as l}
						<p class="num flex justify-between gap-2 text-caption">
							<span class="truncate">{l.name}{l.terminal ? ' (its terminal)' : ''}</span><span class="shrink-0 text-ink-muted">{times(l.n)}</span>
						</p>
					{/each}
				{/if}
				{#if usage.ua || usage.pf}
					<p class="text-caption font-semibold">Windows history</p>
					{#if usage.ua?.runs}
						<p class="num flex justify-between gap-2 text-caption">
							<span class="text-ink-muted">Opened from Start or Explorer</span><span class="shrink-0">{times(usage.ua.runs)}</span>
						</p>
					{/if}
					{#if usage.ua?.focus_ms}
						<p class="num flex justify-between gap-2 text-caption">
							<span class="text-ink-muted">In front, you using it</span><span class="shrink-0">{times(usage.ua.focus_n)} · {dur(usage.ua.focus_ms / 1000)}</span>
						</p>
					{/if}
					{#if usage.pf}
						<p class="num flex justify-between gap-2 text-caption">
							<span class="text-ink-muted">All launches (Prefetch)</span><span class="shrink-0">{times(usage.pf.runs)}</span>
						</p>
					{/if}
				{/if}
				<p class="text-caption text-ink-muted">Recording since {date(usage.since)}, while Toolshed runs.</p>
			{/if}
		</section>

		{#if usage}
			<section class="sec">
				<h3>Used by{usage.used_by.length ? ` · ${usage.used_by.length}` : ''}</h3>
				{#if usage.used_by.length === 0}
					<p class="text-caption text-ink-muted">No other app is known to need it.</p>
				{:else}
					<p class="flex gap-2 text-caption text-warn"><HugeiconsIcon icon={Alert02Icon} size={14} /> These may stop working without it.</p>
					{@render links(usage.used_by, showAll)}
					{#if usage.used_by.length > LIMIT && !showAll}
						<button class="text-left text-caption font-semibold text-primary" onclick={() => (showAll = true)}>Show all {usage.used_by.length}</button>
					{/if}
				{/if}
			</section>
			{#if usage.uses.length}
				<section class="sec">
					<h3>Uses · {usage.uses.length}</h3>
					{@render links(usage.uses, true)}
				</section>
			{/if}
		{/if}

		{#if !removed}
			<section class="sec">
				<h3>Tag</h3>
				<div class="flex rounded-pill bg-surface-muted p-1" role="radiogroup" aria-label="Tag">
					{#each tags as [t, l]}
						<button class="flex-1 rounded-pill py-2 text-body font-medium" class:on={app.tag === t} role="radio" aria-checked={app.tag === t} onclick={() => setTag(t)}>{l}</button>
					{/each}
				</div>
			</section>

			{#if app.flags.managed}
				<section class="sec">
					<p class="flex items-center gap-2 font-semibold text-protected">
						<HugeiconsIcon icon={Building03Icon} size={16} /> Company-managed
					</p>
					<p class="text-caption text-ink-muted">Required by {policy.org ?? 'your organization'}. It can't be removed or unlocked in Basic or Pro mode; ask your IT team if you think it shouldn't be here.</p>
				</section>
			{:else if app.flags.protected}
				<section class="sec">
					<p class="flex items-center gap-2 font-semibold text-protected">
						<HugeiconsIcon icon={app.unlocked ? SquareUnlock01Icon : LockIcon} size={16} />
						{app.unlocked && policy.pro ? 'Unlocked for removal' : 'Protected'}
					</p>
					<p class="text-caption text-ink-muted">Runtime, driver or system component. Other software may stop working without it.</p>
					{#if !policy.pro}
						<p class="text-caption text-ink-muted">Switch to Pro mode to unlock it.</p>
					{:else if !app.unlocked}
						{#if confirmUnlock}
							<div class="flex gap-2">
								<button class="btn-secondary flex-1" onclick={() => (confirmUnlock = false)}>Cancel</button>
								<button class="btn-secondary flex-1 !text-alert" onclick={() => { invoke('set_unlocked', { id: app.id, on: true }); confirmUnlock = false; }}>Unlock</button>
							</div>
						{:else}
							<button class="btn-secondary" onclick={() => (confirmUnlock = true)}>Unlock this app…</button>
						{/if}
					{:else}
						<button class="btn-secondary" onclick={() => invoke('set_unlocked', { id: app.id, on: false })}>Lock again</button>
					{/if}
				</section>
			{/if}
		{/if}

		{#if left}
			<section class="sec">
				<h3>Leftovers</h3>
				<p class="text-caption text-ink-muted">Folders left behind. Check each before removing; they go to the Recycle Bin.</p>
				{#each left.folders as [path, size]}
					<div class="flex items-start gap-2 rounded-tile bg-surface-muted p-2">
						<button class="mt-1 text-ink-muted" aria-label="Show {path} in Explorer" onclick={() => invoke('reveal', { path })}><HugeiconsIcon icon={Folder01Icon} size={16} /></button>
						<div class="min-w-0 flex-1">
							<p class="break-all text-caption">{path}</p>
							<p class="num text-caption text-ink-muted">{bytes(size)}{leftoverMsg[path] ? ` · ${leftoverMsg[path]}` : ''}</p>
						</div>
						{#if !leftoverMsg[path]}
							<button class="grid size-11 shrink-0 place-items-center rounded-tile text-alert hover:bg-surface" aria-label="Move {path} to Recycle Bin" onclick={() => deleteLeftover(path)}><HugeiconsIcon icon={Delete02Icon} size={16} /></button>
						{/if}
					</div>
				{/each}
			</section>
		{/if}

		<div class="flex-1"></div>
		{#if !removed}
			<div class="flex flex-col gap-2 p-4">
				{#if app.flags.destructive}
					<p class="flex gap-2 text-caption text-warn"><HugeiconsIcon icon={Alert02Icon} size={14} /> Removing deletes all data inside it.</p>
				{/if}
				<button class="btn-primary" disabled={blocked || app.uninstall === 'None'} onclick={() => onUninstall([app.id])}>
					<HugeiconsIcon icon={Delete02Icon} size={18} /> Uninstall
				</button>
				{#if blocked}<p class="text-center text-caption text-ink-muted">{app.flags.managed ? 'Company-managed: removal is not allowed.' : policy.pro ? 'Protected apps must be unlocked first.' : 'Protected: not removable in Basic mode.'}</p>{/if}
				{#if machineWide && inventory.elevation === 'declined'}
					<button class="btn-secondary" onclick={() => invoke('open_vendor_uninstaller', { id: app.id })}>Open vendor uninstaller</button>
				{/if}
			</div>
		{/if}
	{/if}
</aside>

<style>
	.facts {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 8px 16px;
		padding: 16px 20px;
		border-top: 1px solid var(--color-border);
		font-size: var(--text-body);
	}
	.facts dt {
		color: var(--color-ink-muted);
	}
	.sec {
		display: flex;
		flex-direction: column;
		gap: 8px;
		padding: 16px 20px;
		border-top: 1px solid var(--color-border);
	}
	.sec h3 {
		font-size: var(--text-caption);
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--color-ink-muted);
	}
	.key {
		display: inline-block;
		width: 8px;
		height: 8px;
		border-radius: var(--radius-pill);
	}
	.on {
		background: var(--color-surface);
		color: var(--color-primary);
		box-shadow: 0 1px 2px rgb(0 0 0 / 0.12);
	}
	:global(.btn-primary),
	:global(.btn-secondary) {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 8px;
		min-height: 44px;
		padding: 0 18px;
		border-radius: var(--radius-pill);
		font-weight: 600;
	}
	:global(.btn-primary) {
		background: var(--color-primary);
		color: var(--color-primary-ink);
	}
	:global(.btn-primary:disabled) {
		opacity: 0.4;
	}
	:global(.btn-secondary) {
		background: var(--color-surface-muted);
		color: var(--color-ink);
	}
	:global(.btn-primary:hover:not(:disabled)),
	:global(.btn-secondary:hover) {
		filter: brightness(1.06);
	}
</style>
