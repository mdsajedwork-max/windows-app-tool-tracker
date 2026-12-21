<script lang="ts" module>
	import { invoke } from '@tauri-apps/api/core';
	const cache = new Map<string, Promise<string | null>>();
	function load(id: string): Promise<string | null> {
		let p = cache.get(id);
		if (!p) {
			// Raw bytes arrive as an ArrayBuffer or, over the fallback IPC, a number[]; Uint8Array takes both.
			p = invoke<ArrayBuffer | number[]>('get_icon', { id })
				.then((b) => new Uint8Array(b))
				.then((u) => (u.length ? URL.createObjectURL(new Blob([u], { type: 'image/png' })) : null))
				.catch(() => null);
			cache.set(id, p);
		}
		return p;
	}
</script>

<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { ComputerTerminal01Icon, PackageIcon, SourceCodeIcon, Folder01Icon, AppStoreIcon } from '@hugeicons/core-free-icons';
	import type { App } from '../types';

	let { app, size = 20 }: { app: App; size?: number } = $props();
	let src = $state<string | null | undefined>(undefined);

	$effect(() => {
		const id = app.id;
		src = undefined;
		load(id).then((s) => {
			if (app.id === id) src = s;
		});
	});

	const fallback = $derived(
		app.source.kind === 'Wsl'
			? ComputerTerminal01Icon
			: app.source.kind === 'Pkg'
				? SourceCodeIcon
				: app.source.kind === 'Portable'
					? Folder01Icon
					: app.source.kind === 'Appx'
						? AppStoreIcon
						: PackageIcon
	);
</script>

<span class="inline-flex shrink-0 items-center justify-center" style:width="{size}px" style:height="{size}px">
	{#if src}
		<img {src} alt="" class="size-full object-contain" draggable="false" />
	{:else if src === undefined}
		<span class="skeleton size-full rounded-md"></span>
	{:else}
		<span class="text-ink-muted"><HugeiconsIcon icon={fallback} size={size * 0.9} strokeWidth={1.6} /></span>
	{/if}
</span>
