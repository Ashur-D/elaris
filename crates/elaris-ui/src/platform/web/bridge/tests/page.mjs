import assert from 'node:assert/strict';
import test from 'node:test';
import { bridge, setup } from './fixture.mjs';

test('syncWebImages renders display-only <img> elements without crossOrigin, reuses nodes, nests clips, and cleans up', () => {
    const { h, doc } = setup();
    try {
        // Lazy layer creation: empty sync creates no DOM layer.
        bridge.syncWebImages(h, '[]');
        assert.equal(h.webImages, null);

        // 1. Mount two unclipped images: layer sits directly before a11y, aria-hidden, pointer-events:none.
        bridge.syncWebImages(h, JSON.stringify([
            { id: '10', u: 'https://cdn.example.com/a.png', r: [20, 30, 64, 48], rad: [12, 12, 12, 12], f: 'cover', p: '0% 100%', n: true, o: 0.75 },
            { id: '20', u: 'https://cdn.example.com/b.png', r: [100, 30, 40, 40], m: [0, 1, -1, 0, 140, 30] },
        ]));
        assert.ok(h.webImages, 'webImages layer must be created');
        assert.equal(h.webImages.getAttribute('data-rune-web-images'), '');
        assert.equal(h.webImages.getAttribute('aria-hidden'), 'true');
        assert.ok(h.webImages.style.cssText.includes('pointer-events:none'));
        const bodyKids = doc.body.children;
        assert.ok(bodyKids.indexOf(h.webImages) < bodyKids.indexOf(h.a11y), 'webImages must precede a11y in DOM order');
        assert.equal(h.webImages.children.length, 2);

        const imgA = h.webImages.children[0];
        const imgB = h.webImages.children[1];
        assert.equal(imgA.tagName, 'IMG');
        assert.equal(imgA.src, 'https://cdn.example.com/a.png');
        assert.equal(imgA.crossOrigin, undefined, 'must never set crossOrigin so cross-origin images display without CORS');
        assert.equal(imgA.getAttribute('crossorigin'), null);
        assert.equal(imgA.alt, '');
        assert.equal(imgA.decoding, 'async');
        assert.equal(imgA.draggable, false);
        assert.equal(imgA.getAttribute('aria-hidden'), 'true');
        assert.ok(imgA.style.cssText.includes('left:20px;top:30px;width:64px;height:48px'));
        assert.ok(imgA.style.cssText.includes('object-fit:cover;object-position:0% 100%'));
        assert.ok(imgA.style.cssText.includes('border-radius:12px 12px 12px 12px'));
        assert.ok(imgA.style.cssText.includes('image-rendering:pixelated'));
        assert.ok(imgA.style.cssText.includes('opacity:0.75'));
        assert.ok(imgB.style.cssText.includes('transform:matrix(0,1,-1,0,140,30)'));

        // 2. Add hard clip + rounded clip wrapper and reorder B before A: must reuse exact same <img> elements.
        let srcWrites = 0;
        const origSrc = imgA.src;
        Object.defineProperty(imgA, 'src', {
            get() { return origSrc; },
            set() { srcWrites += 1; },
            configurable: true,
        });
        bridge.syncWebImages(h, JSON.stringify([
            { id: '20', u: 'https://cdn.example.com/b.png', r: [100, 30, 40, 40] },
            {
                id: '10',
                u: 'https://cdn.example.com/a.png',
                r: [20, 30, 64, 48],
                c: [10, 40, 80, 38],
                rc: [[15, 25, 90, 80, 16, 16, 16, 16]],
            },
        ]));
        assert.equal(srcWrites, 0, 'moving or clipping an image must not reassign img.src');
        assert.equal(h.webImages.children.length, 2);
        assert.equal(h.webImages.children[0], imgB, 'paint order must update in DOM');
        const outerClip = h.webImages.children[1];
        assert.equal(outerClip.tagName, 'DIV');
        assert.ok(outerClip.style.cssText.includes('left:10px;top:40px;width:80px;height:38px;overflow:hidden'));
        const roundClip = outerClip.children[0];
        assert.equal(roundClip.tagName, 'DIV');
        // Relative to outerClip origin (10, 40): (15-10, 25-40) = (5, -15).
        assert.ok(roundClip.style.cssText.includes('left:5px;top:-15px;width:90px;height:80px;overflow:hidden;pointer-events:none;border-radius:16px 16px 16px 16px'));
        assert.equal(roundClip.children[0], imgA, 'imgA must be moved inside nested clip wrappers without recreation');
        // Relative to roundClip origin (15, 25): (20-15, 30-25) = (5, 5).
        assert.ok(imgA.style.cssText.includes('left:5px;top:5px;width:64px;height:48px'));

        // 3. Unwrap back to 0 clips and remove imgB: imgA stays reused directly in layer.
        bridge.syncWebImages(h, JSON.stringify([
            { id: '10', u: 'https://cdn.example.com/a.png', r: [24, 34, 64, 48] },
        ]));
        assert.equal(h.webImages.children.length, 1);
        assert.equal(h.webImages.children[0], imgA);
        assert.ok(imgA.style.cssText.includes('left:24px;top:34px;width:64px;height:48px'));

        // 4. Keyboard shift moves webImages alongside canvas and a11y.
        bridge.sync(h, 'field', 'abc', 0, 3, 3, false);
        bridge.syncCaret(h, 20, 420, 2, 20);
        bridge.syncVisualViewport(h, 0, 300, 600);
        assert.ok(h.webImages.style.transform.includes('translate3d(0, -'), 'keyboard shift must translate webImages');

        // 5. Empty sync removes layer cleanly.
        bridge.syncWebImages(h, '[]');
        assert.equal(h.webImages, null);
    } finally {
        bridge.destroy(h);
    }
});

