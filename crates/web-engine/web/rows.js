    function mixedFloatRow(el, space) {
        const c = el._computed;
        if (c.raw.direction === 'rtl') return null;
        const left = [],
            right = [],
            inline = [];
        for (const child of flatChildren(el)) {
            const style = child._computed?.raw;
            if (!style || topLayers.has(child)) continue;
            if (style.float === 'left') left.push(child);
            else if (style.float === 'right') right.push(child);
            else inline.push(child);
        }
        const alignment = c.raw['text-align'];
        const center = alignment === 'center';
        const end = alignment === 'right' || alignment === 'end';
        if (inline.length && (center || end)) left.push(null);
        if (!inline.length || center || (right.length && !end)) inline.push(null);
        const items = left.concat(inline, right.reverse());
        return { css: { ...inlineRow(c, space), justify: 'flex-start' }, items };
    }

    function controlRow(el) {
        let atomic = false,
            space = !!el._itemSpacing,
            text = false,
            left = 0,
            right = 0,
            cells = 0,
            visible = 0;
        for (const child of flatChildren(el)) {
            if (child.nodeType === 3) {
                if (/\S/.test(child.data)) text = true;
                if (/\s$/.test(child.data)) space = true;
                continue;
            }
            const style = child._computed?.raw;
            if (!style || topLayers.has(child)) continue;
            if (
                child.localName === 'br' ||
                style.position === 'fixed' ||
                style.position === 'absolute' ||
                (style.clear && style.clear !== 'none')
            )
                return null;
            visible++;
            if (style.float === 'left') {
                left++;
                continue;
            }
            if (style.float === 'right') {
                right++;
                continue;
            }
            if (style.display === 'table-cell') {
                cells++;
                continue;
            }
            if (!/^inline(?:-block|-grid|-flex)?$/.test(style.display)) return null;
            if (interactive.has(child.localName) || style.display !== 'inline') atomic = true;
        }
        const floating = left + right;
        if (!visible || (text && (!atomic || floating || cells)) || (cells && cells !== visible))
            return null;
        if (!atomic && !floating && !cells && visible < 2) return null;
        const c = el._computed;
        if (floating && left !== visible && right !== visible) return mixedFloatRow(el, space);
        if (floating || cells)
            return {
                css: {
                    display: 'flex',
                    wrap: cells ? 'nowrap' : 'wrap',
                    align: cells ? 'stretch' : 'flex-start',
                    direction: right ? 'row-reverse' : 'row',
                    justify: 'flex-start',
                },
            };
        return { css: inlineRow(c, space) };
    }

    function inlineRow(c, space) {
        return {
            display: 'flex',
            wrap: c.raw['white-space'] === 'nowrap' ? 'nowrap' : 'wrap',
            align: 'center',
            justify: c.raw['text-align'],
            gap: [0, space ? Math.round(c.font * 0.28) : 0],
        };
    }

    function lineControl(child) {
        if (!interactive.has(child.localName) || child.localName === 'summary' || topLayers.has(child))
            return false;
        const raw = child._computed?.raw;
        return (
            raw &&
            /^inline(?:-block|-grid|-flex)?$/.test(raw.display) &&
            !/^(?:absolute|fixed)$/.test(raw.position) &&
            !/^(left|right)$/.test(raw.float) &&
            (!raw.clear || raw.clear === 'none')
        );
    }

    function controlSequence(children, first, style, hasSpace) {
        let last = first;
        let space = hasSpace;
        for (let i = first + 1; i < children.length; i++) {
            const item = children[i];
            if (item.nodeType === 3) {
                if (/\S/.test(item.data)) break;
                space ||= !!item.data;
            } else if (lineControl(item)) {
                last = i;
            } else if (item._computed && !topLayers.has(item)) {
                break;
            }
        }
        if (last > first) return { last, css: inlineRow(style, space) };
    }
