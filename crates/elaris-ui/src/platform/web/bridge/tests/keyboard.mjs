import assert from 'node:assert/strict';
import test from 'node:test';
import { bridge, setup, installDom, dispatchKeydown, dispatchBeforeInput } from './fixture.mjs';

test('keydown forwards Backspace at offset 0 with empty selection on textarea', () => {
    const { events, h } = setup();

    // Empty field: caret at 0..0.
    bridge.sync(h, 'field', '', 0, 0, 0, false);
    bridge.activate(h);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Backspace', code: 'Backspace', keyCode: 8 }), true);
    assert.deepEqual(events, [{
        kind: 'key',
        key: 'Backspace',
        code: 'Backspace',
        shift: false,
        ctrl: false,
        alt: false,
        meta: false,
        repeat: false,
    }]);

    // Non-empty field with caret at offset 0: modifiers and repeat pass through.
    events.length = 0;
    bridge.sync(h, 'field', 'hello', 0, 0, 0, false);
    assert.equal(dispatchKeydown(h.textarea, {
        key: 'Backspace',
        code: 'Backspace',
        altKey: true,
        repeat: true,
        keyCode: 8,
    }), true);
    assert.deepEqual(events, [{
        kind: 'key',
        key: 'Backspace',
        code: 'Backspace',
        shift: false,
        ctrl: false,
        alt: true,
        meta: false,
        repeat: true,
    }]);

    bridge.destroy(h);
});

test('keydown leaves Backspace to browser editing past offset 0, with a selection, or while composing', () => {
    const { events, h } = setup();

    // Caret after text: browser deletes via input event.
    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    bridge.activate(h);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Backspace', code: 'Backspace', keyCode: 8 }), false);
    assert.equal(events.length, 0);

    // Non-empty forward selection starting at 0.
    bridge.sync(h, 'field', 'hello', 0, 0, 3, false);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Backspace', code: 'Backspace', keyCode: 8 }), false);
    assert.equal(events.length, 0);

    // Non-empty backward selection ending at 0.
    bridge.sync(h, 'field', 'hello', 0, 3, 0, false);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Backspace', code: 'Backspace', keyCode: 8 }), false);
    assert.equal(events.length, 0);

    // IME composition at offset 0 must not be intercepted.
    bridge.sync(h, 'field', '', 0, 0, 0, false);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Backspace', code: 'Backspace', isComposing: true, keyCode: 8 }), false);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Backspace', code: 'Backspace', keyCode: 229 }), false);
    h.textarea.dispatchEvent({ type: 'compositionstart' });
    assert.equal(dispatchKeydown(h.textarea, { key: 'Backspace', code: 'Backspace', keyCode: 8 }), false);
    assert.equal(events.length, 0);

    bridge.destroy(h);
});

test('beforeinput forwards backward delete at offset 0 when soft keyboard bypasses keydown', () => {
    const { events, h } = setup();

    bridge.sync(h, 'field', 'hello', 0, 0, 0, false);
    bridge.activate(h);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentBackward' }), true);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteWordBackward' }), true);
    assert.deepEqual(events, [
        { kind: 'key', key: 'Backspace', code: 'Backspace', shift: false, ctrl: false, alt: false, meta: false, repeat: false },
        { kind: 'key', key: 'Backspace', code: 'Backspace', shift: false, ctrl: false, alt: true, meta: false, repeat: false },
    ]);

    // Must not intercept forward delete, non-zero caret, selection, or composition.
    events.length = 0;
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentForward' }), false);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentBackward', isComposing: true }), false);
    bridge.sync(h, 'field', 'hello', 0, 1, 1, false);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentBackward' }), false);
    bridge.sync(h, 'field', 'hello', 0, 0, 2, false);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentBackward' }), false);
    bridge.sync(h, 'field', '', 0, 0, 0, false);
    h.textarea.dispatchEvent({ type: 'compositionstart' });
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentBackward' }), false);
    assert.equal(events.length, 0);

    bridge.destroy(h);
});