test('syncWebImages follows page height in document mode and cleans up on destroy', () => {
    const { h } = setup({ page: true });
    try {
        bridge.syncPage(h, 1800, false);
        bridge.syncWebImages(h, JSON.stringify([
            { id: '1', u: '/hero.webp', r: [0, 900, 320, 180] },
        ]));
        assert.ok(h.webImages);
        assert.ok(h.webImages.style.cssText.includes('position:absolute'));
        assert.ok(h.webImages.style.cssText.includes('height:1800px'));

        bridge.syncPage(h, 2400, false);
        assert.equal(h.webImages.style.height, '2400px');

        const layer = h.webImages;
        bridge.destroy(h);
        assert.equal(h.webImages, null);
        assert.equal(layer.parentElement, null);
    } finally {
        bridge.destroy(h);
    }
});

test('cssEscape follows CSSOM escaping for numeric-leading and punctuation element ids', () => {
    const savedCss = globalThis.CSS;
    Object.defineProperty(globalThis, 'CSS', { value: undefined, configurable: true, writable: true });
    try {
        assert.equal(bridge.cssEscape('3d-device-view'), '\\33 d-device-view');
        assert.equal(bridge.cssEscape('0'), '\\30 ');
        assert.equal(bridge.cssEscape('-1a'), '-\\31 a');
        assert.equal(bridge.cssEscape('-'), '\\-');
        assert.equal(bridge.cssEscape('--html'), '--html');
        assert.equal(bridge.cssEscape('_intro'), '_intro');
        assert.equal(bridge.cssEscape('views'), 'views');
    } finally {
        Object.defineProperty(globalThis, 'CSS', { value: savedCss, configurable: true, writable: true });
    }
});

