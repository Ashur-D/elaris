const MAX_IMAGE_PIXELS = 64 * 1024 * 1024;

function isRasterImageType(type) {
    if (typeof type !== 'string') return false;
    const t = type.toLowerCase();
    return t.startsWith('image/') && t !== 'image/svg+xml';
}

export function findClipboardImageFile(items, files) {
    const list = [...(items ?? [])];
    const pngItem = list.find(i => i.kind === 'file' && String(i.type ?? '').toLowerCase() === 'image/png');
    if (pngItem) return pngItem.getAsFile?.() ?? undefined;
    const otherItem = list.find(i => i.kind === 'file' && isRasterImageType(i.type));
    if (otherItem) return otherItem.getAsFile?.() ?? undefined;
    if (!list.length && files?.length) {
        const fl = [...files];
        return fl.find(f => String(f.type ?? '').toLowerCase() === 'image/png') ?? fl.find(f => isRasterImageType(f.type));
    }
    return undefined;
}

export function installDrop(h, listen) {
    const { canvas, a11y, page, send } = h;
    // File drags and drops over the canvas (or mirrored a11y layer) route first to hit-tested
    // Rune `El::on_drop_file_handles` targets (with hover/move/feedback), falling back to
    // focused text-field paste (#2157) only when no Rune drop target claims the drop.
    // Elsewhere preventDefault keeps the browser from navigating away to open the file.
    const hasDraggedFiles = event => {
        const dt = event.dataTransfer;
        if (!dt) return false;
        const types = dt.types;
        if (types) {
            if (typeof types.includes === 'function' && types.includes('Files')) return true;
            if (typeof types.contains === 'function' && types.contains('Files')) return true;
            if (typeof types[Symbol.iterator] === 'function' && Array.from(types).includes('Files')) return true;
        }
        return (dt.files?.length ?? 0) > 0;
    };
    const dragPoint = event => {
        if (!Number.isFinite(event.clientX) || !Number.isFinite(event.clientY)) return null;
        if (page) return { x: event.clientX, y: event.clientY };
        const r = canvas.getBoundingClientRect?.() ?? { left: 0, top: 0 };
        return { x: event.clientX - r.left, y: event.clientY - r.top };
    };
    const dragMeta = event => ({
        shift: !!event.shiftKey,
        ctrl: !!event.ctrlKey,
        alt: !!event.altKey,
        meta: !!event.metaKey,
        allowed: String(event.dataTransfer?.effectAllowed || 'all'),
    });
    const isDropSurface = target =>
        target === canvas || target === a11y || (typeof Node !== 'undefined' && target instanceof Node && a11y.contains(target));
    const onFileDragOver = event => {
        if (!hasDraggedFiles(event)) return;
        event.preventDefault();
        h.fileDragActive = true;
        h.dropEffect = '';
        const pt = dragPoint(event);
        const payload = { kind: 'file_drag_over', ...dragMeta(event) };
        if (pt) { payload.x = pt.x; payload.y = pt.y; }
        send(payload);
        const effect = h.dropEffect;
        h.dropEffect = '';
        if (effect && effect !== 'none') {
            event.dataTransfer.dropEffect = effect;
        } else {
            event.dataTransfer.dropEffect = h.key ? 'copy' : 'none';
        }
    };
    const onFileDragLeave = event => {
        if (!h.fileDragActive || isDropSurface(event.relatedTarget)) return;
        h.fileDragActive = false;
        send({ kind: 'file_drag_leave' });
    };
    const onFileDrop = async event => {
        const fileList = event.dataTransfer?.files;
        const file = fileList?.[0];
        if (!file) {
            if (h.fileDragActive) {
                h.fileDragActive = false;
                send({ kind: 'file_drag_leave' });
            }
            return;
        }
        event.preventDefault();
        h.fileDragActive = false;
        // Snapshot the `FileList` synchronously before any `await` (browsers clear it once `drop` yields).
        const rawFiles = [...fileList].slice(0, MAX_DROP_FILES);
        const dropped = offerPickedFiles(rawFiles.map(f => ({
            kind: 'read',
            file: f,
            name: f.name ?? '',
            type: f.type ?? '',
            size: typeof f.size === 'number' ? f.size : undefined,
        })));
        h.dropClaimed = false;
        const pt = dragPoint(event);
        const payload = { kind: 'file_drop', files: dropped, ...dragMeta(event) };
        if (pt) { payload.x = pt.x; payload.y = pt.y; }
        send(payload, () => settlePickedFiles(dropped));
        const claimed = h.dropClaimed;
        h.dropClaimed = false;
        if (claimed || !h.key) return;
        // No Rune drop target claimed the drop: fall back to pasting into the focused text field.
        const files = h.field === h.password ? [] : offerFiles(rawFiles);
        if (h.field !== h.password && isRasterImageType(file.type)) {
            h.image = file;
            try {
                send({ kind: 'paste', text: '', html: '', image: true, files }, () => settleFiles(files));
            } finally {
                if (h.syncing) queueMicrotask(() => { h.image = undefined; });
                else h.image = undefined;
            }
            return;
        }
        // Only a small text file is read as text; a bigger one arrives as a handle alone.
        const text = file.size <= MAX_DROP_TEXT && (file.type.startsWith('text/') || !file.type);
        let content = '';
        try { if (text) content = await file.text(); } catch { content = ''; }
        // Nothing to paste (a PDF dropped on a password field, say): leave the field as it is.
        if (!content && !files.length) return;
        send({ kind: 'paste', text: content, html: '', image: false, files }, () => settleFiles(files));
    };
    for (const target of [canvas, a11y]) {
        listen(target, 'dragenter', onFileDragOver);
        listen(target, 'dragover', onFileDragOver);
        listen(target, 'dragleave', onFileDragLeave);
        listen(target, 'drop', onFileDrop);
    }
}

