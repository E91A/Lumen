    const importedSheets = new WeakMap();
    const importCache = new Map();
    const maxImports = 8;
    let importsSeen = 0;
    let importRoom = 192 * 1024;

    function parseImport(statement, base) {
        const match =
            /^(?:"([^"]+)"|'([^']+)'|url\(\s*(?:"([^"]+)"|'([^']+)'|([^\s()'"]+))\s*\))\s*(.*)$/i.exec(
                statement.trim().replace(/[\r\n\t]/g, ' ')
            );
        if (!match) return;
        const path = match[1] || match[2] || match[3] || match[4] || match[5];
        if (!path || path.length > LIMIT.sheetURL || /[\s\\#]/.test(path)) return;
        const url = URL.parse(path, base);
        if (
            !url ||
            url.protocol !== 'https:' ||
            url.origin !== page.location.origin ||
            !/\.css$/i.test(url.pathname)
        )
            return;
        let media = match[6].trim();
        const condition = /^supports\(([^()]*)\)\s*/i.exec(media);
        if (condition) {
            if (!supports(condition[1].trim())) return;
            media = media.slice(condition[0].length);
        }
        if (
            media &&
            (!/^(?:only\b|not\b|all\b|screen\b|print\b|speech\b|\()/i.test(media) ||
                media
                    .split(',')
                    .every(branch =>
                        /^\s*(?:only\s+)?(?:print|speech)(?:\s+and\s+|\s*$)/i.test(branch)
                    ))
        )
            return;
        return { url: url.href, media };
    }

    function firstImports(text, base) {
        if (importsSeen >= maxImports || !importRoom || !text || !/^[\s\ufeff]*(?:@|\/\*)/.test(text))
            return [];
        let prefix = text.slice(0, 8192);
        if (!/@import\b/i.test(prefix)) return [];
        prefix = prefix.replace(/\/\*[\s\S]*?\*\//g, ' ');
        const imports = [];
        for (let i = 0; i < 32 && imports.length < maxImports; i++) {
            const match = /^\s*@(import|charset|layer)\b([^;{}\\]*);/i.exec(prefix);
            if (!match) break;
            prefix = prefix.slice(match[0].length);
            if (match[1].toLowerCase() !== 'import') continue;
            const candidate = parseImport(match[2], base);
            if (candidate) imports.push(candidate);
        }
        return imports;
    }

    async function importSource(url) {
        if (importCache.has(url)) return importCache.get(url);
        const source = resource('CSS', url)
            .then(value => (typeof value === 'string' ? value : unpackStyles(value, pageKeys())))
            .then(text => {
                if (!text || text.length > importRoom) {
                    if (text) page.incomplete = true;
                    return null;
                }
                importRoom -= text.length;
                return text;
            })
            .catch(() => null);
        importCache.set(url, source);
        return source;
    }

    async function gatherImports(entries, ancestors, queries, group) {
        for (const { url, media } of entries) {
            if (ancestors.includes(url)) continue;
            if (importsSeen >= maxImports || ancestors.length > 3) {
                page.incomplete = true;
                return group;
            }
            importsSeen++;
            const text = await importSource(url);
            if (!text) {
                stats.unavailable++;
                continue;
            }
            const conditions = media ? [...queries, media] : queries;
            const children = firstImports(text, url);
            if (children.length) await gatherImports(children, [...ancestors, url], conditions, group);
            group.push({ text, url, queries: conditions });
        }
        return group;
    }

    function readImports(text, base, media) {
        if (!text || page.local || page.noStyle || !permitNetwork('CSS') || offscreenMedia(media))
            return;
        const owner = base || page.baseURL;
        if (!owner.startsWith(page.location.origin + '/')) return;
        const entries = firstImports(text, owner);
        if (entries.length) return gatherImports(entries, [owner], [], []);
    }

    function applySheet(text, media, base, imports, filtered = false) {
        const conditions = media ? [media] : [];
        if (imports)
            for (const child of imports)
                addStyle(child.text, conditions.concat(child.queries), 0, child.url);
        addStyle(text, conditions, 0, base, new Map(), null, filtered);
    }