test('presented hands off scroll anchor with numeric-leading id from static export to live mirror via CSSOM escaping', () => {
    const { doc, win, body, h } = setup({ page: true });
    const savedRaf = globalThis.requestAnimationFrame;
    const savedCustomEvent = globalThis.CustomEvent;
    const savedCss = globalThis.CSS;
    const rafQueue = [];
    const scrolls = [];
    Object.defineProperty(globalThis, 'requestAnimationFrame', {
        value: fn => { rafQueue.push(fn); return rafQueue.length; },
        configurable: true,
        writable: true,
    });
    Object.defineProperty(globalThis, 'CustomEvent', {
        value: class CustomEvent { constructor(type, init = {}) { this.type = type; this.bubbles = !!init.bubbles; } },
        configurable: true,
        writable: true,
    });
    Object.defineProperty(globalThis, 'CSS', { value: undefined, configurable: true, writable: true });
    try {
        win.scrollY = 240;
        win.scrollTo = opts => scrolls.push(opts);
        h.lastScrollAt = -1000;

        // Build static export DOM under document with a numeric-leading heading id.
        doc.append(body);
        const staticStyle = doc.createElement('style');
        staticStyle.setAttribute('data-rune-static', '');
        const staticRoot = doc.createElement('main');
        staticRoot.setAttribute('data-rune-static', '');
        staticRoot.id = 'root';
        const staticHeading = doc.createElement('h2');
        staticHeading.id = '3d-device-view';
        staticHeading.getBoundingClientRect = () => ({ left: 0, top: 40, right: 300, bottom: 72, width: 300, height: 32 });
        staticRoot.append(staticHeading);
        body.append(staticStyle, staticRoot);

        // Populate live mirror with matching numeric-leading heading id at a slightly different y.
        bridge.syncA11y(h, JSON.stringify([
            { k: 'heading', p: '#0/3d-device-view', r: [0, 300, 300, 32], l: 2, t: '3D Device View', i: '3d-device-view' },
        ]));
        const liveHeading = h.a11y.children.find(el => el.tagName === 'H2');
        assert.equal(liveHeading.id, '3d-device-view');
        liveHeading.getBoundingClientRect = () => ({ left: 0, top: 64, right: 300, bottom: 96, width: 300, height: 32 });

        // Two rAF ticks trigger dropStatic(), which strips static ids and anchors scroll to `#\33 d-device-view`.
        bridge.presented(h);
        while (rafQueue.length) rafQueue.shift()();

        assert.equal(staticStyle.parentElement, null, 'static style tag removed');
        assert.equal(staticHeading.hasAttribute('id'), false, 'static export heading id stripped');
        assert.equal(liveHeading.id, '3d-device-view', 'live mirror keeps numeric-leading id');
        assert.deepEqual(scrolls, [{ top: 264, behavior: 'instant' }]);
    } finally {
        Object.defineProperty(globalThis, 'requestAnimationFrame', { value: savedRaf, configurable: true, writable: true });
        Object.defineProperty(globalThis, 'CustomEvent', { value: savedCustomEvent, configurable: true, writable: true });
        Object.defineProperty(globalThis, 'CSS', { value: savedCss, configurable: true, writable: true });
        bridge.destroy(h);
    }
});

