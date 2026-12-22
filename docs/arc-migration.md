# Bring Arc links into Elaris

Elaris can bring over bookmarks, open web tabs and, if selected, browsing history. It does not recreate live Spaces, profiles, split layouts, signed-in sessions, extensions or passwords. Keep a working browser and a separate backup. Elaris is experimental.

## Back up first

1. If Arc still opens, use [Arc’s export option](https://arc.net/) and separately save any important open links. Verify you can access your passwords and account recovery methods outside Arc.
2. On macOS, quit Arc. In Finder, press **Shift-Command-G** and enter `~/Library/Application Support/Arc/`. Copy `StorableSidebar.json` to a private backup location. Do not move or edit the original. If Arc no longer opens, look for the file or a backup before uninstalling anything.
3. Keep exports private. Sidebar files can contain sensitive URLs. Never attach the file or a password export to a bug report.

## Import links

Open **Settings → Bookmarks** in Elaris. These actions are separate:

- **Switch from Arc:** use **Import** beside Arc. With **Include open tabs** on, Elaris restores favorites, pins and unpinned web tabs into the current window. Pages load when selected. Space and folder names label groups, not separate identities. **Include browsing history** applies only to the next browser import and brings up to 50,000 recent addresses from the most recent Chromium profile.
- **Bookmarks only:** switch off both options before importing, or use **Import from a file → Choose File** and select the saved `StorableSidebar.json`. This brings over favorites, pinned tabs and folders. A standard bookmarks HTML file also works with **Choose File**. Do not select an entire export archive.
- **Unpinned tabs as bookmarks:** under **Recover unpinned Arc tabs**, click **Choose Sidebar** and select the saved `StorableSidebar.json`. This reads links still listed in unpinned sections, not archived tabs or browsing history. It does not open the links.

## Check the result

Look in **Other bookmarks** for **Imported from Arc** and **Imported from Arc Unpinned Tabs**. The latter groups links by Space. These are bookmark folders, not isolated browser profiles. Links from different Spaces with the same folder name may share a folder.

Compare important links with your backup. Repeating an import skips identical URLs in the same destination folder. The counts describe the bookmarks Elaris processed, not every tab Arc ever held. Use **Export bookmarks** to save an HTML copy you can open in another browser.
