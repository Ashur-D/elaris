import assert from 'node:assert/strict';
import test from 'node:test';
import { bridge, setup } from './fixture.mjs';

test('syncVisualViewport shifts covered focused fields above the keyboard without blurring or resizing, and clears on retract or blur', () => {
    const { doc, body, canvas, h } = setup({ coarsePointer: true });
    const cpu = doc.createElement('canvas');
    cpu.setAttribute('data-rune-cpu', '');
    body.insertBefore(cpu, canvas);
    try {
        // Focus password field at mid-screen (y=260..284), already visible above h=362.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        bridge.syncCaret(h, 24, 260, 2, 24);
        assert.equal(doc.activeElement, h.password);
        assert.equal(h.password.inert, false);
        assert.equal(h.password.inputMode, 'text');

        bridge.syncVisualViewport(h, 0, 389, 699);
        bridge.syncVisualViewport(h, 0, 362, 699);
        assert.equal(doc.activeElement, h.password, 'visualViewport shrink must not blur focused password input');
        assert.equal(h.password.inert, false);
        assert.equal(h.password.inputMode, 'text');
        assert.equal(canvas.style.transform || '', '', 'already-visible field needs no canvas shift');
        assert.equal(cpu.style.transform || '', '');
        assert.equal(h.a11y.style.transform || '', '');

        // Move focus to a lower plain field (y=520..544) covered by the keyboard (visBottom=362).
        bridge.sync(h, 'bottom', 'hi', 0, 2, 2, false);
        bridge.syncCaret(h, 24, 520, 2, 24);
        assert.equal(doc.activeElement, h.textarea);
        // shift = min(544 + 16 - 362, 520 - 16, 699 - 362) = 198
        assert.equal(canvas.style.transform, 'translate3d(0, -198px, 0)');
        assert.equal(cpu.style.transform, 'translate3d(0, -198px, 0)');
        assert.equal(h.a11y.style.transform, 'translate3d(0, -198px, 0)');
        assert.equal(h.textarea.style.top, '322px', 'hidden input tracks visual shifted caret position');

        // Keyboard retracts back to full layout height: transform clears cleanly while keeping focus.
        bridge.syncVisualViewport(h, 0, 699, 699);
        assert.equal(canvas.style.transform, '');
        assert.equal(cpu.style.transform, '');
        assert.equal(h.a11y.style.transform, '');
        assert.equal(h.textarea.style.top, '520px');
        assert.equal(doc.activeElement, h.textarea);

        // Re-open keyboard and blur: clearing focus resets transform immediately.
        bridge.syncVisualViewport(h, 0, 362, 699);
        assert.equal(canvas.style.transform, 'translate3d(0, -198px, 0)');
        bridge.sync(h, '', '', 0, 0, 0, false);
        assert.equal(canvas.style.transform, '');
        assert.equal(cpu.style.transform, '');
        assert.equal(h.a11y.style.transform, '');
        assert.equal(h.textarea.inert, true);
        assert.equal(h.password.inert, true);
    } finally {
        bridge.destroy(h);
        cpu.remove();
    }

    // Embedded and document (page) modes must never overwrite canvas transform.
    for (const opts of [{ embedded: true }, { page: true }]) {
        const ctx = setup(opts);
        try {
            bridge.sync(ctx.h, 'f', 'abc', 0, 3, 3, false);
            bridge.syncCaret(ctx.h, 24, 520, 2, 24);
            bridge.syncVisualViewport(ctx.h, 0, 362, 699);
            assert.equal(ctx.canvas.style.transform || '', '');
        } finally {
            bridge.destroy(ctx.h);
        }
    }
});

