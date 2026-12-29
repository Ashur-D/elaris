# Using Elaris

Elaris is a free, open-source (GPL-3.0) browser inspired by Arc, written in Rust for macOS and Linux.
It uses the Ladybird web engine, not Chromium, WebKit or Gecko. It is not affiliated with Ladybird.

This guide describes the released version, 0.4.0 (public beta, December 2026). Features under
"Coming after 0.4.0" are not in a release yet. Cmd/Ctrl means Command on macOS and Ctrl on Linux.
Alt is Option on macOS.

## Basics and common questions

- **Is it ready for daily use?** It is in public beta. Expect bugs, slow spots and sites that don't work. Keep another browser and back up your data.
- **Which systems?** Apple Silicon Macs on macOS 14.4 or newer, and 64-bit Linux (x86-64 and ARM64) with glibc 2.39 or newer and a Vulkan driver. No Intel Mac, Windows, iOS or Android version, and no announced dates for them.
- **Where do I download it?** https://github.com/obliqueco/elaris/releases. macOS: open the DMG and drag Elaris to Applications. Linux: AppImage, .deb, .rpm or tarball. No Flatpak or AUR package yet.
- **How do I update?** Settings → About → Software updates. On .deb or .rpm installs, install the newer package file or use APT or DNF.
- **The Linux AppImage won't update from 0.2.0.** Known problem: Restart to update closes Elaris without installing. Close Elaris, download the newest AppImage from the releases page, replace the old file and run chmod +x on it. Tabs and settings carry over. macOS, .deb and .rpm are not affected.
- **MP4 videos don't play on Linux, but WebM does.** Install the system codecs, then reopen Elaris. Ubuntu 24.04: sudo apt install libavcodec60. Fedora 44: sudo dnf install libavcodec-free.
- **Can I import from my browser?** Yes, during setup or in Settings → Bookmarks & import: Arc, Dia, Ardia, Safari, Chrome, Firefox, Brave, Edge, Vivaldi, Opera, Chromium, Helium, Zen, LibreWolf, Waterfox and Floorp. Bookmarks, open tabs and history can come over. Each browser profile is imported separately, and saved windows or workspaces become spaces, up to 16 profiles and 16 spaces in a window. Passwords, sign-ins, extensions and split layouts cannot.
- **Does it have a password manager or autofill?** No. macOS Passwords autofill is a requested feature (issue 745).
- **Do passkeys work?** Elaris can create and use its own passkeys, a security key, or a phone by QR code with Bluetooth on. Passkeys from iCloud Keychain and other browsers are not available, and Elaris passkeys don't sync.
- **Does it sync between devices?** No. Profiles, bookmarks and settings stay on the device.
- **Does it support extensions?** Yes, Firefox extensions, though they aren't tested on Elaris and some won't work. See Extensions.
- **Will it get AI features?** No, never, not even as an option. A command-line tool may one day let outside tools use the browser, but AI stays outside Elaris.
- **Does it collect data?** No telemetry, analytics or automatic crash reports.
- **How do I report a bug or suggest something?** Ask Aris to file it, use /issue, or use Send feedback in the sidebar. Security problems go only to https://github.com/obliqueco/elaris/security/advisories/new.
- **How do I build it?** Clone the repository, then ./elaris setup --ui --run for the interface only or ./elaris setup --run for the full browser. See SETUP.md and CONTRIBUTING.md.
- **Does it have developer tools?** Yes, since 0.4.0: a docked panel with Elements, Console, Sources and Network. Ctrl+Shift+I on Linux, Cmd+Option+I on macOS. The Performance Inspector is now Ctrl+Shift+Alt+I on Linux and Cmd+Shift+I on macOS.
- **The PDF Save button does nothing.** That was 0.3.0. Update to 0.4.0; if it still happens, say so on issue 841.
- **A site is broken.** Reload. Then open site controls in the address bar and turn Elaris Shields off for that site. If it still fails, it may be an engine limit; file an issue with the address, OS and version.

## Window layout

- **Vertical (default):** a sidebar holds, from the top, the toolbar buttons, address bar, favourites, pinned tabs and folders, regular tabs, then the bottom buttons and the space switcher. Drag the sidebar's edge to resize it. Cmd/Ctrl+S hides or shows it; move the pointer to the window edge to reveal a hidden sidebar.
- **Horizontal:** tabs run across the top. Compact puts tabs and address bar in one row.
- **Address bar:** type a web address or a search. Cmd/Ctrl+L focuses it. Type > first, or press Cmd/Ctrl+K, to search every command. Type an engine's keyword and a space to use that engine once.
- **New Tab:** Cmd/Ctrl+T. In the vertical layout it opens a floating search bar rather than a page. In the horizontal layout it opens a tab.
- **Customize the toolbar:** right-click the sidebar → Customize Toolbar…, then drag buttons on or off. Reset restores the defaults.
- **Built-in pages:** elaris://settings, elaris://history, elaris://bookmarks, elaris://downloads, elaris://extensions, elaris://processes (Task Manager), elaris://about.

