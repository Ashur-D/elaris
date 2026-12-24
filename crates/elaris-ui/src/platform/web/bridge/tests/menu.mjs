import assert from 'node:assert/strict';
import test from 'node:test';
import { bridge, setup } from './fixture.mjs';

test('showMenu blocks activate while open and restores focus and selection to active field on close', () => {
    const { doc, win, body, events, h } = setup({ coarse: true });
    const spec = JSON.stringify({
        items: [
            { id: 'copy', title: 'Copy' },
            { id: 'paste', title: 'Paste' },
        ],
    });

    bridge.sync(h, 'editor', 'hello', 0, 5, 5, false);
    bridge.activate(h);
    assert.equal(doc.activeElement, h.textarea);

    bridge.showMenu(h, spec, 20, 40, 160, false);
    const menu = body.children.find(el => el.getAttribute('data-rune-menu') !== null);
    assert.ok(menu, 'popup menu should be mounted');
    assert.equal(doc.activeElement, menu);

    // Chrome collapses an unfocused textarea's selection to 0.
    h.textarea.selectionStart = 0;
    h.textarea.selectionEnd = 0;
    h.textarea.selectionDirection = 'none';

    // A stray activate() while the menu is open (such as lifting a finger after a long press)
    // must keep DOM focus in the menu.
    bridge.activate(h);
    assert.equal(doc.activeElement, menu);

    // Viewport resize dismisses the menu and must return DOM focus + selection to h.textarea.
    win.dispatchEvent({ type: 'resize' });
    assert.equal(body.children.find(el => el.getAttribute('data-rune-menu') !== null), undefined);
    assert.deepEqual(events, [{ kind: 'menu', id: null }]);
    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.inputMode, 'text');
    assert.equal(h.textarea.selectionStart, 5);
    assert.equal(h.textarea.selectionEnd, 5);
    assert.equal(h.textarea.selectionDirection, 'forward');

    // Picking a menu item also returns DOM focus + selection to h.textarea.
    events.length = 0;
    bridge.showMenu(h, spec, 20, 40, 160, false);
    const menu2 = body.children.find(el => el.getAttribute('data-rune-menu') !== null);
    assert.equal(doc.activeElement, menu2);
    h.textarea.selectionStart = 0;
    h.textarea.selectionEnd = 0;
    menu2.children[0].dispatchEvent({ type: 'click', preventDefault() {} });
    assert.deepEqual(events, [{ kind: 'menu', id: 'copy' }]);
    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.selectionStart, 5);
    assert.equal(h.textarea.selectionEnd, 5);

    // Secure field: dismissing the menu returns DOM focus to h.password.
    events.length = 0;
    bridge.sync(h, 'secret', '', 0, 0, 0, true);
    bridge.activate(h);
    assert.equal(doc.activeElement, h.password);
    bridge.showMenu(h, spec, 20, 40, 160, false);
    assert.notEqual(doc.activeElement, h.password);
    doc.dispatchEvent({ type: 'keydown', key: 'Escape', preventDefault() {}, stopPropagation() {} });
    assert.deepEqual(events, [{ kind: 'menu', id: null }]);
    assert.equal(doc.activeElement, h.password);
    assert.equal(h.password.inputMode, 'text');

    bridge.destroy(h);
});

