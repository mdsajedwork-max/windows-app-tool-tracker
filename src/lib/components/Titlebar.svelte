<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ArrowLeft01Icon, ArrowRight01Icon, RefreshIcon, Search01Icon, Activity01Icon, MinusSignIcon, SquareIcon, Cancel01Icon } from '@hugeicons/core-free-icons';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import { invoke } from '@tauri-apps/api/core';
	import { vs } from '../view.svelte';
	import { inventory } from '../inventory.svelte';

	let { onActivity, searchEl = $bindable() }: { onActivity: () => void; searchEl?: HTMLInputElement } = $props();
	const win = getCurrentWindow();
</script>

<header class="flex h-titlebar shrink-0 items-center gap-1 pl-4 pr-1" data-tauri-drag-region>
	<img src="/logo.svg" alt="" class="mr-2 size-6" data-tauri-drag-region />
	<button class="tb" aria-label="Back" disabled={!vs.canBack} onclick={() => vs.goBack()}><HugeiconsIcon icon={ArrowLeft01Icon} size={18} /></button>
	<button class="tb" aria-label="Forward" disabled={!vs.canForward} onclick={() => vs.goForward()}><HugeiconsIcon icon={ArrowRight01Icon} size={18} /></button>
	<button class="tb" aria-label="Rescan" onclick={() => invoke('rescan')}><HugeiconsIcon icon={RefreshIcon} size={18} /></button>

	<div class="flex flex-1 justify-center px-6" data-tauri-drag-region>
		<label class="flex h-9 w-full max-w-xl items-center gap-2 rounded-pill bg-surface-muted px-4 text-ink-muted focus-within:outline-2 focus-within:outline-primary">
			<HugeiconsIcon icon={Search01Icon} size={16} />
			<input
				bind:this={searchEl}
				bind:value={vs.search}
				class="w-full bg-transparent text-body text-ink outline-none placeholder:text-ink-muted"
				placeholder="Search apps, tools, publishers (Ctrl+F)"
				aria-label="Search"
			/>
		</label>
	</div>

	<button class="tb relative" aria-label="Activity" onclick={onActivity}>
		<HugeiconsIcon icon={Activity01Icon} size={18} />
		{#if inventory.busy}<span class="absolute right-2 top-2 size-2 rounded-pill bg-accent"></span>{/if}
	</button>
	<span class="w-2"></span>
	<button class="tb" aria-label="Minimize" onclick={() => win.minimize()}><HugeiconsIcon icon={MinusSignIcon} size={16} /></button>
	<button class="tb" aria-label="Maximize" onclick={() => win.toggleMaximize()}><HugeiconsIcon icon={SquareIcon} size={14} /></button>
	<button class="tb hover:bg-alert hover:text-primary-ink" aria-label="Close to tray" onclick={() => win.hide()}><HugeiconsIcon icon={Cancel01Icon} size={16} /></button>
</header>

<style>
	.tb {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 44px;
		height: 44px;
		border-radius: 12px;
		color: var(--color-ink);
	}
	.tb:hover:not(:disabled) {
		background: var(--color-surface-muted);
	}
	.tb:disabled {
		color: var(--color-ink-muted);
		opacity: 0.5;
	}
</style>
