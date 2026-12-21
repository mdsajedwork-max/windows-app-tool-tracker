# Trip Point design system

> **Toolshed (this repo) fork.** Tokens live in `design/tokens.css` (copied once from Trip Point, no sync script; edit there). Desktop additions, which override the mobile rules below where they conflict:
>
> | Addition | Value | Use |
> |---|---|---|
> | `--row-h` (`h-row`) | 40px comfortable (default), 32px under `[data-density="compact"]` | list rows; set in Settings. Buttons, floating bar and titlebar controls keep ≥ 44px. |
> | `warn` | `#C27803` / `#F0B429` | low-confidence last used, "needs your input", warnings |
> | `protected` | `#4F6BD8` / `#7D95F0` | protected (runtime/driver/system) marker |
> | `pane` / `chrome` | translucent surface / translucent sidebar tint | content pane and window chrome over the Windows Mica backdrop |
> | `num` utility | system UI font + `tabular-nums` | sizes, dates, counts (Urbanist has no tabular figures) |
> | content pane radius | `rounded-tile` (16) | main pane, flyouts |
> | `h-titlebar`, `w-sidebar`, `w-preview`, `max-h-flyout`, `max-h-dialog` | 52px, 260px, 300px, 70vh, 80vh | layout sizes |
>
> Not used here: photos-first, bottom dock, flags, mobile breakpoints. Hover is fine (desktop, mouse) but every action is also reachable by keyboard.

Mobile-first travel app UI with one green accent, lots of white space, photos first and glass over photos.
> **Status:** tokens, theme, liquid glass and the user app's components are built; agency and admin have not started their UI. Planned parts not built yet are marked so below; the original build plan is in `openspec/changes/design-system-foundation/`.

Shared by all three apps (user, agency, admin). **Shared:** this file, its rules, and the styles in `design/tokens.css` (Tailwind v4 `@theme` tokens, theme and glass modes), which each app copies to `src/design-tokens.css` (`npm run sync:design`, runs automatically before dev, check and build) and imports from its `src/routes/layout.css`. Edit only `design/tokens.css`; the copies are generated and committed so each app deploys on its own. **Not shared:** components and functions; each app builds its own, following these rules. Each app gets its own style guide page at **`/design`**.

## Rules

1. **Tokens only.** Never write hex colours or Tailwind arbitrary values (`w-[...]`, `bg-[...]`) in components or routes. Need a new value? Add a token to `design/tokens.css` and document it here (it then applies to all three apps). A `npm run lint:design` check will enforce this.
2. **Use the components.** Screens compose `src/lib/components/**`; they do layout only. Don't restyle a primitive from outside; add a variant to it.
3. **Mobile first.** Write the base classes for mobile, then add `md:` / `lg:` / `xl:` only where something changes.
4. **Themes swap values, not classes.** Dark mode redefines the same tokens. Don't sprinkle `dark:` classes; use `dark:` only for things that truly differ (e.g. light vs dark map image).
5. **Icons:** only `@hugeicons/core-free-icons` via `HugeiconsIcon`. **Flags:** `flag-icons` classes (`fi fi-ch`), never emoji.
6. **Accessibility:** touch targets ≥ 44px (`size-11` / `min-h-11`), visible focus (global `:focus-visible`), icon-only buttons need `label`, nothing may require hover.

## Tokens

| Token (class) | Light | Dark | Use |
|---|---|---|---|
| `primary` | `#2E9E5B` | `#3DBA6F` | CTA, active nav, links, selected chip border |
| `primary-ink` | `#FFFFFF` | `#0F1412` | text/icons on primary |
| `surface` | `#FFFFFF` | `#0F1412` | page, cards, sheet |
| `surface-muted` | `#F3F4F3` | `#1A211E` | segment track, hover, placeholders |
| `surface-sunken` | `#E8EAE8` | `#070A09` | gaps between full-width cards in lists (Home, Agencies) |
| `scrim` | `#000000` | `#000000` | behind full-screen photos (photo viewer) |
| `ink` | `#111111` | `#F2F4F3` | main text |
| `ink-muted` | `#8A8F8C` | `#8E9692` | secondary text |
| `alert` | `#F0522D` | `#FF6A47` | notification dot, map pin, saved heart |
| `star` | `#F5B800` | `#F5B800` | rating star |
| `accent` | `#F97316` | `#FB923C` | section header icons: filled outer shape (inner shapes use `star`) |
| `border` | `#E6E8E7` | `#26302B` | hairlines, chip borders |
| `glass-ink` | white | white | text on glass (becomes `ink` when transparency is reduced) |

**Radius:** `rounded-tile` 16 (chips, map, captions) · `rounded-card` 28 (place cards) · `rounded-sheet` 32 (sheet) · `rounded-pill` (buttons, segments, nav, badges).

