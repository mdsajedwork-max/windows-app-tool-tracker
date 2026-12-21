import { invoke } from '@tauri-apps/api/core';
import type { App } from './types';

interface Policy {
	pro: boolean;
	managed_device: boolean;
	org: string | null;
}

/** Basic/Pro mode and what the organization enforces. The backend checks both on every removal. */
class PolicyState {
	pro = $state(false);
	managedDevice = $state(false);
	org = $state<string | null>(null);

	async load() {
		const p = await invoke<Policy>('get_policy');
		this.pro = p.pro;
		this.managedDevice = p.managed_device;
		this.org = p.org;
	}
	async setPro(on: boolean) {
		await invoke('set_pro', { on });
		this.pro = on;
	}
	/** Hidden in Basic: system parts, updates, protected runtimes/drivers, company-managed apps. */
	unsafe(a: App): boolean {
		return a.flags.system || a.flags.update || a.flags.protected || a.flags.managed;
	}
	/** Why it cannot be removed right now, or null. */
	block(a: App): string | null {
		if (a.flags.managed) return `Required by ${this.org ?? 'your organization'}: company-managed`;
		if (a.flags.protected && !(a.unlocked && this.pro)) return 'Protected: runtime, driver or system component.';
		return null;
	}
}

export const policy = new PolicyState();
