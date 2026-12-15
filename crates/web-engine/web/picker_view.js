    function paintPicker(enqueue, available) {
        const p = picker;
        if (!p) return;
        const el = p.owner;
        if (
            !el.isConnected ||
            el.disabled ||
            !rendered(el) ||
            el !== document.activeElement ||
            (page.modal && !page.modal.contains(el)) ||
            available < 4
        ) {
            closePicker();
            return;
        }
        const list = visibleChoices(el);
        if (!list.includes(p.highlight)) {
            p.highlight = list.find(o => !inactiveOption(o));
            if (!p.highlight) {
                closePicker();
                return;
            }
        }
        const selected = new Set(selectedChoices(el));
        const bounds = elementRect(el);
        const row = 30;
        const total = list.length;
        const max = Math.min(10, available - 1, Math.max(3, Math.floor((page.height - 26) / row)));
        const pages = total > max;
        const visible = pages ? max - 2 : total;
        const active = list.indexOf(p.highlight);
        const n = list.reduce((n, opt) => Math.max(n, opt.label.length), 0);
        const width = Math.min(
            page.width - 16,
            Math.max(bounds?.width || 0, clamp(54 + n * 8, 152, 390))
        );
        const height = (pages ? max : total) * row + 10;
        let x = 8,
            y = 8;
        if (bounds?.width && bounds.bottom >= 0 && bounds.top <= page.height) {
            x = clamp(bounds.left, 8, page.width - width - 8);
            const below = bounds.bottom + 4;
            const above = bounds.top - height - 4;
            y =
                below + height <= page.height - 8 || above < 8
                    ? clamp(below, 8, page.height - height - 8)
                    : above;
        } else {
            x = (page.width - width) / 2;
            y = (page.height - height) / 2;
        }
        p.visible = visible;
        p.top = clamp(p.top, Math.max(0, active - visible + 1), Math.min(active, total - visible));
        p.back = pages && p.top > 0 ? 65532 : 0;
        p.next = pages && p.top + visible < total ? 65533 : 0;
        const dark = page.dark;
        const surface = dark ? 0xff28292d : 0xffffffff;
        const ink = dark ? 0xfff0f0f3 : 0xff20242a;
        const subdued = dark ? 0xffa8aab0 : 0xff6d727d;
        const stroke = dark ? 0xff5d6066 : 0xffaeb3bd;
        const parent = enqueue({
            parent: 0,
            stack: topLayerLevel,
            css: {
                position: 'fixed',
                inset: [Math.round(y), null, null, Math.round(x)],
                size: [Math.round(width), height],
                padding: [4, 4, 4, 4],
                border: 1,
            },
            background: surface,
            stroke,
            radius: 7,
            shield: true,
        });

        function item(node, text, focused, chosen, dim) {
            const color = dim ? subdued : focused ? 0xffffffff : ink;
            const label = clean(text).replace(/\s+/g, ' ').trim();
            const limit = Math.max(9, Math.floor((width - 47) / 8));
            const shown =
                label.length > limit ? label.slice(0, boundary(label, limit - 1)) + '…' : label;
            enqueue({
                parent,
                node,
                css: { size: [null, row], padding: [0, 8, 0, 8] },
                line: 20,
                nowrap: true,
                middle: true,
                radius: 4,
                background: focused ? 0xff265fc8 : 0,
                runs: [{ text: (chosen ? '✓  ' : '') + shown, color, font: chosen ? 6 : 5 }],
            });
        }

        if (pages) item(p.back, '↑  Previous', false, false, !p.back);
        for (const option of list.slice(p.top, p.top + visible)) {
            const inactive = !!inactiveOption(option);
            if (!inactive) nodes.set(option._id, option);
            item(
                inactive ? 0 : option._id,
                option.label,
                p.highlight === option && !inactive,
                selected.has(option),
                inactive
            );
        }
        if (pages) item(p.next, '↓  Next', false, false, !p.next);
    }