test('keydown forwards Delete at end of value with empty selection on textarea', () => {
    const { events, h } = setup();

    // Empty field: caret is at both start (0) and end (0).
    bridge.sync(h, 'field', '', 0, 0, 0, false);
    bridge.activate(h);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Delete', code: 'Delete', keyCode: 46 }), true);
    assert.deepEqual(events, [{
        kind: 'key',
        key: 'Delete',
        code: 'Delete',
        shift: false,
        ctrl: false,
        alt: false,
        meta: false,
        repeat: false,
    }]);

    // Non-empty field with caret at the end: modifiers and repeat pass through.
    events.length = 0;
    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    assert.equal(dispatchKeydown(h.textarea, {
        key: 'Delete',
        code: 'Delete',
        altKey: true,
        repeat: true,
        keyCode: 46,
    }), true);
    assert.deepEqual(events, [{
        kind: 'key',
        key: 'Delete',
        code: 'Delete',
        shift: false,
        ctrl: false,
        alt: true,
        meta: false,
        repeat: true,
    }]);

    // CRLF text: raw length is 7 while the LF-normalized textarea mirror has length 5.
    events.length = 0;
    const crlf = 'a\r\nb\r\nc';
    bridge.sync(h, 'field', crlf, 0, crlf.length, crlf.length, false);
    assert.equal(h.textarea.value.length, 5);
    assert.equal(h.textarea.selectionStart, 5);
    assert.equal(h.textarea.selectionEnd, 5);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Delete', code: 'Delete', keyCode: 46 }), true);
    assert.deepEqual(events, [{
        kind: 'key',
        key: 'Delete',
        code: 'Delete',
        shift: false,
        ctrl: false,
        alt: false,
        meta: false,
        repeat: false,
    }]);

    bridge.destroy(h);
});

test('keydown leaves Delete to browser editing before end, with a selection, or while composing', () => {
    const { events, h } = setup();

    // Caret at start or middle: browser deletes via input event.
    bridge.sync(h, 'field', 'hello', 0, 0, 0, false);
    bridge.activate(h);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Delete', code: 'Delete', keyCode: 46 }), false);
    bridge.sync(h, 'field', 'hello', 0, 2, 2, false);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Delete', code: 'Delete', keyCode: 46 }), false);
    assert.equal(events.length, 0);

    // Caret before last character in CRLF text (raw 6 -> DOM 4 < 5).
    const crlf = 'a\r\nb\r\nc';
    bridge.sync(h, 'field', crlf, 0, 6, 6, false);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Delete', code: 'Delete', keyCode: 46 }), false);
    assert.equal(events.length, 0);

    // Non-empty forward selection ending at the end.
    bridge.sync(h, 'field', 'hello', 0, 2, 5, false);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Delete', code: 'Delete', keyCode: 46 }), false);
    assert.equal(events.length, 0);

    // Non-empty backward selection starting at the end.
    bridge.sync(h, 'field', 'hello', 0, 5, 2, false);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Delete', code: 'Delete', keyCode: 46 }), false);
    assert.equal(events.length, 0);

    // IME composition at the end must not be intercepted.
    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Delete', code: 'Delete', isComposing: true, keyCode: 46 }), false);
    assert.equal(dispatchKeydown(h.textarea, { key: 'Delete', code: 'Delete', keyCode: 229 }), false);
    h.textarea.dispatchEvent({ type: 'compositionstart' });
    assert.equal(dispatchKeydown(h.textarea, { key: 'Delete', code: 'Delete', keyCode: 46 }), false);
    assert.equal(events.length, 0);

    bridge.destroy(h);
});

