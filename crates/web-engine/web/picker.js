    let picker = null;
    let typeAhead = null;

    function visibleChoices(e) {
        return collectionItems(e.options).filter(
            o => !o.hidden && !(o.parentElement?.localName === 'optgroup' && o.parentElement.hidden)
        );
    }

    function closePicker() {
        if (!picker) return;
        picker = null;
        dirty();
    }

    function beginPicker(e) {
        const list = visibleChoices(e);
        const first = list.find(o => !inactiveOption(o));
        if (!first) return;
        const selected = selectedChoices(e).find(o => list.includes(o) && !inactiveOption(o));
        picker = { owner: e, highlight: selected || first, top: 0, back: 0, next: 0, visible: 0 };
        typeAhead = null;
        dirty();
    }

    function choose(e, option) {
        if (
            !e.isConnected ||
            e.disabled ||
            !option ||
            !collectionItems(e.options).includes(option) ||
            inactiveOption(option)
        )
            return;
        if (!e.multiple) {
            closePicker();
            if (selectedChoices(e)[0] === option) return;
            setChoices(e, [option]);
        } else option.selected = !option.selected;
        e.dispatchEvent(new Event('input', { bubbles: true }));
        e.dispatchEvent(new Event('change', { bubbles: true }));
    }

    function moveChoice(e, key) {
        const list = visibleChoices(e).filter(o => !inactiveOption(o));
        if (!list.length) return;
        const i = list.indexOf(picker?.highlight || selectedChoices(e)[0]);
        let next;
        if (key === 'Home') next = list[0];
        else if (key === 'End') next = list.at(-1);
        else if (key === 'ArrowDown' || key === 'ArrowRight')
            next = list[Math.min(i + 1, list.length - 1)];
        else if (key === 'ArrowUp' || key === 'ArrowLeft') next = list[Math.max(i - 1, 0)];
        else {
            const now = port.now();
            const c = key.toLowerCase();
            const prefix = typeAhead?.owner === e && now - typeAhead.time <= 750 ? typeAhead.text : '';
            const word = (prefix + c).slice(-48);
            const first = (prefix ? Math.max(i, 0) : i + 1) % list.length;
            for (let j = 0; j < list.length; j++) {
                const item = list[(first + j) % list.length];
                if (item.label.toLowerCase().startsWith(word)) {
                    next = item;
                    break;
                }
            }
            typeAhead = { owner: e, time: now, text: next ? word : '' };
        }
        if (!next) return;
        if (picker) {
            picker.highlight = next;
            dirty();
        } else choose(e, next);
    }

    function pickerKey(e, key, ctrl) {
        if (e?.localName !== 'select' || e.disabled || !rendered(e)) return false;
        if (picker) {
            if (key === 'Escape') {
                closePicker();
                return true;
            }
            if (key === 'Tab') {
                closePicker();
                return false;
            }
            if (key === 'Enter' || key === ' ') {
                choose(e, picker.highlight);
                if (key === 'Enter') closePicker();
                return true;
            }
        }
        if (
            !ctrl &&
            (key.startsWith('Arrow') ||
                key === 'Home' ||
                key === 'End' ||
                (key.length === 1 && key !== ' '))
        ) {
            moveChoice(e, key);
            return true;
        }
        return false;
    }

    function pickerClick(id) {
        if (!picker) return false;
        const p = picker;
        const el = p.owner;
        if (el.isConnected && focusTarget === el && !el.disabled) {
            if (id && (id === p.back || id === p.next)) {
                const list = visibleChoices(el);
                const reverse = id === p.back;
                const start = clamp(
                    p.top + (reverse ? -p.visible : p.visible),
                    0,
                    Math.max(0, list.length - p.visible)
                );
                const block = list.slice(start, start + p.visible);
                p.top = start;
                p.highlight = block.find(o => !inactiveOption(o)) || block[0];
                dirty();
                return true;
            }
            const item = nodes.get(id);
            if (item?.localName === 'option') {
                choose(el, item);
                return true;
            }
        }
        closePicker();
        return true;
    }

    function selectLabel(el) {
        return selectedChoices(el)
            .slice(0, 8)
            .map(o => o.label.slice(0, 256))
            .join(', ');
    }

    function selectBox(el, box, style) {
        box.element = el._id;
        box.nowrap = true;
        box.choice = picker?.owner === el ? 2 : 1;
        const css = box.css;
        if (!css.size?.[0]) {
            const n = collectionItems(el.options).reduce((n, opt) => Math.max(n, opt.label.length), 0);
            const width = clamp(Math.round(n * style.font * 0.57) + 52, 100, 340);
            box.css = { ...css, size: [width, css.size?.[1]], max: css.max || ['100%', null] };
        }
    }
