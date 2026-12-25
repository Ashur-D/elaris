import assert from 'node:assert/strict';
import test from 'node:test';
import { bridge, setup } from './fixture.mjs';

test('paste and drop accept non-PNG raster images via createImageBitmap transcode and reject SVG/oversized', async () => {
    const origCreateBitmap = globalThis.createImageBitmap;
    const origOffscreen = globalThis.OffscreenCanvas;
    const { events, h } = setup();
    try {
        const fakePngBytes = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3, 4]);
        let bitmapCalls = 0;
        let closedCount = 0;
        let nextSize = [4, 4];
        Object.defineProperty(globalThis, 'createImageBitmap', {
            value: async () => {
                bitmapCalls++;
                return { width: nextSize[0], height: nextSize[1], close() { closedCount++; } };
            },
            configurable: true,
        });
        Object.defineProperty(globalThis, 'OffscreenCanvas', {
            value: class FakeOffscreenCanvas {
                constructor(w, bh) { this.width = w; this.height = bh; }
                getContext() { return { drawImage() {} }; }
                async convertToBlob(opts) {
                    assert.equal(opts.type, 'image/png');
                    return new Blob([fakePngBytes], { type: 'image/png' });
                }
            },
            configurable: true,
        });

        bridge.sync(h, 'editor', '', 0, 0, 0, false);
        const jpegFile = new Blob([new Uint8Array([0xff, 0xd8, 0xff])], { type: 'image/jpeg' });
        h.textarea.dispatchEvent({
            type: 'paste',
            preventDefault() {},
            clipboardData: {
                items: [{ kind: 'file', type: 'image/jpeg', getAsFile: () => jpegFile }],
                files: [jpegFile],
                getData: () => '',
            },
        });
        assert.equal(events.at(-1).kind, 'paste');
        assert.equal(events.at(-1).image, true);

        const captured = [];
        const ctx2 = setup();
        try {
            const h2 = bridge.mount(ctx2.canvas, msg => {
                const ev = JSON.parse(msg);
                if (ev.kind === 'paste' && ev.image) captured.push(bridge.pastedImage(h2, 1024));
            }, false, false, false);
            try {
                bridge.sync(h2, 'url', '', 0, 0, 0, false, true, 'url', '');
                const webpFile = new Blob([new Uint8Array([0x52, 0x49, 0x46, 0x46])], { type: 'image/webp' });
                h2.input.dispatchEvent({
                    type: 'paste',
                    preventDefault() {},
                    clipboardData: {
                        items: [{ kind: 'file', type: 'image/webp', getAsFile: () => webpFile }],
                        files: [webpFile],
                        getData: () => '',
                    },
                });
                const outWebp = await captured.pop();
                assert.deepEqual(outWebp, fakePngBytes);
                assert.equal(bitmapCalls, 1);
                assert.equal(closedCount, 1);

                const rawPng = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 9, 9, 9]);
                const pngFile = new Blob([rawPng], { type: 'image/png' });
                h2.input.dispatchEvent({
                    type: 'paste',
                    preventDefault() {},
                    clipboardData: {
                        items: [
                            { kind: 'file', type: 'image/jpeg', getAsFile: () => jpegFile },
                            { kind: 'file', type: 'image/png', getAsFile: () => pngFile },
                        ],
                        files: [jpegFile, pngFile],
                        getData: () => '',
                    },
                });
                const outPng = await captured.pop();
                assert.deepEqual(outPng, rawPng);
                assert.equal(bitmapCalls, 1, 'PNG fast path must skip createImageBitmap');

                ctx2.canvas.dispatchEvent({
                    type: 'drop',
                    preventDefault() {},
                    dataTransfer: { files: [jpegFile] },
                });
                const outDrop = await captured.pop();
                assert.deepEqual(outDrop, fakePngBytes);
                assert.equal(bitmapCalls, 2);
                assert.equal(closedCount, 2);

                const svgFile = new Blob(['<svg/>'], { type: 'image/svg+xml' });
                h2.input.dispatchEvent({
                    type: 'paste',
                    preventDefault() {},
                    clipboardData: {
                        items: [{ kind: 'file', type: 'image/svg+xml', getAsFile: () => svgFile }],
                        files: [svgFile],
                        getData: () => '',
                    },
                });
                assert.equal(captured.length, 0, 'image/svg+xml must not set image:true');

                nextSize = [10000, 10000];
                h2.input.dispatchEvent({
                    type: 'paste',
                    preventDefault() {},
                    clipboardData: {
                        items: [{ kind: 'file', type: 'image/jpeg', getAsFile: () => jpegFile }],
                        files: [jpegFile],
                        getData: () => '',
                    },
                });
                const outTooBig = await captured.pop();
                assert.equal(outTooBig, undefined);
                assert.equal(closedCount, 3);
            } finally {
                bridge.destroy(h2);
            }
        } finally {
            bridge.destroy(ctx2.h);
        }
    } finally {
        bridge.destroy(h);
        Object.defineProperty(globalThis, 'createImageBitmap', { value: origCreateBitmap, configurable: true });
        Object.defineProperty(globalThis, 'OffscreenCanvas', { value: origOffscreen, configurable: true });
    }
});