test('beforeinput forwards forward delete at end of value when soft keyboard bypasses keydown', () => {
    const { events, h } = setup();

    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    bridge.activate(h);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentForward' }), true);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteWordForward' }), true);
    assert.deepEqual(events, [
        { kind: 'key', key: 'Delete', code: 'Delete', shift: false, ctrl: false, alt: false, meta: false, repeat: false },
        { kind: 'key', key: 'Delete', code: 'Delete', shift: false, ctrl: false, alt: true, meta: false, repeat: false },
    ]);

    // Empty field and CRLF field at end also forward deleteContentForward.
    events.length = 0;
    bridge.sync(h, 'field', '', 0, 0, 0, false);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentForward' }), true);
    const crlf = 'a\r\nb';
    bridge.sync(h, 'field', crlf, 0, crlf.length, crlf.length, false);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentForward' }), true);
    assert.deepEqual(events, [
        { kind: 'key', key: 'Delete', code: 'Delete', shift: false, ctrl: false, alt: false, meta: false, repeat: false },
        { kind: 'key', key: 'Delete', code: 'Delete', shift: false, ctrl: false, alt: false, meta: false, repeat: false },
    ]);

    // Must not intercept backward delete at end, non-end caret, selection, or composition.
    events.length = 0;
    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentBackward' }), false);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentForward', isComposing: true }), false);
    bridge.sync(h, 'field', 'hello', 0, 4, 4, false);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentForward' }), false);
    bridge.sync(h, 'field', 'hello', 0, 3, 5, false);
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentForward' }), false);
    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    h.textarea.dispatchEvent({ type: 'compositionstart' });
    assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'deleteContentForward' }), false);
    assert.equal(events.length, 0);

    bridge.destroy(h);
});

test('keydown forwards non-browser function keys on focused textarea and password fields', () => {
    const { events, h } = setup();

    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    bridge.activate(h);

    // Every F1–F24 except browser-reserved F5 and F12 is prevented and forwarded.
    for (let n = 1; n <= 24; n++) {
        if (n === 5 || n === 12) continue;
        const name = `F${n}`;
        events.length = 0;
        assert.equal(dispatchKeydown(h.textarea, { key: name, code: name }), true, `${name} should be prevented`);
        assert.deepEqual(events, [{
            kind: 'key',
            key: name,
            code: name,
            shift: false,
            ctrl: false,
            alt: false,
            meta: false,
            repeat: false,
        }]);
    }

    // Shift/Alt modifiers and repeat pass through for non-chord function keys.
    events.length = 0;
    assert.equal(dispatchKeydown(h.textarea, { key: 'F10', code: 'F10', shiftKey: true }), true);
    assert.equal(dispatchKeydown(h.textarea, { key: 'F8', code: 'F8', altKey: true, repeat: true }), true);
    assert.deepEqual(events, [
        { kind: 'key', key: 'F10', code: 'F10', shift: true, ctrl: false, alt: false, meta: false, repeat: false },
        { kind: 'key', key: 'F8', code: 'F8', shift: false, ctrl: false, alt: true, meta: false, repeat: true },
    ]);

    // Focused password fields forward non-browser function keys too.
    events.length = 0;
    bridge.sync(h, 'secret', '', 0, 0, 0, true);
    bridge.activate(h);
    assert.equal(dispatchKeydown(h.password, { key: 'F8', code: 'F8' }), true);
    assert.deepEqual(events, [{
        kind: 'key',
        key: 'F8',
        code: 'F8',
        shift: false,
        ctrl: false,
        alt: false,
        meta: false,
        repeat: false,
    }]);

    bridge.destroy(h);
});

test('keydown leaves browser-reserved function keys, non-function keys, and composing function keys untouched', () => {
    const { events, h } = setup();

    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    bridge.activate(h);

    // Browser-reserved F5 and F12 stay un-prevented and unforwarded on both fields.
    for (const key of ['F5', 'F12']) {
        assert.equal(dispatchKeydown(h.textarea, { key, code: key }), false);
        assert.equal(dispatchKeydown(h.textarea, { key, code: key, shiftKey: true }), false);
    }
    bridge.sync(h, 'secret', '', 0, 0, 0, true);
    bridge.activate(h);
    for (const key of ['F5', 'F12']) {
        assert.equal(dispatchKeydown(h.password, { key, code: key }), false);
    }

    // Out-of-range F-names and regular keys must not be intercepted.
    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    bridge.activate(h);
    for (const key of ['F', 'f8', 'F0', 'F01', 'F25', 'Fn', 'a']) {
        assert.equal(dispatchKeydown(h.textarea, { key, code: key }), false);
    }

    // IME composition owns function keys (e.g. Japanese kana conversion F6–F10).
    assert.equal(dispatchKeydown(h.textarea, { key: 'F8', code: 'F8', isComposing: true }), false);
    assert.equal(dispatchKeydown(h.textarea, { key: 'F8', code: 'F8', keyCode: 229 }), false);
    h.textarea.dispatchEvent({ type: 'compositionstart' });
    assert.equal(dispatchKeydown(h.textarea, { key: 'F8', code: 'F8' }), false);

    assert.equal(events.length, 0);
    bridge.destroy(h);
});