**Type** (Urbanist): `text-display` 24 (`lg:text-display-lg` 32) · `text-price` 22 · `text-section` 16 · `text-body` 14 · `text-caption` 12.

**Spacing:** Tailwind's 4px scale on an 8pt rhythm. Page gutter `px-4 md:px-6 lg:px-10`, content `max-w-page` (1440px, centred).

## Theme and glass

`data-theme` on `<html>` is set before first paint by an inline script in `src/app.html` and changed through `src/lib/state/prefs.svelte.ts` (`setTheme`, saved as `tp-theme`; user app: Settings > Appearance).

- Theme: `light` · `dark` · `system` (default, follows the OS live).
- **Glass is liquid glass (Apple style), not frosted glassmorphism:** nearly clear, the backdrop bent at the rim like a lens, a light blur, boosted colour, a bright inner rim (dimmer in dark) and a soft shadow. The lens is the SVG filter `#liquid-glass` in `src/app.html`, used through `--glass-filter`.
- Glass utilities:
  - `glass`: liquid glass. Icon buttons and Sign in over the hero, the photo viewer's close button, the floating pills (dock, AI bubble, Save bar; these add surface tint so their icons stay readable over any content).
  - `glass-solid`: frosted, mostly opaque surface for full-width bars and small badges (top bar, hero bar once collapsed, rating badges). No refraction: a lens across a whole bar distorts too much.
- **Browser support:** refraction (`url()` in `backdrop-filter`) works in Chromium only (Chrome, Edge, Android TWA). Elsewhere the inline script sets `data-glass-refract="off"`: blur + rim highlights instead.
- `prefers-reduced-transparency: reduce` turns every glass surface solid.
- Text on photos: put a scrim (`bg-linear-to-t from-black/50`) under glass captions.

## Responsive

| Name | Width | Prefix |
|---|---|---|
| mobile (primary) | < 768 | none |
| tablet | ≥ 768 | `md:` |
| laptop | ≥ 1024 | `lg:` |
| desktop | ≥ 1280 | `xl:` |

| Part | Mobile | Tablet | Laptop+ |
|---|---|---|---|
| `BottomDock` | floating liquid-glass pill at the bottom (+ AI bubble) | same | same |
| Package / agency / post lists | 1 col, edge to edge with off-white gaps | 2 cols, rounded cards | 3 (`lg`), 4 (`xl`) |
| Package, agency, profile pages | photo first, edge to edge | one centred column (`max-w-3xl`), rounded photo | same |
| Tag rows (`Tag`) | horizontal scroll | same | same |
| Page actions (Book now, Save) | `FloatingBar` in the dock's place | same | same |
| `TopBar` / `HeroTopBar` | logo left; bell + profile (settings on Profile) or Sign in right | same | same |

Hover effects are fine (Tailwind v4 `hover:` only applies on hover-capable devices) but must never be the only way to reach something.

## Components

Built in the user app (each app keeps its own copies). Planned but not built yet: `BottomSheet`, `MapPreview`, a side rail for laptops.

**Primitives** (`src/lib/components/ui/`): `Button` (primary · secondary, `icon`, `href` makes a link) · `IconButton` (plain · glass, `dot`) · `SegmentedControl` (radio group, arrow keys) · `Avatar` (initials fallback) · `Tag` (icon + short fact) · `Img` (placeholder until loaded) · `Skeleton` · `LoadFailed` (Retry line) · `SectionHeader` (two-colour icon, title, subtitle, slot on the right) · `ShareButton` · `Logo` · `FloatingBar` + `FloatingPill` (liquid glass bottom bar) · `DockLink`.

**Blocks** (`src/lib/components/blocks/`): `TopBar` (`back`) · `HeroTopBar` (photo hero that collapses into the bar) · `HeroSearch` · `AccountActions` (bell, profile or settings, Sign in) · `BottomDock` · `PackageCard` (own skeleton per missing field) · `PhotoSlider` (swipe gallery + full-screen viewer) · `ItineraryRoute`.

**Features** (`src/lib/features/`): page-specific pieces (package-feed, package-details, agency-profile, blog, search, notifications, profile, settings). See ARCHITECTURE.md.

## Loading placeholders

- Every placeholder uses the `skeleton` utility (`apps/user/src/routes/layout.css`): `surface-muted` with a soft lighter band sweeping across (1.6 s loop); reduced motion: a slow breathe (opacity) instead. No `animate-pulse`.
- A placeholder has the **same shape and position** as what replaces it. Cards draw their own placeholder when given no data (`<PackageCard />`, `<AgencyListCard />`, `<PostCard />`), so a layout change updates both.
- Text lines: `ui/Skeleton` sized with classes; images: `ui/Img` shows the skeleton until loaded.

## Checks (once built)

```
npm run check
npm run lint:design
npm run build
```
