<script lang="ts">
	import { SvelteSet } from 'svelte/reactivity';
	import Dialog from './Dialog.svelte';
	import { backup } from '../backup.svelte';
	import type { RestoreRow } from '../types';

	const STATUS: Record<RestoreRow['status'], [string, string]> = {
		ready: ['Will install', 'text-primary'],
		setup: ['Setup file found', 'text-accent'],
		installed: ['Already installed', 'text-ink-muted'],
		manual: ['Install yourself', 'text-ink-muted']
	};
	const RUN: Record<string, [string, string]> = {
		waiting: ['Waiting', 'text-ink-muted'],
		running: ['Installing…', 'text-primary'],
		input: ['Needs your input', 'text-warn'],
		done: ['Done', 'text-primary'],
		failed: ['Failed', 'text-alert']
	};
	const VIA: Record<string, string> = {
		winget: 'winget', msstore: 'Microsoft Store', npm: 'npm', pip: 'pip', cargo: 'cargo', scoop: 'Scoop',
		dotnet: '.NET tool', vscode: 'VS Code extension', setup: 'Setup file', manual: ''
	};

	const pickable = (r: RestoreRow) => r.status === 'ready' || r.status === 'setup';
	let chosen = new SvelteSet<number>(backup.rows.filter((r) => pickable(r) && r.via !== 'setup').map((r) => r.idx));
	let filter = $state<'all' | 'todo'>('todo');

	const shown = $derived(filter === 'all' ? backup.rows : backup.rows.filter((r) => r.status !== 'installed'));
	const picked = $derived(backup.rows.filter((r) => chosen.has(r.idx)));
	const count = (s: RestoreRow['status']) => backup.rows.filter((r) => r.status === s).length;
	const bySource = $derived.by(() => {
		const m: Record<string, number> = {};
		for (const r of picked) m[VIA[r.via] || r.via] = (m[VIA[r.via] || r.via] ?? 0) + 1;
		return Object.entries(m);
	});
	const running = $derived(backup.step === 'running');
	const done = $derived(Object.values(backup.progress).filter((p) => p.state === 'done').length);
	const failed = $derived(Object.values(backup.progress).filter((p) => p.state === 'failed').length);

	function close() {
		if (running) return; // closing would hide progress; Cancel first
		backup.step = 'closed';
	}
	function toggle(r: RestoreRow) {
		if (!pickable(r) || backup.step !== 'preview') return;
		if (chosen.has(r.idx)) chosen.delete(r.idx);
		else chosen.add(r.idx);
	}
</script>

{#if backup.step === 'confirm'}
	<Dialog title="Install {picked.length} app{picked.length === 1 ? '' : 's'}?" onClose={() => (backup.step = 'preview')}>
		<p>Toolshed will download and install, one at a time:</p>
		<ul class="list-disc pl-6">
			{#each bySource as [via, n]}<li>{n} from {via}</li>{/each}
		</ul>
		<p class="text-ink-muted">Installers may ask for administrator permission (a Windows prompt) or show their own window. You can cancel the rest at any time.</p>
		{#if picked.some((r) => r.via === 'setup')}
			<p class="text-accent">Setup files from this PC run as if you double-clicked them; follow their windows.</p>
		{/if}
		<div class="flex justify-end gap-2">
			<button class="btn-secondary" onclick={() => (backup.step = 'preview')}>Back</button>
			<button class="btn-primary" onclick={() => backup.start(picked.map((r) => r.idx))}>Allow and install</button>
		</div>
	</Dialog>
{:else}
	<Dialog wide title={backup.step === 'preview' ? 'Restore apps from file' : backup.step === 'running' ? 'Installing apps…' : 'Restore finished'} onClose={close}>
		{#if backup.step === 'preview'}
			<p class="text-ink-muted">
				{count('ready')} can install automatically · {count('setup')} have a setup file here · {count('installed')} already installed · {count('manual')} to install yourself. Nothing runs until you allow it.
			</p>
			<div class="flex gap-2">
				<button class="chip" class:on={filter === 'todo'} onclick={() => (filter = 'todo')}>Not installed</button>
				<button class="chip" class:on={filter === 'all'} onclick={() => (filter = 'all')}>All {backup.rows.length}</button>
			</div>
		{:else}
			<p class="text-ink-muted">{done} done · {failed} failed · {picked.length - done - failed} to go</p>
		{/if}

		<ul class="flex max-h-[50vh] flex-col overflow-y-auto rounded-tile border border-border" aria-label="Apps in the file">
			{#each backup.step === 'preview' ? shown : picked as r (r.idx)}
				{@const p = backup.progress[r.idx]}
				<li class="flex min-h-11 items-center gap-3 border-b border-border px-3 last:border-b-0">
					<input
						type="checkbox"
						class="size-4 shrink-0 accent-primary"
						aria-label="Install {r.name}"
						checked={chosen.has(r.idx)}
						disabled={!pickable(r) || backup.step !== 'preview'}
						onchange={() => toggle(r)}
					/>
					<span class="flex min-w-0 flex-1 flex-col py-1">
						<span class="truncate font-medium">{r.name}</span>
						<span class="truncate text-caption text-ink-muted" title={r.detail}>
							{[r.version, r.publisher, VIA[r.via] ? `${VIA[r.via]}${r.via === 'setup' ? '' : ` · ${r.detail}`}` : ''].filter(Boolean).join(' · ')}
						</span>
					</span>
					{#if p}
						<span class="max-w-60 shrink-0 truncate text-right text-caption font-semibold {RUN[p.state]?.[1] ?? ''}" title={p.msg ?? ''}>
							{RUN[p.state]?.[0] ?? p.state}{p.msg ? ` · ${p.msg}` : ''}
						</span>
					{:else}
						<span class="shrink-0 text-caption font-semibold {STATUS[r.status][1]}">{STATUS[r.status][0]}</span>
					{/if}
				</li>
			{/each}
		</ul>

		<div class="flex items-center justify-end gap-2">
			{#if backup.step === 'preview'}
				<span class="flex-1 text-caption text-ink-muted">{picked.length} selected</span>
				<button class="btn-secondary" onclick={close}>Close</button>
				<button class="btn-primary" disabled={picked.length === 0} onclick={() => (backup.step = 'confirm')}>Install selected…</button>
			{:else if running}
				<button class="btn-secondary" onclick={() => backup.cancel()}>Cancel the rest</button>
			{:else}
				<button class="btn-primary" onclick={close}>Done</button>
			{/if}
		</div>
	</Dialog>
{/if}

<style>
	.chip {
		height: 32px;
		padding: 0 12px;
		border-radius: var(--radius-pill);
		font-weight: 500;
		background: var(--color-surface-muted);
	}
	.chip.on {
		color: var(--color-primary);
		box-shadow: inset 0 0 0 1px var(--color-primary);
	}
</style>
