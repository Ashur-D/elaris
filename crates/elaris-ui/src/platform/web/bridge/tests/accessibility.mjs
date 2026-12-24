import assert from 'node:assert/strict';
import test from 'node:test';
import { bridge, setup } from './fixture.mjs';

test('focusA11y writes aria-pressed on focused toggle buttons and keeps aria-checked/aria-selected separate', () => {
    const { h } = setup();

    bridge.focusA11y(h, JSON.stringify({ o: 'button', t: 'Wrap', pr: 'true' }));
    let proxy = h.focusProxies[h.focusTurn];
    assert.equal(proxy.getAttribute('role'), 'button');
    assert.equal(proxy.getAttribute('aria-pressed'), 'true');
    assert.equal(proxy.getAttribute('aria-checked'), null);
    assert.equal(proxy.getAttribute('aria-selected'), null);

    bridge.focusA11y(h, JSON.stringify({ o: 'checkbox', t: 'All', c: 'mixed' }));
    proxy = h.focusProxies[h.focusTurn];
    assert.equal(proxy.getAttribute('role'), 'checkbox');
    assert.equal(proxy.getAttribute('aria-checked'), 'mixed');
    assert.equal(proxy.getAttribute('aria-pressed'), null);

    bridge.focusA11y(h, JSON.stringify({ o: 'tab', t: 'Files', s: true }));
    proxy = h.focusProxies[h.focusTurn];
    assert.equal(proxy.getAttribute('role'), 'tab');
    assert.equal(proxy.getAttribute('aria-selected'), 'true');
    assert.equal(proxy.getAttribute('aria-checked'), null);
    assert.equal(proxy.getAttribute('aria-pressed'), null);

    bridge.destroy(h);
});

test('focusA11y exposes combobox values via textContent, range values via aria-valuetext, and clears stale values', () => {
    const { h } = setup();

    bridge.focusA11y(h, JSON.stringify({ o: 'combobox', t: 'Message content preset', x: false, v: 'Balanced' }));
    const first = h.focusProxies[h.focusTurn];
    assert.equal(first.getAttribute('role'), 'combobox');
    assert.equal(first.getAttribute('aria-label'), 'Message content preset');
    assert.equal(first.getAttribute('aria-expanded'), 'false');
    assert.equal(first.getAttribute('aria-valuetext'), null);
    assert.equal(first.textContent, 'Balanced');

    bridge.focusA11y(h, JSON.stringify({ o: 'slider', t: 'Volume', v: '50%' }));
    const second = h.focusProxies[h.focusTurn];
    assert.equal(second.getAttribute('role'), 'slider');
    assert.equal(second.getAttribute('aria-label'), 'Volume');
    assert.equal(second.getAttribute('aria-valuetext'), '50%');
    assert.equal(second.textContent, '');

    // Reusing the first proxy slot for a control without a value clears the old textContent.
    bridge.focusA11y(h, JSON.stringify({ o: 'button', t: 'Save' }));
    assert.equal(h.focusProxies[h.focusTurn], first);
    assert.equal(first.getAttribute('role'), 'button');
    assert.equal(first.getAttribute('aria-label'), 'Save');
    assert.equal(first.getAttribute('aria-valuetext'), null);
    assert.equal(first.textContent, '');

    // Reusing the second proxy slot clears aria-valuetext too.
    bridge.focusA11y(h, JSON.stringify({ o: 'combobox', t: 'Message content preset', x: false }));
    assert.equal(h.focusProxies[h.focusTurn], second);
    assert.equal(second.getAttribute('role'), 'combobox');
    assert.equal(second.getAttribute('aria-label'), 'Message content preset');
    assert.equal(second.getAttribute('aria-valuetext'), null);
    assert.equal(second.textContent, '');

    bridge.destroy(h);
});

