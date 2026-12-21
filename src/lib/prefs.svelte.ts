import { getCurrentWindow } from '@tauri-apps/api/window';
import type { SourceGroup, View, ViewMode } from './types';

export type Theme = 'light' | 'dark' | 'system';
export type Density = 'comfortable' | 'compact';
export interface SavedFilter {
	name: string;
	view: View;
	source: SourceGroup | null;
	search: string;
}

function load<T>(key: string, fallback: T): T {
	try {
		const v = localStorage.getItem(key);
		return v === null ? fallback : (JSON.parse(v) as T);
	} catch {
		return fallback;
	}
}

class Prefs {
	theme = $state<Theme>((localStorage.getItem('ts-theme') as Theme) || 'system');
	density = $state<Density>((localStorage.getItem('ts-density') as Density) || 'comfortable');
	mode = $state<ViewMode>(load('ts-mode', 'details'));
	preview = $state<boolean>(load('ts-preview', true));
	showSystem = $state<boolean>(load('ts-system', false));
	saved = $state<SavedFilter[]>(load('ts-saved', []));

	setTheme(t: Theme) {
		this.theme = t;
		localStorage.setItem('ts-theme', t);
		(window as unknown as { __applyTheme: () => void }).__applyTheme();
		getCurrentWindow()
			.setTheme(t === 'system' ? null : t)
			.catch(() => {});
	}
	setDensity(d: Density) {
		this.density = d;
		localStorage.setItem('ts-density', d);
		document.documentElement.dataset.density = d;
	}
	setMode(m: ViewMode) {
		this.mode = m;
		localStorage.setItem('ts-mode', JSON.stringify(m));
	}
	setPreview(on: boolean) {
		this.preview = on;
		localStorage.setItem('ts-preview', JSON.stringify(on));
	}
	setShowSystem(on: boolean) {
		this.showSystem = on;
		localStorage.setItem('ts-system', JSON.stringify(on));
	}
	addSaved(f: SavedFilter) {
		this.saved = [...this.saved.filter((s) => s.name !== f.name), f];
		localStorage.setItem('ts-saved', JSON.stringify(this.saved));
	}
	removeSaved(name: string) {
		this.saved = this.saved.filter((s) => s.name !== name);
		localStorage.setItem('ts-saved', JSON.stringify(this.saved));
	}
}

export const prefs = new Prefs();
