import { isFieldFocused } from './editing.js';
import { applyKeyboardShift } from './viewport.js';
import { disarmLink, disarmMenu } from './links.js';

export function installFocus(h, listen, ownsTarget) {
    const { canvas, send } = h;
    const MOD_KEYS = ['Shift', 'Control', 'Alt', 'Meta', 'AltGraph', 'Hyper'];
    const modState = (event, name) => typeof event.getModifierState === 'function' && !!event.getModifierState(name);
    const syncMods = event => {
        const bits = (event.shiftKey ? 1 : 0)
            | (event.ctrlKey ? 2 : 0)
            | (event.altKey ? 4 : 0)
            | (event.metaKey ? 8 : 0)
            | (modState(event, 'CapsLock') ? 16 : 0)
            | (modState(event, 'NumLock') ? 32 : 0)
            | (modState(event, 'ScrollLock') ? 64 : 0)
            | (modState(event, 'AltGraph') ? 128 : 0)
            | (modState(event, 'Hyper') ? 256 : 0);
        if (bits === h.modBits) return;
        h.modBits = bits;
        send({
            kind: 'mods',
            shift: !!(bits & 1), ctrl: !!(bits & 2), alt: !!(bits & 4), meta: !!(bits & 8),
            capsLock: !!(bits & 16), numLock: !!(bits & 32), scrollLock: !!(bits & 64), altGraph: !!(bits & 128),
            hyper: !!(bits & 256),
        });
    };
    // Refresh modifiers from DOM events before winit's canvas listeners run: winit suppresses
    // ModifiersChanged on pointer/wheel when the canvas lacks focus (e.g. while a text field is
    // focused or in document mode) and emits KeyboardInput before ModifiersChanged.
    for (const name of ['pointerdown', 'pointermove', 'pointerup', 'pointerover', 'pointerout', 'wheel', 'keydown']) {
        listen(window, name, event => { if (ownsTarget(event.target)) syncMods(event); }, { capture: true, passive: true });
    }
    // Capture hardware PointerEvent.timeStamp before winit's canvas listeners drop it, so Rune
    // gets real event times for pan velocity, fling hold, and long-press delay compensation
    // without patching vendored winit.
    const MAX_TOUCH_TIMESTAMPS = 64;
    const recordTouchTimestamp = (isMove, event) => {
        if (event.target !== canvas || event.pointerType !== 'touch') return;
        // winit routes chorded pointermove (button !== -1) as a button press, not a touch move.
        if (isMove && typeof event.button === 'number' && event.button !== -1) return;
        const coalesced = isMove && typeof event.getCoalescedEvents === 'function' ? event.getCoalescedEvents() : null;
        const items = coalesced && coalesced.length > 0 ? coalesced : [event];
        for (const item of items) {
            h.touchTimestamps.push({ id: event.pointerId, ts: item.timeStamp });
            if (h.touchTimestamps.length > MAX_TOUCH_TIMESTAMPS) h.touchTimestamps.shift();
        }
    };
    const clearPointerEndTimer = pid => {
        const id = h.pointerEndTimers.get(pid);
        if (id) {
            clearTimeout(id);
            h.pointerEndTimers.delete(pid);
        }
    };
    const clearAllPointerEndTimers = () => {
        for (const id of h.pointerEndTimers.values()) clearTimeout(id);
        h.pointerEndTimers.clear();
    };
    h.clearAllPointerEndTimers = clearAllPointerEndTimers;
    listen(window, 'pointerdown', event => {
        if (ownsTarget(event.target) && typeof event.pointerId === 'number') {
            clearPointerEndTimer(event.pointerId);
            h.pressedPointers.set(event.pointerId, ++h.pointerGen);
        }
        if (event.target === canvas && event.pointerType === 'touch' && h.activeTouchId === null) {
            h.activeTouchId = event.pointerId;
        }
        recordTouchTimestamp(false, event);
    }, { capture: true, passive: true });
    const RECONCILE_BACKOFF_MS = [40, 120, 400, 1200, 1200];
    const cancelReconcile = () => {
        if (h.reconcileRaf) {
            if (typeof globalThis.cancelAnimationFrame === 'function') globalThis.cancelAnimationFrame(h.reconcileRaf);
            else clearTimeout(h.reconcileRaf);
            h.reconcileRaf = 0;
        }
        if (h.reconcileTimer) {
            clearTimeout(h.reconcileTimer);
            h.reconcileTimer = 0;
        }
        h.reconcileFollowUp = false;
    };
    const reconcileFocus = (clearPending = false) => {
        if (h.disposed || h.syncing) return false;
        if (h.activeTouchId !== null || h.pressedPointers.size > 0) return false;
        if (clearPending) h.pendingFieldBlur = false;
        if (!h.key || !h.domFocused || typeof h.menu?.done === 'function') return false;
        if (isFieldFocused(h)) return false;
        if (typeof document.hasFocus === 'function' && !document.hasFocus()) return false;
        if (document.hidden) return false;
        h.pendingFieldBlur = false;
        h.domFocused = false;
        cancelReconcile();
        send({ kind: 'field_blur', key: h.key });
        return true;
    };
    // Bounded reconciliation after blur, focusout, focusin, window focus, visibility return, or
    // visualViewport resize so event-order races (delayed activeElement settlement, transient
    // window blur during keyboard hide, or visualViewport retraction after a suppressed blur)
    // clear a stale caret without adding any idle timer or frame loop. Tagged with focusGen so a
    // newer focus cancels any stale check. When followUp is true (blur/focusout fired while
    // activeElement was still h.field), a short bounded back-off checks at next rAF, +40, +120,
    // +400, +1200, and +1200 ms (~3 s total) and then stops; document focusin and subsequent user
    // input (keydown/wheel/pointermove/pointerup) catch arbitrarily late settles at zero idle cost.
    const scheduleReconcile = (followUp = false) => {
        if (h.disposed || !h.key || !h.domFocused) return;
        if (followUp) h.reconcileFollowUp = true;
        if (h.reconcileRaf) return;
        if (h.reconcileTimer) {
            if (isFieldFocused(h)) return;
            clearTimeout(h.reconcileTimer);
            h.reconcileTimer = 0;
        }
        const gen = h.focusGen;
        const scheduleBackoff = idx => {
            if (idx >= RECONCILE_BACKOFF_MS.length || h.disposed || gen !== h.focusGen) {
                h.pendingFieldBlur = false;
                h.reconcileFollowUp = false;
                return;
            }
            if (!h.key || !h.domFocused || !isFieldFocused(h)) {
                reconcileFocus(true);
                return;
            }
            h.reconcileTimer = setTimeout(() => {
                h.reconcileTimer = 0;
                if (h.disposed || gen !== h.focusGen) return;
                const last = idx + 1 >= RECONCILE_BACKOFF_MS.length;
                if (reconcileFocus(last)) return;
                if (!last && h.reconcileFollowUp && h.key && h.domFocused && isFieldFocused(h)) {
                    scheduleBackoff(idx + 1);
                } else {
                    h.pendingFieldBlur = false;
                    h.reconcileFollowUp = false;
                }
            }, RECONCILE_BACKOFF_MS[idx]);
        };
        const run = () => {
            h.reconcileRaf = 0;
            if (h.disposed || gen !== h.focusGen) return;
            const more = h.reconcileFollowUp;
            if (reconcileFocus(!more)) return;
            if (more && !h.disposed && gen === h.focusGen && h.key && h.domFocused && isFieldFocused(h)) {
                scheduleBackoff(0);
            } else {
                h.pendingFieldBlur = false;
                h.reconcileFollowUp = false;
            }
        };
        if (typeof globalThis.requestAnimationFrame === 'function') {
            h.reconcileRaf = globalThis.requestAnimationFrame(run);
        } else {
            h.reconcileRaf = setTimeout(run, 0);
        }
    };
    h.cancelReconcile = cancelReconcile;
    h.scheduleReconcile = scheduleReconcile;
    const checkFieldBlur = () => {
        if (!h.pendingFieldBlur) return;
        if (!reconcileFocus(false)) scheduleReconcile(true);
    };
    const reconcileOnActivity = () => {
        if (h.disposed || h.syncing || !h.key || !h.domFocused || typeof h.menu?.done === 'function') return;
        if (isFieldFocused(h)) return;
        reconcileFocus(false);
    };
    listen(document, 'focusin', event => {
        if (h.disposed || h.syncing || !h.key || !h.domFocused || typeof h.menu?.done === 'function') return;
        if (event.target === h.field || event.target?.hasAttribute?.('data-rune-clipboard')) return;
        h.pendingFieldBlur = true;
        queueMicrotask(checkFieldBlur);
    });
    listen(window, 'keydown', reconcileOnActivity, { capture: true, passive: true });
    listen(window, 'wheel', reconcileOnActivity, { capture: true, passive: true });
    listen(window, 'pointermove', event => {
        recordTouchTimestamp(true, event);
        reconcileOnActivity();
    }, { capture: true, passive: true });
    const finishPointer = (pid, gen) => {
        if (gen === undefined || h.pressedPointers.get(pid) !== gen) return;
        clearPointerEndTimer(pid);
        h.pressedPointers.delete(pid);
        if (h.disposed) return;
        if (h.pressedPointers.size === 0) applyKeyboardShift(h);
        if (h.pendingFieldBlur) queueMicrotask(checkFieldBlur);
        else if (h.key && h.domFocused && !isFieldFocused(h)) queueMicrotask(reconcileOnActivity);
    };
    const capturePointerEnd = event => {
        const pid = event.pointerId;
        if (event.pointerType === 'touch' && pid === h.activeTouchId) {
            h.activeTouchId = null;
        }
        // Fallback if a page listener stops propagation before window bubble phase runs;
        // tagged with this press's generation and cancelled on bubblePointerEnd or a new press.
        const gen = typeof pid === 'number' ? h.pressedPointers.get(pid) : undefined;
        if (gen !== undefined) {
            clearPointerEndTimer(pid);
            h.pointerEndTimers.set(pid, setTimeout(() => {
                h.pointerEndTimers.delete(pid);
                finishPointer(pid, gen);
            }, 0));
        } else if (h.pendingFieldBlur) {
            queueMicrotask(checkFieldBlur);
        }
        recordTouchTimestamp(false, event);
    };
    // Release pressedPointers in window bubble phase — AFTER winit's target-phase listener on
    // canvas has already read offsetX/offsetY and completed the press. (A microtask queued from
    // capture phase runs at the per-listener microtask checkpoint BEFORE canvas's listener.)
    const bubblePointerEnd = event => {
        const pid = event.pointerId;
        if (typeof pid === 'number') finishPointer(pid, h.pressedPointers.get(pid));
    };
    listen(window, 'pointerup', capturePointerEnd, { capture: true, passive: true });
    listen(window, 'pointercancel', capturePointerEnd, { capture: true, passive: true });
    listen(window, 'pointerup', bubblePointerEnd, { passive: true });
    listen(window, 'pointercancel', bubblePointerEnd, { passive: true });
    listen(window, 'keyup', event => {
        if (ownsTarget(event.target) && !(event.target === canvas && MOD_KEYS.includes(event.key))) syncMods(event);
    }, { capture: true, passive: true });
    // Let winit deliver a modifier key's own release on the canvas before clearing its flag so
    // on_physical_input handlers see the key-up first.
    listen(window, 'keyup', event => {
        if (event.target === canvas && MOD_KEYS.includes(event.key)) syncMods(event);
    }, { passive: true });
    listen(window, 'blur', () => { h.modBits = 0; h.activeTouchId = null; h.a11yTouchId = null; h.a11yPointers.clear(); h.forwardedClick = null; h.pendingLinkDrag = null; h.pendingFieldBlur = false; h.gestureUsed = false; h.gestureActive = false; clearAllPointerEndTimers(); h.pressedPointers.clear(); applyKeyboardShift(h); disarmLink(h); disarmMenu(h); });
    listen(window, 'focus', () => { if (h.key && h.domFocused && !isFieldFocused(h)) scheduleReconcile(false); });
    listen(document, 'visibilitychange', () => {
        if (document.hidden) {
            h.modBits = 0; h.activeTouchId = null; h.a11yTouchId = null; h.a11yPointers.clear(); h.forwardedClick = null; h.pendingLinkDrag = null; h.pendingFieldBlur = false; h.gestureUsed = false; h.gestureActive = false; clearAllPointerEndTimers(); h.pressedPointers.clear(); applyKeyboardShift(h); disarmLink(h); disarmMenu(h);
        } else if (h.key && h.domFocused && !isFieldFocused(h)) {
            scheduleReconcile(false);
        }
    });
    listen(document, 'pointerlockchange', () => {
        if (h.disposed) return;
        const locked = document.pointerLockElement === canvas;
        if (locked) {
            if (h.pointerLocked) {
                // Second pointerlockchange from an in-place option upgrade (W3C Pointer Lock 2.0
                // step 6.3.2): already locked, no duplicate event to Rust.
                return;
            }
            if (!h.pointerLockPending) {
                // Lock arrived after Rune cancelled or unmounted: exit immediately.
                if (typeof document.exitPointerLock === 'function') {
                    try { document.exitPointerLock(); } catch {}
                }
                return;
            }
            h.pointerLocked = true;
            h.pointerLockPending = false;
            h.pointerLockHasPromise = false;
            const seq = h.pointerLockSeq;
            send({ kind: 'pointer_lock', locked: true });
            upgradeUnadjustedMovement(h, seq);
        } else if (h.pointerLocked) {
            h.pointerLocked = false;
            h.pointerLockPending = false;
            h.pointerLockHasPromise = false;
            send({ kind: 'pointer_lock', locked: false });
        }
    });
    listen(document, 'pointerlockerror', () => {
        if (h.disposed || h.pointerLockHasPromise || !h.pointerLockPending) return;
        if (h.pointerLockCalling) { h.pointerLockSyncError = true; return; }
        h.pointerLockPending = false;
        send({ kind: 'pointer_lock', locked: false, refused: true });
    });
    listen(document, 'pointermove', event => {
        if (!h.pointerLocked || document.pointerLockElement !== canvas) return;
        if (event.pointerType && event.pointerType !== 'mouse') return;
        const dx = typeof event.movementX === 'number' ? event.movementX : 0;
        const dy = typeof event.movementY === 'number' ? event.movementY : 0;
        if (dx === 0 && dy === 0) return;
        send({ kind: 'pointer_motion', dx, dy });
    }, { capture: true, passive: true });
    return checkFieldBlur;
}

