import { Channel, invoke } from '@tauri-apps/api/core';
import type { App, Ev } from './types';
import { backup } from './backup.svelte';

export interface TierState {
	state: string;
	ms: number;
	count: number;
}
export interface QueueItem {
	id: string;
	name: string;
	state: string;
	msg: string | null;
}

/** Live inventory fed by engine batches. The Map is not reactive; `version` bumps once per batch. */
class Inventory {
	map = new Map<string, App>();
	/** Apps removed during this session, kept so the preview pane can still show them and their leftovers. */
	removed = new Map<string, App>();
	children = new Map<string, string[]>();
	version = $state(0);
	loaded = $state(false);
	tiers = $state<Record<number, TierState>>({});
	errors = $state<{ source: string; msg: string }[]>([]);
	deep = $state<{ done: number; total: number; phase: string } | null>(null);
	elevation = $state('unknown');
	queue = $state<QueueItem[]>([]);
	leftovers = $state<Record<string, { app: App; folders: [string, number][] }>>({});

	get busy() {
		const tiersRunning = Object.values(this.tiers).some((t) => t.state === 'running');
		const deepRunning = this.deep !== null && this.deep.phase !== 'done' && this.deep.phase !== 'unavailable';
		const queueRunning = this.queue.some((q) => ['waiting', 'running', 'input'].includes(q.state));
		return tiersRunning || deepRunning || queueRunning;
	}

	get(id: string): App | undefined {
		return this.map.get(id) ?? this.removed.get(id);
	}

	private rebuildChildren() {
		this.children.clear();
		for (const a of this.map.values()) {
			if (a.parent && this.map.has(a.parent)) {
				const list = this.children.get(a.parent) ?? [];
				list.push(a.id);
				this.children.set(a.parent, list);
			}
		}
	}

	apply(batch: Ev[]) {
		let structure = false;
		for (const ev of batch) {
			switch (ev.t) {
				case 'Upsert':
					if (this.map.get(ev.app.id)?.parent !== ev.app.parent) structure = true;
					this.map.set(ev.app.id, ev.app);
					this.removed.delete(ev.app.id);
					break;
				case 'Remove': {
					const a = this.map.get(ev.id);
					if (a) this.removed.set(ev.id, a);
					this.map.delete(ev.id);
					structure = true;
					break;
				}
				case 'Tier':
					this.tiers[ev.tier] = { state: ev.state, ms: ev.ms, count: ev.count };
					if (ev.state === 'done' && ev.tier >= 1) this.loaded = true;
					break;
				case 'Error':
					this.errors = [...this.errors.slice(-49), { source: ev.source, msg: ev.msg }];
					break;
				case 'Deep':
					this.deep = { done: ev.done, total: ev.total, phase: ev.phase };
					break;
				case 'Elevation':
					this.elevation = ev.state;
					break;
				case 'Queue': {
					const i = this.queue.findIndex((q) => q.id === ev.id);
					const item = { id: ev.id, name: ev.name, state: ev.state, msg: ev.msg };
					if (i >= 0) this.queue[i] = item;
					else this.queue.push(item);
					break;
				}
				case 'Leftovers':
					this.leftovers[ev.app.id] = { app: ev.app, folders: ev.folders };
					break;
				case 'Restore':
					backup.onEvent(ev.idx, ev.state, ev.msg);
					break;
			}
		}
		if (structure || batch.some((e) => e.t === 'Upsert')) this.rebuildChildren();
		if (this.map.size > 0) this.loaded = true;
		this.version++;
	}

	start() {
		const ch = new Channel<Ev[]>();
		ch.onmessage = (b) => this.apply(b);
		invoke('start', { channel: ch });
	}

	clearFinishedQueue() {
		this.queue = this.queue.filter((q) => ['waiting', 'running', 'input'].includes(q.state));
	}
}

export const inventory = new Inventory();