// Drop effect chosen synchronously by a hit-tested Rune drop target during `dragenter`/`dragover`.
export function syncDrop(h, effect) {
    h.dropEffect = String(effect || '');
}

// Whether a hit-tested Rune drop target claimed the `file_drop` event it just heard.
export function syncDropClaimed(h, claimed) {
    h.dropClaimed = !!claimed;
}

// Browser `File` handles a paste or drop offered the focused field, by id, for
// `rune::clipboard::WebFile`: Rust holds only the id, name, type and size. Nothing is read
// until the app asks. Rust claims each handle while it handles the event (`claimWebFile`) and
// releases it when its last `WebFile` drops; `settleFiles` lets go of any handle the event
// offered but Rust didn't claim (a paste Rust dropped), so no handle outlives both.
const MAX_WEB_FILES = 32;
// Maximum files offered in a single canvas `file_drop` to `El::on_drop_file_handles`.
const MAX_DROP_FILES = 1024;
// The largest dropped text file whose contents a drop pastes as text (1 MiB).
const MAX_DROP_TEXT = 1048576;
const webFiles = new Map();
let nextWebFile = 1;
export function offerFiles(files) {
    const out = [];
    for (const file of [...(files ?? [])].slice(0, MAX_WEB_FILES)) {
        const id = nextWebFile++;
        webFiles.set(id, { file, claimed: false });
        out.push({ id, name: file.name ?? '', type: file.type ?? '', size: file.size ?? 0 });
    }
    return out;
}
export function settleFiles(offered) {
    for (const { id } of offered) if (webFiles.get(id)?.claimed === false) webFiles.delete(id);
}

export function claimWebFile(id) {
    const entry = webFiles.get(id);
    if (!entry || entry.claimed) return false;
    entry.claimed = true;
    return true;
}

export function webFile(id) { return webFiles.get(id)?.file; }

export function releaseWebFile(id) { webFiles.delete(id); }

export async function readWebFile(id, max) {
    const file = webFiles.get(id)?.file;
    return file && file.size <= max ? new Uint8Array(await file.arrayBuffer()) : undefined;
}

async function transcodePastedImage(file, max) {
    if (typeof globalThis.createImageBitmap !== 'function') return undefined;
    let bitmap;
    try {
        bitmap = await globalThis.createImageBitmap(file);
    } catch {
        return undefined;
    }
    try {
        const w = bitmap.width | 0, bh = bitmap.height | 0;
        if (w <= 0 || bh <= 0 || w * bh > MAX_IMAGE_PIXELS) return undefined;
        let canvas, ctx;
        if (typeof globalThis.OffscreenCanvas === 'function') {
            canvas = new globalThis.OffscreenCanvas(w, bh);
            ctx = canvas.getContext('2d');
        } else if (typeof globalThis.document?.createElement === 'function') {
            canvas = globalThis.document.createElement('canvas');
            canvas.width = w;
            canvas.height = bh;
            ctx = canvas.getContext('2d');
        }
        if (!ctx) return undefined;
        ctx.drawImage(bitmap, 0, 0);
        let out = null;
        if (typeof canvas.convertToBlob === 'function') {
            out = await canvas.convertToBlob({ type: 'image/png' });
        } else if (typeof canvas.toBlob === 'function') {
            out = await new Promise((resolve) => canvas.toBlob(resolve, 'image/png'));
        }
        return out && out.size > 0 && out.size <= max ? new Uint8Array(await out.arrayBuffer()) : undefined;
    } catch {
        return undefined;
    } finally {
        bitmap.close?.();
    }
}

