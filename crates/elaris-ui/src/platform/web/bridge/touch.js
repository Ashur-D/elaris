// Detects platforms whose browser dispatches touch `contextmenu` while the finger is still down
// (Android, ChromeOS, Linux). Excludes Windows (Chrome defers touch contextmenu until finger lift
// via context_menu_on_mouse_up), iOS/iPadOS (WebKit never fires touch contextmenu, including
// iPadOS desktop mode where platform is MacIntel with maxTouchPoints > 1), and macOS.
export function supportsLiveTouchContextMenu(nav = globalThis.navigator) {
    if (!nav) return false;
    const uad = (nav.userAgentData?.platform ?? '').toLowerCase();
    const plat = (nav.platform ?? '').toLowerCase();
    const ua = (nav.userAgent ?? '').toLowerCase();
    const maxTouch = typeof nav.maxTouchPoints === 'number' ? nav.maxTouchPoints : 0;

    if (uad.includes('win') || uad.includes('mac') || uad.includes('ios')) return false;
    if (plat.includes('win') || plat.includes('mac') || /iphone|ipad|ipod/.test(plat)) return false;
    if (/windows|iphone|ipad|ipod|macintosh|mac os x/.test(ua)) return false;
    if (plat === 'macintel' && maxTouch > 1) return false;

    if (uad.includes('android') || uad.includes('chrome os') || uad.includes('chromeos') || uad.includes('linux')) return true;
    if (plat.includes('linux') || plat.includes('android')) return true;
    return /android|cros|linux/.test(ua);
}

// Pops the oldest captured PointerEvent.timeStamp (ms since timeOrigin) for touch pointer `id`,
// clamped to performance.now(), or NaN when absent, non-finite, or non-positive.
export function takeTouchTimestamp(h, id) {
    const idx = h.touchTimestamps.findIndex(entry => entry.id === id);
    if (idx < 0) return Number.NaN;
    const [{ ts }] = h.touchTimestamps.splice(idx, 1);
    if (typeof ts !== 'number' || !Number.isFinite(ts) || ts <= 0) return Number.NaN;
    const now = performance.now();
    return Number.isFinite(now) && now > 0 ? Math.min(ts, now) : ts;
}

export function performanceNow() {
    return performance.now();
}

// Cancels any pending touch-hold confirmation frames or trailing macrotask.
export function cancelTouchHoldConfirm(h) {
    const pending = h.touchHoldConfirm;
    if (!pending) return;
    h.touchHoldConfirm = null;
    pending.cancelled = true;
    if (pending.raf && typeof globalThis.cancelAnimationFrame === 'function') globalThis.cancelAnimationFrame(pending.raf);
    if (pending.controller) pending.controller.abort();
    if (pending.timer) clearTimeout(pending.timer);
}

// Waits two animation frames and a trailing low-priority macrotask (re-yielding up to 2 turns if
// input is pending) before confirming a due touch hold. After a main-thread stall, the first rAF
// commits any overdue frame from the stall (flushing compositor/browser acks), the second rAF
// runs on a fresh post-stall BeginMainFrame after rAF-aligned touchmove and discrete pointerup
// delivery, and the trailing task lets any remaining input drain (~33 ms on 60 Hz, ~17 ms on
// 120 Hz for an unstalled hold).
export function scheduleTouchHoldConfirm(h, attempt) {
    cancelTouchHoldConfirm(h);
    if (h.disposed) return;
    const token = { cancelled: false, raf: 0, controller: null, timer: 0 };
    h.touchHoldConfirm = token;
    let yields = 0;
    const isCancelled = () => token.cancelled || h.disposed || h.touchHoldConfirm !== token;
    const run = () => {
        token.controller = null;
        token.timer = 0;
        if (isCancelled()) return;
        if (yields < 2 && globalThis.navigator?.scheduling?.isInputPending?.({ includeContinuous: true })) {
            yields += 1;
            scheduleTask();
            return;
        }
        h.touchHoldConfirm = null;
        h.send({ kind: 'touch_hold_confirm', attempt });
    };
    const scheduleTask = () => {
        if (typeof globalThis.scheduler?.postTask === 'function') {
            const controller = typeof AbortController === 'function' ? new AbortController() : null;
            token.controller = controller;
            const opts = controller ? { priority: 'background', signal: controller.signal } : { priority: 'background' };
            Promise.resolve(globalThis.scheduler.postTask(run, opts)).catch(() => {});
        } else {
            token.timer = setTimeout(run, 0);
        }
    };
    if (typeof globalThis.requestAnimationFrame === 'function') {
        token.raf = globalThis.requestAnimationFrame(() => {
            token.raf = 0;
            if (isCancelled()) return;
            token.raf = globalThis.requestAnimationFrame(() => {
                token.raf = 0;
                if (isCancelled()) return;
                scheduleTask();
            });
        });
    } else {
        scheduleTask();
    }
}
