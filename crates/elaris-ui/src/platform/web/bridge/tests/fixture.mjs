class FakeNode {
    constructor(tagName) {
        this.tagName = tagName.toUpperCase();
        this.style = { cssText: '', setProperty() {} };
        this._attrs = new Map();
        this.listeners = new Map();
        this.children = [];
        this.parentElement = null;
        this.tabIndex = 0;
        this._inert = false;
        this.inputMode = '';
        this.type = '';
        this.wrap = '';
        this.autocomplete = '';
        this.spellcheck = true;
        this._value = '';
        this.selectionStart = 0;
        this.selectionEnd = 0;
        this.selectionDirection = 'forward';
        this.onFocus = null;
    }

    get inert() { return this._inert; }
    set inert(next) {
        this._inert = Boolean(next);
        if (this._inert && globalThis.document?.activeElement === this) {
            globalThis.document.activeElement = globalThis.document.body;
            this.dispatchEvent({ type: 'blur' });
        }
    }

    get value() { return this._value; }
    set value(next) {
        // HTML <textarea> normalizes CRLF and lone CR to LF in its API value.
        this._value = this.tagName === 'TEXTAREA' ? String(next).replace(/\r\n?/g, '\n') : String(next);
        this.selectionStart = this._value.length;
        this.selectionEnd = this._value.length;
        this.selectionDirection = 'forward';
    }

    get id() { return this._attrs.get('id') ?? ''; }
    set id(next) { this._attrs.set('id', String(next)); }
    get attributes() { return [...this._attrs].map(([name, value]) => ({ name, value })); }
    setAttribute(name, value) { this._attrs.set(name, String(value)); }
    removeAttribute(name) {
        this._attrs.delete(name);
        if (name === 'href') delete this.href;
        if (name === 'target') delete this.target;
        if (name === 'rel') delete this.rel;
    }
    getAttribute(name) { return this._attrs.get(name) ?? null; }
    hasAttribute(name) { return this._attrs.has(name); }

    get firstElementChild() { return this.children[0] ?? null; }
    get previousElementSibling() {
        if (!this.parentElement) return null;
        const i = this.parentElement.children.indexOf(this);
        return i > 0 ? this.parentElement.children[i - 1] : null;
    }
    get nextElementSibling() {
        if (!this.parentElement) return null;
        const i = this.parentElement.children.indexOf(this);
        return i >= 0 ? (this.parentElement.children[i + 1] ?? null) : null;
    }

    insertBefore(node, ref) {
        if (node.parentElement) node.remove();
        node.parentElement = this;
        const i = ref ? this.children.indexOf(ref) : -1;
        if (i >= 0) this.children.splice(i, 0, node);
        else this.children.push(node);
        return node;
    }

    replaceChildren(...nodes) {
        for (const child of this.children) child.parentElement = null;
        this.children = [];
        this.append(...nodes);
    }

    addEventListener(name, handler) {
        let list = this.listeners.get(name);
        if (!list) { list = []; this.listeners.set(name, list); }
        list.push(handler);
    }

    removeEventListener(name, handler) {
        const list = this.listeners.get(name);
        if (!list) return;
        const i = list.indexOf(handler);
        if (i >= 0) list.splice(i, 1);
    }

    dispatchEvent(event) {
        event.target ??= this;
        for (const handler of [...(this.listeners.get(event.type) ?? [])]) handler(event);
    }

    append(...nodes) {
        for (const node of nodes) {
            node.parentElement = this;
            this.children.push(node);
        }
    }

    after(node) {
        if (this.parentElement) this.parentElement.append(node);
    }

    replaceWith(node) {
        if (this.parentElement) this.parentElement.append(node);
    }

    remove() {
        if (!this.parentElement) return;
        if (globalThis.document?.activeElement && this.contains(globalThis.document.activeElement)) {
            globalThis.document.activeElement = globalThis.document.body;
        }
        const i = this.parentElement.children.indexOf(this);
        if (i >= 0) this.parentElement.children.splice(i, 1);
        this.parentElement = null;
    }

    querySelectorAll(selector) {
        const parts = selector.split(',').map(s => s.trim());
        const out = [];
        const unescapeCssId = raw => {
            if (/^[0-9]|^-[0-9]|^-$/.test(raw)) throw new SyntaxError(`Invalid CSS id selector: #${raw}`);
            return raw.replace(/\\([0-9a-fA-F]{1,6}) ?|\\(.)/g, (_, hex, ch) => hex ? String.fromCodePoint(parseInt(hex, 16)) : ch);
        };
        const walk = node => {
            for (const child of node.children) {
                if (parts.some(sel => {
                    if (sel === 'a[target="_blank"]') return child.tagName === 'A' && child.target === '_blank';
                    if (sel === 'a[href]') return child.tagName === 'A' && typeof child.href === 'string' && child.href.length > 0;
                    if (sel === '[data-rune-static]') return child.hasAttribute('data-rune-static');
                    if (sel === '[id]') return child.hasAttribute('id');
                    if (sel.startsWith('#')) return child.id === unescapeCssId(sel.slice(1));
                    return child.tagName === sel.toUpperCase();
                })) out.push(child);
                walk(child);
            }
        };
        walk(this);
        return out;
    }

    querySelector(selector) {
        return this.querySelectorAll(selector)[0] ?? null;
    }

    getBoundingClientRect() {
        return { left: 0, top: 0, right: 160, bottom: 80, width: 160, height: 80 };
    }

    getClientRects() {
        return [];
    }

    contains(node) {
        let cur = node;
        while (cur) {
            if (cur === this) return true;
            cur = cur.parentElement;
        }
        return false;
    }

    setSelectionRange(start, end, direction = 'forward') {
        const len = this._value.length;
        this.selectionStart = Math.max(0, Math.min(start, len));
        this.selectionEnd = Math.max(this.selectionStart, Math.min(end, len));
        this.selectionDirection = direction;
        if (this.selectionStart !== this.selectionEnd) {
            this.dispatchEvent({ type: 'select' });
        }
    }

    focus() {
        if (this._inert) return;
        const prev = globalThis.document.activeElement;
        if (prev === this) return;
        globalThis.document.activeElement = this;
        if (prev) prev.dispatchEvent({ type: 'blur' });
        if (this.onFocus) this.onFocus();
    }

    blur() {
        if (globalThis.document?.activeElement !== this) return;
        globalThis.document.activeElement = globalThis.document.body;
        this.dispatchEvent({ type: 'blur' });
    }
}