test('legacy writeClipboard fallback does not emit spurious field_blur or hijack copyText while a Rune field is focused', async () => {
    const platformMod = await import('../../platform.js');
    const origNav = globalThis.navigator;
    const { doc, events, h } = setup();
    try {
        // Focus a Rune text field with a backward selection and Shift held.
        bridge.sync(h, 'notes', 'hello world', 1, 8, 2, false, false);
        bridge.activate(h);
        h.textarea.dispatchEvent({ type: 'focus' });
        h.shift = true;
        events.length = 0;

        // Wire browser-like relatedTarget + focusin/focusout/select + execCommand on the test DOM.
        const origFocus = h.textarea.focus.bind(h.textarea);
        const origCreate = doc.createElement;
        let copiedText = null;
        doc.createElement = (tag) => {
            const el = origCreate(tag);
            el.select = () => {
                el.selectionStart = 0;
                el.selectionEnd = el.value.length;
            };
            el.focus = () => {
                const prev = doc.activeElement;
                if (prev === el) return;
                doc.activeElement = el;
                if (prev) {
                    prev.dispatchEvent({ type: 'blur', relatedTarget: el });
                    prev.dispatchEvent({ type: 'focusout', relatedTarget: el });
                }
                doc.dispatchEvent({ type: 'focusin', target: el });
                if (el.onFocus) el.onFocus();
            };
            return el;
        };
        h.textarea.focus = () => {
            const prev = doc.activeElement;
            origFocus();
            if (prev !== h.textarea) h.textarea.dispatchEvent({ type: 'focus' });
        };
        doc.execCommand = (cmd) => {
            assert.equal(cmd, 'copy');
            const active = doc.activeElement;
            const copyEvent = {
                type: 'copy',
                target: active,
                defaultPrevented: false,
                preventDefault() { this.defaultPrevented = true; },
                clipboardData: { setData(_, val) { copiedText = val; } },
            };
            doc.dispatchEvent(copyEvent);
            if (!copyEvent.defaultPrevented) copiedText = active.value;
            return true;
        };

        Object.defineProperty(globalThis, 'navigator', { value: {}, configurable: true });
        await platformMod.writeClipboard('copied value', '', new Uint8Array());
        await Promise.resolve();

        assert.equal(copiedText, 'copied value');
        assert.equal(doc.activeElement, h.textarea);
        assert.equal(h.textarea.selectionStart, 2);
        assert.equal(h.textarea.selectionEnd, 8);
        assert.equal(h.textarea.selectionDirection, 'backward');
        assert.equal(h.shift, true, 'transient clipboard focus hop must not drop held Shift');
        assert.equal(events.some(e => e.kind === 'field_blur'), false, 'must not emit spurious field_blur');

        // Also verify document copy listener with h.copyText does not hijack fallback copy when unfocused.
        bridge.sync(h, '', '', 0, 0, 0, false, false);
        bridge.syncCopy(h, 'stale selectable text');
        doc.activeElement = doc.body;
        copiedText = null;
        await platformMod.writeClipboard('button copy', '', new Uint8Array());
        assert.equal(copiedText, 'button copy');
    } finally {
        Object.defineProperty(globalThis, 'navigator', { value: origNav, configurable: true });
        bridge.destroy(h);
    }
});

