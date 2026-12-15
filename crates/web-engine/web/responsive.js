    const dormantMedia = [];
    let deferredUnits = 0;
    let styleOrder = 0;
    let lateRules = false;

    function postponeMedia(text, queries, depth, base) {
        if (page.scripts || !queries.length || queries.every(activeMedia)) return false;
        if (dormantMedia.length >= 512 || deferredUnits + text.length > 256 * 1024) return false;
        deferredUnits += text.length;
        dormantMedia.push({ text, queries, depth, base, order: styleOrder });
        styleOrder += LIMIT.styles;
        return true;
    }

    function updateMedia() {
        for (let i = 0; i < dormantMedia.length; ) {
            const entry = dormantMedia[i];
            if (!entry.queries.every(activeMedia)) {
                i++;
                continue;
            }
            dormantMedia.splice(i, 1);
            deferredUnits -= entry.text.length;
            lateRules = true;
            addStyle(entry.text, entry.queries, entry.depth, entry.base, new Map(), entry);
        }
    }
