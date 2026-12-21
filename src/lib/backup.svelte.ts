import { invoke } from '@tauri-apps/api/core';
import type { RestoreRow } from './types';

export type Step = 'closed' | 'preview' | 'confirm' | 'running' | 'finished';

/** Export / import state. The backend only installs indexes of the file it parsed. */
class BackupState {
	step = $state<Step>('closed');
	rows = $state<RestoreRow[]>([]);
	progress = $state<Record<number, { state: string; msg: string | null }>>({});
	error = $state<string | null>(null);
	exporting = $state(false);
	exported = $state<string | null>(null);

	async exportApps() {
		this.exporting = true;
		this.error = null;
		try {
			this.exported = await invoke<string>('export_apps');
		} catch (e) {
			this.error = String(e);
		} finally {
			this.exporting = false;
		}
	}
	async open(file: File) {
		this.error = null;
		this.progress = {};
		try {
			this.rows = await invoke<RestoreRow[]>('import_preview', { text: await file.text() });
			this.step = 'preview';
		} catch (e) {
			this.error = String(e);
		}
	}
	async start(idxs: number[]) {
		this.progress = {};
		await invoke('restore_start', { idxs });
		this.step = 'running';
	}
	cancel() {
		invoke('restore_cancel');
	}
	/** From the engine's event stream. */
	onEvent(idx: number, state: string, msg: string | null) {
		if (state === 'finished') this.step = 'finished';
		else this.progress[idx] = { state, msg };
	}
}

export const backup = new BackupState();