export async function pastedImage(h, max) {
    const file = h.image;
    h.image = undefined;
    if (!file) return undefined;
    const type = String(file.type ?? '').toLowerCase();
    if (!type || type === 'image/png') {
        return file.size <= max ? new Uint8Array(await file.arrayBuffer()) : undefined;
    }
    if (isRasterImageType(type)) return transcodePastedImage(file, max);
    return undefined;
}

// Browser file handles opened through `Tx::pick_file`, `Tx::pick_files`, and
// `Tx::pick_save_file`: Rust holds only the id and display name; nothing is read until the
// app asks, and the last `FileHandle` clone dropping calls `releasePickedFile(id)`.
const pickedFiles = new Map();
let nextPickedFile = 1;

const MIME_PATTERN_RE = /^[a-z0-9!#$%&'+.^_`|~-]+\/(?:\*|[a-z0-9!#$%&'+.^_`|~-]+)$/i;

function parsePickerFilterEntry(raw) {
    const trimmed = String(raw ?? "").trim();
    if (!trimmed || trimmed === "*" || trimmed === "*.*" || trimmed === "*/*") return null;
    if (trimmed.includes("/")) {
        return MIME_PATTERN_RE.test(trimmed) ? { kind: "mime", value: trimmed.toLowerCase() } : null;
    }
    const ext = trimmed.replace(/^[* .]+/, "").trim();
    return ext && ext !== "*" ? { kind: "ext", value: `.${ext}` } : null;
}

function formatPickerAccept(filters) {
    const tokens = [];
    for (const f of filters ?? []) {
        for (const raw of f?.extensions ?? []) {
            const parsed = parsePickerFilterEntry(raw);
            if (parsed) tokens.push(parsed.value);
        }
    }
    return [...new Set(tokens)].join(",");
}

function formatFsaTypes(filters) {
    const out = [];
    for (const f of filters ?? []) {
        const mimes = [];
        const exts = [];
        for (const raw of f?.extensions ?? []) {
            const parsed = parsePickerFilterEntry(raw);
            if (!parsed) continue;
            if (parsed.kind === "mime") mimes.push(parsed.value);
            else exts.push(parsed.value);
        }
        const uniqueMimes = [...new Set(mimes)];
        const uniqueExts = [...new Set(exts)];
        if (!uniqueMimes.length && !uniqueExts.length) continue;
        const accept = {};
        if (uniqueMimes.length) {
            uniqueMimes.forEach((mime, i) => {
                accept[mime] = i === 0 ? uniqueExts : [];
            });
        } else {
            accept["application/octet-stream"] = uniqueExts;
        }
        const description = String(f?.name ?? "").trim() || [...uniqueMimes, ...uniqueExts].join(", ");
        out.push({ description, accept });
    }
    return out;
}

function offerPickedFiles(entries) {
    const out = [];
    for (const entry of entries) {
        const id = nextPickedFile++;
        pickedFiles.set(id, Object.assign({ claimed: false }, entry));
        const item = { id, name: entry.name ?? "" };
        const type = entry.type ?? entry.file?.type ?? "";
        if (type) item.type = type;
        const size = typeof entry.size === "number"
            ? entry.size
            : (typeof entry.file?.size === "number" ? entry.file.size : undefined);
        if (size !== undefined) item.size = size;
        out.push(item);
    }
    return out;
}

function settlePickedFiles(offered) {
    for (const { id } of offered) {
        if (pickedFiles.get(id)?.claimed === false) pickedFiles.delete(id);
    }
}

export function openFilePicker(h, id, kind, multiple, filtersJson, fileName, title = "") {
    h.cancelFilePicker?.();
    let filters = [];
    try { filters = JSON.parse(filtersJson || "[]"); } catch { filters = []; }
    const sendDeferred = (event, after) => {
        queueMicrotask(() => {
            if (h.disposed) { after?.(); return; }
            h.send(event, after);
        });
    };
    if (kind === "save") {
        const suggestedName = String(fileName || "").trim() || "download";
        if (typeof globalThis.showSaveFilePicker === "function") {
            const opts = { suggestedName };
            const types = formatFsaTypes(filters);
            if (types.length) opts.types = types;
            let cancelled = false;
            h.cancelFilePicker = () => { cancelled = true; h.cancelFilePicker = null; };
            let promise;
            try {
                promise = globalThis.showSaveFilePicker(opts);
            } catch (err) {
                h.cancelFilePicker = null;
                sendDeferred({ kind: "file_dialog", id, error: String(err?.message || err || "save file picker failed") });
                return;
            }
            Promise.resolve(promise).then((handle) => {
                h.cancelFilePicker = null;
                if (cancelled || h.disposed) return;
                const name = handle?.name || suggestedName;
                const offered = offerPickedFiles([{ kind: "save-fsa", handle, name }]);
                h.send({ kind: "file_dialog", id, files: offered }, () => settlePickedFiles(offered));
            }, (err) => {
                h.cancelFilePicker = null;
                if (cancelled || h.disposed) return;
                if (err?.name === "AbortError") {
                    h.send({ kind: "file_dialog", id, cancel: true });
                } else {
                    h.send({ kind: "file_dialog", id, error: String(err?.message || err || "save file picker failed") });
                }
            });
            return;
        }
        const offered = offerPickedFiles([{ kind: "save-download", name: suggestedName }]);
        sendDeferred({ kind: "file_dialog", id, files: offered }, () => settlePickedFiles(offered));
        return;
    }
    if (typeof document?.createElement !== "function") {
        sendDeferred({ kind: "file_dialog", id, error: "file picker is unavailable in this browser environment" });
        return;
    }
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = !!multiple;
    const label = String(title ?? "").trim() || (multiple ? "Choose files" : "Choose file");
    input.setAttribute("aria-label", label);
    const accept = formatPickerAccept(filters);
    if (accept) input.accept = accept;
    input.style.cssText = "position:fixed;left:-9999px;top:-9999px;width:1px;height:1px;opacity:0;pointer-events:none;";
    document.body?.append?.(input);
    let settled = false;
    let focusTimer = 0;
    const cleanup = () => {
        if (focusTimer) { clearTimeout(focusTimer); focusTimer = 0; }
        globalThis.window?.removeEventListener?.("focus", onFocus);
        input.remove?.();
        if (h.cancelFilePicker === abort) h.cancelFilePicker = null;
    };
    const abort = () => {
        settled = true;
        cleanup();
    };
    const finishCancel = () => {
        if (settled) return;
        settled = true;
        cleanup();
        if (!h.disposed) h.send({ kind: "file_dialog", id, cancel: true });
    };
    const onFocus = () => {
        if (settled) return;
        if (focusTimer) clearTimeout(focusTimer);
        focusTimer = setTimeout(() => {
            focusTimer = 0;
            if (!settled && !(input.files?.length)) finishCancel();
        }, 300);
    };
    input.addEventListener("change", () => {
        if (settled) return;
        settled = true;
        const list = [...(input.files ?? [])];
        cleanup();
        if (!list.length) {
            if (!h.disposed) h.send({ kind: "file_dialog", id, cancel: true });
            return;
        }
        const offered = offerPickedFiles(list.map(file => ({ kind: "read", file, name: file.name ?? "" })));
        if (!h.disposed) h.send({ kind: "file_dialog", id, files: offered }, () => settlePickedFiles(offered));
        else settlePickedFiles(offered);
    });
    input.addEventListener("cancel", finishCancel);
    globalThis.window?.addEventListener?.("focus", onFocus);
    h.cancelFilePicker = abort;
    try {
        input.click();
    } catch (err) {
        settled = true;
        cleanup();
        sendDeferred({ kind: "file_dialog", id, error: String(err?.message || err || "failed to open file picker") });
    }
}

export function claimPickedFile(id) {
    const entry = pickedFiles.get(id);
    if (!entry || entry.claimed) return false;
    entry.claimed = true;
    return true;
}

export function pickedFile(id) {
    const entry = pickedFiles.get(id);
    return entry?.file ?? entry?.handle;
}

export function releasePickedFile(id) {
    pickedFiles.delete(id);
}

export async function readPickedFile(id) {
    const entry = pickedFiles.get(id);
    if (!entry) return undefined;
    if (entry.kind === "read" && entry.file) {
        return new Uint8Array(await entry.file.arrayBuffer());
    }
    if (entry.kind === "save-fsa" && entry.handle) {
        const file = await entry.handle.getFile();
        return new Uint8Array(await file.arrayBuffer());
    }
    throw new Error("this browser file handle is write-only");
}

export async function writePickedFile(id, bytes) {
    const entry = pickedFiles.get(id);
    if (!entry) throw new Error("browser file handle is no longer available");
    if (entry.kind === "save-fsa" && entry.handle) {
        const writable = await entry.handle.createWritable();
        try {
            await writable.write(bytes);
            await writable.close();
        } catch (err) {
            try { await writable.abort?.(); } catch {}
            throw err;
        }
        return;
    }
    if (entry.kind === "save-download") {
        const blob = new Blob([bytes]);
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = entry.name || "download";
        a.style.cssText = "position:fixed;left:-9999px;top:-9999px;opacity:0;";
        document.body?.append?.(a);
        try { a.click(); } finally { a.remove?.(); }
        setTimeout(() => URL.revokeObjectURL(url), 1000);
        return;
    }
    throw new Error("browser <input type=\"file\"> handles are read-only");
}
