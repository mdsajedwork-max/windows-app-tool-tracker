## 1. Engine

- [x] 1.1 `engine/junk.rs`: left-behind scan, groups, ratings, last-scan state, clean with company and mode checks; commands `junk_scan`, `junk_clean` (D1–D4). Verify: unit tests for rating and for the installed-app skip; ignored diagnostic lists this PC's junk.

## 2. UI

- [x] 2.1 Cleaner view, sidebar item, store, confirm dialog, Basic filtering (D5). Verify: `npm run check` has 0 errors.

## 3. Ship

- [x] 3.1 Build, install, check the real scan for wrong Safe ratings.
