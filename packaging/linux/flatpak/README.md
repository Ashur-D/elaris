# Flatpak

Build and install the development Flatpak from the repository root with:

```sh
flatpak-builder --user --install --force-clean build/flatpak packaging/linux/flatpak/org.elarisbrowser.Elaris.yml
flatpak run org.elarisbrowser.Elaris
```

The manifest deliberately builds Elaris inside the Flatpak SDK and reuses the
same Linux prefix assembly as the AppImage and native packages. This keeps the
runtime helpers, resources, libraries, desktop entry, and icons in one tested
layout.
