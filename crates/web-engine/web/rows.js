    function controlRow(el) {
        let atomic = false,
            space = !!el._itemSpacing,
            text = false,
            floating = '',
            cells = 0,
            visible = 0;
        for (const child of el.childNodes) {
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
            if (style.float === 'left' || style.float === 'right') {
                if ((floating && floating !== style.float) || (!floating && visible > 1)) return null;
                floating = style.float;
                continue;
            }
            if (floating) return null;
            if (style.display === 'table-cell') {
                cells++;
                continue;
            }
            if (!/^inline(?:-block|-grid|-flex)?$/.test(style.display)) return null;
            if (interactive.has(child.localName) || style.display !== 'inline') atomic = true;
        }
        if (!visible || (text && (!atomic || floating || cells)) || (cells && cells !== visible))
            return null;
        if (!atomic && !floating && !cells && visible < 2) return null;
        const c = el._computed;
        if (floating || cells)
            return {
                display: 'flex',
                wrap: cells ? 'nowrap' : 'wrap',
                align: cells ? 'stretch' : 'flex-start',
                direction: floating === 'right' ? 'row-reverse' : 'row',
                justify: 'flex-start',
            };
        return {
            display: 'flex',
            wrap: c.raw['white-space'] === 'nowrap' ? 'nowrap' : 'wrap',
            align: 'center',
            justify: c.raw['text-align'],
            gap: [0, space ? Math.round(c.font * 0.28) : 0],
        };
    }
