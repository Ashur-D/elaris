# Elaris first launch: inspiration

Research and visual references for a one-time first-launch animation that resolves into Elaris onboarding. These are inspiration assets, not Elaris UI or production assets.

## Visual references

### Arc welcome screen

![Arc welcome screen](arc-welcome.jpg)

Source image: [TugaTech Arc availability article](https://tugatech.com.pt/t54808-navegador-arc-encontra-se-disponivel-para-macos-sem-lista-de-espera). The screen shows Arc's centered welcome content and saturated atmospheric background.

### Black-hole lensing

![Black hole lensing illustration](black-hole-lensing.png)

Source image: [Pikabu black-hole visualization](https://pikabu.ru/story/outer_wilds_s_nauchnoy_tochki_zreniya_chast_2_10738302). Reference for the dark event-horizon center, bright ring, and warped surroundings.

## Video and motion references

- [Arc first launch on macOS (2024)](https://odysee.com/%40corymccabe%3A1/arc-browser-initial-onboarding%3Af) — user-recorded walkthrough referenced by [UX Collective's Arc onboarding analysis](https://uxdesign.cc/why-the-arc-browser-is-the-chrome-replacement-ive-been-waiting-for-1e0a05da9fc9). The analysis specifically describes the opening desktop transformation as a black-hole animation with sound.
- [Arc first launch on Windows](https://www.youtube.com/watch?v=v4zBtiDGQo4) — useful comparison for adapting the staged intro beyond macOS.
- [Arc: 10 key moments to v1.0](https://www.youtube.com/watch?v=izZqmklAOiY) — includes the team's onboarding/storytelling context.
- [Dia launch film breakdown](https://cutmap.co/v/dia-meet-dia) — a different, warmer direction: sunrise motif becomes the Dia mark, then transitions into product UI.
- [Real-time desktop black-hole renderer](https://github.com/hunt4dm/blackhole-desktop) — technical reference for a transparent desktop overlay and real-time lensing; not a recommendation to adopt its code.

## Elaris direction

Make the launch feel like a tiny cosmic event that turns into a useful welcome, not a long cinematic. Suggested sequence (about 4–6 seconds, skippable):

1. **Quiet arrival (0.0–0.4s):** Start from the actual desktop, dim it slightly, and reveal a small dark center point. No app window frame yet.
2. **Lensing (0.4–1.6s):** Pull a local screenshot of the desktop toward the center using a radial UV warp. Add a thin, restrained Elaris-colored ring and a few moving highlights. Keep distortion localized so icons remain recognizable.
3. **Mark (1.6–2.3s):** Resolve the ring into the Elaris symbol/name at center; use a short scale/opacity settle and optional quiet sound, off by default or respecting system sound preferences.
4. **Become onboarding (2.3–3.2s):** The glow softens into a blurred glass/dark card. The card grows from a compact centered panel into the onboarding window; reveal one clear welcome action.
5. **Hand off (after onboarding):** On completion, expand the same window into the browser's normal frame, then fade the launch layer away. Reuse the same geometry and easing so it feels like one continuous object.

### Practical implementation notes

- For the literal “warp the desktop” effect, render a temporary full-screen, click-through overlay over a captured desktop frame, and distort that texture in a GPU shader. This is the most faithful approach, but it needs a platform-specific capture/overlay path and careful handling of macOS screen-recording permission and Linux compositor differences.
- A simpler and more robust first version can render a convincing lensing field on a full-screen launch surface using a blurred/tinted desktop snapshot or abstract background. The shader only needs radial displacement, chromatic fringe kept subtle, and a procedural ring; the onboarding window can then appear as a normal native window.
- Keep the animation first-run only, provide a visible skip affordance and a reduced-motion path, and don't block launch if capture/animation setup fails.
- Avoid a hard “black hole eats the user's desktop” visual. A gentle pull-in, bright edge ring, and warm Elaris mark should read as a transition rather than a crash or data loss.

## Research notes

Arc's distinctive intro is documented in a UX analysis that describes the desktop becoming a black hole before onboarding continues. Arc also published/recorded a Windows first-launch intro, so the staged concept is not inherently macOS-only, although desktop capture and window behavior differ by platform. Dia's launch film offers an alternate metaphor if Elaris wants a less dark, more welcoming tone.

The saved images are for internal visual reference. Follow their original source pages for reuse/attribution terms before publishing them elsewhere.