test('syncA11y mirrors container roles, aria-disabled without HTML disabled, aria-busy, aria-level, and range controls', () => {
    const { events, h } = setup();

    bridge.syncA11y(h, JSON.stringify([
        { k: 'group', g: 'div', p: '#0/menu', r: [0, 0, 180, 80], o: 'menu', t: 'Actions' },
        { k: 'button', p: '#0/menu/open', r: [0, 0, 180, 28], o: 'menuitem', t: 'Open', a: 0 },
        { k: 'button', p: '#0/menu/off', r: [0, 28, 180, 28], o: 'menuitem', t: 'Disabled item', dis: true, a: 0 },
        { k: 'group', g: 'div', p: '#0/tree', r: [0, 90, 240, 80], o: 'tree', t: 'Files', b: true },
        { k: 'button', p: '#0/tree/src', r: [0, 90, 240, 28], o: 'treeitem', t: 'src', x: true, b: true, l: 1, se: false, a: 3 },
        { k: 'group', g: 'div', p: '#0/panel', r: [0, 180, 240, 60], o: 'tabpanel', t: 'Day' },
        { k: 'button', p: '#0/panel/vol', r: [0, 184, 140, 24], o: 'slider', t: 'Volume', rg: [0, 100, 40], vt: '40%', a: 5 },
        { k: 'button', p: '#0/panel/retries', r: [0, 212, 140, 24], o: 'spinbutton', t: 'Retries', rg: [1, 10, 3], vt: '3 retries', dis: true, a: 5 },
    ]));

    const menu = h.a11yNodes.get('div:#0/menu');
    assert.equal(menu.getAttribute('role'), 'menu');
    assert.equal(menu.getAttribute('aria-label'), 'Actions');
    assert.equal(menu.children.length, 2);

    const open = h.a11yNodes.get('button:#0/menu/open');
    assert.equal(open.getAttribute('role'), 'menuitem');
    assert.equal(open.getAttribute('aria-disabled'), null);
    assert.equal(open.disabled, undefined);
    open.dispatchEvent({ type: 'click', preventDefault() {} });
    assert.deepEqual(events.pop(), { kind: 'a11y_press', path: '#0/menu/open' });

    const off = h.a11yNodes.get('button:#0/menu/off');
    assert.equal(off.getAttribute('role'), 'menuitem');
    assert.equal(off.getAttribute('aria-disabled'), 'true');
    assert.equal(off.disabled, undefined, 'disabled mirror controls stay discoverable without HTML disabled');
    events.length = 0;
    off.dispatchEvent({ type: 'click', preventDefault() {} });
    assert.deepEqual(events, [], 'clicking an aria-disabled mirror button sends no a11y_press');

    const tree = h.a11yNodes.get('div:#0/tree');
    assert.equal(tree.getAttribute('role'), 'tree');
    assert.equal(tree.getAttribute('aria-label'), 'Files');
    assert.equal(tree.getAttribute('aria-busy'), 'true');

    const src = h.a11yNodes.get('button:#0/tree/src');
    assert.equal(src.getAttribute('role'), 'treeitem');
    assert.equal(src.getAttribute('aria-expanded'), 'true');
    assert.equal(src.getAttribute('aria-busy'), 'true');
    assert.equal(src.getAttribute('aria-level'), '1');
    assert.equal(src.getAttribute('aria-selected'), 'false');

    const panel = h.a11yNodes.get('div:#0/panel');
    assert.equal(panel.getAttribute('role'), 'tabpanel');
    assert.equal(panel.getAttribute('aria-label'), 'Day');

    const vol = h.a11yNodes.get('button:#0/panel/vol');
    assert.equal(vol.getAttribute('role'), 'slider');
    assert.equal(vol.getAttribute('aria-label'), 'Volume');
    assert.equal(vol.getAttribute('aria-valuemin'), '0');
    assert.equal(vol.getAttribute('aria-valuemax'), '100');
    assert.equal(vol.getAttribute('aria-valuenow'), '40');
    assert.equal(vol.getAttribute('aria-valuetext'), '40%');
    assert.equal(vol.textContent, '');

    const retries = h.a11yNodes.get('button:#0/panel/retries');
    assert.equal(retries.getAttribute('role'), 'spinbutton');
    assert.equal(retries.getAttribute('aria-label'), 'Retries');
    assert.equal(retries.getAttribute('aria-valuemin'), '1');
    assert.equal(retries.getAttribute('aria-valuemax'), '10');
    assert.equal(retries.getAttribute('aria-valuenow'), '3');
    assert.equal(retries.getAttribute('aria-valuetext'), '3 retries');
    assert.equal(retries.getAttribute('aria-disabled'), 'true');
    assert.equal(retries.textContent, '');

    // Updating clears aria-disabled, aria-busy, aria-level, and range attributes cleanly in-place.
    bridge.syncA11y(h, JSON.stringify([
        { k: 'group', g: 'div', p: '#0/menu', r: [0, 0, 180, 80], o: 'menu', t: 'Actions' },
        { k: 'button', p: '#0/menu/off', r: [0, 28, 180, 28], o: 'menuitem', t: 'Enabled item', a: 0 },
        { k: 'group', g: 'div', p: '#0/tree', r: [0, 90, 240, 80], o: 'tree', t: 'Files' },
        { k: 'button', p: '#0/tree/src', r: [0, 90, 240, 28], o: 'treeitem', t: 'src', x: false, se: true, a: 2 },
        { k: 'group', g: 'div', p: '#0/panel', r: [0, 180, 240, 60], o: 'tabpanel', t: 'Day' },
        { k: 'button', p: '#0/panel/vol', r: [0, 184, 140, 24], t: 'Mute', a: 4 },
    ]));
    assert.equal(h.a11yNodes.get('button:#0/menu/off'), off);
    assert.equal(off.getAttribute('aria-disabled'), null);
    assert.equal(tree.getAttribute('aria-busy'), null);
    assert.equal(src.getAttribute('aria-busy'), null);
    assert.equal(src.getAttribute('aria-level'), null);
    assert.equal(vol.getAttribute('role'), null);
    assert.equal(vol.getAttribute('aria-label'), null);
    assert.equal(vol.getAttribute('aria-valuenow'), null);
    assert.equal(vol.getAttribute('aria-valuetext'), null);
    assert.equal(vol.textContent, 'Mute');

    bridge.destroy(h);
});

test('focusA11y sets and clears aria-disabled, aria-busy, and numeric range attributes on the focus proxy', () => {
    const { h } = setup();

    bridge.focusA11y(h, JSON.stringify({ o: 'slider', t: 'Volume', rg: [0, 100, 65], v: '65%', dis: true, b: true }));
    const first = h.focusProxies[h.focusTurn];
    assert.equal(first.getAttribute('role'), 'slider');
    assert.equal(first.getAttribute('aria-label'), 'Volume');
    assert.equal(first.getAttribute('aria-valuemin'), '0');
    assert.equal(first.getAttribute('aria-valuemax'), '100');
    assert.equal(first.getAttribute('aria-valuenow'), '65');
    assert.equal(first.getAttribute('aria-valuetext'), '65%');
    assert.equal(first.getAttribute('aria-disabled'), 'true');
    assert.equal(first.getAttribute('aria-busy'), 'true');
    assert.equal(first.textContent, '');

    bridge.focusA11y(h, JSON.stringify({ o: 'spinbutton', t: 'Retries', rg: [1, 10, 4], vt: '4 retries' }));
    const second = h.focusProxies[h.focusTurn];
    assert.equal(second.getAttribute('role'), 'spinbutton');
    assert.equal(second.getAttribute('aria-valuemin'), '1');
    assert.equal(second.getAttribute('aria-valuemax'), '10');
    assert.equal(second.getAttribute('aria-valuenow'), '4');
    assert.equal(second.getAttribute('aria-valuetext'), '4 retries');
    assert.equal(second.getAttribute('aria-disabled'), null);
    assert.equal(second.getAttribute('aria-busy'), null);

    // Reusing the first proxy slot clears disabled, busy, and range attributes.
    bridge.focusA11y(h, JSON.stringify({ o: 'button', t: 'Apply' }));
    assert.equal(h.focusProxies[h.focusTurn], first);
    assert.equal(first.getAttribute('role'), 'button');
    assert.equal(first.getAttribute('aria-label'), 'Apply');
    assert.equal(first.getAttribute('aria-disabled'), null);
    assert.equal(first.getAttribute('aria-busy'), null);
    assert.equal(first.getAttribute('aria-valuemin'), null);
    assert.equal(first.getAttribute('aria-valuemax'), null);
    assert.equal(first.getAttribute('aria-valuenow'), null);
    assert.equal(first.getAttribute('aria-valuetext'), null);

    bridge.destroy(h);
});

