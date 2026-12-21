import { SvelteSet } from 'svelte/reactivity';
import { inventory } from './inventory.svelte';
import { prefs } from './prefs.svelte';
import { policy } from './policy.svelte';
import { group, sizeOf, LARGE_BYTES, RECENT_DAYS, UNUSED_DAYS, sourceLabel } from './format';
import type { App, SortKey, SourceGroup, View } from './types';

export interface Row {
	app: App;
	depth: number;
	hasChildren: boolean;
}

interface Nav {
	view: View;
	source: SourceGroup | null;
}

const now = () => Date.now() / 1000;

export function inView(a: App, view: View): boolean {
	switch (view) {
		case 'all':
			return true;
		case 'unused':
			return a.last_used.at !== null && now() - a.last_used.at > UNUSED_DAYS * 86400;
		case 'large':
			return sizeOf(a) >= LARGE_BYTES;
		case 'recent':
			return a.installed !== null && now() - a.installed < RECENT_DAYS * 86400;
		case 'dev':
			return a.source.kind === 'Pkg' || a.source.kind === 'Wsl';
		default:
			return a.tag === view;
	}
}

function visibleTop(a: App): boolean {
	if (a.parent && inventory.map.has(a.parent)) return false; // shown under its parent
	if (!policy.pro) return !policy.unsafe(a); // Basic: only what is safe to remove
	return prefs.showSystem || !(a.flags.system || a.flags.update);
}

/** Top-level entries Basic mode hides (for the sidebar note). */
export function hiddenInBasic(): number {
	let n = 0;
	for (const a of inventory.map.values()) if (!(a.parent && inventory.map.has(a.parent)) && policy.unsafe(a)) n++;
	return n;
}

function cmp(key: SortKey, a: App, b: App): number {
	switch (key) {
		case 'name':
			return a.name.localeCompare(b.name);
		case 'publisher':
			return (a.publisher ?? '').localeCompare(b.publisher ?? '');
		case 'version':
			return (a.version ?? '').localeCompare(b.version ?? '', undefined, { numeric: true });
		case 'size':
			return sizeOf(a) - sizeOf(b);
		case 'installed':
			return (a.installed ?? 0) - (b.installed ?? 0);
		case 'source':
			return sourceLabel(a).localeCompare(sourceLabel(b));
		case 'last_used': {
			// Unknown always after dated entries, in both directions.
			const x = a.last_used.at, y = b.last_used.at;
			if (x === null && y === null) return a.name.localeCompare(b.name);
			if (x === null) return Infinity;
			if (y === null) return -Infinity;
			return x - y;
		}
	}
}

class ViewState {
	view = $state<View>('all');
	source = $state<SourceGroup | null>(null);
	search = $state('');
	sort = $state<SortKey>('last_used');
	desc = $state(false);
	selection = new SvelteSet<string>();
	expanded = new SvelteSet<string>();
	focused = $state<string | null>(null);
	anchor: string | null = null;
	private back: Nav[] = [];
	private fwd: Nav[] = [];
	navVersion = $state(0);

	go(view: View, source: SourceGroup | null = null) {
		if (view === this.view && source === this.source) return;
		this.back.push({ view: this.view, source: this.source });
		this.fwd = [];
		this.view = view;
		this.source = source;
		this.selection.clear();
		this.navVersion++;
	}
	goBack() {
		const n = this.back.pop();
		if (!n) return;
		this.fwd.push({ view: this.view, source: this.source });
		this.view = n.view;
		this.source = n.source;
		this.navVersion++;
	}
	goForward() {
		const n = this.fwd.pop();
		if (!n) return;
		this.back.push({ view: this.view, source: this.source });
		this.view = n.view;
		this.source = n.source;
		this.navVersion++;
	}
	get canBack() {
		this.navVersion;
		return this.back.length > 0;
	}
	get canForward() {
		this.navVersion;
		return this.fwd.length > 0;
	}

	setSort(k: SortKey) {
		if (this.sort === k) this.desc = !this.desc;
		else {
			this.sort = k;
			this.desc = k === 'size' || k === 'installed';
		}
	}

	/** Filtered, sorted, tree-flattened rows. */
	rows = $derived.by((): Row[] => {
		inventory.version;
		const q = this.search.trim().toLowerCase();
		const match = (a: App) =>
			!q || a.name.toLowerCase().includes(q) || (a.publisher ?? '').toLowerCase().includes(q) || sourceLabel(a).toLowerCase().includes(q);
		const sign = this.desc ? -1 : 1;
		const key = this.sort;
		const sorter = (a: App, b: App) => {
			const c = cmp(key, a, b);
			// keep unknown last-used at the bottom regardless of direction
			if (key === 'last_used' && (a.last_used.at === null) !== (b.last_used.at === null)) return c;
			return sign * c;
		};
		const top: App[] = [];
		for (const a of inventory.map.values()) {
			if (!visibleTop(a) || !inView(a, this.view)) continue;
			if (this.source && group(a) !== this.source) continue;
			if (!match(a)) continue;
			top.push(a);
		}
		top.sort(sorter);
		const out: Row[] = [];
		for (const a of top) {
			const kids = (inventory.children.get(a.id) ?? []).filter((id) => {
				const c = inventory.map.get(id);
				return policy.pro || (c && !policy.unsafe(c));
			});
			out.push({ app: a, depth: 0, hasChildren: kids.length > 0 });
			if (kids.length && this.expanded.has(a.id)) {
				for (const id of kids) {
					const c = inventory.map.get(id);
					if (c) out.push({ app: c, depth: 1, hasChildren: false });
				}
			}
		}
		return out;
	});

	/** Counts per view and per source group for the sidebar. */
	counts = $derived.by(() => {
		inventory.version;
		const views: Record<string, number> = {};
		const groups: Record<string, { n: number; bytes: number }> = {};
		let all = 0;
		for (const a of inventory.map.values()) {
			if (!visibleTop(a)) continue;
			all++;
			for (const v of ['unused', 'large', 'recent', 'dev', 'keep', 'review', 'remove'] as View[]) if (inView(a, v)) views[v] = (views[v] ?? 0) + 1;
			const g = (groups[group(a)] ??= { n: 0, bytes: 0 });
			g.n++;
			g.bytes += sizeOf(a);
		}
		views.all = all;
		return { views, groups };
	});

	selectedApps(): App[] {
		return [...this.selection].map((id) => inventory.map.get(id)).filter((a): a is App => !!a);
	}

	click(id: string, e: { ctrlKey: boolean; shiftKey: boolean }) {
		if (e.shiftKey && this.anchor) {
			const ids = this.rows.map((r) => r.app.id);
			const [i, j] = [ids.indexOf(this.anchor), ids.indexOf(id)].sort((x, y) => x - y);
			if (i >= 0 && j >= 0) {
				if (!e.ctrlKey) this.selection.clear();
				for (const x of ids.slice(i, j + 1)) this.selection.add(x);
			}
		} else if (e.ctrlKey) {
			if (this.selection.has(id)) this.selection.delete(id);
			else this.selection.add(id);
			this.anchor = id;
		} else {
			this.selection.clear();
			this.selection.add(id);
			this.anchor = id;
		}
		this.focused = id;
	}

	selectAll() {
		for (const r of this.rows) this.selection.add(r.app.id);
	}
}

export const vs = new ViewState();