## Tabs

- **Favourites** are icons at the top for sites you always want. Right-click a tab → Add to Favourites, or Cmd/Ctrl+Shift+B.
- **Pinned tabs** stay between sessions and remember their page. Cmd/Ctrl+Shift+P pins or unpins. Closing one with Cmd/Ctrl+W normally resets it, puts it to sleep and switches away. Cmd/Ctrl+Shift+W really closes it. Cmd/Ctrl+Shift+H returns to its pinned page. Right-click → Replace Pinned URL with Current changes the saved page.
- **Folders** hold tabs and up to five levels of subfolders. Cmd/Ctrl+Shift+E makes one, or right-click the sidebar → New Folder. Drag tabs onto it. Right-click a folder to rename, customize its icon and colour, sort, copy links, ungroup or delete it. Rest the pointer on a closed folder to search inside it.
- **Tab menu (right-click):** favourite, pin, reload, duplicate, rename, mute, bookmark, hibernate, move to a folder or space, split view, open in a container or profile, close other tabs.
- **Select several tabs** with Cmd/Ctrl-click or Shift-click, then drag them together.
- **Reopen a closed tab** with Cmd/Ctrl+Shift+T, or find it in History → Tab archive.
- **Hibernated tabs** are asleep to save memory. Click one to wake it.

## Spaces, profiles and containers

- **Spaces** are separate sets of tabs in one window, up to 16. Cmd/Ctrl+Alt+N makes one. Switch by swiping sideways with two fingers over the sidebar, clicking the dots, or Cmd/Ctrl+Alt+1 to 9. Cmd/Ctrl+Alt+Shift+N edits the space's name, icon, profile and search engine.
- **Colours for a space:** right-click empty space in the sidebar or tab bar → Customize…. Drag the dot for a colour, mix up to three, choose light, system or dark, and set the tint, blur and grain. Each space keeps its own. Right-click the colour field to remove the mix.
- **Profiles** keep separate history, bookmarks, cookies, sign-ins and settings, for example for work and personal. Create one in Settings → General → Profiles → New Profile. Each space can use its own profile.
- **Site containers** give separate sign-ins while sharing one profile's bookmarks, history and settings, so you can use two accounts on one site. Create one in Settings → General → Site containers, then right-click a tab or link → Open in Container.
- Use a space to organise tabs, a container for a second account, and a profile to keep everything apart.

## Split View, Peek and mini windows

- **Split View** shows pages side by side. Cmd/Ctrl+\ adds a pane, Cmd/Ctrl+Shift+\ adds one below, or right-click a tab → Split View. Drag the divider to resize and double-click it to even out. Cmd/Ctrl+Alt+[ and ] move between panes. Cmd/Ctrl+Alt+\ exits. Two panes by default, up to four in Settings.
- **Peek** previews a link without leaving the page. Shift-click a link, right-click → Peek Link, or press Cmd/Ctrl+P for an address or search. Escape closes it, Cmd/Ctrl+Alt+P opens it as a tab, Cmd/Ctrl+Alt+Shift+P opens it in split view.
- **Mini window** is a small window for one page. Cmd+Option-click (macOS) or Ctrl+Alt-click (Linux) a link, or right-click → Open Link in Mini Window. Links from other apps can open in one too. It has back, forward and reload buttons, and Open in Elaris moves the page to the main window.

## Pages

- Find with Cmd/Ctrl+F, zoom with Cmd/Ctrl+= and Cmd/Ctrl+-, reset with Cmd/Ctrl+0. Zoom is remembered per site.
- Right-click a page for Take Screenshot, Screenshot Full Page, Translate (when the page is in another language), View Page Source and, on video, Picture in Picture.
- **PDFs** open in Elaris's own reader, with grouped markup tools.
- **Media:** background players stack in the sidebar and expand when you hover over them.
- **Site controls:** the button in the address bar shows connection security, permissions (camera, microphone, location, notifications), autoplay, dark mode, Shields and extensions for that site.

## Settings

Open with Cmd/Ctrl+, or the gear. Use the search box at the top to find any setting. Each page is listed below with its options; (default) marks the default.

