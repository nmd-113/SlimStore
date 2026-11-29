# Changelog

## 1.0.2

Windows displays version `1.0.2.0`.

- Combine categories and collections in Discover. **Show more apps** appends WinGet results below the curated picks, including when All categories is selected.
- Reflow grids during resize, with up to five columns on wide windows. Restore the first row when everything fits and keep the Discover heading above the action buttons on narrow windows.
- Show an immediate notice when WinGet is missing and offer Microsoft's repair flow in Settings.
- Install Scoop through Settings and detect successful setup. Verified Scoop installs use the official manifest pinned to the reviewed commit. Show verified installed versions for Scoop results.
- Load known icons before descriptions and add checksum-pinned links for 135 non-curated WinGet apps. Try verified project paths earlier and skip duplicate requests.
- Show progress during batch review and check up to three packages in parallel. Package changes still run one at a time.
- Simplify package details and remove the screenshot gallery, which frequently had no images from verified sources.

## 1.0.1

Windows displays version `1.0.1.0`.

- Load descriptions and icons for visible search results from exact package metadata and verified artwork sources. Descriptions get priority over slower icon probes.
- Show catalog metadata and validated links in Details while WinGet checks installed state. Back restores the correct package immediately.
- Fetch screenshots on demand in Details, including for live search results.
- Use **Save settings locally** and **Cache app icon and data locally** to keep icons, descriptions, and public package details between launches.
- Click an eligible card or row to toggle selection and use **Details** to open its overview. Find **Clear selection** beside the main actions.
- Keep overview links on one row, fix screenshot preview controls, and refresh Downloads progress when installer output changes.
- Verify that a renamed executable can reuse its portable settings and caches.

## 1.0.0

First stable Windows x64 release. Windows displays version `1.0.0.0`.

- Browse, search, and manage apps from the WinGet community source through a portable single EXE.
- Search Scoop Main and Extras when WinGet returns no matches. Use **Also search Scoop** from other search results.
- Review selected installs, uninstalls, and updates before they enter the operation queue.
- Load app icons on demand and keep them in memory. Use Settings to control online artwork and optional portable storage.
- Read artwork credits and source availability in quiet dialogs.