test('keydown leaves media keys untouched until syncMediaKeys(true), then prevents and forwards them', () => {
    const { canvas, events, h } = setup();
    const mediaKeys = ['MediaPlayPause', 'MediaPlay', 'MediaPause', 'MediaTrackNext', 'MediaTrackPrevious', 'MediaStop', 'MediaFastForward', 'MediaRewind'];
    try {
        // Off by default: neither canvas nor focused fields prevent default or forward media keys.
        for (const name of mediaKeys) {
            assert.equal(dispatchKeydown(canvas, { key: name, code: name }), false, `canvas opt-out ${name}`);
        }
        bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
        bridge.activate(h);
        for (const name of mediaKeys) {
            assert.equal(dispatchKeydown(h.textarea, { key: name, code: name }), false, `textarea opt-out ${name}`);
        }
        assert.deepEqual(events, []);

        // Opted in: canvas prevents default and focused textarea/password forward every media key.
        bridge.syncMediaKeys(h, true);
        for (const name of mediaKeys) {
            events.length = 0;
            assert.equal(dispatchKeydown(canvas, { key: name, code: name }), true, `canvas opt-in ${name}`);
            assert.equal(dispatchKeydown(h.textarea, { key: name, code: name }), true, `textarea opt-in ${name}`);
            assert.deepEqual(events, [{
                kind: 'key',
                key: name,
                code: name,
                shift: false,
                ctrl: false,
                alt: false,
                meta: false,
                repeat: false,
            }]);
        }
        events.length = 0;
        bridge.sync(h, 'secret', '', 0, 0, 0, true);
        bridge.activate(h);
        assert.equal(dispatchKeydown(h.password, { key: 'MediaPlayPause', code: 'MediaPlayPause' }), true);
        assert.equal(events.length, 1);
        assert.equal(events[0].key, 'MediaPlayPause');
    } finally {
        bridge.destroy(h);
    }
});

test('keydown forwards BrowserBack and BrowserForward and prevents default only when Rune consumes them', () => {
    const { canvas, events, h } = setup();
    const navKeys = ['BrowserBack', 'BrowserForward'];
    try {
        // Canvas: unhandled leaves browser navigation alone; consumed prevents default.
        for (const name of navKeys) {
            bridge.syncKey(h, false);
            assert.equal(dispatchKeydown(canvas, { key: name, code: name }), false, `canvas unhandled ${name}`);
            bridge.syncKey(h, true);
            assert.equal(dispatchKeydown(canvas, { key: name, code: name }), true, `canvas consumed ${name}`);
        }

        // Focused field: forwards key to Rune; prevents default only when syncKey(h, true) runs synchronously.
        bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
        bridge.activate(h);
        for (const name of navKeys) {
            events.length = 0;
            assert.equal(dispatchKeydown(h.textarea, { key: name, code: name }), false, `textarea unhandled ${name}`);
            assert.equal(events.length, 1);
            assert.equal(events[0].key, name);
        }
    } finally {
        bridge.destroy(h);
    }
});

