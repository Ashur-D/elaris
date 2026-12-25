import assert from 'node:assert/strict';
import test from 'node:test';
import { bridge, setup } from './fixture.mjs';

test('syncA11y writes aria-pressed, aria-checked, and aria-selected cleanly across updates', () => {
    const { h } = setup();

    bridge.syncA11y(h, JSON.stringify([
        { k: 'button', p: 'wrap', r: [0, 0, 80, 24], t: 'Wrap', pr: 'false' },
        { k: 'button', p: 'mixed', r: [0, 28, 80, 24], t: 'Bold', pr: 'mixed' },
        { k: 'button', p: 'check', r: [0, 56, 80, 24], t: 'All', o: 'checkbox', c: 'mixed' },
        { k: 'button', p: 'sw', r: [0, 84, 80, 24], t: 'Switch', o: 'switch', c: 'true' },
        { k: 'button', p: 'tab', r: [0, 112, 80, 24], t: 'Files', o: 'tab', se: true },
    ]));

    const wrap = h.a11yNodes.get('button:wrap');
    assert.equal(wrap.getAttribute('role'), null);
    assert.equal(wrap.getAttribute('aria-pressed'), 'false');
    assert.equal(wrap.getAttribute('aria-checked'), null);
    assert.equal(wrap.getAttribute('aria-selected'), null);

    const mixed = h.a11yNodes.get('button:mixed');
    assert.equal(mixed.getAttribute('aria-pressed'), 'mixed');
    assert.equal(mixed.getAttribute('aria-checked'), null);

    const check = h.a11yNodes.get('button:check');
    assert.equal(check.getAttribute('role'), 'checkbox');
    assert.equal(check.getAttribute('aria-checked'), 'mixed');
    assert.equal(check.getAttribute('aria-pressed'), null);

    const sw = h.a11yNodes.get('button:sw');
    assert.equal(sw.getAttribute('role'), 'switch');
    assert.equal(sw.getAttribute('aria-checked'), 'true');
    assert.equal(sw.getAttribute('aria-pressed'), null);

    const tab = h.a11yNodes.get('button:tab');
    assert.equal(tab.getAttribute('role'), 'tab');
    assert.equal(tab.getAttribute('aria-selected'), 'true');
    assert.equal(tab.getAttribute('aria-checked'), null);
    assert.equal(tab.getAttribute('aria-pressed'), null);

    // Flip toggle button to pressed=true, then clear pressed, and switch checkbox to toggle button.
    bridge.syncA11y(h, JSON.stringify([
        { k: 'button', p: 'wrap', r: [0, 0, 80, 24], t: 'Wrap', pr: 'true' },
        { k: 'button', p: 'mixed', r: [0, 28, 80, 24], t: 'Bold' },
        { k: 'button', p: 'check', r: [0, 56, 80, 24], t: 'All', pr: 'false' },
    ]));
    assert.equal(wrap.getAttribute('aria-pressed'), 'true');
    assert.equal(mixed.getAttribute('aria-pressed'), null);
    assert.equal(check.getAttribute('role'), null);
    assert.equal(check.getAttribute('aria-checked'), null);
    assert.equal(check.getAttribute('aria-pressed'), 'false');

    bridge.destroy(h);
});

test('syncA11y sets aria-description on inline link anchors while preserving text and href', () => {
    const { h } = setup();

    bridge.syncA11y(h, JSON.stringify([
        {
            k: 'text',
            p: 'root/p',
            r: [0, 0, 240, 20],
            u: [
                { t: 'Open ' },
                { t: 'Local app', h: 'http://localhost:8123/', p: 'root/p', i: 0, d: 'This address opens on your device.' },
                { t: ' or ' },
                { t: 'notes', h: '/notes', p: 'root/p', i: 1, d: 'Local notes' },
                { t: ' or ' },
                { t: 'plain', h: 'https://example.com/', p: 'root/p', i: 2 },
            ],
        },
    ]));

    const p = h.a11yNodes.get('p:root/p');
    const anchors = p.children.filter(c => c.tagName === 'A');
    assert.equal(anchors.length, 3);

    assert.equal(anchors[0].textContent, 'Local app');
    assert.equal(anchors[0].href, 'http://localhost:8123/');
    assert.equal(anchors[0].target, '_blank');
    assert.equal(anchors[0].getAttribute('aria-description'), 'This address opens on your device.');
    assert.equal(anchors[0].getAttribute('title'), null);

    assert.equal(anchors[1].textContent, 'notes');
    assert.equal(anchors[1].href, '/notes');
    assert.equal(anchors[1].target, undefined);
    assert.equal(anchors[1].getAttribute('aria-description'), 'Local notes');

    assert.equal(anchors[2].textContent, 'plain');
    assert.equal(anchors[2].href, 'https://example.com/');
    assert.equal(anchors[2].getAttribute('aria-description'), null);

    // Updating or clearing a run description rebuilds the anchor attributes cleanly.
    bridge.syncA11y(h, JSON.stringify([
        {
            k: 'text',
            p: 'root/p',
            r: [0, 0, 240, 20],
            u: [
                { t: 'Local app', h: 'http://localhost:8123/', p: 'root/p', i: 0 },
            ],
        },
    ]));
    const updated = p.children.filter(c => c.tagName === 'A');
    assert.equal(updated.length, 1);
    assert.equal(updated[0].textContent, 'Local app');
    assert.equal(updated[0].href, 'http://localhost:8123/');
    assert.equal(updated[0].getAttribute('aria-description'), null);

    bridge.destroy(h);
});

