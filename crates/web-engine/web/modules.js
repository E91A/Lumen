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

    function moduleURL(request, base, mapped = true, element = null) {
        if (request.length > 4096 || /[\u0000-\u001f\u007f\\]/.test(request))
            throw new TypeError('Invalid module URL');
        if (mapped && Object.hasOwn(importNames, request))
            return moduleURL(importNames[request], page.location.href, false);
        if (element && String(element.crossOrigin).toLowerCase() === 'use-credentials')
            throw new TypeError('Credentialed modules are unavailable');
        if (dataScript.test(request)) {
            if (!page.dataScripts && !(element && matchesNonce(element)))
                throw new TypeError('Data modules are disabled');
            return 'data:' + request.slice(5);
        }
        if (page.local || !/^(?:\.\.?\/|\/|https:\/\/)/i.test(request))
            throw new TypeError('The module is unavailable');
        const url = new URL(request, base);
        if (url.protocol !== 'https:') throw new TypeError('HTTPS is required for modules');
        if (url.origin === page.location.origin) {
            if (!permitNetwork('SCRIPT')) throw new TypeError('The page cannot load this module');
        } else if (
            !page.protected ||
            !page.external ||
            url.search ||
            url.hash ||
            (!element && URL.parse(base)?.origin !== url.origin)
        ) {
            throw new TypeError('The module origin is unavailable');
        }
        return url.href;
    }

    function getModule(url, element) {
        if (moduleText.has(url)) return moduleText.get(url);
        if (!page.scripts || moduleText.size >= 16) throw new RangeError('Module count exceeded');
        const pending = resource('SCRIPT', url, element, '').then(text => {
            if (text.length > 512 * 1024 || text.length > 768 * 1024 - moduleSize)
                throw new RangeError('Module size exceeded');
            moduleSize += text.length;
            return text;
        });
        moduleText.set(url, pending);
        return pending;
    }

    function prepareModule(el, src) {
        if (src === null) return null;
        try {
            const url = moduleURL(src, page.location.href, false, el);
            getModule(url, el).catch(() => {});
            return url;
        } catch {
            return '';
        }
    }

    const scriptBases = new Map();
    const moduleWork = new Map();

    function classicName(script) {
        const name = 'lumen:script-' + script.index;
        const path = script.src;
        const base =
            path === null
                ? page.baseURL
                : dataScript.test(path)
                  ? 'data:,'
                  : URL.parse(path, page.baseURL)?.href;
        if (base) scriptBases.set(name, base);
        return name;
    }

    async function importModule(parent, request) {
        if (!page.scripts) throw new TypeError('Scripts are disabled');
        const base = scriptBases.get(parent) ?? (moduleText.has(parent) ? parent : null);
        if (!base) throw new TypeError('Unknown module parent');
        const source = new URL(base);
        if (source.protocol !== 'data:' && source.origin !== page.location.origin)
            throw new TypeError('External dynamic imports are disabled');
        const url = moduleURL(request, base);
        if (!dataScript.test(url) && new URL(url).origin !== page.location.origin)
            throw new TypeError('External dynamic imports are disabled');
        await runModule({ src: url, href: url, integrity: '' });
        return port.namespace(url);
    }

    async function runModule({ src, text, index, integrity, href }) {
        const external = src !== null;
        const url = external ? href : page.baseURL;
        if (!url) throw new TypeError('The module URL was denied');
        const root = external ? url : 'lumen:module-' + index;
        const source = external ? checkedSource(await getModule(url), integrity) : text;
        if (!external) {
            scriptBases.set(root, url);
            return evaluateGraph(root, url, source);
        }
        if (moduleWork.has(root)) return moduleWork.get(root);
        if (moduleRan.has(root)) return;
        const pending = evaluateGraph(root, url, source);
        moduleWork.set(root, pending);
        return pending;
    }

    async function evaluateGraph(root, url, source) {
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

        await collect(root, url, source, 0);
        if (moduleRan.has(root)) return;
        const evaluation = port.module(root, url, sources, links);
        for (const name of Object.keys(sources)) moduleRan.add(name);
        await evaluation;
    }
