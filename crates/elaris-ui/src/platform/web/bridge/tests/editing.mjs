import assert from 'node:assert/strict';
import test from 'node:test';
import { bridge, setup, insertAtCaret, dispatchKeydown } from './fixture.mjs';

test('sync reclaims DOM focus and selection from canvas after a one-frame blur', async () => {
    const { doc, canvas, events, h } = setup();
    await Promise.resolve();
    assert.equal(doc.activeElement, canvas);

    // Focus field at end of "hello" via click.
    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    bridge.activate(h);
    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.selectionStart, 5);
    assert.equal(h.textarea.selectionEnd, 5);

    // Frame blurs all fields (e.g. pressing an El::window_drag() element).
    bridge.sync(h, '', '', 0, 0, 0, false);
    assert.equal(doc.activeElement, canvas);
    assert.equal(h.textarea.value, '');

    // Next frame restores Rune focus to the field without activate() (sync_input(false)).
    // Simulate a browser collapsing the textarea selection when it takes focus.
    h.textarea.onFocus = () => {
        h.textarea.selectionStart = 0;
        h.textarea.selectionEnd = 0;
        h.textarea.selectionDirection = 'none';
    };
    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    h.textarea.onFocus = null;

    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.selectionStart, 5);
    assert.equal(h.textarea.selectionEnd, 5);
    assert.equal(h.textarea.selectionDirection, 'forward');

    // Text inserted via IME / browser text services lands at the end, not index 0.
    insertAtCaret(h.textarea, '!');
    assert.equal(events.length, 1);
    assert.deepEqual(events[0], {
        kind: 'edit',
        key: 'field',
        base: 0,
        expected: 'hello',
        start: 5,
        end: 5,
        text: '!',
        anchor: 6,
        focus: 6,
    });
    bridge.destroy(h);
});

test('activate restores saved selection when sync is skipped after Chrome collapsed it to 0', () => {
    const { doc, canvas, events, h } = setup();
    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    bridge.activate(h);
    assert.equal(doc.activeElement, h.textarea);

    // DOM focus moved back to canvas and Chrome collapsed the unfocused textarea's selection to 0.
    canvas.focus();
    h.textarea.selectionStart = 0;
    h.textarea.selectionEnd = 0;
    h.textarea.selectionDirection = 'none';

    // User clicks back at the exact same caret: mirror did not change, so sync() is skipped
    // and only activate() runs.
    bridge.activate(h);
    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.selectionStart, 5);
    assert.equal(h.textarea.selectionEnd, 5);
    assert.equal(h.textarea.selectionDirection, 'forward');

    insertAtCaret(h.textarea, ' world');
    assert.equal(events.length, 1);
    assert.equal(events[0].start, 5);
    assert.equal(events[0].end, 5);
    assert.equal(events[0].text, ' world');
    bridge.destroy(h);
});

test('activate restores backward non-collapsed selection without echoing a selection event', () => {
    const { doc, canvas, events, h } = setup();
    bridge.sync(h, 'field', 'hello', 0, 5, 1, false);
    bridge.activate(h);
    assert.equal(events.length, 0);

    canvas.focus();
    h.textarea.selectionStart = 0;
    h.textarea.selectionEnd = 0;
    h.textarea.selectionDirection = 'forward';

    bridge.activate(h);
    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.selectionStart, 1);
    assert.equal(h.textarea.selectionEnd, 5);
    assert.equal(h.textarea.selectionDirection, 'backward');
    assert.equal(events.length, 0, 'reselect must not echo a spurious selection event');
    bridge.destroy(h);
});

test('sync sets inputMode text before reclaiming focus from canvas on coarse pointers', async () => {
    const { doc, canvas, h } = setup({ coarse: true });
    await Promise.resolve();
    assert.equal(doc.activeElement, canvas);
    assert.equal(h.textarea.inputMode, 'none');

    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.inputMode, 'text');
    assert.equal(h.textarea.selectionStart, 5);

    bridge.activate(h);
    assert.equal(h.textarea.inputMode, 'text');
    bridge.destroy(h);
});