### General
- When Elaris opens: Restore previous session (default) or Open a blank window.
- Ask before quitting: on by default.
- Default web browser: Make Default.
- Show the Send feedback button: on by default.
- Downloads: Download location; Ask where to save each file before downloading (off by default); Show the Downloads button only after a download (off by default; starts hidden each time you open Elaris).
- Profiles: create, edit, switch and delete profiles. Switching profiles: Same window (default) or Open a new window. Close previous window. Share settings across profiles. Ask which profile to use for new tabs. Open other profiles' tabs in their own space.
- Site containers: New Container, delete containers.

### Appearance
- Page style: As a card (default) or Edge to edge.
- Force dark mode: darkens sites without their own dark theme. Off by default. Can be set per site.
- Accent colour: each space keeps its own when there are several.
- Window effects: Glass (on by default on macOS, off on Linux), Glass style Frosted (default) or Liquid (macOS 26 or newer), Transparency, Grain and Grain intensity.
- Interface font: changes Elaris, not websites.
- Reduce motion: turns off most animations.
- Light or dark follows the system.

### Tabs & sidebar
- Browser layout: Vertical (default) or Horizontal, with a Compact option.
- Vertical only: Sidebar position Left (default) or Right. Address bar in the Sidebar (default), Toolbar or Compact. When the sidebar is hidden: Keep toolbar (default) or Fill window. Compact toolbar: Docked or Floating. Show the space name. Pinned tabs as a List (default) or Grid.
- Horizontal only: Tab style Separate (default) or Connected. Pinned tabs as Icons or Full tabs (default). When closing the last tab: Close the window (default) or Open a new tab. Empty window address bar width. Bookmarks bar: Always hide (default), Always show or New Tab page only.
- New Tab button: Top (default), Bottom or None.
- When closing a pinned tab: Reset, hibernate and switch (default), Hibernate and switch, Reset and switch, Switch only, Reset only, or Close the tab.
- Return pinned tabs to their original page on launch: when off, they reopen on the last page you visited. Off by default.
- Open other sites in a new tab: typing another site's address in a pinned tab opens a new tab. On by default.
- Separate favourites by space: off by default.
- Ask before deleting a folder with tabs: on by default.
- Archive inactive tabs: Off (default), or after 12 hours, 1 day, 3 days, 1 week or 30 days.
- Open links in: where links from other apps open, with rules per website.
- Split view: Maximum panes 2 (default) to 4. Pane titles: All titles (default) or Focused title only.

### Search
- Default search engine: Google (default), DuckDuckGo, Bing, Brave, or your own.
- Search keywords: @g Google, @b Bing, @ddg DuckDuckGo, @br Brave. Editable.
- Add a search engine: give a name and an address with %s where the search goes, for example https://kagi.com/search?q=%s. The keyword is optional and does nothing until you set one. A space can have its own engine.
- There are no live search suggestions from the engine as you type (issue 333).

### Privacy & security
- Elaris Shields: Block ads and trackers. Protection level is Standard or Aggressive. Aggressive can break sign-ins and embeds. Choose what to block: Ads and Trackers (on by default), Cookie banners, Pop-ups and distractions, and German, French or Spanish filters. Add a filter list from a link or file, or write your own rules. Update now refreshes lists. Sites without protection lists your exceptions.
- Website privacy: Ask websites not to sell or share your personal information (Global Privacy Control). On by default. Change it in the default profile, then restart.
- Clear browsing data: pick history, cookies and site data, cached files and download history.
- Clear on quit: nothing selected by default.
- Privacy notice.

### Site settings
- Default page zoom: 100% by default.
- Autoplay: Allow (default), Block audio or Block all.
- Saved site settings: see or reset permissions, zoom, autoplay and dark mode for each site.

### Performance
- Memory Saver: Off, Balanced (default, tabs unused for 30 minutes sleep) or Maximum (10 minutes). Tabs sleep sooner when memory is low. Tabs playing audio, downloading or with unsaved changes stay awake.
- Always keep these sites awake: good for email, chat and music.
- Open new tabs faster: uses more memory. Off by default.

### Bookmarks & import
- Import from a browser (all its profiles, kept separate), with Include open tabs and Include browsing history. Import a browser export file (HTML, Arc sidebar or Dia Markdown). Recover unpinned Arc tabs. Export bookmarks as HTML.

### Keyboard shortcuts
- Click a shortcut and press new keys. Backspace removes it, Escape cancels. Reset All Shortcuts restores the defaults.

