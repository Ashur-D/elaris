import assert from 'node:assert/strict';
import test from 'node:test';
import { bridge, setup, installDom } from './fixture.mjs';

test('takeTouchTimestamp captures PointerEvent.timeStamp in FIFO order, expands coalesced moves, clamps and bounds to 64', () => {
    const { win, canvas, h } = setup();
    const origPerf = globalThis.performance;
    let perfNow = 1000;
    Object.defineProperty(globalThis, 'performance', {
        value: { now: () => perfNow },
        configurable: true,
    });
    try {
        // Non-touch and non-canvas events are ignored.
        win.dispatchEvent({ type: 'pointerdown', target: canvas, pointerType: 'mouse', pointerId: 1, timeStamp: 100 });
        win.dispatchEvent({ type: 'pointerdown', target: {}, pointerType: 'touch', pointerId: 1, timeStamp: 100 });
        assert.ok(Number.isNaN(bridge.takeTouchTimestamp(h, 1)));

        // Coalesced pointermove expands in order; chorded button !== -1 is skipped.
        win.dispatchEvent({ type: 'pointerdown', target: canvas, pointerType: 'touch', pointerId: 7, timeStamp: 200 });
        win.dispatchEvent({
            type: 'pointermove',
            target: canvas,
            pointerType: 'touch',
            pointerId: 7,
            button: -1,
            timeStamp: 230,
            getCoalescedEvents: () => [{ timeStamp: 210 }, { timeStamp: 220 }],
        });
        win.dispatchEvent({ type: 'pointermove', target: canvas, pointerType: 'touch', pointerId: 7, button: 0, timeStamp: 225 });
        win.dispatchEvent({ type: 'pointerup', target: canvas, pointerType: 'touch', pointerId: 7, timeStamp: 1500 });
        assert.equal(bridge.takeTouchTimestamp(h, 7), 200);
        assert.equal(bridge.takeTouchTimestamp(h, 7), 210);
        assert.equal(bridge.takeTouchTimestamp(h, 7), 220);
        // Future timestamp (1500 > perfNow 1000) is clamped to performance.now().
        assert.equal(bridge.takeTouchTimestamp(h, 7), 1000);
        assert.ok(Number.isNaN(bridge.takeTouchTimestamp(h, 7)));

        // Malformed / non-positive timestamps return NaN.
        win.dispatchEvent({ type: 'pointerdown', target: canvas, pointerType: 'touch', pointerId: 9, timeStamp: 0 });
        win.dispatchEvent({ type: 'pointerup', target: canvas, pointerType: 'touch', pointerId: 9, timeStamp: -5 });
        assert.ok(Number.isNaN(bridge.takeTouchTimestamp(h, 9)));
        assert.ok(Number.isNaN(bridge.takeTouchTimestamp(h, 9)));

        // Bounded FIFO (max 64): pushing 70 drops the oldest 6.
        for (let i = 1; i <= 70; i++) {
            win.dispatchEvent({ type: 'pointermove', target: canvas, pointerType: 'touch', pointerId: 3, button: -1, timeStamp: i * 10 });
        }
        assert.equal(bridge.takeTouchTimestamp(h, 3), 70);
    } finally {
        Object.defineProperty(globalThis, 'performance', { value: origPerf, configurable: true });
        bridge.destroy(h);
    }
});