test('openFilePicker handles open, multi-select, cancel, read, and save-download/FSA handles', async () => {
    const { doc, body, events, h } = setup();
    try {
        // 1. Single/multi open via <input type="file">.
        let clickedInput = null;
        const origCreate = doc.createElement;
        doc.createElement = tag => {
            const node = origCreate.call(doc, tag);
            node.click = () => { clickedInput = node; };
            return node;
        };
        const filters = JSON.stringify([{ name: 'CSV', extensions: ['csv', '*.tsv'] }]);
        bridge.openFilePicker(h, 7, 'open', true, filters, '');
        assert.ok(clickedInput, 'picker should click a hidden <input type="file">');
        assert.equal(clickedInput.type, 'file');
        assert.equal(clickedInput.multiple, true);
        assert.equal(clickedInput.accept, '.csv,.tsv');
        assert.equal(clickedInput.getAttribute('aria-label'), 'Choose files');
        assert.equal(clickedInput.parentElement, body);

        // Deliver two picked files and claim + read them.
        const fileA = { name: 'a.csv', async arrayBuffer() { return new TextEncoder().encode('col1,col2').buffer; } };
        const fileB = { name: 'b.tsv', async arrayBuffer() { return new TextEncoder().encode('x\ty').buffer; } };
        clickedInput.files = [fileA, fileB];
        let claimedIds = [];
        const origSend = h.send;
        h.send = (ev, after) => {
            events.push(ev);
            if (ev.files) {
                for (const f of ev.files) {
                    assert.equal(bridge.claimPickedFile(f.id), true);
                    claimedIds.push(f.id);
                }
            }
            after?.();
        };
        clickedInput.dispatchEvent({ type: 'change' });
        assert.equal(clickedInput.parentElement, null, 'input removed after change');
        const openEv = events.at(-1);
        assert.equal(openEv.kind, 'file_dialog');
        assert.equal(openEv.id, 7);
        assert.deepEqual(openEv.files.map(f => f.name), ['a.csv', 'b.tsv']);
        assert.equal(new TextDecoder().decode(await bridge.readPickedFile(claimedIds[0])), 'col1,col2');
        assert.equal(bridge.pickedFile(claimedIds[0]), fileA);
        await assert.rejects(() => bridge.writePickedFile(claimedIds[0], new Uint8Array([1])), /read-only/);
        for (const id of claimedIds) bridge.releasePickedFile(id);
        assert.equal(bridge.pickedFile(claimedIds[0]), undefined);

        // 2. Cancel event answers cancel: true.
        clickedInput = null;
        bridge.openFilePicker(h, 8, 'open', false, '[]', '');
        assert.equal(clickedInput.multiple, false);
        clickedInput.dispatchEvent({ type: 'cancel' });
        assert.deepEqual(events.at(-1), { kind: 'file_dialog', id: 8, cancel: true });

        // 3. Save picker with showSaveFilePicker (FSA) supports writing + AbortError cancellation.
        const written = [];
        let fsaOpts = null;
        globalThis.showSaveFilePicker = async (opts) => {
            fsaOpts = opts;
            return {
                name: 'chosen.json',
                async createWritable() {
                    return {
                        async write(bytes) { written.push(new Uint8Array(bytes)); },
                        async close() {},
                    };
                },
            };
        };
        try {
            claimedIds = [];
            bridge.openFilePicker(h, 9, 'save', false, JSON.stringify([{ name: 'JSON', extensions: ['json'] }]), 'out.json');
            await new Promise(r => setTimeout(r, 0));
            assert.equal(fsaOpts.suggestedName, 'out.json');
            assert.deepEqual(fsaOpts.types[0].accept['application/octet-stream'], ['.json']);
            assert.equal(events.at(-1).id, 9);
            assert.equal(events.at(-1).files[0].name, 'chosen.json');
            await bridge.writePickedFile(claimedIds[0], new TextEncoder().encode('{"saved":1}'));
            assert.equal(new TextDecoder().decode(written[0]), '{"saved":1}');
            bridge.releasePickedFile(claimedIds[0]);

            // AbortError maps to cancel: true.
            globalThis.showSaveFilePicker = async () => { const e = new Error('aborted'); e.name = 'AbortError'; throw e; };
            bridge.openFilePicker(h, 10, 'save', false, '[]', 'out.json');
            await new Promise(r => setTimeout(r, 0));
            assert.deepEqual(events.at(-1), { kind: 'file_dialog', id: 10, cancel: true });
        } finally {
            delete globalThis.showSaveFilePicker;
        }

        // 4. Fallback save picker without showSaveFilePicker triggers <a download> on write.
        claimedIds = [];
        let clickedLink = null;
        doc.createElement = tag => {
            const node = origCreate.call(doc, tag);
            node.click = () => { clickedLink = node; };
            return node;
        };
        const origCreateObj = URL.createObjectURL;
        const origRevokeObj = URL.revokeObjectURL;
        URL.createObjectURL = () => 'blob:test-save';
        URL.revokeObjectURL = () => {};
        try {
            bridge.openFilePicker(h, 11, 'save', false, '[]', 'backup.txt');
            await Promise.resolve();
            assert.equal(events.at(-1).id, 11);
            assert.equal(events.at(-1).files[0].name, 'backup.txt');
            await bridge.writePickedFile(claimedIds[0], new TextEncoder().encode('data'));
            assert.ok(clickedLink);
            assert.equal(clickedLink.download, 'backup.txt');
            assert.equal(clickedLink.href, 'blob:test-save');
            bridge.releasePickedFile(claimedIds[0]);
        } finally {
            URL.createObjectURL = origCreateObj;
            URL.revokeObjectURL = origRevokeObj;
            h.send = origSend;
        }
    } finally {
        bridge.destroy(h);
    }
});