test('keydown forwards Space, sibling control keys, printable shortcuts, and Cmd/Ctrl+V on stray proxies after text focus ends', () => {
    const { doc, canvas, events, h } = setup();
    try {
        // While a Rune text field is active on textarea, input, or password, Space and ordinary
        // characters stay browser text input and Cmd/Ctrl+V stays un-prevented for paste.
        const activeConfigs = [
            { field: h.textarea, args: ['plain', 'hi', 0, 2, 2, false] },
            { field: h.input, args: ['email', 'hi', 0, 2, 2, false, true, 'email', 'email'] },
            { field: h.password, args: ['secret', '', 0, 0, 0, true] },
        ];
        for (const { field, args } of activeConfigs) {
            events.length = 0;
            bridge.sync(h, ...args);
            bridge.activate(h);
            assert.equal(dispatchKeydown(field, { key: ' ', code: 'Space' }), false);
            assert.equal(dispatchKeydown(field, { key: 'j', code: 'KeyJ' }), false);
            assert.equal(dispatchKeydown(field, { key: 'v', code: 'KeyV', ctrlKey: true }), false);
            assert.equal(events.length, 0);
        }

        // End text focus: h.key becomes '' and h.field resets to h.textarea.
        bridge.sync(h, '', '', 0, 0, 0, false);

        // Simulate DOM focus lingering on each hidden proxy (textarea, semantic input, or password)
        // for a turn after text focus ended, even with residual value/selection.
        for (const field of [h.textarea, h.input, h.password]) {
            events.length = 0;
            field._inert = false;
            field.value = 'stale';
            field.selectionStart = 2;
            field.selectionEnd = 3;
            doc.activeElement = field;

            assert.equal(dispatchKeydown(field, { key: ' ', code: 'Space' }), true);
            assert.equal(doc.activeElement, canvas, 'stray proxy focus must return to canvas after forwarding Space');
            assert.deepEqual(events[0], {
                kind: 'key',
                key: ' ',
                code: 'Space',
                shift: false,
                ctrl: false,
                alt: false,
                meta: false,
                repeat: false,
            });

            // Sibling editing/control keys, printable shortcuts, and Ctrl+V also forward on every proxy.
            events.length = 0;
            doc.activeElement = field;
            for (const [k, code, extra] of [
                ['Enter', 'Enter', {}],
                ['Tab', 'Tab', {}],
                ['Escape', 'Escape', {}],
                ['Backspace', 'Backspace', {}],
                ['Delete', 'Delete', {}],
                ['ArrowDown', 'ArrowDown', {}],
                ['Insert', 'Insert', {}],
                ['j', 'KeyJ', {}],
                ['v', 'KeyV', { ctrlKey: true }],
            ]) {
                assert.equal(dispatchKeydown(field, { key: k, code, ...extra }), true, field.tagName + ' ' + k);
            }
            assert.deepEqual(events.map(e => e.key), ['Enter', 'Tab', 'Escape', 'Backspace', 'Delete', 'ArrowDown', 'Insert', 'j', 'v']);

            // Browser shortcuts stay un-prevented when !h.key (F5/F12 untouched; Ctrl+R forwarded un-prevented).
            events.length = 0;
            assert.equal(dispatchKeydown(field, { key: 'F5', code: 'F5' }), false);
            assert.equal(dispatchKeydown(field, { key: 'F12', code: 'F12' }), false);
            assert.equal(dispatchKeydown(field, { key: 'r', code: 'KeyR', ctrlKey: true }), false);
            assert.deepEqual(events.map(e => e.key), ['r']);
        }
    } finally {
        bridge.destroy(h);
    }
});

