(() => {
    'use strict';
    const port = globalThis.__lumen;
    delete globalThis.__lumen;
    const stringify = JSON.stringify.bind(JSON);
    const arrayFrom = Array.from.bind(Array);
    const parseJSON = JSON.parse.bind(JSON);
    const LIMIT = Object.freeze({
        nodes: 5120,
        markup: 4096,
        textLeaves: 1536,
        scriptLeaves: 2048,
        markers: 5120,
        depth: 44,
        shadowRoots: 128,
        get styles() {
            if (page.local) return 768;
            return page.scripts ? 2048 : 1536;
        },
        timers: 64,
        inline: 256 * 1024,
        objectBytes: 512 * 1024,
        resources: 24,
        attempts: 48,
        modules: 96,
        transfers: 3,
        smallAssets: 12,
        thumbnails: 6,
        moduleBytes: 1792 * 1024,
        sheetURL: 1536,
        scripts: 96,
        text: 45000,
        get boxes() {
            return page.scripts && !page.local ? 1280 : 704;
        },
    });
    const page = {
        width: 800,
        height: 480,
        dark: false,
        location: null,
        scripts: false,
        version: 0,
        parsed: false,
        noStyle: false,
        local: true,
        dirty: true,
        keyboard: false,
        loaded: false,
        hovered: null,
    };
    const stats = {
        ready: 0,
        missing: 0,
        reference: 0,
        type: 0,
        other: 0,
        failed: 0,
        reason: 0,
        sheets: 0,
        unavailable: 0,
        modules: 0,
        rejectedModules: 0,
        moduleStage: 0,
    };
    const nodes = new Map();
    const styles = [];
    let lastId = 0;
    let textLeaves = 0;
    let markerLeaves = 0;
    let scriptLeaves = 0;

    function nodeLimit(base = LIMIT.nodes) {
        return base + textLeaves + markerLeaves + scriptLeaves;
    }

    const NativeWeakRef = globalThis.WeakRef;
    const dereference = NativeWeakRef && Function.call.bind(NativeWeakRef.prototype.deref);
    const transientNodes = [];
    let retiredNodes = 0;
    let lastSweep = 0;

    function idLimit(base = LIMIT.nodes) {
        return Math.min(32767, nodeLimit(base) + retiredNodes);
    }

    function reclaimNodes(now) {
        if (!transientNodes.length || lastId + 1536 < idLimit() || now < lastSweep + 100) return;
        lastSweep = now;
        let kept = 0;
        for (let i = 0; i < transientNodes.length; i++) {
            const ref = transientNodes[i];
            if (dereference(ref)) transientNodes[kept++] = ref;
        }
        retiredNodes += transientNodes.length - kept;
        transientNodes.length = kept;
    }

    let document;
    let styleReads = null;
    const dirty = () => {
        styleReads = null;
        page.dirty = true;
        page.edit = null;
        page.hoverOnly = false;
        page.moveLink = null;
    };

    function dirtyField(element) {
        if (element !== page.retained || (page.dirty && page.edit !== element)) {
            dirty();
            return;
        }
        page.edit = element;
        page.dirty = true;
    }

    const clamp = (x, min, max) => Math.min(max, Math.max(min, Number(x) || 0));
    const camel = s => s.replace(/-([a-z])/g, (_, c) => c.toUpperCase());
    const hyphen = s => String(s).replace(/[A-Z]/g, c => '-' + c.toLowerCase());
    const clean = s =>
        String(s).replace(
            /[\x00-\x08\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069\ud800-\udfff]/gu,
            c => (c.charCodeAt(0) >= 0xd800 ? '\ufffd' : '')
        );
    const define = (name, value) =>
        Object.defineProperty(globalThis, name, {
            value,
            writable: true,
            configurable: true,
            enumerable: true,
        });

    function defineInterface(cls) {
        Object.defineProperty(cls.prototype, Symbol.toStringTag, {
            value: cls.name,
            configurable: true,
        });
        define(cls.name, cls);
    }

    function attempt(callback) {
        try {
            return callback();
        } catch (_) {
            return undefined;
        }
    }
