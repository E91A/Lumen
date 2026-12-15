    const moduleText = new Map();
    const moduleRan = new Set();
    const importNames = Object.create(null);
    let moduleSize = 0;

    function registerImports(text) {
        if (text.length > 16384) return;
        const map = attempt(() => parseJSON(text))?.imports;
        if (!map || typeof map !== 'object' || Array.isArray(map)) return;
        for (const [name, value] of Object.entries(map).slice(0, 32)) {
            if (
                name.length <= 256 &&
                typeof value === 'string' &&
                value.length <= 4096 &&
                !Object.hasOwn(importNames, name)
            )
                importNames[name] = value;
        }
    }

    function moduleURL(request, base, mapped = true) {
        if (request.length > 4096 || /[\u0000-\u001f\u007f\\]/.test(request))
            throw new TypeError('Invalid module URL');
        if (mapped && Object.hasOwn(importNames, request))
            return moduleURL(importNames[request], page.location.href, false);
        if (dataScript.test(request)) return request;
        if (page.local || !/^(?:\.\.?\/|\/|https:\/\/)/i.test(request))
            throw new TypeError('The module is unavailable');
        const url = new URL(request, base);
        if (url.protocol !== 'https:' || url.origin !== page.location.origin)
            throw new TypeError('The module must have the same origin');
        return url.href;
    }

    function getModule(url) {
        if (moduleText.has(url)) return moduleText.get(url);
        if (!page.scripts || moduleText.size >= 16) throw new RangeError('Module count exceeded');
        const source = resource('SCRIPT', url);
        const pending = source.then(text => {
            moduleSize += text.length;
            if (moduleSize > 240 * 1024) throw new RangeError('Module size exceeded');
            return text;
        });
        moduleText.set(url, pending);
        return pending;
    }

    async function runModule({ src, text, index, integrity }) {
        const external = src !== null;
        const url = external ? moduleURL(src, page.location.href, false) : page.location.href;
        const root = external ? url : 'lumen:module-' + index;
        if (moduleRan.has(root)) return;
        const sources = Object.create(null);
        const links = Object.create(null);

        async function collect(name, base, text, depth) {
            if (Object.hasOwn(sources, name)) return;
            if (depth > 12 || Object.keys(sources).length >= 16)
                throw new RangeError('Module graph exceeded');
            const imports = (links[name] = Object.create(null));
            sources[name] = text;

            if (!text.includes('import') && !text.includes('export')) return;
            for (const specifier of port.dependencies(text)) {
                if (specifier.includes('\0')) throw new TypeError('Invalid import');
                const target = moduleURL(specifier, base);
                imports[specifier] = target;
                if (!Object.hasOwn(sources, target))
                    await collect(target, target, await getModule(target), depth + 1);
            }
        }

        const source = external ? checkedSource(await getModule(url), integrity) : text;
        await collect(root, url, source, 0);
        await port.module(root, url, sources, links);
        for (const name of Object.keys(sources)) moduleRan.add(name);
    }

    const handledScripts = new WeakSet();
    let scriptCount = 0;

    function connectedScript(el) {
        if (
            !page.scripts ||
            handledScripts.has(el) ||
            !el.isConnected ||
            (!el.hasAttribute('src') && !el.textContent)
        )
            return;
        const batch = [];
        queueScript(el, batch);
        if (!batch.length) return;

        const run = runScripts(batch, batch[0].defer).catch(() => {
            stats.other++;
        });
        if (batch[0].src !== null || batch[0].module) holdLoad(run);
    }

    function queueScript(el, scripts) {
        if (handledScripts.has(el)) return;
        handledScripts.add(el);
        const type = el.type.trim().toLowerCase();
        if (invalidAssets.has(el) || scriptCount >= LIMIT.scripts) return;
        const src = el.hasAttribute('src') ? el.src : null;
        const text = src === null ? el.textContent : '';
        if ((src !== null && typeof src !== 'string') || typeof text !== 'string') return;
        const integrity = el.getAttribute('integrity') || '';
        if (typeof integrity !== 'string' || integrity.length > 4096 || (integrity && src === null))
            return;
        if (!permittedScript(el, src, text)) return;
        if (type === 'importmap') {
            if (src === null && !el.hasAttribute('integrity')) registerImports(text);
            return;
        }
        if (type === 'module') {
            scripts.push({ el, src, text, module: true, integrity, defer: true, index: scriptCount++ });
            return;
        }
        if (
            el.hasAttribute('nomodule') ||
            ![
                '',
                'text/javascript',
                'application/javascript',
                'text/ecmascript',
                'application/ecmascript',
                'application/x-javascript',
                'text/x-javascript',
                'text/x-ecmascript',
                'application/x-ecmascript',
                'text/jscript',
                'text/livescript',
                'text/javascript1.0',
                'text/javascript1.1',
                'text/javascript1.2',
                'text/javascript1.3',
                'text/javascript1.4',
                'text/javascript1.5',
            ].includes(type)
        )
            return;
        const external = src !== null;
        scriptCount++;
        const source = external ? resource('SCRIPT', src, el, integrity).catch(() => null) : text;
        scripts.push({
            el,
            src,
            source,
            index: scriptCount - 1,
            defer: external && el.hasAttribute('defer'),
        });
    }

    async function runScripts(scripts, defer) {
        for (const script of scripts) {
            if (script.defer !== defer) continue;
            const el = script.el;
            let large = false;
            try {
                if (script.module) await runModule(script);
                else {
                    const text =
                        typeof script.source === 'string' ? script.source : await script.source;
                    script.source = null;
                    if (text == null) {
                        stats.missing++;
                        el.dispatchEvent(new Event('error'));
                        continue;
                    }
                    large = text.length >= 65536;
                    const parent = document.currentScript || null;
                    document.currentScript = el;
                    try {
                        if (text) port.execute(text);
                    } finally {
                        document.currentScript = parent;
                    }
                }
                stats.ready++;
                if (script.src !== null) el.dispatchEvent(new Event('load'));
            } catch (reason) {
                if (!stats.failed) {
                    stats.failed = script.index + 1;

                    stats.reason =
                        attempt(() => {
                            const message = String(reason?.message ?? '').slice(0, 200);
                            return (
                                1 +
                                [
                                    /not a function/i,
                                    /not a constructor/i,
                                    /undefined/i,
                                    /cannot read|cannot get/i,
                                    /not iterable/i,
                                    /read.only/i,
                                    /immutable/i,
                                    /not extensible/i,
                                    /stack overflow/i,
                                    /invalid URL/i,
                                    /invalid mutation options/i,
                                    /instanceof/i,
                                    /invalid/i,
                                    /not.*object/i,
                                    /null/i,
                                    /out of memory/i,
                                ].findIndex(re => re.test(message))
                            );
                        }) || 0;
                }
                if (reason instanceof ReferenceError) stats.reference++;
                else if (reason instanceof TypeError) stats.type++;
                else stats.other++;
                el.dispatchEvent(new Event('error'));
            } finally {
                script.source = null;
                if (large) port.collect();
                if (page.loaded && !page.local && el.hasAttribute('src')) assetReport();
            }
        }
    }