test('beforeinput forwards Space, Enter, and Delete/Backspace from stray proxies when text focus has ended', () => {
    const { doc, body, events, h } = setup({ page: true });
    try {
        // Active field: beforeinput insertText ' ' is left to browser editing.
        bridge.sync(h, 'field', 'abc', 0, 1, 1, false);
        bridge.activate(h);
        assert.equal(dispatchBeforeInput(h.textarea, { inputType: 'insertText', data: ' ' }), false);
        assert.equal(events.length, 0);

        // Focus leaves text; simulate stray focus remaining on h.input in page mode.
        bridge.sync(h, '', '', 0, 0, 0, false);
        h.input._inert = false;
        h.input.value = 'abc';
        h.input.selectionStart = 1;
        h.input.selectionEnd = 1;
        doc.activeElement = h.input;

        assert.equal(dispatchBeforeInput(h.input, { inputType: 'insertText', data: ' ' }), true);
        assert.equal(doc.activeElement, body, 'page mode releases stray proxy focus via blur instead of focusing canvas');
        assert.equal(dispatchBeforeInput(h.input, { inputType: 'insertLineBreak' }), true);
        assert.equal(dispatchBeforeInput(h.input, { inputType: 'deleteContentBackward' }), true);
        assert.equal(dispatchBeforeInput(h.input, { inputType: 'deleteContentForward' }), true);
        assert.deepEqual(events.map(e => e.key), [' ', 'Enter', 'Backspace', 'Delete']);
    } finally {
        bridge.destroy(h);
    }
});

test('keydown leaves browser shortcuts un-prevented in focused text inputs unless Rune consumes them', () => {
    const { doc, body } = installDom({ platform: 'Linux x86_64' });
    const canvas = doc.createElement('canvas');
    body.append(canvas);
    const events = [];
    let consumeKeys = new Set();
    let h;
    h = bridge.mount(canvas, msg => {
        const ev = JSON.parse(msg);
        events.push(ev);
        if (ev.kind === 'key') bridge.syncKey(h, consumeKeys.has(ev.key.toLowerCase()));
    }, false, false, false);
    try {
        const activeConfigs = [
            { field: h.textarea, args: ['plain', 'hello', 0, 2, 2, false] },
            { field: h.input, args: ['single', 'hello', 0, 2, 2, false, true, 'search', ''] },
            { field: h.password, args: ['secret', '', 0, 0, 0, true] },
        ];
        const browserChords = [
            { key: 'l', code: 'KeyL', ctrlKey: true },
            { key: 'r', code: 'KeyR', ctrlKey: true },
            { key: 'R', code: 'KeyR', ctrlKey: true, shiftKey: true },
            { key: 'f', code: 'KeyF', ctrlKey: true },
            { key: 'g', code: 'KeyG', ctrlKey: true },
            { key: 'G', code: 'KeyG', ctrlKey: true, shiftKey: true },
            { key: 't', code: 'KeyT', ctrlKey: true },
            { key: 'w', code: 'KeyW', ctrlKey: true },
            { key: 'n', code: 'KeyN', ctrlKey: true },
            { key: '=', code: 'Equal', ctrlKey: true },
            { key: '+', code: 'Equal', ctrlKey: true, shiftKey: true },
            { key: '-', code: 'Minus', ctrlKey: true },
            { key: '0', code: 'Digit0', ctrlKey: true },
            { key: 'i', code: 'KeyI', ctrlKey: true, altKey: true },
            { key: 'j', code: 'KeyJ', ctrlKey: true, altKey: true },
            { key: 'u', code: 'KeyU', ctrlKey: true, altKey: true },
            { key: 'I', code: 'KeyI', ctrlKey: true, shiftKey: true },
            { key: 'J', code: 'KeyJ', ctrlKey: true, shiftKey: true },
            { key: 'C', code: 'KeyC', ctrlKey: true, shiftKey: true },
        ];
        for (const { field, args } of activeConfigs) {
            bridge.sync(h, ...args);
            bridge.activate(h);
            consumeKeys = new Set();
            events.length = 0;
            for (const chord of browserChords) {
                assert.equal(
                    dispatchKeydown(field, chord),
                    false,
                    `${field.tagName} unconsumed browser shortcut ${chord.key} must not call preventDefault`,
                );
            }
            assert.equal(events.length, browserChords.length, 'browser chords still offer app handlers a turn');

            // When an app handler explicitly consumes a browser shortcut (e.g. in-app Cmd/Ctrl+F or zoom),
            // syncKey(h, true) prevents the browser's default action.
            consumeKeys = new Set(['f', 'l', '+', '0']);
            assert.equal(dispatchKeydown(field, { key: 'f', code: 'KeyF', ctrlKey: true }), true);
            assert.equal(dispatchKeydown(field, { key: 'l', code: 'KeyL', ctrlKey: true }), true);
            assert.equal(dispatchKeydown(field, { key: '+', code: 'Equal', ctrlKey: true, shiftKey: true }), true);
            assert.equal(dispatchKeydown(field, { key: '0', code: 'Digit0', ctrlKey: true }), true);
            assert.equal(dispatchKeydown(field, { key: 'r', code: 'KeyR', ctrlKey: true }), false);

            // Text-editing and non-browser chords stay prevented even when consumeKeys is empty.
            consumeKeys = new Set();
            const editingChords = [
                { key: 'a', code: 'KeyA', ctrlKey: true },
                { key: 'c', code: 'KeyC', ctrlKey: true },
                { key: 'x', code: 'KeyX', ctrlKey: true },
                { key: 'z', code: 'KeyZ', ctrlKey: true },
                { key: 'Z', code: 'KeyZ', ctrlKey: true, shiftKey: true },
                { key: 'y', code: 'KeyY', ctrlKey: true },
                { key: 'b', code: 'KeyB', ctrlKey: true },
                { key: 'i', code: 'KeyI', ctrlKey: true },
                { key: 'u', code: 'KeyU', ctrlKey: true },
                { key: 'k', code: 'KeyK', ctrlKey: true },
                { key: 'w', code: 'KeyW', ctrlKey: true, altKey: true },
                { key: 'ArrowLeft', code: 'ArrowLeft', ctrlKey: true },
                { key: 'Enter', code: 'Enter', ctrlKey: true },
            ];
            for (const chord of editingChords) {
                assert.equal(
                    dispatchKeydown(field, chord),
                    true,
                    `${field.tagName} editing/app chord ${chord.key} must stay prevented`,
                );
            }
            // Cmd/Ctrl+V stays un-prevented in focused fields so the browser fires paste.
            events.length = 0;
            assert.equal(dispatchKeydown(field, { key: 'v', code: 'KeyV', ctrlKey: true }), false);
            assert.equal(events.length, 0);
        }
    } finally {
        bridge.destroy(h);
    }
});