test('external hidden-input blur reports field_blur, ignores window/menu/sync blurs, and activate refocuses already-focused input', async () => {
    const { doc, body, canvas, win, events, h } = setup({ coarse: true });
    let focusedDoc = true;
    doc.hasFocus = () => focusedDoc;
    const focusCalls = [];
    for (const [name, el] of [['textarea', h.textarea], ['password', h.password]]) {
        const orig = el.focus.bind(el);
        el.focus = opts => {
            focusCalls.push({ name, wasActive: doc.activeElement === el, inputMode: el.inputMode, inert: el.inert });
            return orig(opts);
        };
    }
    try {
        await Promise.resolve();
        // 1. Focus password field, then blur externally to body (iOS keyboard dismissal with no pointer event).
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        assert.equal(doc.activeElement, h.password);
        events.length = 0;

        doc.activeElement = body;
        h.password.dispatchEvent({ type: 'blur' });
        await Promise.resolve();
        assert.deepEqual(events, [{ kind: 'field_blur', key: 'pw' }]);

        // Rust answers with sync(h, '', ...) -> clears key and sets inert without stealing focus to canvas.
        bridge.sync(h, '', '', 0, 0, 0, false);
        assert.equal(doc.activeElement, body);
        assert.equal(h.password.inert, true);
        assert.equal(h.password.inputMode, 'none');

        // 2. External blur to canvas (Lyzev trace: focusout next=BODY, focusin <CANVAS>) emits field_blur,
        // and a non-gesture sync() before the microtask must not silently reclaim focus from canvas.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        events.length = 0;
        focusCalls.length = 0;

        canvas.focus();
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        assert.equal(doc.activeElement, canvas, 'sync must not reclaim focus while an external blur is pending');
        assert.equal(focusCalls.length, 0);
        await Promise.resolve();
        assert.deepEqual(events, [{ kind: 'field_blur', key: 'pw' }]);
        bridge.sync(h, '', '', 0, 0, 0, false);

        // 3. Re-tapping an already-focused field still invokes focus() inside activate() so WebKit runs elementDidRefocus.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        assert.equal(doc.activeElement, h.password);
        focusCalls.length = 0;
        bridge.activate(h);
        assert.deepEqual(focusCalls, [{ name: 'password', wasActive: true, inputMode: 'text', inert: false }]);

        // 4. Window blur (!document.hasFocus()) does NOT emit field_blur (handled by window_focus).
        events.length = 0;
        focusedDoc = false;
        doc.activeElement = body;
        h.password.dispatchEvent({ type: 'blur' });
        win.dispatchEvent({ type: 'blur' });
        await Promise.resolve();
        assert.deepEqual(events, []);
        focusedDoc = true;

        // 5. Internal sync() clearing focus or switching fields does NOT emit field_blur.
        bridge.activate(h);
        events.length = 0;
        bridge.sync(h, 'plain', 'hi', 0, 2, 2, false);
        bridge.sync(h, '', '', 0, 0, 0, false);
        await Promise.resolve();
        assert.deepEqual(events, []);

        // 6. Blur during an active touch defers until pointerup: activate() suppresses it, otherwise it emits field_blur.
        bridge.sync(h, 'plain', 'hi', 0, 2, 2, false);
        bridge.activate(h);
        events.length = 0;
        win.dispatchEvent({ type: 'pointerdown', target: canvas, pointerType: 'touch', pointerId: 7, timeStamp: 10 });
        canvas.focus();
        await Promise.resolve();
        assert.deepEqual(events, [], 'blur held while touch is down');
        win.dispatchEvent({ type: 'pointerup', target: canvas, pointerType: 'touch', pointerId: 7, timeStamp: 20 });
        bridge.activate(h);
        await Promise.resolve();
        assert.deepEqual(events, [], 'activate() inside pointerup cancels deferred field_blur');

        // Touch cancelled without activate() flushes the deferred field_blur.
        win.dispatchEvent({ type: 'pointerdown', target: canvas, pointerType: 'touch', pointerId: 8, timeStamp: 30 });
        canvas.focus();
        win.dispatchEvent({ type: 'pointercancel', target: canvas, pointerType: 'touch', pointerId: 8, timeStamp: 40 });
        await Promise.resolve();
        assert.deepEqual(events, [{ kind: 'field_blur', key: 'plain' }]);

        // 7. Holding keyboard shift across pointerdown -> pointerup for mouse, pen, and touch.
        for (const [pointerType, pid] of [['mouse', 11], ['pen', 12], ['touch', 13]]) {
            bridge.sync(h, 'bottom', 'hi', 0, 2, 2, false);
            bridge.activate(h);
            bridge.syncCaret(h, 24, 520, 2, 24);
            bridge.syncVisualViewport(h, 0, 362, 699);
            assert.equal(canvas.style.transform, 'translate3d(0, -198px, 0)');

            // pointerdown blurs the field in Rune -> sync(h, '', ...) runs while pointer is held.
            win.dispatchEvent({ type: 'pointerdown', target: canvas, pointerType, pointerId: pid, timeStamp: 50 });
            bridge.sync(h, '', '', 0, 0, 0, false);
            assert.equal(canvas.style.transform, 'translate3d(0, -198px, 0)', `${pointerType}: transform stays held until pointerup`);

            // Window bubble pointerup clears transform after target-phase canvas pointerup has finished.
            win.dispatchEvent({ type: 'pointerup', target: canvas, pointerType, pointerId: pid, timeStamp: 60 });
            assert.equal(canvas.style.transform, '', `${pointerType}: transform clears after pointerup`);
        }
    } finally {
        bridge.destroy(h);
    }
});