test('sync does not steal focus from outside elements, and activate still restores selection', () => {
    const { doc, body, h } = setup({ embedded: true });
    const outside = doc.createElement('button');
    body.append(outside);
    outside.focus();

    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    assert.equal(doc.activeElement, outside);

    h.textarea.selectionStart = 0;
    h.textarea.selectionEnd = 0;
    bridge.activate(h);
    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.selectionStart, 5);
    assert.equal(h.textarea.selectionEnd, 5);
    bridge.destroy(h);
});

test('activate leaves selection alone during IME composition', () => {
    const { doc, canvas, h } = setup();
    bridge.sync(h, 'field', 'hello', 0, 5, 5, false);
    bridge.activate(h);

    h.textarea.dispatchEvent({ type: 'compositionstart' });
    h.textarea.value = 'helloni';
    h.textarea.setSelectionRange(5, 7, 'forward');

    canvas.focus();
    bridge.activate(h);
    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.selectionStart, 5);
    assert.equal(h.textarea.selectionEnd, 7);
    bridge.destroy(h);
});

test('sync reclaims focus from canvas for secure fields without touching textarea selection', async () => {
    const { doc, canvas, h } = setup();
    await Promise.resolve();
    assert.equal(doc.activeElement, canvas);

    bridge.sync(h, 'secret', '', 0, 0, 0, true);
    assert.equal(doc.activeElement, h.password);
    assert.equal(h.textarea.value, '');
    bridge.destroy(h);
});

test('standalone launch focuses the synced field whether sync runs before or after mount microtask', async () => {
    const first = setup();
    bridge.sync(first.h, 'field', 'hello', 0, 5, 5, false);
    await Promise.resolve();
    assert.equal(first.doc.activeElement, first.h.textarea);
    assert.equal(first.h.textarea.selectionStart, 5);
    assert.equal(first.h.textarea.selectionEnd, 5);
    bridge.destroy(first.h);

    const second = setup();
    await Promise.resolve();
    assert.equal(second.doc.activeElement, second.canvas);
    bridge.sync(second.h, 'field', 'hello', 0, 5, 5, false);
    assert.equal(second.doc.activeElement, second.h.textarea);
    assert.equal(second.h.textarea.selectionStart, 5);
    assert.equal(second.h.textarea.selectionEnd, 5);
    bridge.destroy(second.h);
});

test('mount keeps both hidden editing proxies inert until a field is focused', async () => {
    for (const opts of [{}, { embedded: true }, { page: true }]) {
        const { h } = setup(opts);
        assert.equal(h.textarea.inert, true);
        assert.equal(h.password.inert, true);
        await Promise.resolve();
        assert.equal(h.textarea.inert, true);
        assert.equal(h.password.inert, true);
        bridge.destroy(h);
    }
});