test('syncA11y applies root dir/lang, per-item dir overrides, and logical text-align across patches', () => {
    const { h } = setup();

    bridge.syncA11y(h, JSON.stringify({
        p: 1,
        dir: 'rtl',
        lang: 'ar-EG',
        u: [
            { k: 'text', p: '#0/rtl', r: [0, 0, 200, 24], t: 'مرحبا', f: ['sans', 400, 20, 0, false, 'start'] },
            { k: 'text', p: '#0/end', r: [0, 28, 200, 24], t: 'نهاية', f: ['sans', 400, 20, 0, false, 'end'] },
            { k: 'text', p: '#0/island', r: [0, 56, 200, 24], t: 'README.md', dir: 'ltr', f: ['mono', 400, 20, 0, false, 'start'] },
            { k: 'group', g: 'div', p: '#0/bar', r: [0, 84, 200, 32], o: 'toolbar', t: 'Actions', dir: 'ltr' },
            { k: 'text', p: '#0/bar/inner', r: [0, 0, 80, 24], t: 'إرسال', dir: 'rtl' },
        ],
        o: {
            '': ['p:#0/rtl', 'p:#0/end', 'p:#0/island', 'div:#0/bar'],
            'div:#0/bar': ['p:#0/bar/inner'],
        },
    }));

    assert.equal(h.a11y.getAttribute('dir'), 'rtl');
    assert.equal(h.a11y.getAttribute('lang'), 'ar-EG');
    const rtl = h.a11yNodes.get('p:#0/rtl');
    const end = h.a11yNodes.get('p:#0/end');
    const island = h.a11yNodes.get('p:#0/island');
    const bar = h.a11yNodes.get('div:#0/bar');
    const inner = h.a11yNodes.get('p:#0/bar/inner');
    assert.equal(rtl.getAttribute('dir'), null);
    assert.match(rtl.style.cssText, /text-align:start;/);
    assert.match(end.style.cssText, /text-align:end;/);
    assert.equal(island.getAttribute('dir'), 'ltr');
    assert.equal(bar.getAttribute('dir'), 'ltr');
    assert.equal(inner.getAttribute('dir'), 'rtl');

    // Flip root to ltr, update lang, and clear island/bar dir when they match the new parent.
    bridge.syncA11y(h, JSON.stringify({
        p: 1,
        dir: 'ltr',
        lang: 'en-US',
        u: [
            { k: 'text', p: '#0/island', r: [0, 56, 200, 24], t: 'README.md', f: ['mono', 400, 20, 0, false, 'start'] },
            { k: 'group', g: 'div', p: '#0/bar', r: [0, 84, 200, 32], o: 'toolbar', t: 'Actions' },
        ],
    }));
    assert.equal(h.a11y.getAttribute('dir'), 'ltr');
    assert.equal(h.a11y.getAttribute('lang'), 'en-US');
    assert.equal(island.getAttribute('dir'), null);
    assert.equal(bar.getAttribute('dir'), null);
    assert.equal(inner.getAttribute('dir'), 'rtl');

    // Clearing lang with an empty string removes the attribute cleanly.
    bridge.syncA11y(h, JSON.stringify({ p: 1, lang: '' }));
    assert.equal(h.a11y.getAttribute('dir'), 'ltr');
    assert.equal(h.a11y.getAttribute('lang'), null);

    bridge.destroy(h);
});