let coarsePointer = false;

function installDom({ platform = 'Linux x86_64' } = {}) {
    const body = new FakeNode('body');
    const head = new FakeNode('head');
    const doc = new FakeNode('#document');
    doc.body = body;
    doc.head = head;
    doc.documentElement = new FakeNode('html');
    doc.activeElement = body;
    doc.hidden = false;
    doc.title = '';
    doc.createElement = tag => new FakeNode(tag);
    doc.createTextNode = text => Object.assign(new FakeNode('#text'), { textContent: String(text) });

    const win = new FakeNode('window');
    Object.defineProperty(globalThis, 'Node', { value: FakeNode, configurable: true });
    Object.defineProperty(globalThis, 'document', { value: doc, configurable: true });
    Object.defineProperty(globalThis, 'window', { value: win, configurable: true });
    Object.defineProperty(globalThis, 'navigator', {
        value: { platform, standalone: false },
        configurable: true,
    });
    Object.defineProperty(globalThis, 'matchMedia', {
        value: query => ({ matches: query === '(pointer: coarse)' ? coarsePointer : false }),
        configurable: true,
    });
    Object.defineProperty(globalThis, 'getComputedStyle', {
        value: () => ({ position: 'relative', direction: 'ltr' }),
        configurable: true,
    });
    Object.defineProperty(globalThis, 'innerWidth', { value: 800, writable: true, configurable: true });
    Object.defineProperty(globalThis, 'innerHeight', { value: 844, writable: true, configurable: true });
    return { doc, win, body };
}

installDom();
const bridge = await import('../../bridge.js');

function setup({ embedded = false, fitHeight = false, page = false, coarse = false, platform = 'Linux x86_64' } = {}) {
    coarsePointer = coarse;
    const { doc, win, body } = installDom({ platform });
    globalThis.innerWidth = 800;
    const canvas = doc.createElement('canvas');
    body.append(canvas);
    const events = [];
    const h = bridge.mount(canvas, msg => events.push(JSON.parse(msg)), embedded, fitHeight, page);
    return { doc, win, body, canvas, events, h };
}

function insertAtCaret(textarea, text) {
    const before = textarea.value.slice(0, textarea.selectionStart);
    const after = textarea.value.slice(textarea.selectionEnd);
    const nextCaret = before.length + text.length;
    textarea.value = before + text + after;
    textarea.setSelectionRange(nextCaret, nextCaret, 'forward');
    textarea.dispatchEvent({ type: 'input', isComposing: false });
}

function dispatchKeydown(target, props) {
    let prevented = false;
    target.dispatchEvent({
        type: 'keydown',
        code: '',
        shiftKey: false,
        ctrlKey: false,
        altKey: false,
        metaKey: false,
        repeat: false,
        isComposing: false,
        keyCode: 0,
        preventDefault() { prevented = true; },
        ...props,
    });
    return prevented;
}

function dispatchBeforeInput(target, props) {
    let prevented = false;
    target.dispatchEvent({
        type: 'beforeinput',
        isComposing: false,
        preventDefault() { prevented = true; },
        ...props,
    });
    return prevented;
}

export { bridge, setup, installDom, insertAtCaret, dispatchKeydown, dispatchBeforeInput };
