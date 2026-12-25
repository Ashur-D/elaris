import assert from 'node:assert/strict';
import test from 'node:test';
import { bridge, setup, installDom } from './fixture.mjs';

test('RUNE_AUTOMATION flag and mount automation parameter resolve cleanly with default off non-regression', () => {
    const prev = globalThis.RUNE_AUTOMATION;
    try {
        delete globalThis.RUNE_AUTOMATION;
        // Default off: mirror controls remain click-through and textbox stays a <div>.
        const off = setup();
        try {
            assert.equal(off.h.automation, false);
            bridge.syncA11y(off.h, JSON.stringify([
                { k: 'button', p: '#0/save', r: [10, 20, 100, 36], t: 'Save' },
                { k: 'button', p: '#0/cb', r: [10, 64, 24, 24], o: 'checkbox', t: 'Agree', c: 'false' },
                { k: 'textbox', p: '#0/search', r: [10, 96, 200, 32], o: 'textbox', t: 'Search', v: 'abc', ti: 'search' },
                { k: 'group', g: 'div', p: '#0/card', r: [0, 0, 300, 200], ti: 'card' },
            ]));
            assert.match(off.h.a11yNodes.get('button:#0/save').style.cssText, /pointer-events:none/);
            assert.match(off.h.a11yNodes.get('button:#0/cb').style.cssText, /pointer-events:none/);
            assert.match(off.h.a11yNodes.get('div:#0/search').style.cssText, /pointer-events:none/);
            assert.equal(off.h.a11yNodes.get('div:#0/search').tagName, 'DIV');
            assert.match(off.h.a11yNodes.get('div:#0/card').style.cssText, /pointer-events:none/);
        } finally {
            bridge.destroy(off.h);
        }

        // Truthy globalThis.RUNE_AUTOMATION variants enable automation mode; falsy strings disable even when mount arg is true.
        for (const [val, arg, want] of [
            [true, false, true],
            [1, false, true],
            ['1', false, true],
            ['true', false, true],
            ['on', false, true],
            [false, true, false],
            [0, true, false],
            ['0', true, false],
            ['false', true, false],
            ['off', true, false],
            ['', true, false],
            [undefined, true, true],
            [undefined, false, false],
        ]) {
            if (val === undefined) delete globalThis.RUNE_AUTOMATION;
            else globalThis.RUNE_AUTOMATION = val;
            const { doc, body } = installDom();
            const canvas = doc.createElement('canvas');
            body.append(canvas);
            const h = bridge.mount(canvas, () => {}, false, false, false, 'data-testid', arg);
            try {
                assert.equal(h.automation, want, `RUNE_AUTOMATION=${JSON.stringify(val)}, arg=${arg}`);
            } finally {
                bridge.destroy(h);
            }
        }
    } finally {
        if (prev === undefined) delete globalThis.RUNE_AUTOMATION;
        else globalThis.RUNE_AUTOMATION = prev;
    }
});

