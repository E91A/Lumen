    const handledScripts = new WeakSet();
    let scriptCount = 0;
    let currentClassic = null;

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

        const run = runScripts(batch, { defer: batch[0].defer }).catch(() => {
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
            const href = prepareModule(el, src);
            scripts.push({
                el,
                src,
                href,
                text,
                module: true,
                integrity,
                defer: true,
                index: scriptCount++,
            });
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
        if (!external && trackerBootstrap(text)) {
            stats.missing++;
            return;
        }
        const source = external ? resource('SCRIPT', src, el, integrity).catch(() => null) : text;
        scripts.push({
            el,
            src,
            source,
            index: scriptCount - 1,
            defer: external && el.hasAttribute('defer'),
        });
    }

    async function runScripts(scripts, { defer, initial = false }) {
        for (let index = 0; index < scripts.length; index++) {
            const script = scripts[index];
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
                    if (
                        initial &&
                        large &&
                        !page.local &&
                        port.now() - turnStarted >= turnLimit.scriptStart
                    )
                        await nextScriptTurn();
                    const parent = currentClassic;
                    const insertion = scriptInsertion;
                    scriptInsertion =
                        initial && !defer && !page.local && !el.hasAttribute('async')
                            ? { tail: el, batch: [] }
                            : null;
                    currentClassic = el;
                    try {
                        if (text) port.execute(text, classicName(script));
                    } finally {
                        const batch = scriptInsertion?.batch;
                        scriptInsertion = insertion;
                        currentClassic = parent;
                        if (batch?.length) scripts.splice(index + 1, 0, ...batch);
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
