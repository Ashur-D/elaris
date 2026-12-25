import assert from 'node:assert/strict';
import test from 'node:test';
import { bridge, setup } from './fixture.mjs';

test('requestPointerLock requests plain lock synchronously, upgrades unadjustedMovement in place, and handles exit and refusal', async () => {
    const { events, doc, canvas, h } = setup();
    const flushMicrotasks = () => new Promise(r => queueMicrotask(r));
    const calls = [];
    let exitCalls = 0;
    doc.pointerLockElement = null;
    doc.exitPointerLock = () => {
        exitCalls++;
        if (doc.pointerLockElement) {
            doc.pointerLockElement = null;
            doc.dispatchEvent({ type: 'pointerlockchange' });
        }
    };
    try {
        // 1. Plain requestPointerLock() runs synchronously on the first click; once locked,
        // in-place { unadjustedMovement: true } upgrade rejecting with NotSupportedError
        // (even alongside pointerlockerror) keeps the plain lock intact and caches fallback.
        canvas.requestPointerLock = opts => {
            calls.push(opts);
            if (opts && opts.unadjustedMovement) {
                doc.dispatchEvent({ type: 'pointerlockerror' });
                const err = new Error('not supported');
                err.name = 'NotSupportedError';
                return Promise.reject(err);
            }
            return Promise.resolve().then(() => {
                doc.pointerLockElement = canvas;
                // Even a stray pointerlockerror arriving between promise resolution and
                // pointerlockchange must not abort the pending lock.
                doc.dispatchEvent({ type: 'pointerlockerror' });
                doc.dispatchEvent({ type: 'pointerlockchange' });
            });
        };
        bridge.requestPointerLock(h);
        assert.deepEqual(calls, [undefined], 'first call is synchronous plain requestPointerLock()');
        await flushMicrotasks();
        await flushMicrotasks();
        await flushMicrotasks();
        assert.deepEqual(calls, [undefined, { unadjustedMovement: true }]);
        assert.equal(doc.pointerLockElement, canvas, 'plain lock stays intact after NotSupportedError upgrade');
        assert.equal(exitCalls, 0);
        assert.deepEqual(events, [{ kind: 'pointer_lock', locked: true }]);

        // 2. While locked, mouse pointermove sends movementX/movementY; touch and zero deltas are ignored.
        events.length = 0;
        doc.dispatchEvent({ type: 'pointermove', pointerType: 'mouse', movementX: 12, movementY: -4 });
        doc.dispatchEvent({ type: 'pointermove', pointerType: 'mouse', movementX: 0, movementY: 0 });
        doc.dispatchEvent({ type: 'pointermove', pointerType: 'touch', movementX: 9, movementY: 9 });
        assert.deepEqual(events, [{ kind: 'pointer_motion', dx: 12, dy: -4 }]);

        // 3. Browser exits lock (Escape / tab switch): pointerlockchange sends locked: false,
        // and subsequent pointermove sends nothing.
        events.length = 0;
        doc.pointerLockElement = null;
        doc.dispatchEvent({ type: 'pointerlockchange' });
        doc.dispatchEvent({ type: 'pointermove', pointerType: 'mouse', movementX: 25, movementY: 5 });
        assert.deepEqual(events, [{ kind: 'pointer_lock', locked: false }]);

        // 4. Subsequent grant skips unadjustedMovement upgrade (cached), and SecurityError refusal
        // (e.g. Chrome cooldown or unfocused document) reports locked: false without retrying.
        calls.length = 0;
        events.length = 0;
        canvas.requestPointerLock = opts => {
            calls.push(opts);
            const err = new Error('cooldown');
            err.name = 'SecurityError';
            return Promise.reject(err);
        };
        bridge.requestPointerLock(h);
        await flushMicrotasks();
        await flushMicrotasks();
        assert.deepEqual(calls, [undefined]);
        assert.deepEqual(events, [{ kind: 'pointer_lock', locked: false, refused: true }]);

        // 5. On a browser that DOES support unadjustedMovement, the in-place upgrade succeeds
        // and its second pointerlockchange does not emit a duplicate locked: true event.
        h.pointerLockUnadjustedFailed = false;
        calls.length = 0;
        events.length = 0;
        canvas.requestPointerLock = opts => {
            calls.push(opts);
            return Promise.resolve().then(() => {
                doc.pointerLockElement = canvas;
                doc.dispatchEvent({ type: 'pointerlockchange' });
            });
        };
        bridge.requestPointerLock(h);
        await flushMicrotasks();
        await flushMicrotasks();
        await flushMicrotasks();
        assert.deepEqual(calls, [undefined, { unadjustedMovement: true }]);
        assert.deepEqual(events, [{ kind: 'pointer_lock', locked: true }]);
        doc.pointerLockElement = null;
        doc.dispatchEvent({ type: 'pointerlockchange' });

        // 6. Legacy non-Promise browser: pointerlockerror reports refusal.
        events.length = 0;
        canvas.requestPointerLock = () => undefined;
        bridge.requestPointerLock(h);
        doc.dispatchEvent({ type: 'pointerlockerror' });
        assert.deepEqual(events, [{ kind: 'pointer_lock', locked: false, refused: true }]);

        // 7. exitPointerLock cancels a pending request so a stale late grant exits immediately,
        // and destroy() exits an active lock.
        events.length = 0;
        canvas.requestPointerLock = () => new Promise(() => {});
        bridge.requestPointerLock(h);
        bridge.exitPointerLock(h);
        doc.pointerLockElement = canvas;
        doc.dispatchEvent({ type: 'pointerlockchange' });
        assert.equal(exitCalls, 1, 'stale grant after exitPointerLock must exit immediately');
        assert.deepEqual(events, []);

        // Active lock is released on destroy().
        doc.pointerLockElement = canvas;
        h.pointerLocked = true;
    } finally {
        bridge.destroy(h);
    }
    assert.equal(doc.pointerLockElement, null);
});