test('keydown handles macOS DevTools, PWA window shortcuts, and canvas synchronous copy cleanly', () => {
    // macOS DevTools chords (including Option-transformed glyphs) vs non-DevTools chords.
    const mac = setup({ platform: 'MacIntel' });
    try {
        bridge.sync(mac.h, 'field', 'hello', 0, 5, 5, false);
        bridge.activate(mac.h);
        assert.equal(dispatchKeydown(mac.h.textarea, { key: 'l', code: 'KeyL', metaKey: true }), false);
        assert.equal(dispatchKeydown(mac.h.textarea, { key: 'f', code: 'KeyF', metaKey: true }), false);
        assert.equal(dispatchKeydown(mac.h.textarea, { key: 'C', code: 'KeyC', metaKey: true, shiftKey: true }), false);
        assert.equal(dispatchKeydown(mac.h.textarea, { key: 'c', code: 'KeyC', metaKey: true, altKey: true }), false);
        assert.equal(dispatchKeydown(mac.h.textarea, { key: 'Dead', code: 'KeyI', metaKey: true, altKey: true }), false);
        assert.equal(dispatchKeydown(mac.h.textarea, { key: '∆', code: 'KeyJ', metaKey: true, altKey: true }), false);
        assert.equal(dispatchKeydown(mac.h.textarea, { key: 'ç', code: 'KeyC', metaKey: true, altKey: true }), false);
        // Plain Cmd+C in a focused field stays prevented for Rune text copy.
        assert.equal(dispatchKeydown(mac.h.textarea, { key: 'c', code: 'KeyC', metaKey: true }), true);
        // Cmd+Shift+I is not macOS DevTools; Cmd+Option+G (Dvorak physical KeyU) is not View Source.
        assert.equal(dispatchKeydown(mac.h.textarea, { key: 'I', code: 'KeyI', metaKey: true, shiftKey: true }), true);
        assert.equal(dispatchKeydown(mac.h.textarea, { key: 'g', code: 'KeyU', metaKey: true, altKey: true }), true);

        // Installed app window (PWA): Cmd/Ctrl+T/W/N belong to the app even inside a text field,
        // while Cmd/Ctrl+L/R/F still pass through to the browser unless consumed.
        const origNav = globalThis.navigator;
        Object.defineProperty(globalThis, 'navigator', {
            value: { platform: 'MacIntel', standalone: true },
            configurable: true,
        });
        try {
            assert.equal(dispatchKeydown(mac.h.textarea, { key: 't', code: 'KeyT', metaKey: true }), true);
            assert.equal(dispatchKeydown(mac.h.textarea, { key: 'w', code: 'KeyW', metaKey: true }), true);
            assert.equal(dispatchKeydown(mac.h.textarea, { key: 'n', code: 'KeyN', metaKey: true }), true);
            assert.equal(dispatchKeydown(mac.h.textarea, { key: 'r', code: 'KeyR', metaKey: true }), false);
            assert.equal(dispatchKeydown(mac.h.textarea, { key: 'f', code: 'KeyF', metaKey: true }), false);
        } finally {
            Object.defineProperty(globalThis, 'navigator', { value: origNav, configurable: true });
        }

        // Unfocused canvas: browser shortcuts stay un-prevented until syncKey(h, true), and plain
        // Cmd+C with read-only El::selectable copyText stays un-prevented so document copy fires.
        bridge.sync(mac.h, '', '', 0, 0, 0, false);
        assert.equal(dispatchKeydown(mac.canvas, { key: 'f', code: 'KeyF', metaKey: true }), false);
        bridge.syncKey(mac.h, true);
        assert.equal(dispatchKeydown(mac.canvas, { key: 'f', code: 'KeyF', metaKey: true }), true);
        // syncKey resets after each keydown so it never leaks to the next key.
        assert.equal(dispatchKeydown(mac.canvas, { key: 'r', code: 'KeyR', metaKey: true }), false);

        bridge.syncCopy(mac.h, 'selected text');
        bridge.syncKey(mac.h, true);
        assert.equal(dispatchKeydown(mac.canvas, { key: 'c', code: 'KeyC', metaKey: true }), false);
        bridge.syncCopy(mac.h, '');
        bridge.syncKey(mac.h, true);
        assert.equal(dispatchKeydown(mac.canvas, { key: 'c', code: 'KeyC', metaKey: true }), true);
    } finally {
        bridge.destroy(mac.h);
    }
});