test('showMenu dismissal falls back to canvas only when no field is focused and respects page mode', () => {
    const spec = JSON.stringify({ items: [{ id: 'a', title: 'Action' }] });
    const escape = () => ({ type: 'keydown', key: 'Escape', preventDefault() {}, stopPropagation() {} });

    // Standalone/app mode without a focused field: dismissal focuses the canvas.
    {
        const { doc, canvas, events, h } = setup();
        bridge.showMenu(h, spec, 10, 10, 160, false);
        assert.notEqual(doc.activeElement, canvas);
        doc.dispatchEvent(escape());
        assert.deepEqual(events, [{ kind: 'menu', id: null }]);
        assert.equal(doc.activeElement, canvas);
        bridge.destroy(h);
    }

    // Page mode without a focused field: dismissal must not focus the canvas.
    {
        const { doc, body, canvas, events, h } = setup({ page: true });
        bridge.showMenu(h, spec, 10, 10, 160, false);
        doc.dispatchEvent(escape());
        assert.deepEqual(events, [{ kind: 'menu', id: null }]);
        assert.notEqual(doc.activeElement, canvas);
        assert.equal(doc.activeElement, body);
        bridge.destroy(h);
    }

    // Page mode with a focused field: dismissal restores DOM focus and selection to h.textarea.
    {
        const { doc, events, h } = setup({ page: true });
        bridge.sync(h, 'editor', 'hello', 0, 2, 5, false);
        bridge.activate(h);
        bridge.showMenu(h, spec, 10, 10, 160, false);
        h.textarea.selectionStart = 0;
        h.textarea.selectionEnd = 0;
        doc.dispatchEvent(escape());
        assert.deepEqual(events, [{ kind: 'menu', id: null }]);
        assert.equal(doc.activeElement, h.textarea);
        assert.equal(h.textarea.selectionStart, 2);
        assert.equal(h.textarea.selectionEnd, 5);
        bridge.destroy(h);
    }
});