test('scheduleTouchHoldConfirm uses background postTask, re-yields up to 2 turns on isInputPending, and cancels cleanly', async () => {
    const { events, h } = setup();
    const origScheduler = globalThis.scheduler;
    const origNav = globalThis.navigator;
    const tasks = [];
    let pendingChecks = 0;
    let inputPendingCalls = 0;
    Object.defineProperty(globalThis, 'scheduler', {
        value: {
            postTask(fn, opts) {
                const entry = { fn, opts, aborted: false };
                opts?.signal?.addEventListener?.('abort', () => { entry.aborted = true; });
                tasks.push(entry);
                return new Promise((resolve, reject) => {
                    entry.run = () => {
                        if (entry.aborted) { reject(new Error('aborted')); return; }
                        fn();
                        resolve();
                    };
                });
            },
        },
        configurable: true,
    });
    Object.defineProperty(globalThis, 'navigator', {
        value: {
            ...origNav,
            scheduling: {
                isInputPending(opts) {
                    assert.deepEqual(opts, { includeContinuous: true });
                    inputPendingCalls += 1;
                    return pendingChecks-- > 0;
                },
            },
        },
        configurable: true,
    });
    try {
        // Re-yields at most 2 times when input stays pending, then confirms on turn 3.
        pendingChecks = 5;
        bridge.scheduleTouchHoldConfirm(h, 42);
        assert.equal(tasks.length, 1);
        assert.equal(tasks[0].opts.priority, 'background');
        tasks[0].run();
        assert.equal(events.length, 0);
        assert.equal(tasks.length, 2);
        tasks[1].run();
        assert.equal(events.length, 0);
        assert.equal(tasks.length, 3);
        tasks[2].run();
        assert.deepEqual(events, [{ kind: 'touch_hold_confirm', attempt: 42 }]);
        assert.equal(inputPendingCalls, 2);

        // Simulated 700 ms stall where queued pointerup drains and cancels confirmation before it runs.
        events.length = 0;
        tasks.length = 0;
        pendingChecks = 0;
        bridge.scheduleTouchHoldConfirm(h, 43);
        assert.equal(tasks.length, 1);
        bridge.cancelTouchHoldConfirm(h);
        assert.equal(tasks[0].aborted, true);
        tasks[0].run();
        assert.deepEqual(events, []);
    } finally {
        Object.defineProperty(globalThis, 'scheduler', { value: origScheduler, configurable: true });
        Object.defineProperty(globalThis, 'navigator', { value: origNav, configurable: true });
        bridge.destroy(h);
    }
});

test('scheduleTouchHoldConfirm falls back to setTimeout(0) when scheduler.postTask is unavailable and clears on destroy', async () => {
    const { events, h } = setup();
    const origScheduler = globalThis.scheduler;
    Object.defineProperty(globalThis, 'scheduler', { value: undefined, configurable: true });
    try {
        bridge.scheduleTouchHoldConfirm(h, 7);
        assert.equal(events.length, 0, 'must not confirm synchronously');
        await new Promise(resolve => setTimeout(resolve, 15));
        assert.deepEqual(events, [{ kind: 'touch_hold_confirm', attempt: 7 }]);

        // destroy cancels any in-flight fallback timer.
        events.length = 0;
        bridge.scheduleTouchHoldConfirm(h, 8);
        bridge.destroy(h);
        await new Promise(resolve => setTimeout(resolve, 15));
        assert.deepEqual(events, []);
    } finally {
        Object.defineProperty(globalThis, 'scheduler', { value: origScheduler, configurable: true });
    }
});

