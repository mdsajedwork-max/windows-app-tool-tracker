import type { App, SourceGroup } from './types';

export function bytes(n: number): string {
	if (n <= 0) return '—';
	const u = ['B', 'KB', 'MB', 'GB', 'TB'];
	const i = Math.min(u.length - 1, Math.floor(Math.log(n) / Math.log(1024)));
	const v = n / 1024 ** i;
	return `${v >= 100 || i === 0 ? v.toFixed(0) : v.toFixed(1)} ${u[i]}`;
}

export function sizeOf(a: App): number {
	return a.size.t === 'Unknown' ? 0 : a.size.v;
}

export function sizeText(a: App): string {
	if (a.size.t === 'Unknown') return '—';
	return (a.size.t === 'Estimated' ? '~' : '') + bytes(a.size.v);
}

const DAY = 86400;

export function ago(t: number | null): string {
	if (!t) return 'unknown';
	const d = (Date.now() / 1000 - t) / DAY;
	if (d < 1) return 'today';
	if (d < 2) return 'yesterday';
	if (d < 30) return `${Math.floor(d)} days ago`;
	if (d < 365) return `${Math.floor(d / 30)} mo ago`;
	return `${(d / 365).toFixed(d < 730 ? 1 : 0)} yr ago`;
}

export function date(t: number | null): string {
	if (!t) return '—';
	return new Date(t * 1000).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
}

/** 42 -> "<1m", 3700 -> "1h 1m", 200000 -> "2d 7h" */
export function dur(secs: number): string {
	const m = Math.floor(secs / 60);
	if (m < 1) return '<1m';
	if (m < 60) return `${m}m`;
	const h = Math.floor(m / 60);
	if (h < 24) return `${h}h ${m % 60}m`;
	return `${Math.floor(h / 24)}d ${h % 24}h`;
}

/** Runs per week, readable: 0.04 -> "less than 1 a month", 0.5 -> "2 a month", 3.24 -> "3.2 a week" */
export function rate(perWeek: number): string {
	if (perWeek < 0.23) return 'less than 1 a month';
	if (perWeek < 1) return `${Math.round(perWeek * 4.35)} a month`;
	return `${perWeek < 10 ? perWeek.toFixed(1).replace(/\.0$/, '') : Math.round(perWeek)} a week`;
}

export function group(a: App): SourceGroup {
	const s = a.source;
	if (s.kind === 'Registry') return 'desktop';
	if (s.kind === 'Appx') return 'store';
	if (s.kind === 'Wsl') return 'wsl';
	if (s.kind === 'Portable') return 'portable';
	if (s.mgr === 'scoop' || s.mgr === 'choco') return 'pkgmgr';
	if (s.mgr === 'vscode') return 'vscode';
	return 'dev';
}

export const GROUP_LABEL: Record<SourceGroup, string> = {
	desktop: 'Desktop apps',
	store: 'Store apps',
	pkgmgr: 'Scoop & Choco',
	dev: 'npm · pip · cargo · go',
	vscode: 'VS Code extensions',
	wsl: 'WSL',
	portable: 'Portable'
};

export function sourceLabel(a: App): string {
	const s = a.source;
	switch (s.kind) {
		case 'Registry':
			return s.hive === 'HKCU' ? 'User' : 'System';
		case 'Appx':
			return 'Store';
		case 'Wsl':
			return 'WSL';
		case 'Portable':
			return 'Portable';
		case 'Pkg':
			return s.mgr;
	}
}

export const UNUSED_DAYS = 180;
export const LARGE_BYTES = 500 * 1024 * 1024;
export const RECENT_DAYS = 30;
