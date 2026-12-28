export const features = {
  "Peek": {
    shortcut: "P",
    clues: [
      "Keep your place while you follow a link.",
      "Press Escape to dismiss the preview.",
      "Shift-click a link, or use my shortcut to preview an address or search.",
    ],
  },
  "Split View": {
    shortcut: "\\",
    clues: [
      "Compare two pages without switching tabs.",
      "Double-click the divider to give each page equal room.",
      "My shortcut adds a pane to the right, not below.",
    ],
  },
  "New space": {
    shortcut: "Alt+N",
    clues: [
      "Start a fresh set of tabs in the same window.",
      "Give it a name, a profile and its own search engine.",
      "I add another dot to the switcher at the bottom of the sidebar.",
    ],
  },
  "Pin tab": {
    shortcut: "Shift+P",
    clues: [
      "Keep a page around between sessions.",
      "I remember the original address even if you follow a link.",
      "By default, closing this tab resets it and puts it to sleep instead.",
    ],
  },
  "New folder": {
    shortcut: "Shift+E",
    clues: [
      "Give a group of tabs a home in the sidebar.",
      "Choose a colour and an icon for it.",
      "Nest up to five levels inside one another.",
    ],
  },
  "Hibernate tab": {
    shortcut: "Alt+S",
    clues: [
      "Free up memory without losing your place in the tab list.",
      "Find me by right-clicking a tab.",
      "Click the sleeping tab to wake it up.",
    ],
  },
  "Add to favourites": {
    shortcut: "Shift+B",
    clues: [
      "Put a site you visit often within one click.",
      "It gets an icon instead of a full row.",
      "Look above pinned tabs in the vertical layout.",
    ],
  },
  "Command palette": {
    shortcut: "K",
    clues: [
      "Find an action without remembering its keys.",
      "I search what the browser can do, not the web.",
      "Type `>` first in the address bar to open me.",
    ],
  },
  "Toggle sidebar": {
    shortcut: "S",
    clues: [
      "Make more room for the page without going full screen.",
      "In the vertical layout, the address bar and tabs disappear together.",
      "Move the pointer to the window edge to bring them back temporarily.",
    ],
  },
  "New private window": {
    shortcut: "Shift+N",
    clues: [
      "Bookmarks you save stay, but browsing history does not.",
      "Cookies clear when the last window of this kind closes.",
      "I keep a session off your device’s history, not hidden from websites.",
    ],
  },
  "Reopen closed tab": {
    shortcut: "Shift+T",
    clues: [
      "I undo a very specific mistake.",
      "You can also look in History → Tab archive.",
      "I bring back the last page you dismissed.",
    ],
  },
  "Mute tab": {
    shortcut: "Shift+M",
    clues: [
      "Keep the video playing.",
      "Other pages and apps still sound the same.",
      "Use me again to hear this tab.",
    ],
  },
  "Extensions": {
    shortcut: "Shift+U",
    clues: [
      "I’m a built-in page with a Discover section.",
      "Pin installed tools to the toolbar or remove them here.",
      "My search looks through Firefox Add-ons.",
    ],
  },
  "Find in page": {
    shortcut: "F",
    clues: [
      "I only search what you already have open in the current tab.",
      "I highlight the text you enter.",
      "Jump to the next match without scrolling through the article.",
    ],
  },
  "View page source": {
    shortcut: "Alt+U",
    clues: [
      "I show a different version of the page you’re reading.",
      "You can open me from the page’s right-click menu.",
      "Read the HTML rather than the rendered result.",
    ],
  },
  "Return to pinned page": {
    shortcut: "Shift+H",
    clues: [
      "Follow as many links as you like in one tab.",
      "No need to press Back repeatedly.",
      "I jump straight to the address saved when you pinned it.",
    ],
  },
  "Bookmark page": {
    shortcut: "D",
    clues: [
      "Save one address for later.",
      "You can close its tab and still find it in the library.",
      "Click the star in the address field to do the same thing.",
    ],
  },
  "Copy address": {
    shortcut: "Shift+C",
    clues: [
      "Share where you are without selecting any text.",
      "I leave the page just as it is.",
      "Paste into a message and you’ll see the current URL.",
    ],
  },
  "Reload without cache": {
    shortcut: "Shift+R",
    clues: [
      "Try me when a page still shows yesterday’s design.",
      "I leave your browsing history and cookies alone.",
      "I fetch fresh resources instead of reusing local copies.",
    ],
  },
  "Reset zoom": {
    shortcut: "0",
    clues: [
      "A site remembers a change you made to its appearance.",
      "I undo both bigger and smaller in one step.",
      "The page goes back to 100%.",
    ],
  },
};

function keys(value) {
  return value.toLowerCase()
    .replace(/cmd\/ctrl|ctrl\/cmd|command|control|cmd|⌘|⌃/g, "ctrl")
    .replace(/option|opt|⌥/g, "alt").replaceAll("⇧", "shift")
    .replace(/backslash/g, "\\").replace(/[+\s-]/g, "")
    .match(/ctrl|shift|alt|./g)?.sort().join("+");
}

export function matchesShortcut(input, feature) {
  return keys(input) === keys(`Ctrl+${feature.shortcut}`);
}