test('sync exposes only the active editing proxy and returns both to inert on blur', async () => {
    const { doc, canvas, h } = setup();
    await Promise.resolve();
    assert.equal(doc.activeElement, canvas);
    assert.equal(h.textarea.inert, true);
    assert.equal(h.password.inert, true);

    // Focusing a plain text field clears inert on textarea only before focusing it.
    bridge.sync(h, 'plain', 'hello', 0, 5, 5, false);
    assert.equal(h.textarea.inert, false);
    assert.equal(h.password.inert, true);
    assert.equal(doc.activeElement, h.textarea);

    // Switching directly from plain text to password focuses password before making textarea inert.
    const textareaBlurTargets = [];
    h.textarea.addEventListener('blur', () => textareaBlurTargets.push(doc.activeElement));
    const passwordBlurTargets = [];
    h.password.addEventListener('blur', () => passwordBlurTargets.push(doc.activeElement));

    bridge.sync(h, 'secret', '', 0, 0, 0, true);
    assert.deepEqual(textareaBlurTargets, [h.password], 'focus must move to password before textarea becomes inert');
    assert.equal(doc.activeElement, h.password);
    assert.equal(h.textarea.inert, true);
    assert.equal(h.password.inert, false);

    // Switching directly from password back to plain text focuses textarea before making password inert.
    bridge.sync(h, 'plain', 'hello', 0, 5, 5, false);
    assert.deepEqual(passwordBlurTargets, [h.textarea], 'focus must move to textarea before password becomes inert');
    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.inert, false);
    assert.equal(h.password.inert, true);

    // Blurring returns focus to the canvas before making both proxies inert.
    bridge.sync(h, '', '', 0, 0, 0, false);
    assert.deepEqual(textareaBlurTargets, [h.password, canvas], 'focus must return to canvas before textarea becomes inert');
    assert.equal(doc.activeElement, canvas);
    assert.equal(h.textarea.inert, true);
    assert.equal(h.password.inert, true);

    // Blurring from a password field also returns focus to the canvas before making both inert.
    bridge.sync(h, 'secret', '', 0, 0, 0, true);
    assert.equal(doc.activeElement, h.password);
    assert.equal(h.textarea.inert, true);
    assert.equal(h.password.inert, false);
    bridge.sync(h, '', '', 0, 0, 0, false);
    assert.deepEqual(passwordBlurTargets, [h.textarea, canvas], 'focus must return to canvas before password becomes inert');
    assert.equal(doc.activeElement, canvas);
    assert.equal(h.textarea.inert, true);
    assert.equal(h.password.inert, true);

    bridge.destroy(h);
});

test('password input uses current-password autocomplete and classifies keystrokes vs autofill', () => {
    const { events, h } = setup();
    assert.equal(h.password.autocomplete, 'current-password');

    bridge.sync(h, 'secret', '', 0, 0, 0, true);
    bridge.activate(h);

    // Single-grapheme keystrokes (ASCII, accented, combining mark, ZWJ emoji) go as 'secure'.
    for (const ch of ['a', 'é', 'e\u0301', '👨‍👩‍👧‍👦']) {
        events.length = 0;
        h.password.value = ch;
        h.password.dispatchEvent({ type: 'input', inputType: 'insertText', data: ch });
        assert.equal(h.password.value, '', 'password input must be emptied after every event');
        assert.deepEqual(events, [{ kind: 'secure', key: 'secret', text: ch }]);
    }

    // Empty typing sends nothing.
    events.length = 0;
    h.password.value = '';
    h.password.dispatchEvent({ type: 'input', inputType: 'insertText', data: '' });
    assert.equal(events.length, 0);

    // Missing inputType (plain Event) is a fill, including an empty clear.
    events.length = 0;
    h.password.value = 'filled-pw-123';
    h.password.dispatchEvent({ type: 'input' });
    assert.equal(h.password.value, '');
    assert.deepEqual(events, [{ kind: 'secure_replace', key: 'secret', text: 'filled-pw-123' }]);

    events.length = 0;
    h.password.value = '';
    h.password.dispatchEvent({ type: 'input' });
    assert.deepEqual(events, [{ kind: 'secure_replace', key: 'secret', text: '' }]);

    // insertReplacementText is always a fill.
    events.length = 0;
    h.password.value = 'replacement-pw';
    h.password.dispatchEvent({ type: 'input', inputType: 'insertReplacementText', data: 'replacement-pw' });
    assert.equal(h.password.value, '');
    assert.deepEqual(events, [{ kind: 'secure_replace', key: 'secret', text: 'replacement-pw' }]);

    // Multi-grapheme insertText (via data or via value when data is null) is a fill.
    events.length = 0;
    h.password.value = 'multi-char';
    h.password.dispatchEvent({ type: 'input', inputType: 'insertText', data: 'multi-char' });
    assert.equal(h.password.value, '');
    assert.deepEqual(events, [{ kind: 'secure_replace', key: 'secret', text: 'multi-char' }]);

    events.length = 0;
    h.password.value = 'from-value';
    h.password.dispatchEvent({ type: 'input', inputType: 'insertText', data: null });
    assert.equal(h.password.value, '');
    assert.deepEqual(events, [{ kind: 'secure_replace', key: 'secret', text: 'from-value' }]);

    // An element matching :autofill or :-webkit-autofill is a fill even for 1 char.
    for (const sel of [':autofill', ':-webkit-autofill']) {
        events.length = 0;
        h.password.matches = s => s === sel;
        h.password.value = 'x';
        h.password.dispatchEvent({ type: 'input', inputType: 'insertText', data: 'x' });
        assert.equal(h.password.value, '');
        assert.deepEqual(events, [{ kind: 'secure_replace', key: 'secret', text: 'x' }]);
    }
    delete h.password.matches;

    // Nothing is sent while no Rune field has focus, and the DOM input is still emptied.
    events.length = 0;
    bridge.sync(h, '', '', 0, 0, 0, false);
    h.password.value = 'leaked';
    h.password.dispatchEvent({ type: 'input' });
    assert.equal(h.password.value, '');
    assert.equal(events.length, 0);

    bridge.destroy(h);
});