test('multiple embedded islands on one document keep isolated a11y mirrors, focus proxies, ResizeObservers, pointer/copy routing, and clean unmount', async () => {
    const origResizeObserver = globalThis.ResizeObserver;
    const origRafDesc = Object.getOwnPropertyDescriptor(globalThis, 'requestAnimationFrame');
    const origCancelRafDesc = Object.getOwnPropertyDescriptor(globalThis, 'cancelAnimationFrame');
    const rafQueue = [];
    Object.defineProperty(globalThis, 'requestAnimationFrame', { value: cb => { rafQueue.push(cb); return rafQueue.length; }, configurable: true, writable: true });
    Object.defineProperty(globalThis, 'cancelAnimationFrame', { value: () => {}, configurable: true, writable: true });
    const observers = [];
    globalThis.ResizeObserver = class FakeResizeObserver {
        constructor(cb) {
            this.cb = cb;
            this.observed = [];
            this.disconnected = false;
            observers.push(this);
        }
        observe(el) { this.observed.push(el); }
        disconnect() { this.disconnected = true; }
        trigger() { if (!this.disconnected) this.cb(); }
    };

    const { doc, body, win, canvas: canvasA, events: eventsA, h: hA } = setup({ embedded: true });
    let hB = null;
    try {
        // Place both canvases inside one shared DOM parent at distinct offsets to prove sibling mirrors never overlap.
        const container = doc.createElement('div');
        body.append(container);
        canvasA.id = 'island-list';
        canvasA.offsetLeft = 10;
        canvasA.offsetTop = 20;
        canvasA.offsetWidth = 300;
        canvasA.offsetHeight = 200;
        canvasA.getBoundingClientRect = () => ({ left: 10, top: 20, right: 310, bottom: 220, width: 300, height: 200 });
        container.append(canvasA);

        const canvasB = doc.createElement('canvas');
        canvasB.id = 'island-board';
        canvasB.offsetLeft = 330;
        canvasB.offsetTop = 20;
        canvasB.offsetWidth = 420;
        canvasB.offsetHeight = 260;
        canvasB.getBoundingClientRect = () => ({ left: 330, top: 20, right: 750, bottom: 280, width: 420, height: 260 });
        container.append(canvasB);

        // Remount island A inside the shared container so its a11y mirror and ResizeObserver bind to container + canvasA.
        bridge.destroy(hA);
        observers.length = 0;
        eventsA.length = 0;
        const eventsB = [];
        const islandA = bridge.mount(canvasA, msg => eventsA.push(JSON.parse(msg)), true, false, false);
        hB = bridge.mount(canvasB, msg => eventsB.push(JSON.parse(msg)), true, false, false);

        try {
            // 1. Isolated [data-rune-a11y] mirrors tagged with each canvas id and positioned over each canvas's box.
            assert.notEqual(islandA.a11y, hB.a11y);
            assert.equal(islandA.a11y.getAttribute('data-rune-canvas-id'), 'island-list');
            assert.equal(hB.a11y.getAttribute('data-rune-canvas-id'), 'island-board');
            assert.equal(islandA.a11y.style.left, '10px');
            assert.equal(islandA.a11y.style.width, '300px');
            assert.equal(hB.a11y.style.left, '330px');
            assert.equal(hB.a11y.style.width, '420px');
            assert.equal(observers.length, 2, 'each embedded island registers its own ResizeObserver');
            assert.deepEqual(observers[0].observed, [canvasA]);
            assert.deepEqual(observers[1].observed, [canvasB]);

            // Resizing canvasB updates only island B's mirror box.
            canvasB.offsetWidth = 500;
            canvasB.offsetHeight = 310;
            observers[1].trigger();
            assert.equal(hB.a11y.style.width, '500px');
            assert.equal(hB.a11y.style.height, '310px');
            assert.equal(islandA.a11y.style.width, '300px');

            // 2. Populating mirrors keeps DOM children strictly isolated per island.
            bridge.syncA11y(islandA, JSON.stringify([{ k: 'button', p: '#0/list-btn', r: [0, 0, 100, 32], t: 'List Item' }]));
            bridge.syncA11y(hB, JSON.stringify([{ k: 'button', p: '#0/board-btn', r: [0, 0, 120, 32], t: 'Board Card' }]));
            assert.equal(islandA.a11yNodes.has('button:#0/list-btn'), true);
            assert.equal(islandA.a11yNodes.has('button:#0/board-btn'), false);
            assert.equal(hB.a11yNodes.has('button:#0/board-btn'), true);
            assert.equal(hB.a11yNodes.has('button:#0/list-btn'), false);

            // 3. Focus proxies have unique per-island DOM IDs (no colliding rune-focus-0 across islands).
            bridge.focusA11y(islandA, JSON.stringify({ o: 'button', t: 'List Item' }));
            bridge.focusA11y(hB, JSON.stringify({ o: 'button', t: 'Board Card' }));
            const activeA = canvasA.getAttribute('aria-activedescendant');
            const activeB = canvasB.getAttribute('aria-activedescendant');
            assert.ok(activeA && activeB);
            assert.notEqual(activeA, activeB, 'sibling islands must not share aria-activedescendant IDs');

            // 4. Independent pointer/modifier/copy routing.
            eventsA.length = 0;
            eventsB.length = 0;
            win.dispatchEvent({ type: 'pointerdown', target: canvasA, pointerId: 1, pointerType: 'mouse', shiftKey: true, ctrlKey: false, altKey: false, metaKey: false });
            win.dispatchEvent({ type: 'pointerup', target: canvasA, pointerId: 1, pointerType: 'mouse', shiftKey: true, ctrlKey: false, altKey: false, metaKey: false });
            assert.equal(eventsA.some(e => e.kind === 'mods' && e.shift === true), true);
            assert.equal(eventsB.length, 0, 'pointerdown on island A must not emit modifier events on island B');

            // Copy only serves the focused island and never hijacks page copy when body is active.
            bridge.syncCopy(islandA, 'from-list');
            bridge.syncCopy(hB, 'from-board');
            const runCopy = () => {
                let copied = null;
                let prevented = false;
                doc.dispatchEvent({
                    type: 'copy',
                    target: doc.activeElement,
                    preventDefault() { prevented = true; },
                    clipboardData: { setData(_, val) { copied = val; } },
                });
                return { copied, prevented };
            };
            doc.activeElement = body;
            assert.deepEqual(runCopy(), { copied: null, prevented: false }, 'embedded islands must not hijack page copy when body is active');
            canvasA.focus();
            assert.deepEqual(runCopy(), { copied: 'from-list', prevented: true });
            canvasB.focus();
            assert.deepEqual(runCopy(), { copied: 'from-board', prevented: true });

            // 5. Focus handoff between islands: focusing island B's text field blurs island A's text field cleanly.
            eventsA.length = 0;
            eventsB.length = 0;
            bridge.sync(islandA, 'field-a', 'alpha', 0, 5, 5, false);
            bridge.activate(islandA);
            assert.equal(doc.activeElement, islandA.textarea);
            islandA.textarea.dispatchEvent({ type: 'focus' });

            bridge.sync(hB, 'field-b', 'beta', 0, 4, 4, false);
            bridge.activate(hB);
            assert.equal(doc.activeElement, hB.textarea);
            doc.dispatchEvent({ type: 'focusin', target: hB.textarea });
            await Promise.resolve();
            assert.equal(eventsA.some(e => e.kind === 'field_blur' && e.key === 'field-a'), true, 'island A blurs when island B takes focus');
            assert.equal(eventsB.some(e => e.kind === 'field_blur'), false, 'island B keeps focus');

            // 6. Live regions and focus proxies created on island A are cleaned up on destroy(islandA),
            //    while island B stays 100% live and functional.
            bridge.announceA11y(islandA, 'List updated', false);
            const liveBeforeUnmount = islandA.live.polite;
            assert.ok(liveBeforeUnmount.parentElement, 'island A live region mounted');

            bridge.destroy(islandA);
            for (const cb of rafQueue.splice(0)) cb();
            assert.equal(liveBeforeUnmount.textContent, '', 'disposed island rAF callback does not populate removed live region');
            assert.equal(observers[0].disconnected, true, 'island A ResizeObserver disconnected on unmount');
            assert.equal(observers[1].disconnected, false, 'island B ResizeObserver stays connected');
            assert.equal(islandA.a11y.parentElement, null, 'island A a11y mirror removed');
            assert.equal(islandA.form.parentElement, null, 'island A hidden form removed');
            assert.equal(islandA.textarea.parentElement, null, 'island A hidden textarea removed');
            assert.equal(liveBeforeUnmount.parentElement, null, 'island A live region removed');
            assert.equal(canvasA.children.length, 0, 'island A focus proxies removed from canvas');
            assert.equal(canvasA.getAttribute('aria-activedescendant'), null, 'island A aria-activedescendant cleared');

            // Island B remains completely intact and responsive after island A unmounts.
            assert.equal(hB.a11y.parentElement, container);
            assert.equal(hB.form.parentElement, body);
            assert.equal(canvasB.getAttribute('aria-activedescendant'), activeB);
            eventsA.length = 0;
            eventsB.length = 0;
            win.dispatchEvent({ type: 'pointerdown', target: canvasB, pointerId: 2, pointerType: 'mouse', shiftKey: false, ctrlKey: true, altKey: false, metaKey: false });
            assert.equal(eventsA.length, 0, 'unmounted island A receives zero events');
            assert.equal(eventsB.some(e => e.kind === 'mods' && e.ctrl === true), true, 'island B still receives events');
            bridge.sync(hB, '', '', 0, 0, 0, false);
            canvasB.focus();
            assert.deepEqual(runCopy(), { copied: 'from-board', prevented: true }, 'island B copy still works');
        } finally {
            bridge.destroy(islandA);
        }
    } finally {
        if (hB) bridge.destroy(hB);
        bridge.destroy(hA);
        globalThis.ResizeObserver = origResizeObserver;
        if (origRafDesc) Object.defineProperty(globalThis, 'requestAnimationFrame', origRafDesc);
        else delete globalThis.requestAnimationFrame;
        if (origCancelRafDesc) Object.defineProperty(globalThis, 'cancelAnimationFrame', origCancelRafDesc);
        else delete globalThis.cancelAnimationFrame;
    }
});