function releaseWakeLockSentinel(sentinel) {
    try {
        const p = sentinel?.release?.();
        if (p && typeof p.catch === 'function') p.catch(() => {});
    } catch {}
}

export function requestWakeLock(h) {
    if (h.disposed || !h.keepAwakeWanted) return;
    if (h.wakeLockSentinel && !h.wakeLockSentinel.released) return;
    if (h.wakeLockPending) return;
    if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return;
    const wakeLock = globalThis.navigator?.wakeLock;
    if (!wakeLock || typeof wakeLock.request !== 'function') return;
    const gen = ++h.wakeLockGen;
    h.wakeLockPending = true;
    let req;
    try {
        req = Promise.resolve(wakeLock.request('screen'));
    } catch {
        h.wakeLockPending = false;
        return;
    }
    req.then(sentinel => {
            if (h.wakeLockGen !== gen || h.disposed || !h.keepAwakeWanted) {
                releaseWakeLockSentinel(sentinel);
                return;
            }
            h.wakeLockPending = false;
            h.wakeLockSentinel = sentinel;
            if (typeof sentinel?.addEventListener === 'function') {
                sentinel.addEventListener('release', () => {
                    if (h.wakeLockSentinel === sentinel) {
                        h.wakeLockSentinel = null;
                    }
                }, { once: true });
            }
        })
        .catch(() => {
            if (h.wakeLockGen === gen) {
                h.wakeLockPending = false;
            }
        });
}