test('secureKind falls back to typing when Intl.Segmenter is unavailable', () => {
    const fakeInput = { value: '👨‍👩‍👧‍👦', matches: () => false };
    assert.equal(bridge.secureKind({ inputType: 'insertText', data: '👨‍👩‍👧‍👦' }, fakeInput, null), 'secure');
    assert.equal(bridge.secureKind({ inputType: 'insertText', data: 'ab' }, fakeInput, null), 'secure');
    assert.equal(bridge.secureKind({ inputType: 'insertReplacementText', data: 'ab' }, fakeInput, null), 'secure_replace');
    assert.equal(bridge.secureKind({}, fakeInput, null), 'secure_replace');
    assert.equal(
        bridge.secureKind({ inputType: 'insertText', data: 'x' }, { value: 'x', matches: s => s === ':autofill' }, null),
        'secure_replace',
    );
});

test('page mode mouse release focusing a field via sync + activate focuses textarea and restores selection', () => {
    const { doc, body, events, h } = setup({ page: true });
    assert.equal(doc.activeElement, body);

    // PrimaryDown on a button in page mode calls activate() with no focused field; it leaves
    // document.activeElement on the page (not the canvas).
    bridge.activate(h);
    assert.equal(doc.activeElement, body);

    // Without activate() (sync_input(false)), sync() updates value/selection but leaves textarea
    // unfocused because activeElement is not canvas.
    bridge.sync(h, 'editor', 'Recalled text', 0, 13, 13, false);
    assert.equal(doc.activeElement, body);
    assert.equal(h.textarea.inert, false);
    assert.equal(h.textarea.value, 'Recalled text');

    // Simulate Chrome collapsing an unfocused textarea's selection to 0 when focus moves to it.
    h.textarea.onFocus = () => {
        h.textarea.selectionStart = 0;
        h.textarea.selectionEnd = 0;
        h.textarea.selectionDirection = 'none';
    };
    bridge.activate(h);
    h.textarea.onFocus = null;

    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.inputMode, 'text');
    assert.equal(h.textarea.selectionStart, 13);
    assert.equal(h.textarea.selectionEnd, 13);
    assert.equal(h.textarea.selectionDirection, 'forward');

    insertAtCaret(h.textarea, '!');
    assert.equal(events.length, 1);
    assert.deepEqual(events[0], {
        kind: 'edit',
        key: 'editor',
        base: 0,
        expected: 'Recalled text',
        start: 13,
        end: 13,
        text: '!',
        anchor: 14,
        focus: 14,
    });

    // Blur back to body and focus a secure field on release.
    bridge.sync(h, '', '', 0, 0, 0, false);
    body.focus();
    bridge.sync(h, 'secret', '', 0, 0, 0, true);
    assert.equal(doc.activeElement, body);
    bridge.activate(h);
    assert.equal(doc.activeElement, h.password);
    assert.equal(h.password.inert, false);
    assert.equal(h.password.inputMode, 'text');
    bridge.destroy(h);
});