test('openFilePicker forwards MIME patterns to accept and FSA types and gives <input type="file"> an aria-label', async () => {
    const { doc, body, events, h } = setup();
    try {
        let clickedInput = null;
        const origCreate = doc.createElement;
        doc.createElement = tag => {
            const node = origCreate.call(doc, tag);
            node.click = () => { clickedInput = node; };
            return node;
        };

        // 1. MIME-only filter: FileDialogOptions::new().filter("Images", &["image/*"]) -> accept="image/*", aria-label from title.
        const imageMime = JSON.stringify([{ name: 'Images', extensions: ['image/*'] }]);
        bridge.openFilePicker(h, 21, 'open', false, imageMime, '', 'Pick an image');
        assert.ok(clickedInput);
        assert.equal(clickedInput.accept, 'image/*');
        assert.equal(clickedInput.getAttribute('aria-label'), 'Pick an image');
        assert.equal(clickedInput.parentElement, body);
        clickedInput.dispatchEvent({ type: 'cancel' });

        // 2. Mixed MIME patterns + extensions, case normalization, deduplication, and invalid slash rejection.
        clickedInput = null;
        const mixed = JSON.stringify([
            { name: 'Images', extensions: ['IMAGE/*', 'image/*', 'png', '.jpg', '*.webp', 'image/svg+xml'] },
            { name: 'Docs', extensions: ['application/pdf', 'image/', '/png', 'a/b/c', 'text/plain; charset=utf-8', '*', '*/*'] },
        ]);
        bridge.openFilePicker(h, 22, 'open', false, mixed, '', '   ');
        assert.equal(clickedInput.accept, 'image/*,.png,.jpg,.webp,image/svg+xml,application/pdf');
        assert.equal(clickedInput.getAttribute('aria-label'), 'Choose file', 'whitespace title falls back to singular default');
        clickedInput.dispatchEvent({ type: 'cancel' });

        // 3. Multi-select empty title falls back to plural default; wildcard/invalid-only filters omit accept.
        clickedInput = null;
        const invalidOnly = JSON.stringify([{ name: 'Bad', extensions: ['*', '*.*', '*/*', 'image/', '/png'] }]);
        bridge.openFilePicker(h, 23, 'open', true, invalidOnly, '', '');
        assert.equal(clickedInput.accept, undefined);
        assert.equal(clickedInput.getAttribute('aria-label'), 'Choose files');
        clickedInput.dispatchEvent({ type: 'cancel' });

        // 4. Save picker (FSA) maps MIME patterns into types[].accept keys without prefixing dots.
        const seenOpts = [];
        globalThis.showSaveFilePicker = async (opts) => {
            seenOpts.push(opts);
            const e = new Error('aborted');
            e.name = 'AbortError';
            throw e;
        };
        try {
            // MIME-only filter
            bridge.openFilePicker(h, 24, 'save', false, imageMime, 'photo.png', 'Save image');
            await new Promise(r => setTimeout(r, 0));
            assert.deepEqual(seenOpts.at(-1).types, [
                { description: 'Images', accept: { 'image/*': [] } },
            ]);

            // Mixed MIME + extensions filter
            const mixedSave = JSON.stringify([
                { name: 'Images', extensions: ['image/*', 'png', '.jpg'] },
                { name: 'Photos', extensions: ['IMAGE/PNG', 'image/jpeg', 'png'] },
                { name: 'JSON', extensions: ['json'] },
                { name: '', extensions: ['application/pdf'] },
            ]);
            bridge.openFilePicker(h, 25, 'save', false, mixedSave, 'export.png', '');
            await new Promise(r => setTimeout(r, 0));
            assert.deepEqual(seenOpts.at(-1).types, [
                { description: 'Images', accept: { 'image/*': ['.png', '.jpg'] } },
                { description: 'Photos', accept: { 'image/png': ['.png'], 'image/jpeg': [] } },
                { description: 'JSON', accept: { 'application/octet-stream': ['.json'] } },
                { description: 'application/pdf', accept: { 'application/pdf': [] } },
            ]);

            // Wildcard/invalid-only filter omits opts.types
            bridge.openFilePicker(h, 26, 'save', false, invalidOnly, 'any.bin', '');
            await new Promise(r => setTimeout(r, 0));
            assert.equal('types' in seenOpts.at(-1), false);
            assert.equal(events.at(-1).cancel, true);
        } finally {
            delete globalThis.showSaveFilePicker;
        }
    } finally {
        bridge.destroy(h);
    }
});