test('syncA11y and focusA11y mirror, patch, and clear aria-roledescription on mirror nodes, proxy, and fields', () => {
    const { h } = setup();

    // Full snapshot sets aria-roledescription on mirrored article and button.
    bridge.syncA11y(h, JSON.stringify([
        { k: 'group', p: '#0/row-1', r: [0, 0, 200, 32], g: 'article', t: 'Row one', rd: 'card' },
        { k: 'button', p: '#0/chip', r: [0, 36, 100, 24], t: 'Today', rd: 'divider' },
    ]));
    const article = h.a11yNodes.get('article:#0/row-1');
    const chip = h.a11yNodes.get('button:#0/chip');
    assert.equal(article.getAttribute('aria-roledescription'), 'card');
    assert.equal(chip.getAttribute('aria-roledescription'), 'divider');

    // Incremental patch updates and clears aria-roledescription.
    bridge.syncA11y(h, JSON.stringify({
        p: 1,
        u: [
            { k: 'group', p: '#0/row-1', r: [0, 0, 200, 32], g: 'article', t: 'Row one', rd: 'tile' },
            { k: 'button', p: '#0/chip', r: [0, 36, 100, 24], t: 'Today' },
        ],
    }));
    assert.equal(article.getAttribute('aria-roledescription'), 'tile');
    assert.equal(chip.getAttribute('aria-roledescription'), null);

    // focusA11y sets aria-roledescription on focus proxy and clears it on next focus.
    bridge.focusA11y(h, JSON.stringify({ o: 'article', t: 'Row one', rd: 'card' }));
    let proxy = h.focusProxies[h.focusTurn];
    assert.equal(proxy.getAttribute('role'), 'article');
    assert.equal(proxy.getAttribute('aria-roledescription'), 'card');

    bridge.focusA11y(h, JSON.stringify({ o: 'button', t: 'Save' }));
    proxy = h.focusProxies[h.focusTurn];
    assert.equal(proxy.getAttribute('aria-roledescription'), null);

    // Focused textbox and password field mirror and clear aria-roledescription.
    bridge.focusA11y(h, JSON.stringify({ o: 'textbox', t: 'Command', rd: 'command bar' }));
    assert.equal(h.textarea.getAttribute('aria-roledescription'), 'command bar');
    assert.equal(h.password.getAttribute('aria-roledescription'), null);

    bridge.focusA11y(h, JSON.stringify({ o: 'textbox', t: 'PIN', sec: true, rd: 'PIN input' }));
    assert.equal(h.password.getAttribute('aria-roledescription'), 'PIN input');
    assert.equal(h.textarea.getAttribute('aria-roledescription'), null);

    bridge.focusA11y(h, '');
    assert.equal(h.textarea.getAttribute('aria-roledescription'), null);
    assert.equal(h.password.getAttribute('aria-roledescription'), null);

    bridge.destroy(h);
});

test('syncA11y and focusA11y mirror, patch, and clear aria-autocomplete on mirror nodes, proxy, and textarea', () => {
    const { h } = setup();

    // Full snapshot sets aria-autocomplete on a mirrored combobox.
    bridge.syncA11y(h, JSON.stringify([
        { k: 'button', p: '#0/fruit', r: [0, 0, 200, 28], t: 'Fruit', o: 'combobox', x: false, hp: 'listbox', ac: 'list', v: 'Ap' },
    ]));
    const combo = h.a11yNodes.get('button:#0/fruit');
    assert.equal(combo.getAttribute('role'), 'combobox');
    assert.equal(combo.getAttribute('aria-autocomplete'), 'list');
    assert.equal(combo.getAttribute('aria-haspopup'), 'listbox');
    assert.equal(combo.textContent, 'Ap');

    // Incremental patch updates aria-autocomplete to both, then clears it when omitted.
    bridge.syncA11y(h, JSON.stringify({
        p: 1,
        u: [
            { k: 'button', p: '#0/fruit', r: [0, 0, 200, 28], t: 'Fruit', o: 'combobox', x: true, hp: 'listbox', ct: 'fruit-list', ac: 'both', v: 'Ap' },
        ],
    }));
    assert.equal(combo.getAttribute('aria-autocomplete'), 'both');
    assert.equal(combo.getAttribute('aria-expanded'), 'true');
    assert.equal(combo.getAttribute('aria-controls'), 'fruit-list');

    bridge.syncA11y(h, JSON.stringify({
        p: 1,
        u: [
            { k: 'button', p: '#0/fruit', r: [0, 0, 200, 28], t: 'Fruit', o: 'combobox', x: false, hp: 'listbox', v: 'Ap' },
        ],
    }));
    assert.equal(combo.getAttribute('aria-autocomplete'), null);

    // focusA11y sets aria-autocomplete on both focus proxy and hidden textarea for combobox/textbox.
    bridge.focusA11y(h, JSON.stringify({ o: 'combobox', t: 'Fruit', x: false, hp: 'listbox', ac: 'inline' }));
    let proxy = h.focusProxies[h.focusTurn];
    assert.equal(proxy.getAttribute('aria-autocomplete'), 'inline');
    assert.equal(h.textarea.getAttribute('aria-autocomplete'), 'inline');

    // Active descendant focus keeps the field's aria-autocomplete (f.fac) on textarea while option proxy omits it.
    bridge.focusA11y(h, JSON.stringify({ o: 'option', t: 'Apple', f: 'Search fruit', fac: 'list' }));
    proxy = h.focusProxies[h.focusTurn];
    assert.equal(proxy.getAttribute('role'), 'option');
    assert.equal(proxy.getAttribute('aria-autocomplete'), null);
    assert.equal(h.textarea.getAttribute('aria-label'), 'Search fruit');
    assert.equal(h.textarea.getAttribute('aria-autocomplete'), 'list');

    // Focusing an unrelated button clears textarea aria-autocomplete; clearing focus also removes it.
    bridge.focusA11y(h, JSON.stringify({ o: 'button', t: 'Save' }));
    assert.equal(h.textarea.getAttribute('aria-autocomplete'), null);
    bridge.focusA11y(h, JSON.stringify({ o: 'textbox', t: 'Filter', ac: 'both' }));
    assert.equal(h.textarea.getAttribute('aria-autocomplete'), 'both');
    bridge.focusA11y(h, '');
    assert.equal(h.textarea.getAttribute('aria-autocomplete'), null);

    bridge.destroy(h);
});