test('syncA11y mirrors combobox name in aria-label and selected value in textContent across updates', () => {
    const { h } = setup();

    bridge.syncA11y(h, JSON.stringify([
        { k: 'button', p: 'preset', r: [0, 0, 140, 28], t: 'Message content preset', o: 'combobox', x: false, v: 'Balanced' },
    ]));
    const el = h.a11yNodes.get('button:preset');
    assert.equal(el.getAttribute('role'), 'combobox');
    assert.equal(el.getAttribute('aria-label'), 'Message content preset');
    assert.equal(el.getAttribute('aria-expanded'), 'false');
    assert.equal(el.textContent, 'Balanced');

    // Updating the selected value updates textContent while preserving the label.
    bridge.syncA11y(h, JSON.stringify([
        { k: 'button', p: 'preset', r: [0, 0, 140, 28], t: 'Message content preset', o: 'combobox', x: false, v: 'Everything' },
    ]));
    assert.equal(el.getAttribute('aria-label'), 'Message content preset');
    assert.equal(el.textContent, 'Everything');

    // Clearing the value empties textContent without turning the label into the value.
    bridge.syncA11y(h, JSON.stringify([
        { k: 'button', p: 'preset', r: [0, 0, 140, 28], t: 'Message content preset', o: 'combobox', x: false },
    ]));
    assert.equal(el.getAttribute('aria-label'), 'Message content preset');
    assert.equal(el.textContent, '');

    // Changing back to a plain button clears aria-label and restores label textContent.
    bridge.syncA11y(h, JSON.stringify([
        { k: 'button', p: 'preset', r: [0, 0, 140, 28], t: 'Apply' },
    ]));
    assert.equal(el.getAttribute('role'), null);
    assert.equal(el.getAttribute('aria-label'), null);
    assert.equal(el.textContent, 'Apply');

    bridge.destroy(h);
});

test('syncA11y preserves status/alert roles and aria-live, keeps node identity, and skips unchanged writes', () => {
    const { h } = setup();

    bridge.syncA11y(h, JSON.stringify([
        { k: 'text', p: '#0/save-status', r: [0, 0, 120, 20], t: 'Changes saved', o: 'status', lv: 'polite' },
        { k: 'text', p: '#0/err', r: [0, 24, 120, 20], t: 'Failed', o: 'alert', lv: 'assertive' },
        { k: 'text', p: '#0/muted', r: [0, 48, 120, 20], t: 'Muted', o: 'alert', lv: 'off' },
        { k: 'text', p: '#0/live-only', r: [0, 72, 120, 20], t: 'Hint', lv: 'assertive' },
        { k: 'group', g: 'div', p: '#0/toast', r: [0, 96, 200, 40], t: 'Notice', o: 'status', lv: 'polite' },
        { k: 'text', p: '#0/toast/body', r: [0, 100, 180, 20], t: '3 files written', a: 4 },
    ]));

    const statusEl = h.a11yNodes.get('p:#0/save-status');
    assert.equal(statusEl.getAttribute('role'), 'status');
    assert.equal(statusEl.getAttribute('aria-live'), 'polite');
    assert.equal(statusEl.textContent, 'Changes saved');

    const alertEl = h.a11yNodes.get('p:#0/err');
    assert.equal(alertEl.getAttribute('role'), 'alert');
    assert.equal(alertEl.getAttribute('aria-live'), 'assertive');
    assert.equal(alertEl.textContent, 'Failed');

    const mutedEl = h.a11yNodes.get('p:#0/muted');
    assert.equal(mutedEl.getAttribute('role'), 'alert');
    assert.equal(mutedEl.getAttribute('aria-live'), 'off');

    const liveOnlyEl = h.a11yNodes.get('p:#0/live-only');
    assert.equal(liveOnlyEl.getAttribute('role'), null);
    assert.equal(liveOnlyEl.getAttribute('aria-live'), 'assertive');

    const toastEl = h.a11yNodes.get('div:#0/toast');
    assert.equal(toastEl.getAttribute('role'), 'status');
    assert.equal(toastEl.getAttribute('aria-live'), 'polite');
    assert.equal(toastEl.getAttribute('aria-label'), 'Notice');
    assert.equal(toastEl.children.length, 1);
    assert.equal(toastEl.children[0].textContent, '3 files written');

    // Spy on textContent writes and replaceChildren calls to prove unchanged repaints do not rewrite.
    let textWrites = 0;
    let replaceCalls = 0;
    let currentText = statusEl.textContent;
    Object.defineProperty(statusEl, 'textContent', {
        get() { return currentText; },
        set(v) { textWrites += 1; currentText = v; },
        configurable: true,
    });
    const origReplace = statusEl.replaceChildren.bind(statusEl);
    statusEl.replaceChildren = (...args) => { replaceCalls += 1; return origReplace(...args); };

    // Repaint with unchanged status text (only another node changed): no rewrite.
    bridge.syncA11y(h, JSON.stringify([
        { k: 'text', p: '#0/save-status', r: [0, 0, 120, 20], t: 'Changes saved', o: 'status', lv: 'polite' },
        { k: 'text', p: '#0/err', r: [0, 24, 120, 20], t: 'Retry failed', o: 'alert', lv: 'assertive' },
    ]));
    assert.equal(h.a11yNodes.get('p:#0/save-status'), statusEl);
    assert.equal(textWrites, 0, 'unchanged status text must not be rewritten on repaint');
    assert.equal(replaceCalls, 0, 'unchanged status node must not call replaceChildren on repaint');
    assert.equal(h.a11yNodes.get('p:#0/err'), alertEl);
    assert.equal(alertEl.textContent, 'Retry failed');

    // Update status text: same DOM node, single textContent write.
    bridge.syncA11y(h, JSON.stringify([
        { k: 'text', p: '#0/save-status', r: [0, 0, 120, 20], t: 'All changes saved', o: 'status', lv: 'polite' },
    ]));
    assert.equal(h.a11yNodes.get('p:#0/save-status'), statusEl, 'status updates must keep the same DOM node');
    assert.equal(statusEl.textContent, 'All changes saved');
    assert.equal(textWrites, 1);
    assert.equal(replaceCalls, 0, 'plain text status update writes textContent directly without extra replaceChildren');

    // Dropping role and live removes the attributes cleanly.
    bridge.syncA11y(h, JSON.stringify([
        { k: 'text', p: '#0/save-status', r: [0, 0, 120, 20], t: 'All changes saved' },
    ]));
    assert.equal(h.a11yNodes.get('p:#0/save-status'), statusEl);
    assert.equal(statusEl.getAttribute('role'), null);
    assert.equal(statusEl.getAttribute('aria-live'), null);

    bridge.destroy(h);
});