test('syncKeepAwake acquires, stays idempotent, releases on disable, and releases on destroy', async () => {
    const { doc, h } = setup();
    doc.visibilityState = 'visible';
    const requests = [];
    const sentinels = [];
    globalThis.navigator.wakeLock = {
        request(kind) {
            requests.push(kind);
            const listeners = new Map();
            const sentinel = {
                released: false,
                releaseCalls: 0,
                addEventListener(type, fn) {
                    if (!listeners.has(type)) listeners.set(type, []);
                    listeners.get(type).push(fn);
                },
                async release() {
                    this.releaseCalls++;
                    this.released = true;
                    for (const fn of listeners.get('release') ?? []) fn();
                },
            };
            sentinels.push(sentinel);
            return Promise.resolve(sentinel);
        },
    };
    try {
        bridge.syncKeepAwake(h, true);
        // Second enable while pending is idempotent.
        bridge.syncKeepAwake(h, true);
        await Promise.resolve();
        await Promise.resolve();
        assert.deepEqual(requests, ['screen']);
        assert.equal(sentinels.length, 1);
        assert.equal(sentinels[0].released, false);

        // Idempotent enable while already held.
        bridge.syncKeepAwake(h, true);
        await Promise.resolve();
        assert.equal(requests.length, 1);

        // Disable releases cleanly.
        bridge.syncKeepAwake(h, false);
        assert.equal(sentinels[0].releaseCalls, 1);
        assert.equal(sentinels[0].released, true);

        // Re-enable acquires a fresh sentinel, then destroy releases it.
        bridge.syncKeepAwake(h, true);
        await Promise.resolve();
        await Promise.resolve();
        assert.equal(sentinels.length, 2);
        assert.equal(sentinels[1].released, false);
    } finally {
        bridge.destroy(h);
    }
    assert.equal(sentinels[1].releaseCalls, 1);
    assert.equal(sentinels[1].released, true);
});

test('syncKeepAwake re-acquires Screen Wake Lock on visibilitychange when visible', async () => {
    const { doc, h } = setup();
    doc.visibilityState = 'visible';
    const sentinels = [];
    globalThis.navigator.wakeLock = {
        request() {
            const listeners = new Map();
            const sentinel = {
                released: false,
                addEventListener(type, fn) {
                    if (!listeners.has(type)) listeners.set(type, []);
                    listeners.get(type).push(fn);
                },
                simulateSystemRelease() {
                    this.released = true;
                    for (const fn of listeners.get('release') ?? []) fn();
                },
                async release() { this.released = true; },
            };
            sentinels.push(sentinel);
            return Promise.resolve(sentinel);
        },
    };
    try {
        bridge.syncKeepAwake(h, true);
        await Promise.resolve();
        await Promise.resolve();
        assert.equal(sentinels.length, 1);

        // Browser auto-releases wake lock when tab hides.
        doc.visibilityState = 'hidden';
        sentinels[0].simulateSystemRelease();
        doc.dispatchEvent({ type: 'visibilitychange' });
        await Promise.resolve();
        assert.equal(sentinels.length, 1);

        // Returning to visible re-acquires automatically.
        doc.visibilityState = 'visible';
        doc.dispatchEvent({ type: 'visibilitychange' });
        await Promise.resolve();
        await Promise.resolve();
        assert.equal(sentinels.length, 2);
        assert.equal(sentinels[1].released, false);
    } finally {
        bridge.destroy(h);
    }
});

test('syncKeepAwake releases late sentinel when disabled mid-request and fails soft if unsupported/denied', async () => {
    const { doc, h } = setup();
    doc.visibilityState = 'visible';
    try {
        // Unsupported navigator.wakeLock is a clean no-op.
        delete globalThis.navigator.wakeLock;
        bridge.syncKeepAwake(h, true);
        bridge.syncKeepAwake(h, false);

        // Rejected request fails soft without throwing.
        globalThis.navigator.wakeLock = { request: () => Promise.reject(new Error('NotAllowedError')) };
        bridge.syncKeepAwake(h, true);
        await Promise.resolve();
        await Promise.resolve();
        assert.equal(h.wakeLockPending, false);
        assert.equal(h.wakeLockSentinel, null);

        // Disabling while a request is still in flight releases the resolved sentinel immediately.
        let resolveLock;
        globalThis.navigator.wakeLock = {
            request: () => new Promise(res => { resolveLock = res; }),
        };
        bridge.syncKeepAwake(h, true);
        await Promise.resolve();
        bridge.syncKeepAwake(h, false);
        let lateReleased = 0;
        resolveLock({ released: false, async release() { lateReleased++; this.released = true; } });
        await Promise.resolve();
        await Promise.resolve();
        assert.equal(lateReleased, 1);
        assert.equal(h.wakeLockSentinel, null);
    } finally {
        bridge.destroy(h);
    }
});