test('focusA11y mirrors read-only caret-browsing selection onto proxy attributes and DOM Selection', () => {
    const { h } = setup();
    let baseAndExtent = null;
    let cleared = 0;
    const prevGetSelection = globalThis.getSelection;
    globalThis.getSelection = () => ({
        anchorNode: baseAndExtent ? baseAndExtent[0] : null,
        setBaseAndExtent(an, ao, fn, fo) { baseAndExtent = [an, ao, fn, fo]; },
        removeAllRanges() { cleared++; baseAndExtent = null; },
    });
    try {
        bridge.syncA11y(h, JSON.stringify([
            { k: 'text', p: '#0/doc/p1', r: [0, 0, 200, 20], t: 'Hello world' },
            { k: 'text', p: '#0/doc/p2', r: [0, 24, 200, 20], t: 'Second line' },
        ]));
        const p1 = h.a11yByPath.get('#0/doc/p1');
        const p2 = h.a11yByPath.get('#0/doc/p2');
        p1.childNodes = [{ nodeType: 3, nodeValue: 'Hello world' }];
        p2.childNodes = [{ nodeType: 3, nodeValue: 'Second line' }];

        bridge.focusA11y(h, JSON.stringify({
            o: 'group', t: 'Document', ro: true,
            sel: { ap: '#0/doc/p1', a: 5, fp: '#0/doc/p1', f: 5 },
        }));
        let proxy = h.focusProxies[h.focusTurn];
        assert.equal(proxy.getAttribute('aria-readonly'), 'true');
        assert.deepEqual(JSON.parse(proxy.getAttribute('data-rune-selection')), {
            ap: '#0/doc/p1', a: 5, fp: '#0/doc/p1', f: 5,
        });
        assert.deepEqual(baseAndExtent, [p1.childNodes[0], 5, p1.childNodes[0], 5]);

        bridge.focusA11y(h, JSON.stringify({
            o: 'group', t: 'Document', ro: true,
            sel: { ap: '#0/doc/p1', a: 5, fp: '#0/doc/p2', f: 6 },
        }));
        proxy = h.focusProxies[h.focusTurn];
        assert.deepEqual(baseAndExtent, [p1.childNodes[0], 5, p2.childNodes[0], 6]);

        const origContains = h.a11y.contains;
        h.a11y.contains = node => node === p1.childNodes[0] || origContains.call(h.a11y, node);
        bridge.focusA11y(h, '');
        assert.equal(cleared, 1);
        assert.equal(baseAndExtent, null);
    } finally {
        globalThis.getSelection = prevGetSelection;
        bridge.destroy(h);
    }
});

test('syncA11y mirrors unfocused textboxes, forwards click/focus to a11y_press, and focusA11y syncs textarea/password with zero duplicate proxies', () => {
    const { events, h } = setup();
    try {
        bridge.syncA11y(h, JSON.stringify([
            { k: 'textbox', p: '#0/name', r: [16, 16, 240, 32], o: 'textbox', t: 'Name', v: 'Ada', rq: true, ph: 'Your name' },
            { k: 'textbox', p: '#0/reason', r: [16, 56, 240, 72], o: 'textbox', t: 'Reason', v: 'Line 1\nLine 2', ml: true, ph: 'Explain why' },
            { k: 'textbox', p: '#0/pw', r: [16, 136, 240, 32], o: 'textbox', t: 'Password', rq: true, ph: 'Enter password' },
            { k: 'textbox', p: '#0/ro', r: [16, 176, 240, 32], o: 'textbox', t: 'Token', v: 'fixed', ro: true },
            { k: 'textbox', p: '#0/dis', r: [16, 216, 240, 32], o: 'textbox', t: 'Locked', v: 'nope', dis: true },
            { k: 'textbox', p: '#0/bad', r: [16, 256, 240, 32], o: 'textbox', t: 'Email', v: 'bad@', inv: true },
        ]));

        const name = h.a11yNodes.get('div:#0/name');
        assert.equal(name.getAttribute('role'), 'textbox');
        assert.equal(name.getAttribute('aria-label'), 'Name');
        assert.equal(name.getAttribute('aria-required'), 'true');
        assert.equal(name.getAttribute('aria-placeholder'), 'Your name');
        assert.equal(name.getAttribute('aria-multiline'), null);
        assert.equal(name.textContent, 'Ada');

        const reason = h.a11yNodes.get('div:#0/reason');
        assert.equal(reason.getAttribute('aria-multiline'), 'true');
        assert.equal(reason.textContent, 'Line 1\nLine 2');

        const pw = h.a11yNodes.get('div:#0/pw');
        assert.equal(pw.getAttribute('role'), 'textbox');
        assert.equal(pw.getAttribute('aria-label'), 'Password');
        assert.equal(pw.textContent, '', 'password mirror node carries no secret value');

        assert.equal(h.a11yNodes.get('div:#0/ro').getAttribute('aria-readonly'), 'true');
        assert.equal(h.a11yNodes.get('div:#0/dis').getAttribute('aria-disabled'), 'true');
        assert.equal(h.a11yNodes.get('div:#0/bad').getAttribute('aria-invalid'), 'true');

        // Click and focus on an enabled mirror textbox send a11y_press; disabled ignores both.
        name.dispatchEvent({ type: 'click', preventDefault() {} });
        reason.dispatchEvent({ type: 'focus' });
        const dis = h.a11yNodes.get('div:#0/dis');
        dis.dispatchEvent({ type: 'click', preventDefault() {} });
        dis.dispatchEvent({ type: 'focus' });
        assert.deepEqual(events, [
            { kind: 'a11y_press', path: '#0/name' },
            { kind: 'a11y_press', path: '#0/reason' },
        ]);

        // Focusing multiline Reason syncs aria-label + aria-multiline onto h.textarea and clears both focus proxies.
        bridge.focusA11y(h, JSON.stringify({ o: 'textbox', t: 'Reason', ml: true, ph: 'Explain why', inv: true }));
        assert.equal(h.textarea.getAttribute('aria-label'), 'Reason');
        assert.equal(h.textarea.getAttribute('aria-multiline'), 'true');
        assert.equal(h.textarea.getAttribute('aria-placeholder'), 'Explain why');
        assert.equal(h.textarea.getAttribute('aria-invalid'), 'true');
        assert.equal(h.canvas.getAttribute('aria-activedescendant'), null);
        for (const p of h.focusProxies) {
            assert.equal(p.getAttribute('role'), null, 'canvas focus proxies hold no duplicate textbox role');
            assert.equal(p.getAttribute('aria-label'), null);
        }

        // Focusing password field syncs aria-label + states onto h.password and resets h.textarea.
        bridge.focusA11y(h, JSON.stringify({ o: 'textbox', t: 'Password', sec: true, rq: true, ph: 'Enter password' }));
        assert.equal(h.password.getAttribute('aria-label'), 'Password');
        assert.equal(h.password.getAttribute('aria-required'), 'true');
        assert.equal(h.password.getAttribute('aria-placeholder'), 'Enter password');
        assert.equal(h.password.value, '');
        assert.equal(h.textarea.getAttribute('aria-label'), 'Text input');
        assert.equal(h.textarea.getAttribute('aria-multiline'), null);
        for (const p of h.focusProxies) {
            assert.equal(p.getAttribute('role'), null);
        }

        // Clearing focus resets both hidden fields cleanly.
        bridge.focusA11y(h, '');
        assert.equal(h.password.getAttribute('aria-label'), 'Password input');
        assert.equal(h.password.getAttribute('aria-required'), null);
    } finally {
        bridge.destroy(h);
    }
});