test('supportsLiveTouchContextMenu classifies Android/Linux/ChromeOS vs Windows/iOS/iPadOS/macOS', () => {
    const cases = [
        [{ userAgentData: { platform: 'Android' }, platform: 'Linux armv8l', userAgent: 'Mozilla/5.0 (Linux; Android 15)' }, true],
        [{ userAgentData: { platform: 'Chrome OS' }, platform: 'Linux x86_64', userAgent: 'Mozilla/5.0 (X11; CrOS x86_64)' }, true],
        [{ userAgentData: { platform: 'Linux' }, platform: 'Linux x86_64', userAgent: 'Mozilla/5.0 (X11; Linux x86_64)' }, true],
        [{ platform: 'Linux armv8l', userAgent: 'Mozilla/5.0 (Android 14; Mobile; rv:130.0)' }, true],
        // Windows Chrome defers touch contextmenu until finger lift -> false.
        [{ userAgentData: { platform: 'Windows' }, platform: 'Win32', userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)' }, false],
        // Spoofed Android UA on Windows Chrome where userAgentData still reports Windows -> false.
        [{ userAgentData: { platform: 'Windows' }, platform: 'Linux armv8l', userAgent: 'Mozilla/5.0 (Linux; Android 14)' }, false],
        // iOS / iPadOS (including iPadOS desktop mode MacIntel + maxTouchPoints > 1) -> false.
        [{ platform: 'iPhone', userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)', maxTouchPoints: 5 }, false],
        [{ platform: 'MacIntel', userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)', maxTouchPoints: 5 }, false],
        // macOS -> false.
        [{ userAgentData: { platform: 'macOS' }, platform: 'MacIntel', userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)', maxTouchPoints: 0 }, false],
        // Missing / empty navigator -> false.
        [null, false],
        [{}, false],
    ];
    for (const [nav, want] of cases) {
        assert.equal(bridge.supportsLiveTouchContextMenu(nav), want, JSON.stringify(nav));
    }
});

test('document contextmenu forwards touch_hold only while a canvas touch is active and leaves mouse right-click alone', () => {
    const { doc, win, canvas, events, h } = setup();
    try {
        // Stray contextmenu with no active touch on canvas sends no touch_hold.
        let prevented = false;
        doc.dispatchEvent({ type: 'contextmenu', target: canvas, pointerType: 'touch', pointerId: 5, button: 0, preventDefault() { prevented = true; } });
        assert.equal(prevented, true);
        assert.deepEqual(events, []);

        // Active touch on canvas: contextmenu prevents default and forwards touch_hold with pointerId.
        win.dispatchEvent({ type: 'pointerdown', target: canvas, pointerType: 'touch', pointerId: 11, timeStamp: 100 });
        prevented = false;
        doc.dispatchEvent({ type: 'contextmenu', target: canvas, pointerType: 'touch', pointerId: 11, button: -1, preventDefault() { prevented = true; } });
        assert.equal(prevented, true);
        assert.deepEqual(events, [{ kind: 'touch_hold', id: 11 }]);

        // Mouse right-click contextmenu while touch is active is NOT treated as touch_hold.
        events.length = 0;
        doc.dispatchEvent({ type: 'contextmenu', target: canvas, pointerType: 'mouse', pointerId: 1, button: 2, preventDefault() {} });
        assert.deepEqual(events, []);

        // After pointerup clears activeTouchId, a deferred post-lift contextmenu sends no touch_hold.
        win.dispatchEvent({ type: 'pointerup', target: canvas, pointerType: 'touch', pointerId: 11, timeStamp: 900 });
        doc.dispatchEvent({ type: 'contextmenu', target: canvas, pointerType: 'touch', pointerId: 11, button: 0, preventDefault() {} });
        assert.deepEqual(events, []);
    } finally {
        bridge.destroy(h);
    }
});

test('scheduleTouchHoldConfirm waits two animation frames before confirming so pointerup delivered after raf1 cancels the hold', () => {
    const { events, h } = setup();
    const origRAF = globalThis.requestAnimationFrame;
    const origCAF = globalThis.cancelAnimationFrame;
    const origScheduler = globalThis.scheduler;
    const origNav = globalThis.navigator;
    let nextRafId = 1;
    const rafs = new Map();
    const tasks = [];
    Object.defineProperty(globalThis, 'requestAnimationFrame', {
        value: cb => { const id = nextRafId++; rafs.set(id, cb); return id; },
        configurable: true,
    });
    Object.defineProperty(globalThis, 'cancelAnimationFrame', {
        value: id => { rafs.delete(id); },
        configurable: true,
    });
    Object.defineProperty(globalThis, 'scheduler', {
        value: {
            postTask(fn, opts) {
                const entry = { fn, opts, aborted: false };
                opts?.signal?.addEventListener?.('abort', () => { entry.aborted = true; });
                tasks.push(entry);
                return new Promise((resolve, reject) => {
                    entry.run = () => {
                        if (entry.aborted) { reject(new Error('aborted')); return; }
                        fn();
                        resolve();
                    };
                });
            },
        },
        configurable: true,
    });
    Object.defineProperty(globalThis, 'navigator', {
        value: { ...origNav, scheduling: { isInputPending: () => false } },
        configurable: true,
    });
    const flushOneRaf = () => {
        const batch = [...rafs.entries()];
        rafs.clear();
        for (const [, cb] of batch) cb(performance.now());
    };
    const flushTasks = () => {
        const batch = tasks.splice(0);
        for (const t of batch) t.run();
    };
    try {
        // Reproduce the measured Chromium post-stall order:
        // 1. Stale rAF schedules confirmation.
        // 2. Background tasks + raf1 + post-raf1 tasks all run with isInputPending() === false.
        // 3. Waiting pointerup arrives AFTER raf1 and calls cancelTouchHoldConfirm(h).
        // 4. raf2 + trailing tasks run: touch_hold_confirm must NOT have fired.
        bridge.scheduleTouchHoldConfirm(h, 99);
        flushTasks();
        assert.deepEqual(events, [], 'must not confirm on a background task before raf1');
        flushOneRaf(); // raf1 (overdue post-stall frame)
        flushTasks();
        assert.deepEqual(events, [], 'must not confirm after only raf1 before fresh post-stall raf2');

        // Waiting pointerup arrives after raf1 commits and cancels the hold.
        bridge.cancelTouchHoldConfirm(h);
        assert.equal(rafs.size, 0, 'cancelling must cancel pending raf2 so idle page sleeps');
        flushOneRaf();
        flushTasks();
        assert.deepEqual(events, []);

        // Genuine hold (no pointerup): confirms after raf1 -> raf2 -> background task.
        bridge.scheduleTouchHoldConfirm(h, 100);
        flushOneRaf(); // raf1
        assert.deepEqual(events, []);
        flushOneRaf(); // raf2
        assert.deepEqual(events, [], 'must wait for trailing background task after raf2');
        flushTasks();
        assert.deepEqual(events, [{ kind: 'touch_hold_confirm', attempt: 100 }]);
        assert.equal(rafs.size, 0);
    } finally {
        Object.defineProperty(globalThis, 'requestAnimationFrame', { value: origRAF, configurable: true });
        Object.defineProperty(globalThis, 'cancelAnimationFrame', { value: origCAF, configurable: true });
        Object.defineProperty(globalThis, 'scheduler', { value: origScheduler, configurable: true });
        Object.defineProperty(globalThis, 'navigator', { value: origNav, configurable: true });
        bridge.destroy(h);
    }
});

test('Safari gesturestart and gesturechange only prevent native pinch-zoom when Rune claims it', () => {
    const { doc, win, body } = installDom({ platform: 'MacIntel' });
    const canvas = doc.createElement('canvas');
    canvas.getBoundingClientRect = () => ({ left: 10, top: 20, right: 410, bottom: 320, width: 400, height: 300 });
    body.append(canvas);
    const events = [];
    let shouldClaim = false;
    let h;
    h = bridge.mount(canvas, msg => {
        const ev = JSON.parse(msg);
        events.push(ev);
        if (ev.kind === 'gesture_start') bridge.syncGesture(h, shouldClaim);
    }, false, false, false);
    const dispatchGesture = (type, target, extra = {}) => {
        let prevented = false;
        doc.dispatchEvent({ type, target, preventDefault() { prevented = true; }, ...extra });
        return prevented;
    };
    try {
        // 1. Unclaimed gesturestart/gesturechange on canvas leaves Safari pinch-zoom untouched.
        shouldClaim = false;
        assert.equal(dispatchGesture('gesturestart', canvas, { clientX: 60, clientY: 90 }), false);
        assert.deepEqual(events, [{ kind: 'gesture_start', x: 50, y: 70 }]);
        assert.equal(dispatchGesture('gesturechange', canvas), false);
        dispatchGesture('gestureend', canvas);

        // 2. Claimed gesturestart/gesturechange prevents Safari zoom until gestureend.
        events.length = 0;
        shouldClaim = true;
        assert.equal(dispatchGesture('gesturestart', canvas, { clientX: 110, clientY: 120 }), true);
        assert.deepEqual(events, [{ kind: 'gesture_start', x: 100, y: 100 }]);
        assert.equal(dispatchGesture('gesturechange', canvas), true);
        dispatchGesture('gestureend', canvas);
        assert.equal(dispatchGesture('gesturechange', canvas), false, 'gestureend clears active claim');

        // 3. Window blur clears active gesture claim so stray gesturechange is not prevented.
        assert.equal(dispatchGesture('gesturestart', canvas, { clientX: 50, clientY: 50 }), true);
        win.dispatchEvent({ type: 'blur' });
        assert.equal(dispatchGesture('gesturechange', canvas), false);

        // 4. Armed a11y child is owned by Rune; missing clientX/clientY omits x/y so Rust uses pointer().
        events.length = 0;
        const link = doc.createElement('a');
        h.a11y.append(link);
        shouldClaim = true;
        assert.equal(dispatchGesture('gesturestart', link), true);
        assert.deepEqual(events, [{ kind: 'gesture_start' }]);
        dispatchGesture('gestureend', link);

        // 5. Gesture outside Rune's elements (host page in embedded mode) never queries or prevents.
        events.length = 0;
        const hostDiv = doc.createElement('div');
        body.append(hostDiv);
        shouldClaim = true;
        assert.equal(dispatchGesture('gesturestart', hostDiv, { clientX: 15, clientY: 25 }), false);
        assert.deepEqual(events, []);
        assert.equal(dispatchGesture('gesturechange', hostDiv), false);
    } finally {
        bridge.destroy(h);
    }

    // 6. Document mode (page=true) and fitHeight=true never install gesturestart blockers.
    for (const opts of [{ embedded: false, fitHeight: false, page: true }, { embedded: true, fitHeight: true, page: false }]) {
        const s = setup(opts);
        try {
            let prevented = false;
            s.doc.dispatchEvent({
                type: 'gesturestart', target: s.canvas, clientX: 40, clientY: 40,
                preventDefault() { prevented = true; },
            });
            assert.equal(prevented, false);
            assert.equal(s.events.some(e => e.kind === 'gesture_start'), false);
        } finally {
            bridge.destroy(s.h);
        }
    }
});
