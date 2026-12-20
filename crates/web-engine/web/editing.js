    const ranges = new WeakMap();

    function boundary(text, offset) {
        let i = Math.trunc(clamp(offset, 0, text.length));
        if (
            i > 0 &&
            i < text.length &&
            text.charCodeAt(i) >= 0xdc00 &&
            text.charCodeAt(i) <= 0xdfff &&
            text.charCodeAt(i - 1) >= 0xd800 &&
            text.charCodeAt(i - 1) <= 0xdbff
        )
            --i;
        return i;
    }

    function fieldValue(el, value) {
        let s = String(value ?? '');
        if (el.localName === 'textarea') s = s.replace(/\r\n?/g, '\n');
        else if (el.localName === 'input') s = s.replace(/[\r\n]/g, '');
        return s.slice(0, boundary(s, 4096));
    }

    function range(el) {
        const s = el.value;
        const r = ranges.get(el);
        const anchor = boundary(s, r?.anchor ?? s.length);
        const caret = boundary(s, r?.caret ?? s.length);
        return { anchor, caret, start: Math.min(anchor, caret), end: Math.max(anchor, caret) };
    }

    function selectRange(el, anchor, caret) {
        const s = el.value;
        ranges.set(el, { anchor: boundary(s, anchor), caret: boundary(s, caret) });
        dirtyField(el);
    }

    function editable(e) {
        return (
            !!e &&
            !controlDisabled(e) &&
            !e.readOnly &&
            (e.localName === 'textarea' ||
                (e.localName === 'input' &&
                    ['', 'text', 'number', 'search', 'url', 'email', 'tel'].includes(
                        e.type.toLowerCase()
                    )))
        );
    }

    function concealed(style) {
        const visibility = style?.raw.visibility;
        return visibility === 'hidden' || visibility === 'collapse';
    }

    function rendered(e) {
        if (!e?.isConnected || !e._computed || concealed(e._computed)) return false;
        let depth = 0;
        for (let at = flatParent(e); at; at = flatParent(at))
            if (!at._computed || ++depth > LIMIT.depth) return false;
        return true;
    }

    function focus(element, byKey = false) {
        const previous = focusTarget;
        element = element || activeDialog() || document.body;
        if (activeDialog() && !activeDialog().contains(element)) return;
        const jump =
            page.keepLinks && byKey && !page.dirty && element.localName === 'a' && !!element.href;
        if (page.keyboard !== byKey) {
            page.keyboard = byKey;
            dirty();
        }
        if (previous === element) return;
        closePicker();
        typeAhead = null;
        focusTarget = element;
        if (interactions.focus) restyle(previous, element);
        const related =
            !shadowCount ||
            (previous && treeRoot(previous) === document && treeRoot(element) === document);
        if (previous) {
            const options = { composed: true, relatedTarget: related ? element : null };
            previous.dispatchEvent(new FocusEvent('blur', options));
            previous.dispatchEvent(new FocusEvent('focusout', { ...options, bubbles: true }));
            if (editable(previous) && previous._entryValue !== previous.value)
                previous.dispatchEvent(new Event('change', { bubbles: true }));
        }
        if (editable(element)) element._entryValue = element.value;
        if (element === focusTarget) {
            const options = { composed: true, relatedTarget: related ? previous : null };
            element.dispatchEvent(new FocusEvent('focus', options));
            if (element === focusTarget)
                element.dispatchEvent(new FocusEvent('focusin', { ...options, bubbles: true }));
        }
        dirty();
        if (jump) page.moveLink = element;
    }

    function tabFocus(active, reverse) {
        const order = n => Number(n.getAttribute('tabindex')) || 0;
        let items = page.scripts ? null : page.tabStops;
        if (!items) {
            items = [];
            let sort = false;
            walkTree(
                page.modal && !page.menu ? page.modal : document,
                n => {
                    if (
                        n.nodeType !== 1 ||
                        !n._computed ||
                        (page.menu && !insideModal(n)) ||
                        controlDisabled(n) ||
                        (page.drawn && !page.drawn[n._id])
                    )
                        return;
                    if (
                        !interactive.has(n.localName) &&
                        !(
                            n.localName === 'a' &&
                            (n.hasAttribute('href') || (page.scripts && listens(n)))
                        ) &&
                        !n.hasAttribute('tabindex')
                    )
                        return;
                    if (n.localName === 'input' && n.type.toLowerCase() === 'password') return;
                    const index = order(n);
                    if (index < 0 || !rendered(n)) return;
                    if (index > 0) sort = true;
                    items.push(n);
                },
                flatChildren
            );
            if (sort) items.sort((a, b) => (order(a) || Infinity) - (order(b) || Infinity));
            if (!page.scripts) page.tabStops = items;
        }
        if (!items.length) return;
        const i = items.indexOf(active);
        const next =
            i < 0
                ? reverse
                    ? items.length - 1
                    : 0
                : (i + (reverse ? -1 : 1) + items.length) % items.length;
        focus(items[next], true);
    }

    function moveVertical(s, pos, up) {
        const start = s.slice(0, pos).lastIndexOf('\n') + 1;
        if (up) {
            if (!start) return 0;
            const prev = s.slice(0, start - 1).lastIndexOf('\n') + 1;
            return Math.min(prev + pos - start, start - 1);
        }
        const next = s.indexOf('\n', pos);
        if (next < 0) return s.length;
        const end = s.indexOf('\n', next + 1);
        return Math.min(next + 1 + pos - start, end < 0 ? s.length : end);
    }

    function edit(e, key, shift, ctrl) {
        const s = e.value;
        const { anchor, caret, start, end } = range(e);
        const left = at => boundary(s, at - 1);
        const right = at => Math.min(s.length, at + (s.codePointAt(at) > 65535 ? 2 : 1));
        if (ctrl) {
            if (key.toLowerCase() === 'a') e.select();
            return;
        }
        let to;
        switch (key) {
            case 'ArrowLeft':
                to = !shift && start !== end ? start : left(caret);
                break;
            case 'ArrowRight':
                to = !shift && start !== end ? end : right(caret);
                break;
            case 'ArrowUp':
            case 'ArrowDown':
                to = moveVertical(s, caret, key === 'ArrowUp');
                break;
            case 'Home':
                to = s.slice(0, caret).lastIndexOf('\n') + 1;
                break;
            case 'End':
                to = s.indexOf('\n', caret);
                if (to < 0) to = s.length;
                break;
        }
        if (to !== undefined) {
            selectRange(e, shift ? anchor : to, to);
            return;
        }
        let a = start,
            b = end,
            insert = '',
            inputType = 'insertText';
        if (key === 'Backspace') {
            if (a === b) a = left(a);
            inputType = 'deleteContentBackward';
        } else if (key === 'Delete') {
            if (a === b) b = right(b);
            inputType = 'deleteContentForward';
        } else if (key === 'Enter' && e.localName === 'textarea') {
            insert = '\n';
            inputType = 'insertLineBreak';
        } else if (key === 'Enter') {
            if (e.id === 'filter' && page.location.href === 'lumen://home') submitHome();
            else submitForm(e, true);
            return;
        } else if (key >= ' ' && [...key].length === 1) insert = key;
        else return;
        const max = e.getAttribute('maxlength');
        const limit = max !== null && /^\d+$/.test(max) ? Math.min(4096, Number(max)) : 4096;
        if ((insert && s.length - (b - a) + insert.length > limit) || (!insert && a === b)) return;
        const options = { composed: true, bubbles: true, data: insert || null, inputType };
        if (
            !e.dispatchEvent(new InputEvent('beforeinput', { ...options, cancelable: true })) ||
            e.value !== s ||
            !editable(e) ||
            e !== focusTarget
        )
            return;
        e.value = s.slice(0, a) + insert + s.slice(b);
        selectRange(e, a + insert.length, a + insert.length);
        if (lastId > 1024 && e === page.retained) page.typed = e;
        e.dispatchEvent(new InputEvent('input', options));
    }

    function keyInput(key, mods, scan) {
        let e = focusTarget || document.body;
        if (!insideModal(e)) e = page.modal;
        if (['Left', 'Right', 'Up', 'Down'].includes(key)) key = 'Arrow' + key;
        const shift = !!(mods & 1),
            ctrl = !!(mods & 2);
        const code = keyPosition(key, scan);
        const keyCode = legacyCode(key, code);
        const options = {
            key,
            code,
            keyCode,
            which: keyCode,
            modifierCapsLock: !!(mods & 8),
            location: code.startsWith('Numpad') ? KeyboardEvent.DOM_KEY_LOCATION_NUMPAD : 0,
            view: globalThis,
            composed: true,
            bubbles: true,
            cancelable: true,
            shiftKey: shift,
            ctrlKey: ctrl,
        };
        const down = new KeyboardEvent('keydown', options);
        down.repeat = !!(mods & 4);
        if (e.dispatchEvent(down)) {
            if (pickerKey(e, key, ctrl)) {
                e.dispatchEvent(new KeyboardEvent('keyup', options));
                return;
            }
            if (key === 'Escape') escapeLayer();
            else if (key === 'Tab') tabFocus(e, shift);
            else if (editable(e) && rendered(e)) edit(e, key, shift, ctrl);
            else if ((key === 'Enter' || key === ' ') && e !== document.body)
                activate(e, undefined, true, true);
        }
        e.dispatchEvent(new KeyboardEvent('keyup', options));
    }