test('syncA11y mirrors radiogroup container with child radios and determinate/indeterminate progressbar', () => {
    const { h } = setup();

    bridge.syncA11y(h, JSON.stringify([
        { k: 'group', g: 'div', p: '#0/theme', r: [0, 0, 200, 60], o: 'radiogroup', t: 'Theme' },
        { k: 'button', p: '#0/theme/r0', r: [0, 0, 100, 24], o: 'radio', t: 'Light', c: 'true', a: 0 },
        { k: 'button', p: '#0/theme/r1', r: [0, 28, 100, 24], o: 'radio', t: 'Dark', c: 'false', a: 0 },
        { k: 'progressbar', p: '#0/usage', r: [0, 68, 240, 24], o: 'progressbar', t: '5 hours plan usage', rg: [0, 1, 0.42], vt: '42%' },
        { k: 'progressbar', p: '#0/loading', r: [0, 100, 240, 24], o: 'progressbar', t: 'Syncing' },
    ]));

    const group = h.a11yNodes.get('div:#0/theme');
    assert.equal(group.getAttribute('role'), 'radiogroup');
    assert.equal(group.getAttribute('aria-label'), 'Theme');
    assert.equal(group.children.length, 2);
    assert.equal(group.children[0].getAttribute('role'), 'radio');
    assert.equal(group.children[0].getAttribute('aria-checked'), 'true');
    assert.equal(group.children[1].getAttribute('role'), 'radio');
    assert.equal(group.children[1].getAttribute('aria-checked'), 'false');

    const usage = h.a11yNodes.get('div:#0/usage');
    assert.equal(usage.getAttribute('role'), 'progressbar');
    assert.equal(usage.getAttribute('aria-label'), '5 hours plan usage');
    assert.equal(usage.getAttribute('aria-valuemin'), '0');
    assert.equal(usage.getAttribute('aria-valuemax'), '1');
    assert.equal(usage.getAttribute('aria-valuenow'), '0.42');
    assert.equal(usage.getAttribute('aria-valuetext'), '42%');
    assert.equal(usage.textContent, undefined);

    const loading = h.a11yNodes.get('div:#0/loading');
    assert.equal(loading.getAttribute('role'), 'progressbar');
    assert.equal(loading.getAttribute('aria-label'), 'Syncing');
    assert.equal(loading.getAttribute('aria-valuemin'), null);
    assert.equal(loading.getAttribute('aria-valuemax'), null);
    assert.equal(loading.getAttribute('aria-valuenow'), null);
    assert.equal(loading.getAttribute('aria-valuetext'), null);

    // Update progressbar value in-place, then switch it to indeterminate.
    bridge.syncA11y(h, JSON.stringify([
        { k: 'progressbar', p: '#0/usage', r: [0, 68, 240, 24], o: 'progressbar', t: '5 hours plan usage', rg: [0, 1, 0.75], vt: '75%' },
    ]));
    assert.equal(h.a11yNodes.get('div:#0/usage'), usage);
    assert.equal(usage.getAttribute('aria-valuenow'), '0.75');
    assert.equal(usage.getAttribute('aria-valuetext'), '75%');

    bridge.syncA11y(h, JSON.stringify([
        { k: 'progressbar', p: '#0/usage', r: [0, 68, 240, 24], o: 'progressbar', t: '5 hours plan usage' },
    ]));
    assert.equal(h.a11yNodes.get('div:#0/usage'), usage);
    assert.equal(usage.getAttribute('aria-valuemin'), null);
    assert.equal(usage.getAttribute('aria-valuemax'), null);
    assert.equal(usage.getAttribute('aria-valuenow'), null);
    assert.equal(usage.getAttribute('aria-valuetext'), null);

    bridge.destroy(h);
});

function snapshotDom(node) {
    const attrs = [...node._attrs.entries()].sort((a, b) => a[0].localeCompare(b[0]));
    return {
        tag: node.tagName,
        attrs,
        cssText: node.style.cssText,
        transform: node.style.transform ?? '',
        text: node.children.length === 0 ? (node.textContent ?? '') : '',
        children: node.children.map(snapshotDom),
    };
}

function parseCssPx(css, prop) {
    const m = new RegExp('(?:^|;)' + prop + ':(-?\\d+(?:\\.\\d+)?)px').exec(css);
    return m ? Number(m[1]) : 0;
}