test('RUNE_AUTOMATION makes mirror controls pointer-actionable and forwards click, dblclick, hover, and right-click without double-fire', () => {
    const prev = globalThis.RUNE_AUTOMATION;
    globalThis.RUNE_AUTOMATION = true;
    const { doc, win, canvas, events, h } = setup({ platform: 'Linux x86_64' });
    try {
        assert.equal(h.automation, true);
        // Mirror root stays click-through so empty canvas regions still hit the canvas directly.
        assert.match(h.a11y.style.cssText, /pointer-events:none/);

        bridge.syncA11y(h, JSON.stringify([
            { k: 'button', p: '#0/save', r: [20, 40, 120, 36], t: 'Save', ti: 'save-btn' },
            { k: 'button', p: '#0/save', r: [20, 40, 1, 1], t: 'Archive', ca: 'archive' },
            { k: 'button', p: '#0/check', r: [20, 90, 100, 24], o: 'checkbox', t: 'Remember', c: 'false' },
            { k: 'button', p: '#0/radio', r: [20, 120, 100, 24], o: 'radio', t: 'Option A', c: 'false' },
            { k: 'textbox', g: 'input', p: '#0/name', r: [20, 160, 220, 32], o: 'textbox', t: 'Name', v: 'Ada', ti: 'name-in' },
            { k: 'group', g: 'div', p: '#0/card', r: [10, 10, 300, 250], ti: 'card' },
            { k: 'group', g: 'div', p: '#0/plain', r: [0, 0, 400, 300] },
            { k: 'group', g: 'li', p: '#0/row1', r: [20, 210, 200, 28], t: 'Row 1' },
            { k: 'image', p: '#0/img', r: [260, 20, 48, 48], t: 'Avatar' },
            { k: 'progressbar', p: '#0/prog', r: [20, 250, 200, 8], t: 'Loading' },
        ]));

        const save = h.a11yNodes.get('button:#0/save');
        const customAct = h.a11yNodes.get('button:#0/save\x1farchive');
        const check = h.a11yNodes.get('button:#0/check');
        const radio = h.a11yNodes.get('button:#0/radio');
        const nameIn = h.a11yNodes.get('input:#0/name');
        const card = h.a11yNodes.get('div:#0/card');
        const plain = h.a11yNodes.get('div:#0/plain');
        const row1 = h.a11yNodes.get('li:#0/row1');
        const img = h.a11yNodes.get('div:#0/img');
        const prog = h.a11yNodes.get('div:#0/prog');

        // Exact layout geometry + pointer-events:auto on actionable controls and [data-testid] / li / image / progressbar.
        for (const el of [save, check, radio, nameIn, card, row1, img, prog]) {
            assert.match(el.style.cssText, /pointer-events:auto/, `${el.tagName} must be pointer-actionable`);
        }
        assert.match(save.style.cssText, /left:20px;top:40px;width:120px;height:36px;/);
        assert.match(customAct.style.cssText, /pointer-events:none/, '1x1 custom action buttons stay click-through');
        assert.match(plain.style.cssText, /pointer-events:none/, 'plain unlabelled non-testid groups stay click-through');

        // Capture pointer events forwarded onto canvas (simulating browser capture on win for pointerup + canvas target).
        const canvasEvents = [];
        canvas.addEventListener('pointermove', ev => canvasEvents.push(ev));
        canvas.addEventListener('pointerdown', ev => canvasEvents.push(ev));
        canvas.addEventListener('pointerup', ev => canvasEvents.push(ev));

        // 1. hover() over mirror control sends hover to Rune.
        events.length = 0;
        h.a11y.dispatchEvent({ type: 'pointermove', target: save, pointerType: 'mouse', clientX: 80, clientY: 58 });
        assert.deepEqual(events.filter(e => e.kind === 'hover'), [{ kind: 'hover', x: 80, y: 58 }]);

        // 2. Primary click() on <button> forwards pointerdown + pointerup with coordinates/modifiers and suppresses duplicate a11y_press.
        events.length = 0;
        canvasEvents.length = 0;
        let downPrevented = false;
        h.a11y.dispatchEvent({
            type: 'pointerdown', target: save, pointerType: 'mouse', pointerId: 1, button: 0, buttons: 1,
            clientX: 80, clientY: 58, shiftKey: true, ctrlKey: false, altKey: false, metaKey: false,
            preventDefault() { downPrevented = true; },
        });
        assert.equal(downPrevented, true, 'non-textbox mirror pointerdown prevents focus steal from canvas');
        win.dispatchEvent({
            type: 'pointerup', target: save, pointerType: 'mouse', pointerId: 1, button: 0, buttons: 0,
            clientX: 80, clientY: 58, shiftKey: true, ctrlKey: false, altKey: false, metaKey: false,
        });
        save.dispatchEvent({ type: 'click', target: save, button: 0, detail: 1, preventDefault() {} });

        assert.deepEqual(canvasEvents.map(e => [e.type, e.button, e.clientX, e.clientY, e.shiftKey]), [
            ['pointerdown', 0, 80, 58, true],
            ['pointerup', 0, 80, 58, true],
        ]);
        assert.deepEqual(events.filter(e => e.kind === 'a11y_press'), [], 'pointer click must not double-fire a11y_press');

        // 3. Programmatic/keyboard click (no preceding pointerdown) STILL sends a11y_press.
        events.length = 0;
        save.dispatchEvent({ type: 'click', target: save, button: 0, detail: 0, preventDefault() {} });
        assert.deepEqual(events, [{ kind: 'a11y_press', path: '#0/save' }]);

        // 4. dblclick() forwards both pointerdown/pointerup pairs (plus initial move when coords change) and suppresses both trailing clicks.
        events.length = 0;
        canvasEvents.length = 0;
        for (const detail of [1, 2]) {
            h.a11y.dispatchEvent({ type: 'pointerdown', target: check, pointerType: 'mouse', pointerId: 2, button: 0, buttons: 1, clientX: 50, clientY: 100, preventDefault() {} });
            win.dispatchEvent({ type: 'pointerup', target: check, pointerType: 'mouse', pointerId: 2, button: 0, buttons: 0, clientX: 50, clientY: 100 });
            check.dispatchEvent({ type: 'click', target: check, button: 0, detail, preventDefault() {} });
        }
        assert.deepEqual(canvasEvents.map(e => [e.type, e.button, e.clientX, e.clientY]), [
            ['pointermove', -1, 50, 100],
            ['pointerdown', 0, 50, 100],
            ['pointerup', 0, 50, 100],
            ['pointerdown', 0, 50, 100],
            ['pointerup', 0, 50, 100],
        ]);
        assert.deepEqual(events.filter(e => e.kind === 'a11y_press'), [], 'dblclick must not double-fire a11y_press');

        // 5. Right-click (button: 2) on mirror control forwards pointerdown + pointerup to canvas and routes through syncSecondary/contextmenu.
        events.length = 0;
        canvasEvents.length = 0;
        // Simulate winit/Rust claiming the secondary menu on canvas pointerdown, and browser capture phase delivering forwarded pointerup to win.
        const origDispatch = canvas.dispatchEvent.bind(canvas);
        canvas.dispatchEvent = ev => {
            if (ev.type === 'pointerup' && ev.button === 2) {
                win.dispatchEvent({ ...ev, target: canvas });
            }
            origDispatch(ev);
            if (ev.type === 'pointerdown' && ev.button === 2) {
                bridge.syncSecondary(h, 'app');
            }
        };
        h.a11y.dispatchEvent({ type: 'pointerdown', target: save, pointerType: 'mouse', pointerId: 3, button: 2, buttons: 2, clientX: 85, clientY: 60, shiftKey: false });
        win.dispatchEvent({ type: 'pointerup', target: save, pointerType: 'mouse', pointerId: 3, button: 2, buttons: 0, clientX: 85, clientY: 60, shiftKey: false });
        let ctxPrevented = false;
        doc.dispatchEvent({ type: 'contextmenu', target: save, button: 2, preventDefault() { ctxPrevented = true; } });
        assert.equal(ctxPrevented, true, 'Rune-claimed right-click on mirror control suppresses browser contextmenu');
        assert.deepEqual(canvasEvents.map(e => [e.type, e.button, e.clientX, e.clientY]), [
            ['pointermove', -1, 85, 60],
            ['pointerdown', 2, 85, 60],
            ['pointerup', 2, 85, 60],
        ]);
        assert.deepEqual(events.filter(e => e.kind === 'secondary_browser'), []);

        // When Rune does NOT claim the right-click, browser contextmenu stays allowed and secondary_browser is sent.
        events.length = 0;
        canvas.dispatchEvent = ev => {
            if (ev.type === 'pointerup' && ev.button === 2) {
                win.dispatchEvent({ ...ev, target: canvas });
            }
            origDispatch(ev);
            if (ev.type === 'pointerdown' && ev.button === 2) {
                bridge.syncSecondary(h, 'text');
            }
        };
        h.a11y.dispatchEvent({ type: 'pointerdown', target: save, pointerType: 'mouse', pointerId: 4, button: 2, buttons: 2, clientX: 85, clientY: 60, shiftKey: false });
        win.dispatchEvent({ type: 'pointerup', target: save, pointerType: 'mouse', pointerId: 4, button: 2, buttons: 0, clientX: 85, clientY: 60, shiftKey: false });
        ctxPrevented = false;
        doc.dispatchEvent({ type: 'contextmenu', target: save, button: 2, preventDefault() { ctxPrevented = true; } });
        assert.equal(ctxPrevented, false, 'unclaimed right-click allows browser contextmenu');
        assert.equal(events.some(e => e.kind === 'secondary_browser'), true);
    } finally {
        bridge.destroy(h);
        if (prev === undefined) delete globalThis.RUNE_AUTOMATION;
        else globalThis.RUNE_AUTOMATION = prev;
    }

    // 6. macOS right-click & Ctrl+click on a mirror control forward pointerdown to canvas (arming on pointerdown).
    globalThis.RUNE_AUTOMATION = true;
    const macCtx = setup({ platform: 'MacIntel' });
    try {
        bridge.syncA11y(macCtx.h, JSON.stringify([
            { k: 'button', p: '#0/item', r: [20, 20, 100, 32], t: 'Row' },
        ]));
        const row = macCtx.h.a11yNodes.get('button:#0/item');
        const origDispatch = macCtx.canvas.dispatchEvent.bind(macCtx.canvas);
        const macCanvasDowns = [];
        macCtx.canvas.dispatchEvent = ev => {
            if (ev.type === 'pointerdown') {
                macCanvasDowns.push([ev.button, ev.ctrlKey, ev.clientX, ev.clientY]);
                bridge.syncSecondary(macCtx.h, 'app');
            }
            origDispatch(ev);
        };
        macCtx.h.a11y.dispatchEvent({ type: 'pointerdown', target: row, pointerType: 'mouse', pointerId: 10, button: 0, buttons: 1, ctrlKey: true, clientX: 40, clientY: 30, shiftKey: false });
        let prevented = false;
        macCtx.doc.dispatchEvent({ type: 'contextmenu', target: row, button: 0, ctrlKey: true, preventDefault() { prevented = true; } });
        assert.equal(prevented, true, 'macOS Ctrl+click on mirror control routes to canvas and suppresses browser menu when Rune claims it');
        assert.deepEqual(macCanvasDowns, [[0, true, 40, 30]]);
    } finally {
        bridge.destroy(macCtx.h);
        if (prev === undefined) delete globalThis.RUNE_AUTOMATION;
        else globalThis.RUNE_AUTOMATION = prev;
    }
});