test('next-frame focus reconciliation clears stale caret across transient window blur, delayed activeElement, visualViewport retract, and visibility return with zero idle rAFs', async () => {
    const origRaf = Object.getOwnPropertyDescriptor(globalThis, 'requestAnimationFrame');
    const origCancel = Object.getOwnPropertyDescriptor(globalThis, 'cancelAnimationFrame');
    const rafQueue = [];
    let nextRafId = 1;
    let rafScheduled = 0;
    Object.defineProperty(globalThis, 'requestAnimationFrame', {
        configurable: true,
        value: cb => {
            rafScheduled += 1;
            const id = nextRafId++;
            rafQueue.push({ id, cb });
            return id;
        },
    });
    Object.defineProperty(globalThis, 'cancelAnimationFrame', {
        configurable: true,
        value: id => {
            const idx = rafQueue.findIndex(item => item.id === id);
            if (idx >= 0) rafQueue.splice(idx, 1);
        },
    });
    const flushRaf = () => {
        const batch = rafQueue.splice(0, rafQueue.length);
        for (const item of batch) item.cb(0);
    };

    const { doc, body, win, events, h } = setup({ coarse: true });
    let focusedDoc = true;
    doc.hasFocus = () => focusedDoc;
    try {
        await Promise.resolve();

        // 1. Transient window blur + field blur -> window focus with activeElement === body.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        events.length = 0;
        focusedDoc = false;
        doc.activeElement = body;
        h.password.dispatchEvent({ type: 'blur' });
        win.dispatchEvent({ type: 'blur' });
        await Promise.resolve();
        assert.deepEqual(events, [], 'window blur alone does not emit field_blur');
        focusedDoc = true;
        win.dispatchEvent({ type: 'focus' });
        flushRaf();
        assert.deepEqual(events, [{ kind: 'field_blur', key: 'pw' }]);
        bridge.sync(h, '', '', 0, 0, 0, false);

        // 2. blur fires while document.activeElement briefly still reports h.password, then settles to body before rAF.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        events.length = 0;
        h.password.dispatchEvent({ type: 'blur' });
        await Promise.resolve();
        assert.deepEqual(events, [], 'microtask defers when activeElement is still h.password');
        doc.activeElement = body;
        flushRaf();
        assert.deepEqual(events, [{ kind: 'field_blur', key: 'pw' }]);
        bridge.sync(h, '', '', 0, 0, 0, false);

        // 3. visualViewport retracts to 699 after a suppressed blur left activeElement === body.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        events.length = 0;
        bridge.syncVisualViewport(h, 0, 362, 699);
        focusedDoc = false;
        doc.activeElement = body;
        h.password.dispatchEvent({ type: 'blur' });
        win.dispatchEvent({ type: 'blur' });
        await Promise.resolve();
        focusedDoc = true;
        bridge.syncVisualViewport(h, 0, 699, 699);
        flushRaf();
        assert.deepEqual(events, [{ kind: 'field_blur', key: 'pw' }]);
        bridge.sync(h, '', '', 0, 0, 0, false);

        // 4. visibilitychange returning from hidden when DOM focus left h.password.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        events.length = 0;
        doc.hidden = true;
        doc.dispatchEvent({ type: 'visibilitychange' });
        doc.activeElement = body;
        h.password.dispatchEvent({ type: 'blur' });
        await Promise.resolve();
        assert.deepEqual(events, []);
        doc.hidden = false;
        doc.dispatchEvent({ type: 'visibilitychange' });
        flushRaf();
        assert.deepEqual(events, [{ kind: 'field_blur', key: 'pw' }]);
        bridge.sync(h, '', '', 0, 0, 0, false);

        // 5. No blur (DOM input stays active across keyboard open/retract) keeps focus and schedules 0 rAFs.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        events.length = 0;
        const rafBefore = rafScheduled;
        bridge.syncVisualViewport(h, 0, 362, 699);
        bridge.syncVisualViewport(h, 0, 699, 699);
        assert.equal(rafScheduled, rafBefore, 'focused input across visualViewport resize schedules zero rAFs');
        assert.deepEqual(events, []);
    } finally {
        bridge.destroy(h);
        if (origRaf) Object.defineProperty(globalThis, 'requestAnimationFrame', origRaf);
        else delete globalThis.requestAnimationFrame;
        if (origCancel) Object.defineProperty(globalThis, 'cancelAnimationFrame', origCancel);
        else delete globalThis.cancelAnimationFrame;
    }
});