function parseTranslate3d(tr) {
    if (!tr) return [0, 0];
    const m = /translate3d\((-?\d+(?:\.\d+)?)px,\s*(-?\d+(?:\.\d+)?)px/.exec(tr);
    return m ? [Number(m[1]), Number(m[2])] : [0, 0];
}

function collectScreenBounds(node, origin = [0, 0], out = []) {
    const [tx, ty] = parseTranslate3d(node.style.transform);
    const x = Math.round((origin[0] + parseCssPx(node.style.cssText, 'left') + tx) * 10) / 10;
    const y = Math.round((origin[1] + parseCssPx(node.style.cssText, 'top') + ty) * 10) / 10;
    const w = parseCssPx(node.style.cssText, 'width');
    const h = parseCssPx(node.style.cssText, 'height');
    if (node.getAttribute('data-rune-scroll-content') === null) {
        out.push({ tag: node.tagName, text: node.children.length === 0 ? (node.textContent ?? '') : '', rect: [x, y, w, h] });
    }
    for (const child of node.children) {
        if (child.tagName === '#TEXT' || child.tagName === 'STYLE') continue;
        collectScreenBounds(child, [x, y], out);
    }
    return out;
}

function makePatcher() {
    let sent = new Map();
    let orders = new Map();
    const TAGS = { heading: null, button: 'button', link: 'a', image: 'div', progressbar: 'div', text: 'p', scroll_x: 'div' };
    const keyOf = item => {
        const tag = item.k === 'group' ? (item.g || 'div') : item.k === 'heading' ? `h${item.l || 2}` : (TAGS[item.k] ?? 'p');
        return `${tag}:${item.p}`;
    };
    const r1 = v => { const r = Math.round(v * 10) / 10; return r === 0 ? 0 : r; };
    return items => {
        const keys = items.map(keyOf);
        const nextSent = new Map();
        const nextOrders = new Map();
        for (let i = 0; i < items.length; i++) {
            const item = items[i];
            const key = keys[i];
            const parentKey = item.a === undefined ? '' : keys[item.a];
            const origin = item.a === undefined ? [0, 0] : items[item.a].r;
            const rel = { ...item, r: [r1(item.r[0] - origin[0]), r1(item.r[1] - origin[1]), item.r[2], item.r[3]] };
            delete rel.a;
            nextSent.set(key, JSON.stringify(rel));
            if (!nextOrders.has(parentKey)) nextOrders.set(parentKey, []);
            nextOrders.get(parentKey).push(key);
        }
        const d = [...sent.keys()].filter(k => !nextSent.has(k));
        const u = [];
        for (const [k, raw] of nextSent) {
            if (sent.get(k) !== raw) u.push(JSON.parse(raw));
        }
        const o = {};
        for (const [pk, list] of nextOrders) {
            const prev = orders.get(pk);
            if (!prev || prev.length !== list.length || prev.some((v, idx) => v !== list[idx])) o[pk] = list;
        }
        sent = nextSent;
        orders = nextOrders;
        if (!d.length && !u.length && !Object.keys(o).length) return null;
        const patch = { p: 1 };
        if (d.length) patch.d = d;
        if (u.length) patch.u = u;
        if (Object.keys(o).length) patch.o = o;
        return patch;
    };
}

test('syncA11y incremental patches match full rebuild across virtual shifts, reparenting, tag changes, and sticky headers without mutating staying siblings', () => {
    const { h } = setup();
    const diff = makePatcher();

    const compareWithFull = items => {
        const patch = diff(items);
        if (patch) bridge.syncA11y(h, JSON.stringify(patch));
        const fresh = setup();
        bridge.syncA11y(fresh.h, JSON.stringify(items));
        assert.deepEqual(snapshotDom(h.a11y), snapshotDom(fresh.h.a11y));
        assert.deepEqual(collectScreenBounds(h.a11y), collectScreenBounds(fresh.h.a11y));
        bridge.destroy(fresh.h);
        return patch;
    };

    // Step 1: initial virtual scroll pane with sticky header + 4 rows.
    compareWithFull([
        { k: 'group', g: 'div', p: '#0/pane', r: [0, 20, 300, 200], sc: [0, 0] },
        { k: 'heading', l: 2, p: '#0/pane/sticky', r: [0, 20, 300, 28], t: 'Section', a: 0 },
        { k: 'text', p: '#0/pane/r0', r: [0, 48, 300, 32], t: 'Row 0', a: 0 },
        { k: 'text', p: '#0/pane/r1', r: [0, 80, 300, 32], t: 'Row 1', a: 0 },
        { k: 'text', p: '#0/pane/r2', r: [0, 112, 300, 32], t: 'Row 2', a: 0 },
        { k: 'text', p: '#0/pane/r3', r: [0, 144, 300, 32], t: 'Row 3', a: 0 },
    ]);

    // Spy on staying sibling r1 and r2 to prove zero mutations during scroll + virtual window shift.
    const r1 = h.a11yNodes.get('p:#0/pane/r1');
    const r2 = h.a11yNodes.get('p:#0/pane/r2');
    let r1Writes = 0;
    let r2Writes = 0;
    let r1Css = r1.style.cssText;
    let r2Css = r2.style.cssText;
    Object.defineProperty(r1.style, 'cssText', { get() { return r1Css; }, set(v) { r1Writes++; r1Css = v; }, configurable: true });
    Object.defineProperty(r2.style, 'cssText', { get() { return r2Css; }, set(v) { r2Writes++; r2Css = v; }, configurable: true });

    // Step 2: scroll down 64px, cull r0, mount r4, counter-shift sticky header by +64px.
    const scrollPatch = compareWithFull([
        { k: 'group', g: 'div', p: '#0/pane', r: [0, 20, 300, 200], sc: [0, 64] },
        { k: 'heading', l: 2, p: '#0/pane/sticky', r: [0, 84, 300, 28], t: 'Section', a: 0 },
        { k: 'text', p: '#0/pane/r1', r: [0, 80, 300, 32], t: 'Row 1', a: 0 },
        { k: 'text', p: '#0/pane/r2', r: [0, 112, 300, 32], t: 'Row 2', a: 0 },
        { k: 'text', p: '#0/pane/r3', r: [0, 144, 300, 32], t: 'Row 3', a: 0 },
        { k: 'text', p: '#0/pane/r4', r: [0, 176, 300, 32], t: 'Row 4', a: 0 },
    ]);
    assert.deepEqual(scrollPatch.d, ['p:#0/pane/r0']);
    assert.equal(r1Writes, 0, 'staying row r1 must not rewrite cssText on scroll');
    assert.equal(r2Writes, 0, 'staying row r2 must not rewrite cssText on scroll');
    assert.equal(h.a11yNodes.get('div:#0/pane')._scrollContent.style.transform, 'translate3d(0px,-64px,0)');

    // Check transformed screen bounds: sticky stays at y=20, r1 is at 80-64=16.
    const bounds = collectScreenBounds(h.a11y);
    assert.deepEqual(bounds.find(b => b.text === 'Section').rect, [0, 20, 300, 28]);
    assert.deepEqual(bounds.find(b => b.text === 'Row 1').rect, [0, 16, 300, 32]);

    // Step 3: reparent r2 out of pane into a new group, change sticky heading h2 -> h3,
    // and change r3 from text to button at the same path.
    compareWithFull([
        { k: 'group', g: 'section', p: '#0/box', r: [10, 0, 280, 100], t: 'Pinned' },
        { k: 'text', p: '#0/pane/r2', r: [14, 24, 260, 32], t: 'Row 2', a: 0 },
        { k: 'group', g: 'div', p: '#0/pane', r: [0, 20, 300, 200], sc: [0, 64] },
        { k: 'heading', l: 3, p: '#0/pane/sticky', r: [0, 84, 300, 28], t: 'Section', a: 2 },
        { k: 'text', p: '#0/pane/r1', r: [0, 80, 300, 32], t: 'Row 1', a: 2 },
        { k: 'button', p: '#0/pane/r3', r: [0, 144, 300, 32], t: 'Row 3 Action', a: 2 },
        { k: 'text', p: '#0/pane/r4', r: [0, 176, 300, 32], t: 'Row 4', a: 2 },
    ]);
    assert.equal(r1Writes, 0, 'staying row r1 still unmutated when sibling reparents/morphs');

    // Step 4: delete #0/box while reparenting r2 back to root, and toggle pane scroll wrapper off.
    compareWithFull([
        { k: 'text', p: '#0/pane/r2', r: [0, 0, 260, 32], t: 'Row 2' },
        { k: 'group', g: 'div', p: '#0/pane', r: [0, 20, 300, 200] },
        { k: 'text', p: '#0/pane/r1', r: [0, 80, 300, 32], t: 'Row 1', a: 1 },
        { k: 'button', p: '#0/pane/r3', r: [0, 144, 300, 32], t: 'Row 3 Action', a: 1 },
    ]);
    assert.equal(h.a11yNodes.get('div:#0/pane')._scrollContent, null);

    // Step 5: toggle pane scroll wrapper back on and reorder children.
    compareWithFull([
        { k: 'group', g: 'div', p: '#0/pane', r: [0, 20, 300, 200], sc: [12, 30] },
        { k: 'button', p: '#0/pane/r3', r: [0, 144, 300, 32], t: 'Row 3 Action', a: 0 },
        { k: 'text', p: '#0/pane/r1', r: [0, 80, 300, 32], t: 'Row 1', a: 0 },
    ]);

    // Step 6: 60 deterministic randomized transitions exercising virtual shifts, sticky headers,
    // reparenting (including out of deleted parents), tag morphing, and scroll wrapper toggles.
    let rng = 0x12345678;
    const next = () => { rng = (Math.imul(rng, 1664525) + 1013904223) >>> 0; return rng; };
    for (let step = 0; step < 60; step++) {
        const items = [];
        const hasBox = (next() % 2) === 0;
        let boxIdx;
        if (hasBox) {
            boxIdx = items.length;
            items.push({ k: 'group', g: (next() % 2) ? 'section' : 'div', p: '#0/box', r: [10, 10, 280, 60], t: 'Box' });
        }
        const paneIdx = items.length;
        const paneScroll = (next() % 4) !== 0;
        const sy = (next() % 30) * 16;
        const pane = { k: 'group', g: 'div', p: '#0/pane', r: [0, 80, 320, 240] };
        if (paneScroll) pane.sc = [(next() % 3) * 8, sy];
        items.push(pane);
        if ((next() % 3) !== 0) {
            items.push({ k: 'heading', l: 1 + (next() % 3), p: '#0/pane/sticky', r: [0, 80 + (paneScroll ? sy : 0), 300, 24], t: `H${step % 3}`, a: paneIdx });
        }
        const start = next() % 6;
        const len = next() % 6;
        const rows = Array.from({ length: len }, (_, k) => start + k);
        if (rows.length >= 2 && (next() % 2)) {
            const a = next() % rows.length;
            const b = next() % rows.length;
            [rows[a], rows[b]] = [rows[b], rows[a]];
        }
        for (const r of rows) {
            items.push({ k: 'text', p: `#0/pane/r${r}`, r: [8, 120 + r * 32, 300, 28], t: `R${r}-${(next() % 3) === 0 ? step : 0}`, a: paneIdx });
        }
        const morphParent = (next() % 3 === 0 && boxIdx !== undefined) ? boxIdx : (next() % 2 === 0 ? paneIdx : undefined);
        const mode = next() % 4;
        const morph = mode === 0
            ? { k: 'button', p: '#0/morph', r: [12, 90, 100, 24], o: 'combobox', t: 'Preset', x: (next() % 2) === 0, v: `V${next() % 3}` }
            : mode === 1
                ? { k: 'text', p: '#0/morph', r: [12, 90, 100, 24], o: 'status', lv: 'polite', t: `S${step % 2}` }
                : mode === 2
                    ? { k: 'progressbar', p: '#0/morph', r: [12, 90, 100, 24], o: 'progressbar', t: 'Load', rg: [0, 1, 0.5], vt: '50%' }
                    : { k: 'image', p: '#0/morph', r: [12, 90, 100, 24], t: 'Icon' };
        if (morphParent !== undefined) morph.a = morphParent;
        items.push(morph);
        compareWithFull(items);
    }

    bridge.destroy(h);
});

test('consumer demand triggers flush the mirror and timer helpers pass attempt and cancel cleanly', () => {
    const { win, canvas, events, h } = setup();

    // focusin inside h.a11y flushes immediately.
    h.a11y.dispatchEvent({ type: 'focusin' });
    assert.deepEqual(events.pop(), { kind: 'a11y_flush' });

    // beforeprint flushes immediately.
    win.dispatchEvent({ type: 'beforeprint' });
    assert.deepEqual(events.pop(), { kind: 'a11y_flush' });

    // Ctrl+F / Cmd+F flushes immediately.
    win.dispatchEvent({ type: 'keydown', key: 'f', ctrlKey: true, metaKey: false, altKey: false, target: canvas });
    assert.deepEqual(events.pop(), { kind: 'a11y_flush' });
    win.dispatchEvent({ type: 'keydown', key: 'F', ctrlKey: false, metaKey: true, altKey: false, target: canvas });
    assert.deepEqual(events.pop(), { kind: 'a11y_flush' });

    // Right-click armMenu flushes synchronously before secondary_browser.
    events.length = 0;
    win.dispatchEvent({ type: 'pointerup', button: 2, pointerType: 'mouse', target: canvas, clientX: 10, clientY: 10, shiftKey: false });
    assert.deepEqual(events.filter(e => e.kind !== 'mods'), [{ kind: 'a11y_flush' }, { kind: 'secondary_browser' }]);
    win.dispatchEvent({ type: 'pointerdown', button: 0, pointerType: 'mouse', target: canvas });

    // scheduleA11y / scheduleA11yIdle / cancelA11y carry attempt and cancel cleanly.
    const timers = [];
    const origSetTimeout = globalThis.setTimeout;
    const origClearTimeout = globalThis.clearTimeout;
    const origRic = globalThis.requestIdleCallback;
    const origCic = globalThis.cancelIdleCallback;
    let nextId = 1;
    const active = new Map();
    globalThis.setTimeout = (fn, ms) => { const id = nextId++; active.set(id, { fn, ms }); timers.push({ kind: 'timeout', id, ms }); return id; };
    globalThis.clearTimeout = id => { active.delete(id); };
    globalThis.requestIdleCallback = (fn, opts) => { const id = nextId++; active.set(id, { fn, opts }); timers.push({ kind: 'idle', id, opts }); return id; };
    globalThis.cancelIdleCallback = id => { active.delete(id); };
    try {
        events.length = 0;
        bridge.scheduleA11y(h, 4, 150);
        assert.equal(timers.at(-1).kind, 'timeout');
        assert.equal(timers.at(-1).ms, 150);
        const settleId = timers.at(-1).id;
        active.get(settleId).fn();
        assert.deepEqual(events.pop(), { kind: 'a11y_settle', attempt: 4 });

        bridge.scheduleA11yIdle(h, 5, 100);
        assert.equal(timers.at(-1).kind, 'idle');
        assert.deepEqual(timers.at(-1).opts, { timeout: 100 });
        const idleId = timers.at(-1).id;
        bridge.cancelA11y(h);
        assert.equal(active.has(idleId), false, 'cancelA11y cancels pending requestIdleCallback');

        timers.length = 0;
        bridge.scheduleA11yIdle(h, 6, 100);
        const backstop6 = timers.find(t => t.kind === 'timeout');
        const idleId2 = timers.at(-1).id;
        active.get(idleId2).fn();
        assert.deepEqual(events.pop(), { kind: 'a11y_idle', attempt: 6 });
        assert.equal(active.has(backstop6.id), false, 'firing requestIdleCallback clears its setTimeout backstop');

        // Stalled requestIdleCallback (e.g. idle WebGL2 frame with no next rAF): the bounded
        // setTimeout backstop fires a11y_idle once and cancels the stalled idle callback.
        timers.length = 0;
        bridge.scheduleA11yIdle(h, 7, 100);
        const backstop = timers.find(t => t.kind === 'timeout');
        const stalledIdle = timers.find(t => t.kind === 'idle');
        assert.ok(backstop && stalledIdle, 'scheduleA11yIdle arms both requestIdleCallback and setTimeout backstop');
        assert.ok(backstop.ms <= 16, `backstop fires within one 60 Hz frame, got ${backstop.ms}ms`);
        active.get(backstop.id).fn();
        assert.deepEqual(events.pop(), { kind: 'a11y_idle', attempt: 7 });
        assert.equal(active.has(stalledIdle.id), false, 'backstop cancels stalled requestIdleCallback');

        // cancelA11y cancels both requestIdleCallback and its setTimeout backstop.
        timers.length = 0;
        bridge.scheduleA11yIdle(h, 8, 100);
        const b8 = timers.find(t => t.kind === 'timeout');
        const i8 = timers.find(t => t.kind === 'idle');
        bridge.cancelA11y(h);
        assert.equal(active.has(b8.id), false, 'cancelA11y clears backstop timer');
        assert.equal(active.has(i8.id), false, 'cancelA11y clears requestIdleCallback');
    } finally {
        globalThis.setTimeout = origSetTimeout;
        globalThis.clearTimeout = origClearTimeout;
        globalThis.requestIdleCallback = origRic;
        globalThis.cancelIdleCallback = origCic;
    }

    bridge.destroy(h);
});

test('syncA11y mirrors ordered lists as <ol> with start attribute and preserves native list markers on <ol>/<li> while keeping <ul> list-style:none', () => {
    const { h } = setup();
    try {
        bridge.syncA11y(h, JSON.stringify([
            { k: 'group', g: 'ol', p: '#0/ord1', r: [0, 0, 200, 40] },
            { k: 'group', g: 'li', p: '#0/ord1/i0', r: [0, 0, 200, 20], a: 0 },
            { k: 'text', p: '#0/ord1/i0/b0', r: [20, 0, 180, 20], t: 'First', a: 1 },
            { k: 'group', g: 'ol', p: '#0/ord3', r: [0, 50, 200, 40], st: 3 },
            { k: 'group', g: 'li', p: '#0/ord3/i0', r: [0, 50, 200, 20], a: 3 },
            { k: 'text', p: '#0/ord3/i0/b0', r: [20, 50, 180, 20], t: 'Third', a: 4 },
            { k: 'group', g: 'ul', p: '#0/bul', r: [0, 100, 200, 40] },
            { k: 'group', g: 'li', p: '#0/bul/i0', r: [0, 100, 200, 20], a: 6 },
            { k: 'text', p: '#0/bul/i0/b0', r: [20, 100, 180, 20], t: 'Bullet', a: 7 },
        ]));

        const [ol1, ol3, ul] = h.a11y.children;
        assert.equal(ol1.tagName, 'OL');
        assert.equal(ol1.getAttribute('start'), null, 'default start=1 omits start attribute');
        assert.equal(ol1.children[0].tagName, 'LI');
        assert.ok(!ol1.style.cssText.includes('list-style:none'), '<ol> keeps native decimal marker semantics');
        assert.ok(!ol1.children[0].style.cssText.includes('list-style:none'), '<li> inherits list-style from parent list');

        assert.equal(ol3.tagName, 'OL');
        assert.equal(ol3.getAttribute('start'), '3', 'ordered list starting at 3 sets start="3"');
        assert.equal(ol3.children[0].tagName, 'LI');

        assert.equal(ul.tagName, 'UL');
        assert.equal(ul.getAttribute('start'), null);
        assert.ok(ul.style.cssText.includes('list-style:none'), '<ul> keeps list-style:none');

        // Patch start from 3 -> 5 -> cleared (default 1).
        bridge.syncA11y(h, JSON.stringify({ p: 1, u: [{ k: 'group', g: 'ol', p: '#0/ord3', r: [0, 50, 200, 40], st: 5 }] }));
        assert.equal(ol3.getAttribute('start'), '5');
        bridge.syncA11y(h, JSON.stringify({ p: 1, u: [{ k: 'group', g: 'ol', p: '#0/ord3', r: [0, 50, 200, 40] }] }));
        assert.equal(ol3.getAttribute('start'), null);
    } finally {
        bridge.destroy(h);
    }
});

test('syncA11y renders custom accessibility actions as non-tabbable buttons that dispatch a11y_custom', () => {
    const { h, events: sent } = setup({ page: true });
    try {
        const items = [
            { k: 'group', g: 'article', p: '0/row-1', r: [0, 0, 240, 40], t: 'Row one' },
            { k: 'button', p: '0/row-1', r: [0, 0, 1, 1], t: 'Open', a: 0, ca: 'open' },
            { k: 'button', p: '0/row-1', r: [0, 0, 1, 1], t: 'More', a: 0, ca: 'more' },
        ];
        bridge.syncA11y(h, JSON.stringify(items));

        const article = h.a11yByPath.get('0/row-1');
        assert.ok(article, 'row article stays registered in a11yByPath');
        assert.equal(article.tagName, 'ARTICLE');
        const buttons = article.children.filter(c => c.tagName === 'BUTTON');
        assert.equal(buttons.length, 2);
        assert.equal(buttons[0].textContent, 'Open');
        assert.equal(buttons[0].tabIndex, -1, 'custom actions must never become Tab stops even in document mode');
        assert.equal(buttons[0].getAttribute('data-rune-a11y-action'), 'open');
        assert.equal(buttons[1].textContent, 'More');
        assert.equal(buttons[1].tabIndex, -1);
        assert.equal(buttons[1].getAttribute('data-rune-a11y-action'), 'more');

        sent.length = 0;
        let prevented = false;
        buttons[1].dispatchEvent({ type: 'click', preventDefault() { prevented = true; } });
        assert.ok(prevented);
        assert.deepEqual(sent, [{ kind: 'a11y_custom', path: '0/row-1', id: 'more' }]);

        // Incremental patch removes one action without touching the other.
        bridge.syncA11y(h, JSON.stringify({
            p: 1,
            d: ['button:0/row-1\x1fmore'],
            o: { 'article:0/row-1': ['button:0/row-1\x1fopen'] },
        }));
        assert.equal(article.children.filter(c => c.tagName === 'BUTTON').length, 1);
        assert.equal(h.a11yByPath.get('0/row-1'), article);
    } finally {
        bridge.destroy(h);
    }
});

test('syncA11y applies, patches, and clears CSS text-transform from item.f without affecting plain 6-element fonts', () => {
    const { h } = setup();
    try {
        bridge.syncA11y(h, JSON.stringify([
            { k: 'text', p: '#0/plain', r: [0, 0, 120, 20], s: 14, t: 'Hello', f: ['sans', 400, 18, 0, false, 'start'] },
            { k: 'text', p: '#0/upper', r: [0, 24, 120, 20], s: 14, t: 'Straße', f: ['sans', 500, 18, 0, false, 'start', 'uppercase'] },
            { k: 'heading', p: '#0/lower', r: [0, 48, 120, 24], s: 18, l: 2, t: 'TITLE', f: ['sans', 600, 22, 0, false, 'start', 'lowercase'] },
            { k: 'text', p: '#0/bad', r: [0, 76, 120, 20], s: 14, t: 'Safe', f: ['sans', 400, 18, 0, false, 'start', 'uppercase;color:red'] },
        ]));
        const plain = h.a11yNodes.get('p:#0/plain');
        const upper = h.a11yNodes.get('p:#0/upper');
        const lower = h.a11yNodes.get('h2:#0/lower');
        const bad = h.a11yNodes.get('p:#0/bad');
        assert.ok(!plain.style.cssText.includes('text-transform:'), `plain text must not emit text-transform: ${plain.style.cssText}`);
        assert.match(upper.style.cssText, /text-transform:uppercase;/);
        assert.equal(upper.textContent, 'Straße');
        assert.match(lower.style.cssText, /text-transform:lowercase;/);
        assert.ok(!bad.style.cssText.includes('text-transform:'), `invalid text-transform must be ignored: ${bad.style.cssText}`);
        assert.ok(!bad.style.cssText.includes('color:red'));

        // Patch uppercase -> lowercase -> cleared (6-element font array).
        bridge.syncA11y(h, JSON.stringify({
            p: 1,
            u: [
                { k: 'text', p: '#0/upper', r: [0, 24, 120, 20], s: 14, t: 'Straße', f: ['sans', 500, 18, 0, false, 'start', 'lowercase'] },
                { k: 'heading', p: '#0/lower', r: [0, 48, 120, 24], s: 18, l: 2, t: 'TITLE', f: ['sans', 600, 22, 0, false, 'start'] },
            ],
        }));
        assert.match(upper.style.cssText, /text-transform:lowercase;/);
        assert.ok(!lower.style.cssText.includes('text-transform:'), `clearing text-transform must remove it: ${lower.style.cssText}`);
    } finally {
        bridge.destroy(h);
    }
});

test('syncA11y renders positioned_text runs as absolutely positioned spans and links with exact textContent and caret selection', () => {
    const { h, events } = setup();
    let baseAndExtent = null;
    const prevGetSelection = globalThis.getSelection;
    globalThis.getSelection = () => ({
        anchorNode: baseAndExtent?.[0] ?? null,
        setBaseAndExtent(an, ao, fn, fo) { baseAndExtent = [an, ao, fn, fo]; },
        removeAllRanges() { baseAndExtent = null; },
    });
    try {
        bridge.syncA11y(h, JSON.stringify([
            {
                k: 'text',
                p: '#0/pdf',
                r: [20, 30, 600, 400],
                s: 14,
                f: ['sans', 400, 17.5, 0, false, 'start'],
                e: true,
                u: [
                    { t: 'Header line\n', r: [10, 20, 88, 14] },
                    { t: 'See ', r: [10, 50, 32, 14] },
                    { t: 'docs', h: 'https://example.com/docs', p: '#0/pdf', i: 0, d: 'Open docs', r: [42, 50, 32, 14] },
                    { t: ' now', r: [74, 50, 32, 14] },
                ],
            },
        ]));
        const p = h.a11yByPath.get('#0/pdf');
        assert.ok(p, 'positioned_text mirror element exists');
        assert.equal(p.tagName, 'P');
        assert.equal(p.children.length, 4);
        assert.equal(p.children[0].tagName, 'SPAN');
        assert.equal(p.children[0].textContent, 'Header line\n');
        assert.match(p.children[0].style.cssText, /position:absolute;left:10px;top:20px;width:88px;height:14px;/);
        assert.equal(p.children[2].tagName, 'A');
        assert.equal(p.children[2].textContent, 'docs');
        assert.equal(p.children[2].getAttribute('aria-description'), 'Open docs');
        assert.match(p.children[2].style.cssText, /position:absolute;left:42px;top:50px;width:32px;height:14px;/);
        assert.equal(
            p.children.map(c => c.textContent).join(''),
            'Header line\nSee docs now',
        );
        // Attach synthetic DOM text nodes on each child (matching real browser textContent) so
        // syncMirrorSelection walks positioned spans & links identically to browsers.
        p.childNodes = p.children;
        for (const child of p.children) {
            child.childNodes = [{ nodeType: 3, nodeValue: child.textContent }];
        }
        bridge.focusA11y(h, JSON.stringify({
            o: 'group',
            t: 'Doc',
            ro: true,
            sel: { ap: '#0/pdf', a: 12, fp: '#0/pdf', f: 20 },
        }));
        assert.deepEqual(baseAndExtent, [
            p.children[0].childNodes[0], 12,
            p.children[2].childNodes[0], 4,
        ]);
        assert.equal(events.length, 0);
    } finally {
        globalThis.getSelection = prevGetSelection;
        bridge.destroy(h);
    }
});
