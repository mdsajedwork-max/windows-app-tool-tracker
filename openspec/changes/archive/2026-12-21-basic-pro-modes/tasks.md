## 1. Engine

- [x] 1.1 `engine/company.rs` with device, product-code, org and agent signals; `Flags.managed` set in `upsert`; refresh before full scans (D1, D2). Verify: unit test for code normalisation and agent matching only on managed devices; ignored diagnostic prints this PC's signals and managed apps.
- [x] 1.2 Mode in cache meta, `get_policy` / `set_pro`, `cleanup::block` used by plan, queue and unlock (D3, D4). Verify: unit test: managed blocked in Pro, protected+unlocked blocked in Basic and allowed in Pro.
- [x] 1.3 Installer `company` advice and recycle checks (D5). Verify: unit test for company and system refusal by mode.

## 2. UI

- [x] 2.1 Policy store, sidebar mode switch with Pro confirmation and org line, Basic filtering, Company badge, Preview pane lock text, Installers filtering and locked rows (D6). Verify: `npm run check` has 0 errors.

## 3. Ship

- [x] 3.1 Build, install through the user's terminal; check on real data that FortiClient VPN, RustDesk, Intune Management Extension and CrowdStrike are company-managed and that Basic hides runtimes.