test('syncA11y and focusA11y expose role="feed" and aria-posinset/aria-setsize on non-button articles', () => {
    const { h } = setup();
    try {
        bridge.syncA11y(h, JSON.stringify([
            { k: 'group', p: '#0/rows', r: [0, 0, 400, 240], g: 'div', o: 'feed', t: 'Activity', i: 'rows' },
            { k: 'group', p: '#0/rows/row-11', r: [0, 40, 400, 40], g: 'article', a: 0, t: 'Row 11', i: 'row-11', n: [12, 400] },
        ]));
        const feed = h.a11yNodes.get('div:#0/rows');
        const article = h.a11yNodes.get('article:#0/rows/row-11');
        assert.ok(feed);
        assert.ok(article);
        assert.equal(feed.getAttribute('role'), 'feed');
        assert.equal(feed.getAttribute('aria-label'), 'Activity');
        assert.equal(feed.getAttribute('aria-posinset'), null);
        assert.equal(feed.getAttribute('aria-setsize'), null);
        assert.equal(article.tagName, 'ARTICLE');
        assert.equal(article.getAttribute('role'), null);
        assert.equal(article.getAttribute('aria-posinset'), '12');
        assert.equal(article.getAttribute('aria-setsize'), '400');

        // Clearing item.n in an update removes stale aria-posinset/aria-setsize from the article.
        bridge.syncA11y(h, JSON.stringify([
            { k: 'group', p: '#0/rows', r: [0, 0, 400, 240], g: 'div', o: 'feed', t: 'Activity', i: 'rows' },
            { k: 'group', p: '#0/rows/row-11', r: [0, 40, 400, 40], g: 'article', a: 0, t: 'Row 11', i: 'row-11' },
        ]));
        assert.equal(article.getAttribute('aria-posinset'), null);
        assert.equal(article.getAttribute('aria-setsize'), null);

        // focusA11y exposes role="article" with aria-posinset and aria-setsize on the focus proxy.
        bridge.focusA11y(h, JSON.stringify({ o: 'article', t: 'Row 11', n: [12, 400] }));
        const proxy = h.focusProxies[h.focusTurn];
        assert.equal(proxy.getAttribute('role'), 'article');
        assert.equal(proxy.getAttribute('aria-label'), 'Row 11');
        assert.equal(proxy.getAttribute('aria-posinset'), '12');
        assert.equal(proxy.getAttribute('aria-setsize'), '400');

        // Unknown set size (-1 or null) maps to aria-setsize="-1" on mirror nodes and focus proxy.
        bridge.syncA11y(h, JSON.stringify([
            { k: 'group', p: '#0/rows', r: [0, 0, 400, 240], g: 'div', o: 'feed', t: 'Activity', i: 'rows' },
            { k: 'group', p: '#0/rows/row-11', r: [0, 40, 400, 40], g: 'article', a: 0, t: 'Row 11', i: 'row-11', n: [12, -1] },
        ]));
        assert.equal(article.getAttribute('aria-posinset'), '12');
        assert.equal(article.getAttribute('aria-setsize'), '-1');

        bridge.syncA11y(h, JSON.stringify([
            { k: 'group', p: '#0/rows', r: [0, 0, 400, 240], g: 'div', o: 'feed', t: 'Activity', i: 'rows' },
            { k: 'group', p: '#0/rows/row-11', r: [0, 40, 400, 40], g: 'article', a: 0, t: 'Row 11', i: 'row-11', n: [12, null] },
        ]));
        assert.equal(article.getAttribute('aria-posinset'), '12');
        assert.equal(article.getAttribute('aria-setsize'), '-1');

        bridge.focusA11y(h, JSON.stringify({ o: 'article', t: 'Row 11', n: [12, -1] }));
        const unknownProxy = h.focusProxies[h.focusTurn];
        assert.equal(unknownProxy.getAttribute('role'), 'article');
        assert.equal(unknownProxy.getAttribute('aria-posinset'), '12');
        assert.equal(unknownProxy.getAttribute('aria-setsize'), '-1');
    } finally {
        bridge.destroy(h);
    }
});