// Requests or releases a Screen Wake Lock (`navigator.wakeLock.request("screen")`) for
// `App::keep_awake` / `Tx::set_keep_awake`. Fails soft when unsupported or denied, and
// re-acquires automatically when the document becomes visible again.
export function syncKeepAwake(h, enabled) {
    const want = !!enabled && !h.disposed;
    h.keepAwakeWanted = want;
    if (!want) {
        h.wakeLockGen++;
        h.wakeLockPending = false;
        const sentinel = h.wakeLockSentinel;
        h.wakeLockSentinel = null;
        if (sentinel) releaseWakeLockSentinel(sentinel);
        return;
    }
    requestWakeLock(h);
}

// Upgrades an already-active plain pointer lock to `{ unadjustedMovement: true }` in place
// (W3C Pointer Lock 2.0 step 6.3). If unsupported, the original plain lock remains intact and
// the fallback is cached so later locks skip the upgrade.
function upgradeUnadjustedMovement(h, seq) {
    if (h.disposed || h.pointerLockUnadjustedFailed || !h.pointerLocked || h.pointerLockSeq !== seq) return;
    const canvas = h.canvas;
    if (document.pointerLockElement !== canvas || typeof canvas.requestPointerLock !== 'function') return;
    try {
        const res = canvas.requestPointerLock({ unadjustedMovement: true });
        if (res && typeof res.then === 'function') {
            res.then(
                () => {},
                err => {
                    if (err && err.name === 'NotSupportedError') {
                        h.pointerLockUnadjustedFailed = true;
                    }
                },
            );
        } else {
            h.pointerLockUnadjustedFailed = true;
        }
    } catch (err) {
        if (err && (err.name === 'NotSupportedError' || err.name === 'TypeError')) {
            h.pointerLockUnadjustedFailed = true;
        }
    }
}

