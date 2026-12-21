<script lang="ts">
	import type { Snippet } from 'svelte';
	let { title, onClose, children, wide = false }: { title: string; onClose: () => void; children: Snippet; wide?: boolean } = $props();
	let el: HTMLDialogElement;
	$effect(() => {
		el.showModal();
	});
</script>

<dialog
	bind:this={el}
	class="m-auto w-full {wide ? 'max-w-3xl' : 'max-w-lg'} rounded-sheet bg-surface p-0 text-ink shadow-2xl backdrop:bg-scrim/40"
	onclose={onClose}
	aria-label={title}
>
	<div class="flex max-h-dialog flex-col gap-4 p-6">
		<h2 class="text-display font-semibold">{title}</h2>
		{@render children()}
	</div>
</dialog>