test('showMenu keeps its defaults without a style and draws with what a style sets', () => {
    const items = [{ id: 'a', title: 'Action' }, { separator: true }, { id: 'b', title: 'Off', enabled: false }];
    const { body, h } = setup();
    const mounted = () => body.children.find(el => el.getAttribute('data-rune-menu') !== null);

    bridge.showMenu(h, JSON.stringify({ items }), 10, 10, 160, true);
    let menu = mounted();
    assert.match(menu.style.cssText, /padding:4px;/);
    assert.match(menu.style.cssText, /background:#2b2b2b;/);
    assert.match(menu.style.cssText, /border-radius:8px;/);
    assert.match(menu.style.cssText, /font:13px\/18px system-ui,sans-serif;/);
    assert.match(menu.children[0].style.cssText, /border-radius:4px;/);
    bridge.hideMenu(h);

    const style = { bg: '#102030ff', fg: '#fafafaff', muted: '#808080ff', line: '#334455ff', fontFamily: 'Inter, sans-serif',
        fontSize: 15, lineHeight: 22, padding: 6, radius: 0, itemRadius: 2 };
    bridge.showMenu(h, JSON.stringify({ items, style }), 10, 10, 160, false);
    menu = mounted();
    assert.match(menu.style.cssText, /padding:6px;/);
    assert.match(menu.style.cssText, /background:#102030ff;color:#fafafaff;border:1px solid #334455ff;border-radius:0px;/);
    assert.match(menu.style.cssText, /font:13px\/18px system-ui,sans-serif;user-select:none;/);
    assert.equal(menu.style.fontSize, '15px');
    assert.equal(menu.style.lineHeight, '22px');
    assert.equal(menu.style.fontFamily, 'Inter, sans-serif');
    assert.match(menu.children[0].style.cssText, /border-radius:2px;.*color:#fafafaff;/);
    assert.match(menu.children[1].style.cssText, /background:#334455ff/);
    assert.match(menu.children[2].style.cssText, /color:#808080ff;/);
    assert.equal(menu.getAttribute('role'), 'menu');
    // An unset colour keeps the light default.
    menu.children[0].dispatchEvent({ type: 'pointerenter' });
    assert.equal(menu.children[0].style.background, '#ebebeb');
    bridge.hideMenu(h);

    // A family with an unclosed quote or comment stays out of cssText, so it can't swallow the
    // declarations after it; zero font sizes and colours that aren't `#rrggbbaa` keep defaults.
    for (const fontFamily of ['"Inter', "/* Inter"]) {
        bridge.showMenu(h, JSON.stringify({ items, style: { fontFamily, fontSize: 0, lineHeight: 0, bg: 'red;x:y' } }), 10, 10, 160, false);
        menu = mounted();
        assert.ok(!menu.style.cssText.includes(fontFamily));
        assert.match(menu.style.cssText, /background:#ffffff;/);
        assert.match(menu.style.cssText, /font:13px\/18px system-ui,sans-serif;user-select:none;-webkit-user-select:none;outline:none$/);
        assert.equal(menu.style.fontFamily, fontFamily);
        assert.equal(menu.style.fontSize, undefined);
        assert.equal(menu.style.lineHeight, undefined);
        bridge.hideMenu(h);
    }
    bridge.destroy(h);
});

test('showMenu clamps to window.visualViewport for mobile keyboards and pinch-zoom, and syncCaret offsets embedded/page canvases without visualViewport drift', () => {
    const { doc, win, h } = setup();
    try {
        Object.defineProperty(globalThis, 'innerWidth', { value: 390, configurable: true });
        Object.defineProperty(globalThis, 'innerHeight', { value: 844, configurable: true });
        win.visualViewport = { offsetLeft: 0, offsetTop: 0, width: 390, height: 360, scale: 1 };
        const spec = JSON.stringify({ items: [{ id: 'a', title: 'Cut' }, { id: 'b', title: 'Copy' }] });
        bridge.showMenu(h, spec, 20, 320, 160, false);
        const menu = doc.body.children.find(n => n.getAttribute('data-rune-menu') === '');
        assert.ok(menu);
        assert.ok(menu.style.cssText.includes('max-height:352px'), 'max-height must follow visualViewport');
        assert.equal(menu.style.top, '240px', 'menu must flip above software keyboard');
        bridge.hideMenu(h);

        Object.defineProperty(globalThis, 'innerWidth', { value: 800, configurable: true });
        Object.defineProperty(globalThis, 'innerHeight', { value: 600, configurable: true });
        win.visualViewport = { offsetLeft: 100, offsetTop: 150, width: 400, height: 300, scale: 2 };
        bridge.showMenu(h, spec, 450, 420, 160, false);
        const zoomedMenu = doc.body.children.find(n => n.getAttribute('data-rune-menu') === '');
        assert.ok(zoomedMenu);
        assert.ok(zoomedMenu.style.cssText.includes('max-height:292px'));
        assert.equal(zoomedMenu.style.left, '336px');
        assert.equal(zoomedMenu.style.top, '340px');
        bridge.hideMenu(h);

        bridge.sync(h, 'f', 'hi', 0, 2, 2, false);
        bridge.syncCaret(h, 40, 200, 2, 20);
        assert.equal(h.textarea.style.left, '40px');
        assert.equal(h.textarea.style.top, '200px');
        assert.equal(h.input.style.left, '40px');
        assert.equal(h.input.style.top, '200px');
        assert.equal(h.password.style.left, '40px');
        assert.equal(h.password.style.top, '200px');

        const embCanvas = doc.createElement('canvas');
        let embRect = { left: 120, top: 180, right: 520, bottom: 480, width: 400, height: 300 };
        embCanvas.getBoundingClientRect = () => embRect;
        doc.body.append(embCanvas);
        const he = bridge.mount(embCanvas, () => {}, true, false, false);
        try {
            bridge.sync(he, 'f', 'hi', 0, 2, 2, false, true, 'email', '');
            bridge.syncCaret(he, 15, 25, 2, 18);
            assert.equal(he.input.style.left, '135px');
            assert.equal(he.input.style.top, '205px');

            embRect = { left: 120, top: 60, right: 520, bottom: 360, width: 400, height: 300 };
            win.dispatchEvent({ type: 'scroll' });
            assert.equal(he.input.style.left, '135px');
            assert.equal(he.input.style.top, '85px');
        } finally {
            bridge.destroy(he);
        }
    } finally {
        bridge.destroy(h);
    }
});