test('syncMods forwards CapsLock, NumLock, ScrollLock, AltGraph, and Hyper from getModifierState', () => {
    const { h, win, canvas, events } = setup();
    try {
        const active = new Set(['CapsLock', 'AltGraph', 'Hyper']);
        win.dispatchEvent({
            type: 'keydown',
            target: canvas,
            key: 'AltGraph',
            shiftKey: false,
            ctrlKey: false,
            altKey: false,
            metaKey: false,
            getModifierState: name => active.has(name),
        });
        const mods = events.filter(e => e.kind === 'mods');
        assert.equal(mods.length, 1);
        assert.deepEqual(mods[0], {
            kind: 'mods',
            shift: false, ctrl: false, alt: false, meta: false,
            capsLock: true, numLock: false, scrollLock: false, altGraph: true, hyper: true,
        });

        active.delete('AltGraph');
        active.delete('Hyper');
        active.add('NumLock');
        active.add('ScrollLock');
        win.dispatchEvent({
            type: 'keyup',
            target: canvas,
            key: 'AltGraph',
            shiftKey: false,
            ctrlKey: false,
            altKey: false,
            metaKey: false,
            getModifierState: name => active.has(name),
        });
        const next = events.filter(e => e.kind === 'mods');
        assert.equal(next.length, 2);
        assert.deepEqual(next[1], {
            kind: 'mods',
            shift: false, ctrl: false, alt: false, meta: false,
            capsLock: true, numLock: true, scrollLock: true, altGraph: false, hyper: false,
        });
    } finally {
        bridge.destroy(h);
    }
});
