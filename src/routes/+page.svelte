<script lang="ts">
	import { invoke } from '@tauri-apps/api/core';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import Titlebar from '../lib/components/Titlebar.svelte';
	import Sidebar from '../lib/components/Sidebar.svelte';
	import Toolbar from '../lib/components/Toolbar.svelte';
	import AppList from '../lib/components/AppList.svelte';
	import PreviewPane from '../lib/components/PreviewPane.svelte';
	import SelectionBar from '../lib/components/SelectionBar.svelte';
	import StatusBar from '../lib/components/StatusBar.svelte';
	import ActivityFlyout from '../lib/components/ActivityFlyout.svelte';
	import ConfirmUninstall from '../lib/components/ConfirmUninstall.svelte';
	import SettingsDialog from '../lib/components/SettingsDialog.svelte';
	import HistoryDialog from '../lib/components/HistoryDialog.svelte';
	import InstallerList from '../lib/components/InstallerList.svelte';
	import JunkList from '../lib/components/JunkList.svelte';
	import { inventory } from '../lib/inventory.svelte';
	import { installers } from '../lib/installers.svelte';
	import { policy } from '../lib/policy.svelte';
	import { prefs } from '../lib/prefs.svelte';
	import { vs } from '../lib/view.svelte';

	let searchEl = $state<HTMLInputElement>();
	let activity = $state(false);
	let settings = $state(false);
	let history = $state(false);
	let confirmIds = $state<string[] | null>(null);

	$effect(() => {
		inventory.start();
		installers.load(); // stored list, for the sidebar count
		policy.load();
		getCurrentWindow().setTheme(prefs.theme === 'system' ? null : prefs.theme).catch(() => {});
		// Rescan tier 1 whenever the window comes back (tray, restore).
		const onVis = () => document.visibilityState === 'visible' && invoke('window_shown');
		document.addEventListener('visibilitychange', onVis);
		return () => document.removeEventListener('visibilitychange', onVis);
	});

	function uninstall(ids?: string[]) {
		const list = ids ?? [...vs.selection];
		if (list.length) confirmIds = list;
	}
	function tag(t: string | null) {
		invoke('set_tag', { ids: [...vs.selection], tag: t });
	}
	function onKey(e: KeyboardEvent) {
		if (e.ctrlKey && e.key === 'f') {
			e.preventDefault();
			searchEl?.focus();
			searchEl?.select();
		} else if (e.altKey && e.key === 'ArrowLeft') vs.goBack();
		else if (e.altKey && e.key === 'ArrowRight') vs.goForward();
		else if (e.key === 'F5') {
			e.preventDefault();
			invoke('rescan');
		}
	}
</script>

<svelte:window onkeydown={onKey} />

<div class="flex h-screen flex-col bg-chrome text-ink">
	<Titlebar onActivity={() => (activity = !activity)} bind:searchEl />
	<div class="flex min-h-0 flex-1">
		<Sidebar onSettings={() => (settings = true)} />
		<main class="relative mb-2 mr-2 flex min-w-0 flex-1 flex-col overflow-hidden rounded-tile bg-pane shadow-sm">
			{#if vs.view === 'installers'}
				<InstallerList />
			{:else if vs.view === 'cleaner'}
				<JunkList />
			{:else}
				<Toolbar onUninstall={() => uninstall()} onTag={tag} />
				<div class="flex min-h-0 flex-1">
					<AppList onDelete={() => uninstall()} />
					{#if prefs.preview}<PreviewPane onUninstall={(ids) => uninstall(ids)} />{/if}
				</div>
				<StatusBar />
				<SelectionBar onUninstall={() => uninstall()} onTag={tag} />
			{/if}
		</main>
	</div>
	{#if activity}<ActivityFlyout onClose={() => (activity = false)} onHistory={() => { history = true; activity = false; }} />{/if}
</div>

{#if confirmIds}
	<ConfirmUninstall ids={confirmIds} onClose={(started) => { confirmIds = null; if (started) { vs.selection.clear(); activity = true; } }} />
{/if}
{#if settings}<SettingsDialog onClose={() => (settings = false)} />{/if}
{#if history}<HistoryDialog onClose={() => (history = false)} />{/if}