test('coarse pointer release focusing a field via sync + activate has inputMode text at focus time', async () => {
    const { doc, canvas, h } = setup({ coarse: true });
    await Promise.resolve();
    assert.equal(doc.activeElement, canvas);

    // Blur resets inputMode to none on coarse pointers.
    bridge.sync(h, '', '', 0, 0, 0, false);
    assert.equal(h.textarea.inputMode, 'none');

    // sync() sets inputMode text before focusing so iOS Safari opens the virtual keyboard at focus time.
    bridge.sync(h, 'editor', 'Recalled text', 0, 13, 13, false);
    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.inputMode, 'text');

    bridge.activate(h);
    assert.equal(doc.activeElement, h.textarea);
    assert.equal(h.textarea.inputMode, 'text');
    assert.equal(h.textarea.selectionStart, 13);
    assert.equal(h.textarea.selectionEnd, 13);
    bridge.destroy(h);
});

test('coarse-pointer focus sites set inputMode=text and inert=false before focus() on plain and password inputs, and reset when unfocused', async () => {
    const captureFocus = (h, log) => {
        const opacityOf = el => el.style.cssText.match(/opacity:([^;]+)/)?.[1] ?? '';
        for (const [name, el] of [['textarea', h.textarea], ['password', h.password]]) {
            const orig = el.focus.bind(el);
            el.focus = opts => {
                log.push({
                    field: name,
                    inputMode: el.inputMode,
                    inert: el.inert,
                    opacity: opacityOf(el),
                });
                return orig(opts);
            };
        }
    };

    // Site 1: mount startup microtask with an initially focused plain field, then password field.
    for (const [secure, expectedField] of [[false, 'textarea'], [true, 'password']]) {
        const { doc, h } = setup({ coarse: true });
        const log = [];
        try {
            captureFocus(h, log);
            assert.equal(h.textarea.inputMode, 'none');
            assert.equal(h.password.inputMode, 'none');
            assert.equal(h.textarea.inert, true);
            assert.equal(h.password.inert, true);
            // Simulate an autofocused field synced before mount's microtask runs (activeElement is still body).
            bridge.sync(h, 'auto', secure ? '' : 'hi', 0, secure ? 0 : 2, secure ? 0 : 2, secure);
            assert.equal(log.length, 0, 'body activeElement waits for mount microtask');
            await Promise.resolve();
            assert.deepEqual(log, [{ field: expectedField, inputMode: 'text', inert: false, opacity: '0' }]);
            assert.equal(doc.activeElement, secure ? h.password : h.textarea);
        } finally {
            bridge.destroy(h);
        }
    }

    // Site 2: sync() when activeElement === canvas (tap path on iOS Safari), for plain & password fields,
    // plus Site 3: activate(), and reset when no editable field is focused (!key).
    const { doc, canvas, h } = setup({ coarse: true });
    const log = [];
    try {
        captureFocus(h, log);
        await Promise.resolve();
        assert.equal(doc.activeElement, canvas);

        // Plain field via sync() while canvas is active.
        bridge.sync(h, 'plain', 'hello', 0, 5, 5, false);
        assert.deepEqual(log, [{ field: 'textarea', inputMode: 'text', inert: false, opacity: '0' }]);
        assert.equal(doc.activeElement, h.textarea);
        assert.equal(h.password.inert, true);

        // Blur / non-editable focus resets both hidden inputs back to inputMode='none' and inert=true.
        log.length = 0;
        bridge.sync(h, '', '', 0, 0, 0, false);
        assert.equal(doc.activeElement, canvas);
        assert.equal(h.textarea.inputMode, 'none');
        assert.equal(h.password.inputMode, 'none');
        assert.equal(h.textarea.inert, true);
        assert.equal(h.password.inert, true);

        // Password field via sync() while canvas is active.
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        assert.deepEqual(log, [{ field: 'password', inputMode: 'text', inert: false, opacity: '0' }]);
        assert.equal(doc.activeElement, h.password);
        assert.equal(h.password.value, '', 'password input value stays empty');
        assert.equal(h.textarea.inert, true);

        // Switching directly from password field to plain field via sync() -> activate().
        log.length = 0;
        bridge.sync(h, 'plain', 'abc', 0, 3, 3, false);
        assert.deepEqual(log, [{ field: 'textarea', inputMode: 'text', inert: false, opacity: '0' }]);
        assert.equal(doc.activeElement, h.textarea);

        // Site 3: direct activate() from an unfocused body element.
        log.length = 0;
        bridge.sync(h, '', '', 0, 0, 0, false);
        doc.activeElement = doc.body;
        bridge.sync(h, 'pw', '', 0, 0, 0, true);
        assert.equal(log.length, 0);
        bridge.activate(h);
        assert.deepEqual(log, [{ field: 'password', inputMode: 'text', inert: false, opacity: '0' }]);
        assert.equal(doc.activeElement, h.password);
    } finally {
        bridge.destroy(h);
    }
});

