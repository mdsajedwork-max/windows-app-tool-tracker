<script lang="ts">
	import { invoke } from '@tauri-apps/api/core';
	import Dialog from './Dialog.svelte';
	import { date } from '../format';

	interface Entry {
		at: number;
		name: string;
		version: string | null;
		source: string;
		how: string;
		result: string;
		msg: string | null;
	}
	let { onClose }: { onClose: () => void } = $props();
	let list = $state<Entry[] | null>(null);
	$effect(() => {
		invoke<Entry[]>('history').then((h) => (list = h));
	});
	const color: Record<string, string> = { done: 'text-primary', failed: 'text-alert', skipped: 'text-ink-muted' };
</script>

<Dialog title="Uninstall history" {onClose}>
	<div class="flex min-h-0 flex-col overflow-y-auto">
		{#if list === null}
			<div class="skeleton h-24 rounded-tile"></div>
		{:else if list.length === 0}
			<p class="text-ink-muted">Nothing uninstalled yet.</p>
		{:else}
			{#each list as e}
				<div class="flex items-start justify-between gap-3 border-b border-border py-2">
					<div class="min-w-0">
						<p class="truncate font-medium">{e.name} <span class="text-ink-muted">{e.version ?? ''}</span></p>
						<p class="truncate text-caption text-ink-muted">{e.source}{e.how ? ` · ${e.how}` : ''}</p>
					</div>
					<div class="shrink-0 text-right">
						<p class="text-caption font-semibold capitalize {color[e.result] ?? ''}">{e.result}{e.msg ? ` · ${e.msg}` : ''}</p>
						<p class="num text-caption text-ink-muted">{date(e.at)}</p>
					</div>
				</div>
			{/each}
		{/if}
	</div>
	<div class="flex justify-end"><button class="btn-primary" onclick={onClose}>Close</button></div>
</Dialog>