### Advanced
- Configuration file: Open File, Reload. Configuration folder: Reveal. config.toml is in ~/Library/Application Support/Elaris on macOS and ~/.config/elaris on Linux.
- Reset all settings: keeps site permissions, search engines and custom filters.
- Window frame (Linux): Automatic, System or Elaris, applied after a restart. Show build label on the Dock icon (macOS).

### About
- Version, Software updates (automatic checks and downloads), Send feedback and Your Passport, a local membership card.

## Default shortcuts

- Windows and tabs: new window Cmd/Ctrl+N, private window Cmd/Ctrl+Shift+N, new tab Cmd/Ctrl+T, close tab Cmd/Ctrl+W, reopen Cmd/Ctrl+Shift+T, duplicate Cmd/Ctrl+Alt+D, mute Cmd/Ctrl+Shift+M, hibernate Cmd/Ctrl+Alt+S, tabs 1 to 8 Cmd/Ctrl+1 to 8, last tab Cmd/Ctrl+9, previous or next tab Cmd/Ctrl+Shift+[ or ], recent tabs Ctrl+Tab, neighbouring tabs Ctrl+Page Up or Page Down.
- Navigation: address bar Cmd/Ctrl+L, back Cmd/Ctrl+[, forward Cmd/Ctrl+], reload Cmd/Ctrl+R, reload without cache Cmd/Ctrl+Shift+R, copy address Cmd/Ctrl+Shift+C, open file Cmd/Ctrl+O.
- Page: find Cmd/Ctrl+F, next match Cmd/Ctrl+G, zoom Cmd/Ctrl+= and Cmd/Ctrl+-, reset zoom Cmd/Ctrl+0, view source Cmd/Ctrl+Alt+U.
- Spaces: new Cmd/Ctrl+Alt+N, previous or next Cmd/Ctrl+Alt+, or ., move tab to previous or next Cmd/Ctrl+Alt+Shift+, or .
- Bookmarks and history: bookmark page Cmd/Ctrl+D, all tabs Cmd/Ctrl+Shift+D, manage Cmd/Ctrl+Alt+B, search Cmd/Ctrl+Shift+O, bookmarks bar Cmd/Ctrl+Alt+Shift+B. History is Cmd+Y on macOS and Ctrl+H on Linux. Downloads is Cmd+Shift+J on macOS and Ctrl+J on Linux.
- Browser: sidebar Cmd/Ctrl+S, settings Cmd/Ctrl+, command palette Cmd/Ctrl+K, extensions Cmd/Ctrl+Shift+U, shortcut list Cmd/Ctrl+Shift+/.

## Shields for one site

Open site controls in the address bar → Elaris Shields. Turn it off for that site, Pause until restart, Block an element… to hide something on the page, or Restore hidden elements….

## Extensions

Open elaris://extensions or Cmd/Ctrl+Shift+U. Discover searches Firefox Add-ons; Installed manages, pins and removes them; Install from file… adds a trusted file. They work only in the default profile, outside named containers. They are off in private windows until you turn on Allow in private windows in the extension's details. Pin to toolbar shows its button.

## Private windows

Cmd/Ctrl+Shift+N. They don't save history or tabs, and cookies clear when the last private window closes. Downloaded files and bookmarks you save stay. They don't hide you from websites, your network or your provider.

## Downloads, history and bookmarks

- Downloads can be paused, resumed, retried and shown in their folder. Removing an entry doesn't delete the file.
- History has two views: Visits, and Tab archive for closed tabs.
- Bookmark a page with the star in the address field. In the horizontal layout, right-click empty space on the tab strip → Show Bookmarks Bar, or press Cmd/Ctrl+Alt+Shift+B; the vertical layout has a bookmarks menu.

## Memory and speed

Open Task Manager (right-click the sidebar → Task Manager) to see what each tab uses and end a process. Set Memory Saver to Maximum, close unused tabs, and turn off Glass or turn on Reduce motion if the window feels slow.

## Coming after 0.4.0 (built, not released)

No release date is announced. The commits on main list everything. The main ones:
- Reader View for articles is on main, **not in 0.4.0** (issue 330, merged in PR 918). On a development build, use Show Reader View in site controls or the page context menu.
- Ctrl+scroll reaches canvas apps like Figma and tldraw instead of zooming the page (issue 909).
- Clearer marking of the active space on glass (issue 901).
- Shields can suggest pausing for a session when a page is blocked.
- Experimental webpage themes for each tab.

## Requested, not available

A full New Tab page in the vertical layout (809), macOS Passwords autofill (745), search suggestions (333), AUR package (772), Windows (752).
