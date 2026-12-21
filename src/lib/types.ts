export type Source =
	| { kind: 'Registry'; hive: string; key: string }
	| { kind: 'Appx'; family: string; full_name: string }
	| { kind: 'Pkg'; mgr: string; name: string; tool: string | null }
	| { kind: 'Wsl'; name: string }
	| { kind: 'Portable'; path: string };

export type Size = { t: 'Unknown' } | { t: 'Estimated'; v: number } | { t: 'Measured'; v: number };

export interface Link {
	id: string;
	name: string;
	why: string;
}

export interface Launcher {
	name: string;
	id: string | null;
	n: number;
	last: number;
	/** Typed in a terminal hosted by this app (still a direct launch). */
	terminal: boolean;
}

export interface UsageReport {
	since: number;
	d7: number;
	i7: number;
	d30: number;
	i30: number;
	secs30: number;
	/** 12 weeks, oldest first: [direct, indirect] */
	weeks: [number, number][];
	launchers: Launcher[];
	ua: { runs: number; focus_n: number; focus_ms: number; last: number } | null;
	pf: { runs: number; times: number[] } | null;
	rate: number | null;
	basis: string;
	used_by: Link[];
	uses: Link[];
}
export type Confidence = 'High' | 'Low' | 'Unknown';

export interface App {
	id: string;
	parent: string | null;
	name: string;
	publisher: string | null;
	version: string | null;
	source: Source;
	install_dir: string | null;
	exes: string[];
	icon_src: string | null;
	size: Size;
	installed: number | null;
	last_used: { at: number | null; confidence: Confidence; signals: { kind: string; at: number }[] };
	uninstall: 'Silent' | 'Interactive' | 'PkgMgr' | 'Recycle' | 'None';
	flags: { system: boolean; update: boolean; protected: boolean; destructive: boolean; managed: boolean };
	tag: string | null;
	unlocked: boolean;
}

export type Ev =
	| { t: 'Upsert'; app: App }
	| { t: 'Remove'; id: string }
	| { t: 'Tier'; tier: number; state: string; ms: number; count: number }
	| { t: 'Error'; source: string; msg: string }
	| { t: 'Deep'; done: number; total: number; phase: string }
	| { t: 'Elevation'; state: string }
	| { t: 'Queue'; id: string; name: string; state: string; msg: string | null }
	| { t: 'Leftovers'; app: App; folders: [string, number][] }
	| { t: 'Restore'; idx: number; state: string; msg: string | null };

export interface RestoreRow {
	idx: number;
	name: string;
	publisher: string | null;
	version: string | null;
	via: string;
	detail: string;
	status: 'installed' | 'ready' | 'setup' | 'manual';
}

export interface PlanItem {
	id: string;
	name: string;
	size: number;
	warning: string | null;
}

export interface Plan {
	items: PlanItem[];
	blocked: PlanItem[];
	total: number;
	restore_point: boolean;
}

export type InstallStatus = 'installed' | 'other' | 'none';

export interface Installer {
	path: string;
	kind: 'msi' | 'msix' | 'exe';
	size: number;
	modified: number;
	name: string;
	version: string | null;
	publisher: string | null;
	product_code: string | null;
	status: InstallStatus;
	app_id: string | null;
	app_name: string | null;
	app_version: string | null;
	advice: Advice;
	reason: string;
}

export type Advice = 'keep' | 'delete' | 'review' | 'system' | 'company';

export type View = 'all' | 'unused' | 'large' | 'recent' | 'dev' | 'keep' | 'review' | 'remove' | 'installers' | 'cleaner';

export interface Junk {
	path: string;
	name: string;
	group: 'leftover' | 'temp' | 'crash' | 'cache';
	size: number;
	files: number;
	modified: number;
	safety: 'safe' | 'review' | 'company';
	reason: string;
	machine: boolean;
}
export interface Cleaned {
	path: string;
	ok: boolean;
	msg: string;
}
export type SourceGroup = 'desktop' | 'store' | 'pkgmgr' | 'dev' | 'vscode' | 'wsl' | 'portable';
export type SortKey = 'name' | 'publisher' | 'version' | 'size' | 'last_used' | 'installed' | 'source';
export type ViewMode = 'details' | 'compact' | 'grid';
