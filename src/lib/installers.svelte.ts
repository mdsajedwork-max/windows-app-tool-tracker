import { invoke } from '@tauri-apps/api/core';
import type { Installer } from './types';
import { policy } from './policy.svelte';

class Installers {
	list = $state<Installer[]>([]);
	scanning = $state(false);
	loaded = $state(false);
	/** Basic hides installer caches and company setups; Pro shows all. */
	shown = $derived(this.list.filter((x) => policy.pro || (x.advice !== 'system' && x.advice !== 'company')));

	/** Stored list (fast); with `refresh` the drives are walked again. */
	async load(refresh = false) {
		if (refresh) this.scanning = true;
		try {
			this.list = await invoke<Installer[]>('installers', { refresh });
			this.loaded = true;
		} finally {
			if (refresh) this.scanning = false;
		}
	}

	/** Recycles files; returns the ones that could not be moved. */
	async recycle(paths: string[]): Promise<string[]> {
		const failed = await invoke<string[]>('recycle_installers', { paths });
		const gone = new Set(paths.filter((p) => !failed.includes(p)));
		this.list = this.list.filter((x) => !gone.has(x.path));
		return failed;
	}
}

export const installers = new Installers();