test('semantic single-line inputMode/autofill use hidden <form> <input> and support paired credential autofill', () => {
    const { doc, canvas, events, h } = setup({ coarse: true });
    try {
        canvas.focus();
        assert.equal(h.form.tagName, 'FORM');
        assert.equal(h.form.getAttribute('novalidate'), '');
        assert.equal(h.form.getAttribute('autocomplete'), 'on');
        assert.deepEqual(h.form.children, [h.input, h.password]);
        let submitPrevented = false;
        h.form.dispatchEvent({ type: 'submit', preventDefault() { submitPrevented = true; } });
        assert.equal(submitPrevented, true);

        const focusModes = [];
        h.input.onFocus = () => focusModes.push(h.input.inputMode);
        bridge.sync(h, 'email', '', 0, 0, 0, false, true, 'email', 'username', 'pw', true, 'current-password', 'password');
        assert.equal(doc.activeElement, h.input);
        assert.deepEqual(focusModes, ['email'], 'inputMode must be email before focus() on coarse pointers');
        assert.equal(h.input.type, 'text', 'active email input stays selection-safe type=text');
        assert.equal(h.input.inputMode, 'email');
        assert.equal(h.input.getAttribute('autocapitalize'), 'none');
        assert.equal(h.input.getAttribute('autocorrect'), 'off');
        assert.equal(h.input.spellcheck, false);
        assert.equal(h.input.autocomplete, 'username');
        assert.equal(h.textarea.inert, true);
        assert.equal(h.password.inert, false, 'paired password peer is exposed to password managers');
        assert.equal(h.password.getAttribute('aria-hidden'), 'true');
        assert.equal(h.password.autocomplete, 'current-password');

        events.length = 0;
        h.input.value = 'a@b.co';
        h.input.setSelectionRange(6, 6, 'forward');
        h.input.dispatchEvent({ type: 'input', isComposing: false });
        assert.deepEqual(events, [{
            kind: 'edit', key: 'email', base: 0, expected: '', start: 0, end: 0, text: 'a@b.co', anchor: 6, focus: 6,
        }]);

        events.length = 0;
        h.password.value = 'pw-from-manager';
        h.password.dispatchEvent({ type: 'input' });
        assert.equal(h.password.value, '');
        assert.deepEqual(events, [{ kind: 'autofill', key: 'pw', text: 'pw-from-manager', secure: true }]);

        bridge.focusA11y(h, JSON.stringify({ o: 'textbox', t: 'Email address', rq: true }));
        assert.equal(h.input.getAttribute('aria-label'), 'Email address');
        assert.equal(h.input.getAttribute('aria-required'), 'true');
        assert.equal(h.textarea.getAttribute('aria-label'), 'Text input');

        events.length = 0;
        bridge.sync(h, 'pw', '', 0, 0, 0, true, true, 'text', 'new-password', 'email', false, 'username', 'email');
        assert.equal(doc.activeElement, h.password);
        assert.equal(h.password.autocomplete, 'new-password');
        assert.equal(h.input.inert, false);
        assert.equal(h.input.getAttribute('aria-hidden'), 'true');
        assert.equal(h.input.type, 'email', 'unfocused email peer exposes type=email to password managers');
        assert.equal(h.input.autocomplete, 'username');
        h.input.value = 'ada@example.com';
        h.input.dispatchEvent({ type: 'input' });
        assert.equal(h.input.value, '');
        assert.deepEqual(events, [{ kind: 'autofill', key: 'email', text: 'ada@example.com', secure: false }]);

        bridge.sync(h, 'search', '', 0, 0, 0, false, true, 'search', '');
        assert.equal(h.field, h.input);
        assert.equal(h.input.type, 'search');
        assert.equal(h.input.inputMode, 'search');
        assert.equal(h.input.getAttribute('enterkeyhint'), 'search');
        assert.equal(h.password.inert, true, 'no peer leaves password inert');

        bridge.sync(h, 'site', '', 0, 0, 0, false, true, 'url', 'url');
        assert.equal(h.input.type, 'url');
        assert.equal(h.input.inputMode, 'url');
        assert.equal(h.input.getAttribute('enterkeyhint'), null);
        assert.equal(h.input.autocomplete, 'url');

        bridge.sync(h, 'kbd-only', '', 0, 0, 0, false, true, 'none', 'off');
        assert.equal(h.input.inputMode, 'none');
        assert.equal(h.input.autocomplete, 'off');

        bridge.sync(h, '', '', 0, 0, 0, false);
        assert.equal(h.textarea.inert, true);
        assert.equal(h.input.inert, true);
        assert.equal(h.password.inert, true);
        assert.equal(h.peerKey, '');
    } finally {
        bridge.destroy(h);
    }
});