test('rapid mouse clicks reusing pointerId=1 cancel stale pointer-end fallback timer so second press keeps keyboard shift', () => {
    const origSetTimeout = globalThis.setTimeout;
    const origClearTimeout = globalThis.clearTimeout;
    const timers = new Map();
    let nextTimer = 1;
    Object.defineProperty(globalThis, 'setTimeout', {
        configurable: true,
        value: (fn, _ms) => {
            const id = nextTimer++;
            timers.set(id, fn);
            return id;
        },
    });
    Object.defineProperty(globalThis, 'clearTimeout', {
        configurable: true,
        value: id => { timers.delete(id); },
    });
    const flushTimers = () => {
        const batch = [...timers.entries()];
        timers.clear();
        for (const [, fn] of batch) fn();
    };

    const { canvas, win, h } = setup({ coarse: true });
    try {
        // Press 1 (mouse pointerId=1): focus bottom field, shift up, click and release.
        bridge.sync(h, 'bottom', 'hi', 0, 2, 2, false);
        bridge.activate(h);
        bridge.syncCaret(h, 24, 520, 2, 24);
        bridge.syncVisualViewport(h, 0, 362, 699);
        assert.equal(canvas.style.transform, 'translate3d(0, -198px, 0)');

        win.dispatchEvent({ type: 'pointerdown', target: canvas, pointerType: 'mouse', pointerId: 1, timeStamp: 10 });
        win.dispatchEvent({ type: 'pointerup', target: canvas, pointerType: 'mouse', pointerId: 1, timeStamp: 20 });

        // Press 2 (same mouse pointerId=1) starts BEFORE Press 1's fallback setTimeout(0) has fired.
        // Press 2 blurs the bottom field on pointerdown -> sync('', ...) runs while pointer is held.
        win.dispatchEvent({ type: 'pointerdown', target: canvas, pointerType: 'mouse', pointerId: 1, timeStamp: 25 });
        bridge.sync(h, '', '', 0, 0, 0, false);
        assert.equal(canvas.style.transform, 'translate3d(0, -198px, 0)');

        // Stale timer from Press 1 fires mid-Press 2: must NOT delete Press 2's pid=1 or drop shift!
        flushTimers();
        assert.equal(canvas.style.transform, 'translate3d(0, -198px, 0)', 'stale timer from first press must not drop keyboard shift during second press');

        // Press 2 releases: transform now clears cleanly.
        win.dispatchEvent({ type: 'pointerup', target: canvas, pointerType: 'mouse', pointerId: 1, timeStamp: 35 });
        assert.equal(canvas.style.transform, '');
    } finally {
        bridge.destroy(h);
        Object.defineProperty(globalThis, 'setTimeout', { configurable: true, value: origSetTimeout });
        Object.defineProperty(globalThis, 'clearTimeout', { configurable: true, value: origClearTimeout });
    }
});

