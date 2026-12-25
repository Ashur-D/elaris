export function syncEmbeddedMirrorBox(h) {
    if (!h.embedded || h.page || !h.canvas.parentElement) return;
    const w = h.canvas.offsetWidth;
    const ht = h.canvas.offsetHeight;
    if (typeof w !== 'number' || typeof ht !== 'number' || w <= 0 || ht <= 0) return;
    const left = typeof h.canvas.offsetLeft === 'number' ? h.canvas.offsetLeft : 0;
    const top = typeof h.canvas.offsetTop === 'number' ? h.canvas.offsetTop : 0;
    for (const layer of [h.a11y, h.webImages]) {
        if (!layer) continue;
        layer.style.left = `${left}px`;
        layer.style.top = `${top}px`;
        layer.style.right = 'auto';
        layer.style.bottom = 'auto';
        layer.style.width = `${w}px`;
        layer.style.height = `${ht}px`;
    }
}

// Vertical CSS shift (px, >= 0) to lift a focused field into the visible part of `visualViewport`
// when the on-screen keyboard shrinks only the visual viewport (iOS Safari, Android Chrome default
// `resizes-visual`) and no enclosing Rune scroll container could bring the caret above it.
function keyboardShift(h) {
    if (h.embedded || h.page || !h.key || !h.caret || !h.visualViewport) return 0;
    const { top: visTop, bottom: visBottom, layoutH } = h.visualViewport;
    const coveredBottom = Math.max(0, layoutH - visBottom);
    if (coveredBottom <= 1) return 0;
    const pad = 16;
    const caretTop = h.caret[1];
    const caretBottom = caretTop + h.caret[3];
    const need = caretBottom + pad - visBottom;
    if (need <= 0) return 0;
    const maxKeepTop = Math.max(0, caretTop - (visTop + pad));
    return Math.min(need, maxKeepTop, coveredBottom);
}

export function applyKeyboardShift(h) {
    if (h.pressedPointers.size > 0) return;
    const shift = keyboardShift(h);
    const prev = h.keyboardShiftY || 0;
    if (Math.abs(shift - prev) < 0.5) return;
    h.keyboardShiftY = shift;
    const value = shift > 0 ? `translate3d(0, ${-shift}px, 0)` : '';
    const sibling = h.canvas.previousElementSibling;
    const targets = sibling?.hasAttribute?.('data-rune-cpu') ? [h.canvas, sibling, h.a11y] : [h.canvas, h.a11y];
    if (h.webImages) targets.push(h.webImages);
    for (const target of targets) target.style.transform = value;
    placeCaretFields(h);
}

// Visible viewport box in `position: fixed` (layout-viewport) CSS coordinates, preferring
// `window.visualViewport` when available so popup menus stay clear of mobile software keyboards
// and pinch-zoomed viewport edges.
export function visualViewportBox() {
    const layoutW = Number.isFinite(globalThis.innerWidth) && globalThis.innerWidth > 0 ? globalThis.innerWidth : 0;
    const layoutH = Number.isFinite(globalThis.innerHeight) && globalThis.innerHeight > 0 ? globalThis.innerHeight : 0;
    const v = globalThis.window?.visualViewport;
    if (v && Number.isFinite(v.width) && v.width > 0 && Number.isFinite(v.height) && v.height > 0) {
        const left = Number.isFinite(v.offsetLeft) ? Math.max(0, v.offsetLeft) : 0;
        const top = Number.isFinite(v.offsetTop) ? Math.max(0, v.offsetTop) : 0;
        const right = layoutW > 0 ? Math.min(layoutW, left + v.width) : left + v.width;
        const bottom = layoutH > 0 ? Math.min(layoutH, top + v.height) : top + v.height;
        if (right > left && bottom > top) {
            return { left, top, right, bottom, width: right - left, height: bottom - top };
        }
    }
    return { left: 0, top: 0, right: layoutW, bottom: layoutH, width: layoutW, height: layoutH };
}

// Canvas origin in layout-viewport (`position: fixed`) CSS coordinates: embedded and page
// canvases use `getBoundingClientRect()` while full-window fixed canvases apply `keyboardShiftY`.
// `position: fixed` shares layout-viewport coordinates with the canvas under pinch-zoom, so
// `visualViewport.offsetLeft/offsetTop` is intentionally not added here.
function caretOrigin(h) {
    if (h.embedded || h.page) {
        const box = h.canvas.getBoundingClientRect();
        return [Number.isFinite(box.left) ? box.left : 0, Number.isFinite(box.top) ? box.top : 0];
    }
    return [0, -(h.keyboardShiftY || 0)];
}

export function placeCaretFields(h) {
    if (!h.caret || h.fieldArmed) return;
    const [ox, oy] = caretOrigin(h);
    const rect = [h.caret[0] + ox, h.caret[1] + oy, h.caret[2], h.caret[3]];
    for (const field of [h.textarea, h.input, h.password]) placeField(field, rect);
}

// The focused field's IME area in window points: the page's own text field sits there, so an
// input method's candidate window opens beside the caret, not in the page's corner.
export function syncCaret(h, x, y, w, height) {
    h.caret = [x, y, Math.max(1, w), Math.max(1, height)];
    applyKeyboardShift(h);
    placeCaretFields(h);
}

export function placeField(field, [x, y, w, height], shiftY = 0) {
    Object.assign(field.style, { left: `${x}px`, top: `${y - shiftY}px`, width: `${w}px`, height: `${height}px`, pointerEvents: 'none' });
}