test('RUNE_AUTOMATION renders real <input>/<textarea> mirror textboxes with direct fill(), password secrecy, and zero duplicate hidden fields', async () => {
    const prev = globalThis.RUNE_AUTOMATION;
    globalThis.RUNE_AUTOMATION = true;
    const { doc, canvas, events, h } = setup();
    try {
        bridge.syncA11y(h, JSON.stringify([
            { k: 'textbox', g: 'input', p: '#0/search', r: [16, 16, 240, 32], o: 'searchbox', t: 'Search', v: 'initial', ph: 'Find...', ti: 'search-in' },
            { k: 'textbox', g: 'textarea', p: '#0/bio', r: [16, 60, 240, 80], o: 'textbox', t: 'Bio', v: 'line 1', ml: true, ph: 'About you' },
            { k: 'textbox', g: 'input', p: '#0/pw', r: [16, 150, 240, 32], o: 'textbox', t: 'Password', sec: true, ph: 'Secret' },
            { k: 'textbox', g: 'input', p: '#0/combo', r: [16, 190, 240, 32], o: 'combobox', t: 'Country', v: 'NZ', x: false, ac: 'list' },
            { k: 'textbox', g: 'input', p: '#0/ro', r: [16, 230, 240, 32], o: 'textbox', t: 'Token', v: 'fixed', ro: true },
            { k: 'textbox', g: 'input', p: '#0/dis', r: [16, 270, 240, 32], o: 'textbox', t: 'Locked', v: 'nope', dis: true },
        ]));

        const search = h.a11yNodes.get('input:#0/search');
        const bio = h.a11yNodes.get('textarea:#0/bio');
        const pw = h.a11yNodes.get('input:#0/pw');
        const combo = h.a11yNodes.get('input:#0/combo');
        const ro = h.a11yNodes.get('input:#0/ro');
        const dis = h.a11yNodes.get('input:#0/dis');

        assert.equal(search.tagName, 'INPUT');
        assert.equal(search.type, 'search');
        assert.equal(search.getAttribute('role'), 'searchbox');
        assert.equal(search.getAttribute('aria-label'), 'Search');
        assert.equal(search.getAttribute('placeholder'), 'Find...');
        assert.equal(search.getAttribute('data-testid'), 'search-in');
        assert.equal(search.value, 'initial');

        assert.equal(bio.tagName, 'TEXTAREA');
        assert.equal(bio.value, 'line 1');
        assert.equal(bio.getAttribute('aria-multiline'), 'true');

        assert.equal(pw.tagName, 'INPUT');
        assert.equal(pw.type, 'password');
        assert.equal(pw.value, '');

        assert.equal(combo.tagName, 'INPUT');
        assert.equal(combo.getAttribute('role'), 'combobox');
        assert.equal(combo.value, 'NZ');

        assert.equal(ro.readOnly, true);
        assert.equal(dis.getAttribute('aria-disabled'), 'true');

        // 1. Direct fill() on an unfocused mirror <input> without any prior canvas click sends a11y_value.
        events.length = 0;
        search.focus();
        search.value = 'updated query';
        search.dispatchEvent({ type: 'input' });
        assert.deepEqual(events.filter(e => e.kind === 'a11y_value'), [
            { kind: 'a11y_value', path: '#0/search', text: 'updated query' },
        ]);

        // After Rust commits focus & syncs mirror + focusA11y, hidden bridge fields stay inert with no duplicate testId/aria-label.
        bridge.sync(h, '#0/search', 'updated query', 0, 13, 13, false, true, 'text', '', '', false, '', '', 'search-in');
        bridge.focusA11y(h, JSON.stringify({ o: 'textbox', t: 'Search', ti: 'search-in' }));
        assert.equal(h.textarea.inert, true);
        assert.equal(h.input.inert, true);
        assert.equal(h.password.inert, true);
        assert.equal(h.textarea.getAttribute('data-testid'), null);
        assert.equal(h.input.getAttribute('data-testid'), null);
        assert.equal(doc.activeElement, search, 'DOM focus stays on the mirror <input>');

        // Pointer release / activity reconciliation must NOT treat focus on the mirror <input> as lost.
        events.length = 0;
        globalThis.window.dispatchEvent({ type: 'pointerdown', target: search, pointerId: 20, pointerType: 'mouse', button: 0 });
        globalThis.window.dispatchEvent({ type: 'pointerup', target: search, pointerId: 20, pointerType: 'mouse', button: 0 });
        await Promise.resolve();
        assert.deepEqual(events.filter(e => e.kind === 'field_blur'), [], 'mirror <input> focus must not trigger spurious field_blur');

        // Repeated fill() and clear('') on focused mirror <input> work cleanly.
        events.length = 0;
        search.value = '';
        search.dispatchEvent({ type: 'input' });
        assert.deepEqual(events, [{ kind: 'a11y_value', path: '#0/search', text: '' }]);

        // 2. Direct fill() on unfocused multiline <textarea> sends multiline a11y_value.
        events.length = 0;
        bio.value = 'first\nsecond';
        bio.dispatchEvent({ type: 'input' });
        assert.deepEqual(events, [{ kind: 'a11y_value', path: '#0/bio', text: 'first\nsecond' }]);

        // 3. Password fill() sends a11y_value and immediately clears DOM value; single-char typing sends secure and clears DOM value.
        events.length = 0;
        pw.value = 's3cr3t';
        pw.dispatchEvent({ type: 'input' });
        assert.equal(pw.value, '', 'password mirror DOM value must clear immediately after fill');
        assert.deepEqual(events, [{ kind: 'a11y_value', path: '#0/pw', text: 's3cr3t' }]);

        events.length = 0;
        pw.value = 'x';
        pw.dispatchEvent({ type: 'input', inputType: 'insertText', data: 'x' });
        assert.equal(pw.value, '', 'password mirror DOM value must clear immediately after typing');
        assert.deepEqual(events, [
            { kind: 'a11y_press', path: '#0/pw' },
            { kind: 'secure', key: '#0/pw', text: 'x' },
        ]);

        // 4. Read-only and disabled mirror inputs revert unauthorized mutations and send no a11y_value.
        events.length = 0;
        ro.value = 'hacked';
        ro.dispatchEvent({ type: 'input' });
        assert.equal(ro.value, 'fixed');
        dis.value = 'hacked';
        dis.dispatchEvent({ type: 'input' });
        assert.equal(dis.value, 'nope');
        assert.deepEqual(events, []);

        // 5. Enter / Escape keydown on mirror <input> forwards key to Rune; blur outside sends field_blur.
        events.length = 0;
        bridge.sync(h, '#0/search', 'updated query', 0, 13, 13, false, true);
        let enterPrevented = false;
        search.dispatchEvent({ type: 'keydown', key: 'Enter', code: 'Enter', shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, repeat: false, preventDefault() { enterPrevented = true; } });
        assert.equal(enterPrevented, true);
        assert.equal(events.some(e => e.kind === 'key' && e.key === 'Enter'), true);

        events.length = 0;
        search.dispatchEvent({ type: 'blur', relatedTarget: doc.body });
        assert.deepEqual(events, [{ kind: 'field_blur', key: '#0/search' }]);
        assert.equal(doc.activeElement, search);
        bridge.sync(h, '', '', 0, 0, 0, false, false);
        assert.equal(doc.activeElement, canvas, 'clearing active key returns DOM focus to canvas');
    } finally {
        bridge.destroy(h);
        if (prev === undefined) delete globalThis.RUNE_AUTOMATION;
        else globalThis.RUNE_AUTOMATION = prev;
    }
});