test('blur/focusout with activeElement lagging past first rAF still reconciles on trailing check, and a new focus cancels it', async () => {
    const origRaf = Object.getOwnPropertyDescriptor(globalThis, 'requestAnimationFrame');
    const origCancel = Object.getOwnPropertyDescriptor(globalThis, 'cancelAnimationFrame');
    const origSetTimeout = globalThis.setTimeout;
    const origClearTimeout = globalThis.clearTimeout;
    const rafQueue = [];
    const timers = new Map();
    let nextId = 1;
    Object.defineProperty(globalThis, 'requestAnimationFrame', {
        configurable: true,
        value: cb => { const id = nextId++; rafQueue.push({ id, cb }); return id; },
    });
    Object.defineProperty(globalThis, 'cancelAnimationFrame', {
        configurable: true,
        value: id => { const i = rafQueue.findIndex(x => x.id === id); if (i >= 0) rafQueue.splice(i, 1); },
    });
    Object.defineProperty(globalThis, 'setTimeout', {
        configurable: true,
        value: (fn, _ms) => { const id = nextId++; timers.set(id, fn); return id; },
    });
    Object.defineProperty(globalThis, 'clearTimeout', {
        configurable: true,
        value: id => { timers.delete(id); },
    });
    const flushRaf = () => { for (const x of rafQueue.splice(0)) x.cb(0); };
    const flushTimers = () => { const batch = [...timers.entries()]; timers.clear(); for (const [, fn] of batch) fn(); };

    const { doc, body, events, h } = setup({ coarse: true });
    doc.hasFocus = () => true;
    try {
        await Promise.resolve();
        // 1. blur/focusout fires while activeElement lags past the first rAF, then settles to body.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        events.length = 0;
        h.password.dispatchEvent({ type: 'blur' });
        h.password.dispatchEvent({ type: 'focusout' });
        await Promise.resolve();
        flushRaf(); // rAF1 fires while activeElement is still h.password (e.g. 16.6ms < 20ms lag)
        assert.deepEqual(events, []);
        doc.activeElement = body; // activeElement settles after rAF1
        flushTimers();
        assert.deepEqual(events, [{ kind: 'field_blur', key: 'pw' }]);
        bridge.sync(h, '', '', 0, 0, 0, false);

        // 2. If a new focus/activate arrives before the trailing check fires, the stale check is cancelled.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        events.length = 0;
        h.password.dispatchEvent({ type: 'blur' });
        await Promise.resolve();
        flushRaf();
        bridge.activate(h);
        flushTimers();
        assert.deepEqual(events, []);
    } finally {
        bridge.destroy(h);
        if (origRaf) Object.defineProperty(globalThis, 'requestAnimationFrame', origRaf);
        else delete globalThis.requestAnimationFrame;
        if (origCancel) Object.defineProperty(globalThis, 'cancelAnimationFrame', origCancel);
        else delete globalThis.cancelAnimationFrame;
        Object.defineProperty(globalThis, 'setTimeout', { configurable: true, value: origSetTimeout });
        Object.defineProperty(globalThis, 'clearTimeout', { configurable: true, value: origClearTimeout });
    }
});

