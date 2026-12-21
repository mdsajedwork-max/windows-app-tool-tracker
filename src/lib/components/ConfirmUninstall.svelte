<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Alert02Icon, LockIcon } from '@hugeicons/core-free-icons';
	import { invoke } from '@tauri-apps/api/core';
	import Dialog from './Dialog.svelte';
	import { bytes } from '../format';
	import type { Plan } from '../types';

	let { ids, onClose }: { ids: string[]; onClose: (started: boolean) => void } = $props();
	let plan = $state<Plan | null>(null);
	let step = $state<'review' | 'restore' | 'restore-failed'>('review');
	let restoreError = $state('');

	$effect(() => {
		invoke<Plan>('uninstall_plan', { ids }).then((p) => (plan = p));
	});

	async function confirm() {
		if (!plan) return;
		if (plan.restore_point) {
			step = 'restore';
			try {
				await invoke('create_restore_point');
			} catch (e) {
				restoreError = String(e);
				step = 'restore-failed';
				return;
			}
		}
		start();
	}
	function start() {
		invoke('uninstall_start', { ids: plan!.items.map((i) => i.id) });
		onClose(true);
	}
</script>

<Dialog title="Uninstall {plan?.items.length ?? ''} app{plan?.items.length === 1 ? '' : 's'}?" onClose={() => onClose(false)}>
	{#if !plan}
		<div class="skeleton h-24 rounded-tile"></div>
	{:else if step === 'review'}
		<div class="flex min-h-0 flex-col gap-1 overflow-y-auto">
			{#each plan.items as it}
				<div class="flex items-start justify-between gap-3 rounded-tile px-3 py-2 odd:bg-surface-muted">
					<div class="min-w-0">
						<p class="truncate font-medium">{it.name}</p>
						{#if it.warning}<p class="flex items-center gap-1 text-caption text-warn"><HugeiconsIcon icon={Alert02Icon} size={12} />{it.warning}</p>{/if}
					</div>
					<span class="num shrink-0 text-ink-muted">{bytes(it.size)}</span>
				</div>
			{/each}
			{#each plan.blocked as it}
				<div class="flex items-start justify-between gap-3 rounded-tile px-3 py-2 opacity-60">
					<div class="min-w-0">
						<p class="truncate font-medium line-through">{it.name}</p>
						<p class="flex items-center gap-1 text-caption text-protected"><HugeiconsIcon icon={LockIcon} size={12} />{it.warning} Not removed.</p>
					</div>
				</div>
			{/each}
		</div>
		<p class="num flex justify-between border-t border-border pt-3 font-semibold"><span>Total</span><span>{bytes(plan.total)}</span></p>
		{#if plan.restore_point}<p class="text-caption text-ink-muted">A Windows restore point is created first.</p>{/if}
		<p class="text-caption text-ink-muted">Apps are removed one at a time. Some open their own uninstaller window.</p>
		<div class="flex justify-end gap-2">
			<button class="btn-secondary" onclick={() => onClose(false)}>Cancel</button>
			<button class="btn-primary !bg-alert" disabled={plan.items.length === 0} onclick={confirm}>Uninstall</button>
		</div>
	{:else if step === 'restore'}
		<p>Creating a restore point… (Windows may ask for admin)</p>
		<div class="skeleton h-2 rounded-pill"></div>
	{:else}
		<p class="flex gap-2 text-warn"><HugeiconsIcon icon={Alert02Icon} size={18} /> Could not create a restore point.</p>
		<p class="text-caption text-ink-muted">{restoreError}</p>
		<p>Continue without it?</p>
		<div class="flex justify-end gap-2">
			<button class="btn-secondary" onclick={() => onClose(false)}>Cancel</button>
			<button class="btn-primary !bg-alert" onclick={start}>Continue without</button>
		</div>
	{/if}
</Dialog>