test('automation mode: clearing focus in island A never steals DOM focus from island B mirror textbox', () => {
    const { doc, body, canvas: canvasA, h: hInit } = setup({ embedded: true });
    bridge.destroy(hInit);
    const canvasB = doc.createElement('canvas');
    canvasA.id = 'auto-a';
    canvasB.id = 'auto-b';
    body.append(canvasB);
    const hA = bridge.mount(canvasA, () => {}, true, false, false, 'data-testid', true);
    const hB = bridge.mount(canvasB, () => {}, true, false, false, 'data-testid', true);
    try {
        bridge.syncA11y(hA, JSON.stringify([{ k: 'textbox', g: 'input', p: '#0/a', r: [0, 0, 180, 32], o: 'textbox', t: 'Field A', v: '' }]));
        bridge.syncA11y(hB, JSON.stringify([{ k: 'textbox', g: 'input', p: '#0/b', r: [0, 0, 180, 32], o: 'textbox', t: 'Field B', v: '' }]));
        const inputB = hB.a11yNodes.get('input:#0/b');
        assert.ok(inputB && inputB._autoTextbox);

        bridge.sync(hB, '#0/b', 'typing in B', 0, 11, 11, false, true);
        inputB.focus();
        assert.equal(doc.activeElement, inputB);

        // Island A clears its key while island B's automation textbox is focused: must not steal focus!
        bridge.sync(hA, '', '', 0, 0, 0, false, false);
        assert.equal(doc.activeElement, inputB, 'clearing island A must not steal focus from island B automation textbox');
    } finally {
        bridge.destroy(hA);
        bridge.destroy(hB);
    }
});