test('sync clearing text focus tears down IME composition, ignores trailing composition/select events, and blurs fallback proxy', async () => {
    const { doc, body, canvas, events, h } = setup();
    try {
        bridge.sync(h, 'field', 'hi', 0, 2, 2, false);
        bridge.activate(h);
        assert.equal(doc.activeElement, h.textarea);

        // Start IME composition and simulate a non-focusable canvas whose focus() is a no-op.
        h.textarea.dispatchEvent({ type: 'compositionstart' });
        h.textarea.value = 'hini';
        h.textarea.dispatchEvent({ type: 'compositionupdate', data: 'ni' });
        assert.equal(h.composing, true);
        assert.equal(h.composition, 'ni');

        const origFocus = canvas.focus.bind(canvas);
        canvas.focus = () => {};
        bridge.sync(h, '', '', 0, 0, 0, false);
        canvas.focus = origFocus;

        assert.equal(h.composing, false);
        assert.equal(h.composition, '');
        assert.equal(doc.activeElement, body, 'active.blur() fallback must clear proxy focus when canvas.focus() does not take it');

        // Wait a microtask to ensure the queued compositionupdate microtask drops silently.
        await Promise.resolve();
        assert.equal(events.length, 0);

        // Trailing compositionend/compositionstart/compositionupdate/select after !h.key must not
        // emit edit/preedit/sync/selection or leave h.composing stuck true.
        h.textarea.value = 'committed';
        h.textarea.dispatchEvent({ type: 'compositionend' });
        assert.equal(h.textarea.value, '');
        h.textarea.dispatchEvent({ type: 'compositionstart' });
        h.textarea.dispatchEvent({ type: 'compositionupdate', data: 'late' });
        doc.activeElement = h.textarea;
        h.textarea.dispatchEvent({ type: 'select' });
        await Promise.resolve();

        assert.equal(h.composing, false);
        assert.equal(h.composition, '');
        assert.equal(events.length, 0);

        // Space keydown is not blocked by stale IME state and forwards cleanly.
        assert.equal(dispatchKeydown(h.textarea, { key: ' ', code: 'Space' }), true);
        assert.deepEqual(events.map(e => e.key), [' ']);
    } finally {
        bridge.destroy(h);
    }
});