test('canvas dragenter/dragover/dragleave/drop route to Rune drop targets with no text field focused and expose File bytes', async () => {
    const ctx = setup();
    try {
        ctx.canvas.getBoundingClientRect = () => ({ left: 20, top: 10, width: 400, height: 300 });
        const seen = [];
        const claimedIds = [];
        let effectToReturn = 'copy';
        let claimNextDrop = true;
        const h = bridge.mount(ctx.canvas, msg => {
            const ev = JSON.parse(msg);
            seen.push(ev);
            if (ev.kind === 'file_drag_over') {
                bridge.syncDrop(h, effectToReturn);
            } else if (ev.kind === 'file_drop') {
                if (claimNextDrop) {
                    for (const f of ev.files) {
                        assert.equal(bridge.claimPickedFile(f.id), true);
                        claimedIds.push(f.id);
                    }
                    bridge.syncDropClaimed(h, true);
                } else {
                    bridge.syncDropClaimed(h, false);
                }
            }
        }, false, false, false);
        try {
            // 1. dragenter & dragover with NO focused text field prevent default and apply Rune's dropEffect.
            let enterPrevented = false;
            const enterDt = { types: ['Files'], effectAllowed: 'copyMove', dropEffect: '' };
            ctx.canvas.dispatchEvent({
                type: 'dragenter',
                clientX: 70,
                clientY: 50,
                shiftKey: true,
                ctrlKey: false,
                altKey: false,
                metaKey: false,
                dataTransfer: enterDt,
                preventDefault() { enterPrevented = true; },
            });
            assert.equal(enterPrevented, true);
            assert.equal(enterDt.dropEffect, 'copy');
            assert.deepEqual(seen.at(-1), {
                kind: 'file_drag_over',
                x: 50,
                y: 40,
                shift: true,
                ctrl: false,
                alt: false,
                meta: false,
                allowed: 'copyMove',
            });

            // 2. dragover with syncDrop(h, 'move') sets dropEffect = 'move'; syncDrop(h, 'none') sets 'none'.
            effectToReturn = 'move';
            const moveDt = { types: ['Files'], effectAllowed: 'all', dropEffect: '' };
            let overPrevented = false;
            ctx.canvas.dispatchEvent({
                type: 'dragover',
                clientX: 120,
                clientY: 90,
                shiftKey: false,
                ctrlKey: false,
                altKey: false,
                metaKey: false,
                dataTransfer: moveDt,
                preventDefault() { overPrevented = true; },
            });
            assert.equal(overPrevented, true);
            assert.equal(moveDt.dropEffect, 'move');

            effectToReturn = 'none';
            const noneDt = { types: ['Files'], effectAllowed: 'all', dropEffect: '' };
            ctx.canvas.dispatchEvent({
                type: 'dragover',
                clientX: 300,
                clientY: 200,
                dataTransfer: noneDt,
                preventDefault() {},
            });
            assert.equal(noneDt.dropEffect, 'none', 'refused target without focused text field sets dropEffect none');

            // 3. Moving from canvas to sibling a11y mirror does NOT send file_drag_leave; leaving to body does.
            ctx.canvas.dispatchEvent({ type: 'dragleave', relatedTarget: h.a11y });
            assert.equal(seen.some(e => e.kind === 'file_drag_leave'), false);
            ctx.canvas.dispatchEvent({ type: 'dragleave', relatedTarget: ctx.doc.body });
            assert.equal(seen.at(-1).kind, 'file_drag_leave');

            // 4. Dropping files with no focused text field delivers file_drop with name/type/size and readable bytes.
            const pngBytes = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 1, 2, 3]);
            const filePng = {
                name: 'photo.png',
                type: 'image/png',
                size: pngBytes.length,
                async arrayBuffer() { return pngBytes.buffer.slice(0); },
            };
            const fileNote = {
                name: 'note.txt',
                type: 'text/plain',
                size: 5,
                async arrayBuffer() { return new TextEncoder().encode('hello').buffer; },
            };
            let dropPrevented = false;
            await ctx.canvas.dispatchEvent({
                type: 'drop',
                clientX: 90,
                clientY: 70,
                dataTransfer: { types: ['Files'], effectAllowed: 'copy', files: [filePng, fileNote] },
                preventDefault() { dropPrevented = true; },
            });
            assert.equal(dropPrevented, true);
            const dropEv = seen.at(-1);
            assert.equal(dropEv.kind, 'file_drop');
            assert.equal(dropEv.x, 70);
            assert.equal(dropEv.y, 60);
            assert.equal(dropEv.files.length, 2);
            assert.equal(dropEv.files[0].name, 'photo.png');
            assert.equal(dropEv.files[0].type, 'image/png');
            assert.equal(dropEv.files[0].size, pngBytes.length);
            assert.equal(dropEv.files[1].name, 'note.txt');
            assert.equal(dropEv.files[1].type, 'text/plain');
            assert.equal(dropEv.files[1].size, 5);
            assert.deepEqual(await bridge.readPickedFile(claimedIds[0]), pngBytes);
            assert.equal(new TextDecoder().decode(await bridge.readPickedFile(claimedIds[1])), 'hello');
            assert.equal(bridge.pickedFile(claimedIds[0]), filePng);
            for (const id of claimedIds) bridge.releasePickedFile(id);
            assert.equal(bridge.pickedFile(claimedIds[0]), undefined);
            assert.equal(seen.some(e => e.kind === 'paste'), false, 'no focused field and claimed drop must not emit paste');
        } finally {
            bridge.destroy(h);
        }
    } finally {
        bridge.destroy(ctx.h);
    }
});

