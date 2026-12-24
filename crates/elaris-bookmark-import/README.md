# Adding a browser

For a browser that uses an existing format, add two entries:

1. In [the registry](src/source/registry.rs), add a `browsers!` row. The variant
   name is the display label. Choose `Layout::Chromium` or `Layout::Firefox`,
   then supply macOS app names without `.app` and Linux desktop IDs without
   `.desktop`. The registry order is the order shown in the browser picker.
2. In [Bookmarks settings](../../src/ui/internal/settings/bookmarks.rs), add a
   `browser_entries!` row with a stable search ID and description. The compiler
   flags missing rows. Settings and search use the same entry.

For Chromium, the two layout paths are relative to Application Support on
macOS and the XDG config directory on Linux. For Firefox, use the directory
above `Profiles` in Application Support and the profile root relative to the
Linux home directory. [Profile discovery](src/source/profiles.rs) selects
the profile; the bookmark, tab and history readers are shared by layout.

For a new storage format, add a `Layout` variant and handle discovery and
reading in [source](src/source.rs), [tabs](src/tabs.rs) and
[history](src/history.rs). Keep format parsing separate from profile lookup.
Check whether the browser needs special import options in onboarding.

Run `cargo test --locked -p elaris-bookmark-import` and `./elaris check`.