test('syncA11y and focusA11y mirror, patch, and clear aria-current on mirror nodes, proxy, and inputs', () => {
    const { h } = setup();
    try {
        bridge.syncA11y(h, JSON.stringify([
            { k: 'group', g: 'nav', p: '#0/nav', r: [0, 0, 200, 100], t: 'Sections' },
            { k: 'link', p: '#0/nav/home', a: 0, r: [0, 0, 200, 32], t: 'Home', h: '/', cu: 'page' },
            { k: 'button', p: '#0/nav/step', a: 0, r: [0, 36, 200, 32], t: 'Step 2', cu: 'step' },
            { k: 'link', p: '#0/nav/other', a: 0, r: [0, 72, 200, 28], t: 'Settings', h: '/settings' },
        ]));
        const home = h.a11yNodes.get('a:#0/nav/home');
        const step = h.a11yNodes.get('button:#0/nav/step');
        const other = h.a11yNodes.get('a:#0/nav/other');
        assert.equal(home.getAttribute('aria-current'), 'page');
        assert.equal(step.getAttribute('aria-current'), 'step');
        assert.equal(other.getAttribute('aria-current'), null);

        bridge.syncA11y(h, JSON.stringify({
            p: 1,
            u: [
                { k: 'link', p: '#0/nav/home', r: [0, 0, 200, 32], t: 'Home', h: '/', cu: 'location' },
                { k: 'button', p: '#0/nav/step', r: [0, 36, 200, 32], t: 'Step 2' },
            ],
        }));
        assert.equal(home.getAttribute('aria-current'), 'location');
        assert.equal(step.getAttribute('aria-current'), null);

        bridge.focusA11y(h, JSON.stringify({ o: 'link', t: 'Home', cu: 'page' }));
        let proxy = h.focusProxies[h.focusTurn];
        assert.equal(proxy.getAttribute('role'), 'link');
        assert.equal(proxy.getAttribute('aria-current'), 'page');

        bridge.focusA11y(h, JSON.stringify({ o: 'link', t: 'Settings' }));
        proxy = h.focusProxies[h.focusTurn];
        assert.equal(proxy.getAttribute('aria-current'), null);

        bridge.focusA11y(h, JSON.stringify({ o: 'textbox', t: 'Today', cu: 'date' }));
        assert.equal(h.textarea.getAttribute('aria-current'), 'date');
        bridge.focusA11y(h, '');
        assert.equal(h.textarea.getAttribute('aria-current'), null);
    } finally {
        bridge.destroy(h);
    }
});

test('syncA11y and focusA11y mirror scrollbar range, orientation, controls, and aria-label without textContent', () => {
    const { h } = setup();
    try {
        bridge.syncA11y(h, JSON.stringify([
            { k: 'button', p: '#0/bar', r: [288, 0, 12, 160], o: 'scrollbar', t: 'Document position', rg: [0, 100, 25], vt: 'Line 25 of 100', or: 'vertical', ct: 'content' },
        ]));
        const bar = h.a11yNodes.get('button:#0/bar');
        assert.equal(bar.getAttribute('role'), 'scrollbar');
        assert.equal(bar.getAttribute('aria-label'), 'Document position');
        assert.equal(bar.getAttribute('aria-valuemin'), '0');
        assert.equal(bar.getAttribute('aria-valuemax'), '100');
        assert.equal(bar.getAttribute('aria-valuenow'), '25');
        assert.equal(bar.getAttribute('aria-valuetext'), 'Line 25 of 100');
        assert.equal(bar.getAttribute('aria-orientation'), 'vertical');
        assert.equal(bar.getAttribute('aria-controls'), 'content');
        assert.equal(bar.textContent, '');

        bridge.focusA11y(h, JSON.stringify({
            o: 'scrollbar',
            t: 'Code position',
            rg: [0, 100, 25],
            v: 'Line 25 of 100',
            or: 'vertical',
            ct: 'content',
        }));
        const proxy = h.focusProxies[h.focusTurn];
        assert.equal(proxy.getAttribute('role'), 'scrollbar');
        assert.equal(proxy.getAttribute('aria-label'), 'Code position');
        assert.equal(proxy.getAttribute('aria-valuemin'), '0');
        assert.equal(proxy.getAttribute('aria-valuemax'), '100');
        assert.equal(proxy.getAttribute('aria-valuenow'), '25');
        assert.equal(proxy.getAttribute('aria-valuetext'), 'Line 25 of 100');
        assert.equal(proxy.getAttribute('aria-orientation'), 'vertical');
        assert.equal(proxy.getAttribute('aria-controls'), 'content');
        assert.equal(proxy.textContent, '');
    } finally {
        bridge.destroy(h);
    }
});

