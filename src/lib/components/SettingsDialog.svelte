<script lang="ts">
	import Dialog from './Dialog.svelte';
	import { prefs, type Density, type Theme } from '../prefs.svelte';
	import { invoke } from '@tauri-apps/api/core';
	import { policy } from '../policy.svelte';

	let { onClose }: { onClose: () => void } = $props();
	const themes: [Theme, string][] = [['system', 'System'], ['light', 'Light'], ['dark', 'Dark']];
	const densities: [Density, string][] = [['comfortable', 'Comfortable'], ['compact', 'Compact']];
	let autostart = $state<boolean | null>(null);
	$effect(() => {
		invoke<boolean>('get_autostart').then((v) => (autostart = v));
	});
	function setAutostart(on: boolean) {
		invoke('set_autostart', { on }).then(() => (autostart = on)).catch(() => {});
	}
</script>

<Dialog title="Settings" {onClose}>
	<div class="flex flex-col gap-1">
		<h3 class="text-caption font-semibold uppercase text-ink-muted">Theme</h3>
		<div class="flex rounded-pill bg-surface-muted p-1" role="radiogroup" aria-label="Theme">
			{#each themes as [t, l]}
				<button class="seg" class:on={prefs.theme === t} role="radio" aria-checked={prefs.theme === t} onclick={() => prefs.setTheme(t)}>{l}</button>
			{/each}
		</div>
	</div>
	<div class="flex flex-col gap-1">
		<h3 class="text-caption font-semibold uppercase text-ink-muted">Row density</h3>
		<div class="flex rounded-pill bg-surface-muted p-1" role="radiogroup" aria-label="Row density">
			{#each densities as [d, l]}
				<button class="seg" class:on={prefs.density === d} role="radio" aria-checked={prefs.density === d} onclick={() => prefs.setDensity(d)}>{l}</button>
			{/each}
		</div>
	</div>
	<label class="flex min-h-11 items-center justify-between gap-4">
		<span>
			<span class="block font-medium">Show system components and updates</span>
			<span class="text-caption text-ink-muted">{policy.pro ? 'Hotfixes, runtimes marked as system, hidden installer parts' : 'Pro mode only. Basic always hides them.'}</span>
		</span>
		<input type="checkbox" class="size-5 accent-primary" checked={policy.pro && prefs.showSystem} disabled={!policy.pro} onchange={(e) => prefs.setShowSystem(e.currentTarget.checked)} />
	</label>
	<label class="flex min-h-11 items-center justify-between gap-4">
		<span>
			<span class="block font-medium">Start with Windows</span>
			<span class="text-caption text-ink-muted">Waits in the tray to record how often apps are used. Off: nothing is recorded while Toolshed is closed.</span>
		</span>
		<input type="checkbox" class="size-5 accent-primary" checked={autostart ?? false} disabled={autostart === null} onchange={(e) => setAutostart(e.currentTarget.checked)} />
	</label>
	<div class="flex justify-between gap-2 border-t border-border pt-4">
		<button class="btn-secondary" onclick={() => invoke('quit')}>Quit app</button>
		<button class="btn-primary" onclick={onClose}>Done</button>
	</div>
</Dialog>

<style>
	.seg {
		flex: 1;
		min-height: 40px;
		border-radius: var(--radius-pill);
		font-weight: 500;
	}
	.seg.on {
		background: var(--color-surface);
		color: var(--color-primary);
		box-shadow: 0 1px 2px rgb(0 0 0 / 0.12);
	}
</style>