// Requests plain pointer lock synchronously inside the user gesture so the first click never
// depends on an asynchronous retry (which can lose transient activation or race a stale
// `pointerlockerror` when a platform rejects `unadjustedMovement`). Once `pointerlockchange`
// confirms the lock, `upgradeUnadjustedMovement` upgrades it in place where supported. Any
// refusal (`SecurityError`, missing API, or `pointerlockerror`) reports
// `{ kind: 'pointer_lock', locked: false, refused: true }` so Rune returns cleanly to Ready.
export function requestPointerLock(h) {
    if (h.disposed) return;
    const canvas = h.canvas;
    if (typeof canvas.requestPointerLock !== 'function') {
        h.syncing = true;
        try { h.send({ kind: 'pointer_lock', locked: false, refused: true }); }
        finally { h.syncing = false; }
        return;
    }
    const seq = ++h.pointerLockSeq;
    h.pointerLockPending = true;
    h.pointerLockHasPromise = false;
    const fail = () => {
        if (h.disposed || h.pointerLockSeq !== seq) return;
        h.pointerLockPending = false;
        h.pointerLockHasPromise = false;
        h.send({ kind: 'pointer_lock', locked: false, refused: true });
    };
    h.syncing = true;
    try {
        h.pointerLockCalling = true;
        h.pointerLockSyncError = false;
        let res;
        try {
            res = canvas.requestPointerLock();
        } finally {
            h.pointerLockCalling = false;
        }
        if (res && typeof res.then === 'function') {
            // Keep `pointerLockHasPromise` true until `pointerlockchange` or `fail`, never
            // clearing it in a fulfillment microtask before `pointerlockchange` fires.
            h.pointerLockHasPromise = true;
            h.pointerLockSyncError = false;
            res.then(() => {}, fail);
        } else if (h.pointerLockSyncError) {
            h.pointerLockSyncError = false;
            fail();
        }
    } catch {
        fail();
    } finally {
        h.syncing = false;
    }
}

export function exitPointerLock(h) {
    h.pointerLockSeq++;
    h.pointerLockPending = false;
    h.pointerLockHasPromise = false;
    if (document.pointerLockElement === h.canvas && typeof document.exitPointerLock === 'function') {
        h.syncing = true;
        try { document.exitPointerLock(); }
        catch {}
        finally { h.syncing = false; }
    }
}

// Updates the unzoomed visual viewport vertical band `[top, bottom]` within `layoutH` (CSS px)
// so a focused field covered by the on-screen keyboard is shifted into view without resizing the
// canvas. Passing `layoutH <= 0` or `bottom <= top` clears any active shift.
export function syncVisualViewport(h, top, bottom, layoutH) {
    h.visualViewport = layoutH > 0 && bottom > top ? { top, bottom, layoutH } : null;
    applyKeyboardShift(h);
    if (h.key && h.domFocused && !isFieldFocused(h)) h.scheduleReconcile?.();
}