test('syncA11y and focusA11y write data-testid on mirror nodes and focused text inputs without duplicating on canvas focus proxies', () => {
    const { h } = setup();
    try {
        // Snapshot: plain unmirrored container div (no role) + repeated child rows + unfocused textbox.
        bridge.syncA11y(h, JSON.stringify([
            { k: 'group', g: 'div', p: '#0/pane', r: [0, 0, 320, 200], ti: 'pane-wrap' },
            { k: 'group', g: 'div', p: '#0/pane/r0', r: [0, 0, 320, 32], a: 0, ti: 'row' },
            { k: 'button', p: '#0/pane/r0/btn', r: [8, 4, 80, 24], a: 1, t: 'Open', ti: 'open-btn' },
            { k: 'group', g: 'div', p: '#0/pane/r1', r: [0, 32, 320, 32], a: 0, ti: 'row' },
            { k: 'textbox', o: 'textbox', p: '#0/email', r: [0, 80, 200, 28], t: 'Email', ti: 'email-input' },
        ]));
        const pane = h.a11yNodes.get('div:#0/pane');
        assert.equal(pane.getAttribute('data-testid'), 'pane-wrap');
        assert.equal(pane.getAttribute('role'), null);
        const r0 = h.a11yNodes.get('div:#0/pane/r0');
        const r1 = h.a11yNodes.get('div:#0/pane/r1');
        assert.equal(r0.getAttribute('data-testid'), 'row');
        assert.equal(r1.getAttribute('data-testid'), 'row');
        assert.equal(r0.parentElement, pane);
        assert.equal(h.a11yNodes.get('button:#0/pane/r0/btn').getAttribute('data-testid'), 'open-btn');
        assert.equal(h.a11yNodes.get('div:#0/email').getAttribute('data-testid'), 'email-input');

        // Incremental patch updates and clears data-testid cleanly.
        bridge.syncA11y(h, JSON.stringify({
            p: 1,
            u: [
                { k: 'group', g: 'div', p: '#0/pane', r: [0, 0, 320, 200], ti: 'pane-updated' },
                { k: 'button', p: '#0/pane/r0/btn', r: [8, 4, 80, 24], t: 'Open' },
            ],
        }));
        assert.equal(pane.getAttribute('data-testid'), 'pane-updated');
        assert.equal(h.a11yNodes.get('button:#0/pane/r0/btn').getAttribute('data-testid'), null);

        // Focused single-line <input> carries data-testid while textarea/password do not.
        bridge.sync(h, '#0/email', 'a@b.c', 0, 5, 5, false, true, 'email', '', '', false, '', '', 'email-input');
        bridge.focusA11y(h, JSON.stringify({ o: 'textbox', t: 'Email', ti: 'email-input' }));
        assert.equal(h.input.getAttribute('data-testid'), 'email-input');
        assert.equal(h.textarea.getAttribute('data-testid'), null);
        assert.equal(h.password.getAttribute('data-testid'), null);
        for (const p of h.focusProxies) assert.equal(p.getAttribute('data-testid'), null);

        // Focused <textarea> moves data-testid to textarea and clears <input>.
        bridge.sync(h, '#0/notes', 'hi', 0, 2, 2, false, false, 'text', '', '', false, '', '', 'notes-area');
        bridge.focusA11y(h, JSON.stringify({ o: 'textbox', t: 'Notes', ml: true, ti: 'notes-area' }));
        assert.equal(h.textarea.getAttribute('data-testid'), 'notes-area');
        assert.equal(h.input.getAttribute('data-testid'), null);
        assert.equal(h.password.getAttribute('data-testid'), null);

        // Focused <input type="password"> carries data-testid and clears textarea/input.
        bridge.sync(h, '#0/pw', '', 0, 0, 0, true, true, 'text', '', '', false, '', '', 'pw-field');
        bridge.focusA11y(h, JSON.stringify({ o: 'textbox', t: 'Password', sec: true, ti: 'pw-field' }));
        assert.equal(h.password.getAttribute('data-testid'), 'pw-field');
        assert.equal(h.textarea.getAttribute('data-testid'), null);
        assert.equal(h.input.getAttribute('data-testid'), null);

        // Active-descendant textbox puts fti on activeText and keeps canvas focus proxy free of data-testid.
        bridge.sync(h, '#0/pal', '', 0, 0, 0, false, true, 'text', '', '', false, '', '', 'pal-input');
        bridge.focusA11y(h, JSON.stringify({ o: 'option', t: 'Run', f: 'Command', fti: 'pal-input', ti: 'opt-ignored' }));
        assert.equal(h.textarea.getAttribute('data-testid'), 'pal-input');
        for (const p of h.focusProxies) assert.equal(p.getAttribute('data-testid'), null);

        // Focused non-textbox control (button) clears fields and never sets data-testid on canvas focus proxy.
        bridge.sync(h, '', '', 0, 0, 0, false);
        bridge.focusA11y(h, JSON.stringify({ o: 'button', t: 'Open', ti: 'should-not-duplicate' }));
        assert.equal(h.textarea.getAttribute('data-testid'), null);
        assert.equal(h.input.getAttribute('data-testid'), null);
        assert.equal(h.password.getAttribute('data-testid'), null);
        for (const p of h.focusProxies) assert.equal(p.getAttribute('data-testid'), null);

        // Blur clears everything.
        bridge.focusA11y(h, '');
        assert.equal(h.textarea.getAttribute('data-testid'), null);
        assert.equal(h.input.getAttribute('data-testid'), null);
        assert.equal(h.password.getAttribute('data-testid'), null);
    } finally {
        bridge.destroy(h);
    }
});

test('mount honors custom testIdAttr (normalized to lowercase) and falls back to data-testid on unsafe names', () => {
    const ctx = setup();
    bridge.destroy(ctx.h);
    const hCustom = bridge.mount(ctx.canvas, () => {}, false, false, false, 'data-QA');
    try {
        bridge.syncA11y(hCustom, JSON.stringify([
            { k: 'button', p: '#0/go', r: [0, 0, 80, 24], t: 'Go', ti: 'go-btn' },
        ]));
        const btn = hCustom.a11yNodes.get('button:#0/go');
        assert.equal(btn.getAttribute('data-qa'), 'go-btn');
        assert.equal(btn.getAttribute('data-testid'), null);

        bridge.focusA11y(hCustom, JSON.stringify({ o: 'textbox', t: 'Search', ti: 'search-box' }));
        assert.equal(hCustom.textarea.getAttribute('data-qa'), 'search-box');
        assert.equal(hCustom.textarea.getAttribute('data-testid'), null);
    } finally {
        bridge.destroy(hCustom);
    }

    for (const bad of ['', 'onclick', 'id', 'aria-label', 'data-rune-a11y', 'bad attr']) {
        const hBad = bridge.mount(ctx.canvas, () => {}, false, false, false, bad);
        try {
            assert.equal(hBad.testIdAttr, 'data-testid', `expected fallback for ${JSON.stringify(bad)}`);
            bridge.syncA11y(hBad, JSON.stringify([
                { k: 'group', g: 'div', p: '#0/box', r: [0, 0, 40, 20], ti: 'box' },
            ]));
            assert.equal(hBad.a11yNodes.get('div:#0/box').getAttribute('data-testid'), 'box');
        } finally {
            bridge.destroy(hBad);
        }
    }
});
