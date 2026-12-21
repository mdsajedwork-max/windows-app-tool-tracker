// Copies the built helper to where Tauri's externalBin expects it (name + target triple).
import { copyFileSync, mkdirSync } from 'node:fs';

const profile = process.argv[2] ?? 'release';
mkdirSync('src-tauri/binaries', { recursive: true });
copyFileSync(
	`src-tauri/target/${profile}/toolshed-helper.exe`,
	'src-tauri/binaries/toolshed-helper-x86_64-pc-windows-msvc.exe'
);
