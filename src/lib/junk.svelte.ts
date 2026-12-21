import { invoke } from '@tauri-apps/api/core';
import type { Cleaned, Junk } from './types';
import { policy } from './policy.svelte';

/** Junk scan results. The backend only cleans paths from its last scan and re-checks mode and company. */
class JunkState {
	list = $state<Junk[]>([]);
	scanning = $state(false);
	scanned = $state(false);
	/** Basic hides machine-wide folders and company items. */
	shown = $derived(this.list.filter((x) => policy.pro || (!x.machine && x.safety !== 'company')));

	async scan() {
		this.scanning = true;
		try {
			this.list = await invoke<Junk[]>('junk_scan');
			this.scanned = true;
		} finally {
			this.scanning = false;
		}
	}
	async clean(paths: string[]): Promise<Cleaned[]> {
		const res = await invoke<Cleaned[]>('junk_clean', { paths });
		const done = new Set(res.filter((r) => r.ok).map((r) => r.path));
		this.list = this.list.filter((x) => !done.has(x.path));
		return res;
	}
}

export const junk = new JunkState();