test('delayed activeElement settle at 60ms, 500ms, 2s, and 5s+input reconciles with zero idle timers and preserves protected focus', async () => {
    const origRaf = Object.getOwnPropertyDescriptor(globalThis, 'requestAnimationFrame');
    const origCancel = Object.getOwnPropertyDescriptor(globalThis, 'cancelAnimationFrame');
    const origSetTimeout = globalThis.setTimeout;
    const origClearTimeout = globalThis.clearTimeout;
    let now = 0;
    let nextId = 1;
    const scheduled = new Map();
    const scheduleAt = (fn, delay) => {
        const id = nextId++;
        scheduled.set(id, { at: now + Math.max(0, delay || 0), fn });
        return id;
    };
    const cancelId = id => { scheduled.delete(id); };
    Object.defineProperty(globalThis, 'requestAnimationFrame', {
        configurable: true,
        value: cb => scheduleAt(() => cb(now), 16),
    });
    Object.defineProperty(globalThis, 'cancelAnimationFrame', {
        configurable: true,
        value: cancelId,
    });
    Object.defineProperty(globalThis, 'setTimeout', {
        configurable: true,
        value: (fn, ms) => scheduleAt(fn, ms),
    });
    Object.defineProperty(globalThis, 'clearTimeout', {
        configurable: true,
        value: cancelId,
    });
    const advanceTo = async targetMs => {
        while (true) {
            let earliest = null;
            for (const [id, entry] of scheduled) {
                if (entry.at <= targetMs && (!earliest || entry.at < earliest.at || (entry.at === earliest.at && id < earliest.id))) {
                    earliest = { id, at: entry.at, fn: entry.fn };
                }
            }
            if (!earliest) break;
            scheduled.delete(earliest.id);
            now = earliest.at;
            earliest.fn();
            await Promise.resolve();
        }
        now = Math.max(now, targetMs);
    };

    const { doc, win, body, canvas, events, h } = setup({ coarse: true });
    doc.hasFocus = () => true;
    try {
        await Promise.resolve();
        // Idle page with no focused field schedules zero timers or rAFs.
        assert.equal(scheduled.size, 0, 'idle unfocused page schedules zero timers');

        // 1. Settle at 60 ms, 500 ms, and 2,000 ms after blur/focusout.
        for (const settleMs of [60, 500, 2000]) {
            bridge.sync(h, 'pw', '', 0, 0, 0, true);
            bridge.activate(h);
            events.length = 0;
            const start = now;
            h.password.dispatchEvent({ type: 'blur' });
            h.password.dispatchEvent({ type: 'focusout' });
            await Promise.resolve();
            // Advance just before settleMs: activeElement is still h.password -> no premature blur.
            await advanceTo(start + settleMs - 1);
            assert.deepEqual(events, [], `no blur before activeElement settles at ${settleMs}ms`);
            // activeElement settles to body at settleMs.
            await advanceTo(start + settleMs);
            doc.activeElement = body;
            // Reconciles within bounded back-off without any extra user event.
            await advanceTo(start + settleMs + 1300);
            assert.deepEqual(events, [{ kind: 'field_blur', key: 'pw' }], `reconciles settle at ${settleMs}ms`);
            assert.equal(scheduled.size, 0, `no lingering timers after ${settleMs}ms reconcile`);
            bridge.sync(h, '', '', 0, 0, 0, false);
        }

        // 2. If iOS keeps h.password focused across the entire back-off, it never blurs and stops with 0 timers.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        events.length = 0;
        const keepStart = now;
        h.password.dispatchEvent({ type: 'blur' });
        await Promise.resolve();
        await advanceTo(keepStart + 10000);
        assert.deepEqual(events, [], 'keeping h.password as activeElement never emits field_blur');
        assert.equal(scheduled.size, 0, 'bounded back-off stops completely with 0 timers');

        // 3. Settle arbitrarily late (5,000 ms, past the bounded back-off): caught by focusin or next user input.
        doc.activeElement = canvas;
        doc.dispatchEvent({ type: 'focusin', target: canvas });
        await Promise.resolve();
        assert.deepEqual(events, [{ kind: 'field_blur', key: 'pw' }], 'document focusin catches arbitrarily late focus transfer');
        bridge.sync(h, '', '', 0, 0, 0, false);

        // And when late settle goes to body (no focusin), next user input (keydown / wheel / pointermove) catches it.
        for (const [label, fire] of [
            ['keydown', () => win.dispatchEvent({ type: 'keydown', target: body, key: 'Escape' })],
            ['wheel', () => win.dispatchEvent({ type: 'wheel', target: canvas, deltaY: 10 })],
            ['pointermove', () => win.dispatchEvent({ type: 'pointermove', target: canvas, pointerType: 'mouse', pointerId: 1 })],
        ]) {
            bridge.sync(h, 'pw', '', 0, 0, 0, true);
            bridge.activate(h);
            events.length = 0;
            const lateStart = now;
            h.password.dispatchEvent({ type: 'blur' });
            await Promise.resolve();
            await advanceTo(lateStart + 5000);
            assert.equal(scheduled.size, 0, `back-off stopped before 5s (${label})`);
            assert.deepEqual(events, []);
            doc.activeElement = body;
            fire();
            await Promise.resolve();
            assert.deepEqual(events, [{ kind: 'field_blur', key: 'pw' }], `5s late settle to body caught by ${label}`);
            assert.equal(scheduled.size, 0);
            bridge.sync(h, '', '', 0, 0, 0, false);
        }

        // 4. Protected visualViewport relayout while activeElement stays h.password schedules 0 timers and emits 0 blurs.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        bridge.activate(h);
        events.length = 0;
        bridge.syncVisualViewport(h, 0, 362, 699);
        bridge.syncVisualViewport(h, 0, 699, 699);
        await Promise.resolve();
        assert.equal(scheduled.size, 0, 'protected visualViewport resize schedules 0 timers');
        assert.deepEqual(events, []);

        // 5. In-gesture refocus cancels an active back-off immediately with 0 blurs and 0 timers.
        const tapStart = now;
        h.password.dispatchEvent({ type: 'blur' });
        await Promise.resolve();
        await advanceTo(tapStart + 60);
        assert.ok(scheduled.size > 0, 'back-off is active before refocus');
        bridge.activate(h);
        assert.equal(scheduled.size, 0, 'activate() cancels active back-off immediately');
        await advanceTo(tapStart + 5000);
        assert.deepEqual(events, []);
    } finally {
        bridge.destroy(h);
        if (origRaf) Object.defineProperty(globalThis, 'requestAnimationFrame', origRaf);
        else delete globalThis.requestAnimationFrame;
        if (origCancel) Object.defineProperty(globalThis, 'cancelAnimationFrame', origCancel);
        else delete globalThis.cancelAnimationFrame;
        Object.defineProperty(globalThis, 'setTimeout', { configurable: true, value: origSetTimeout });
        Object.defineProperty(globalThis, 'clearTimeout', { configurable: true, value: origClearTimeout });
    }
});