test('web drop target takes precedence over focused text field and falls back to paste only when unclaimed', async () => {
    const ctx = setup();
    try {
        const seen = [];
        let claimDrop = true;
        let dropEffect = 'copy';
        const h = bridge.mount(ctx.canvas, msg => {
            const ev = JSON.parse(msg);
            seen.push(ev);
            if (ev.kind === 'file_drag_over') {
                bridge.syncDrop(h, dropEffect);
            } else if (ev.kind === 'file_drop') {
                if (claimDrop) {
                    for (const f of ev.files) bridge.claimPickedFile(f.id);
                    bridge.syncDropClaimed(h, true);
                } else {
                    bridge.syncDropClaimed(h, false);
                }
            }
        }, false, false, false);
        try {
            // Focus a text field inside a drop pane.
            bridge.sync(h, 'composer', '', 0, 0, 0, false, false);

            // 1. Claimed drop wins over focused text field (no paste emitted).
            const txtFile = {
                name: 'notes.txt',
                type: 'text/plain',
                size: 4,
                async text() { return 'body'; },
                async arrayBuffer() { return new TextEncoder().encode('body').buffer; },
            };
            ctx.canvas.dispatchEvent({
                type: 'drop',
                clientX: 40,
                clientY: 40,
                dataTransfer: { types: ['Files'], files: [txtFile] },
                preventDefault() {},
            });
            await new Promise(r => setTimeout(r, 0));
            const claimedDrop = seen.find(e => e.kind === 'file_drop');
            assert.ok(claimedDrop);
            assert.equal(seen.some(e => e.kind === 'paste'), false, 'claimed Rune drop target must not fall back to focused-field paste');
            for (const f of claimedDrop.files) bridge.releasePickedFile(f.id);

            // 2. When no drop target accepts during dragover, focused field still gets dropEffect = 'copy'.
            seen.length = 0;
            dropEffect = 'none';
            const dt = { types: ['Files'], effectAllowed: 'all', dropEffect: '' };
            ctx.canvas.dispatchEvent({
                type: 'dragover',
                clientX: 10,
                clientY: 10,
                dataTransfer: dt,
                preventDefault() {},
            });
            assert.equal(dt.dropEffect, 'copy', 'focused text field keeps copy dropEffect when no drop target accepts');

            // 3. Unclaimed drop settles unused picked handles and falls back to focused-field paste.
            claimDrop = false;
            ctx.canvas.dispatchEvent({
                type: 'drop',
                clientX: 10,
                clientY: 10,
                dataTransfer: { types: ['Files'], files: [txtFile] },
                preventDefault() {},
            });
            await new Promise(r => setTimeout(r, 0));
            const unclaimedDrop = seen.find(e => e.kind === 'file_drop');
            assert.ok(unclaimedDrop);
            assert.equal(bridge.pickedFile(unclaimedDrop.files[0].id), undefined, 'unclaimed drop handle must be settled immediately');
            const fallbackPaste = seen.find(e => e.kind === 'paste');
            assert.ok(fallbackPaste, 'unclaimed drop must fall back to focused-field paste');
            assert.equal(fallbackPaste.text, 'body');
            assert.equal(fallbackPaste.files.length, 1);
            assert.equal(fallbackPaste.files[0].name, 'notes.txt');

            // 4. Drop landed on mirrored a11y layer also reaches file_drop.
            seen.length = 0;
            claimDrop = true;
            h.a11y.dispatchEvent({
                type: 'drop',
                clientX: 30,
                clientY: 30,
                dataTransfer: { types: ['Files'], files: [txtFile] },
                preventDefault() {},
            });
            await new Promise(r => setTimeout(r, 0));
            const a11yDrop = seen.find(e => e.kind === 'file_drop');
            assert.ok(a11yDrop, 'drop on a11y mirror must route to file_drop');
            for (const f of a11yDrop.files) bridge.releasePickedFile(f.id);
        } finally {
            bridge.destroy(h);
        }
    } finally {
        bridge.destroy(ctx.h);
    }
});
