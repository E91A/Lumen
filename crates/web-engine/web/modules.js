    const moduleText = new Map();
    const moduleRan = new Set();
    const moduleRoots = new Set();
    const moduleImports = new Map();
    const importNames = Object.create(null);
    let moduleSize = 0;
    let importCount = 0;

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
        if (libraryURLs.has(base)) {
            const url = URL.parse(request, base);
            if (!url || !componentModule(url, base)) throw new TypeError('Invalid component import');
            return url.href;
        }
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
        } else if (!element && componentModule(url, base)) {
            return url.href;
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

    function getModule(url, element, role = 'root') {
        const library = libraryURLs.has(url);
        if (!library && role !== 'dependency' && !moduleRoots.has(url)) {
            if (moduleRoots.size >= 16) throw new RangeError('Module root count exceeded');
            moduleRoots.add(url);
        }
        if (moduleText.has(url)) return moduleText.get(url);
        if (!page.scripts || moduleText.size >= LIMIT.modules)
            throw new RangeError('Module count exceeded');
        const request = library ? 'XMODULE' : role === 'root' ? 'SCRIPT' : 'MODULE';
        const pending = resource(request, url, element, '').then(text => {
            if (library) {
                if (text.length > 192 * 1024 || text.length > 384 * 1024 - librarySize)
                    throw new RangeError('Component size exceeded');
                librarySize += text.length;
                return text;
            }
            if (text.length > 512 * 1024 || text.length > LIMIT.moduleBytes - moduleSize)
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
        try {
            return await importFrom(parent, request);
        } catch (error) {
            if (++stats.rejectedModules === 1 && finished) assetReport();
            throw error;
        }
    }

    async function importFrom(parent, request) {
        if (!page.scripts) throw new TypeError('Scripts are disabled');
        const base = scriptBases.get(parent) ?? (moduleText.has(parent) ? parent : null);
        if (!base) throw new TypeError('Unknown module parent');
        const source = new URL(base);
        if (
            source.protocol !== 'data:' &&
            source.origin !== page.location.origin &&
            !libraryURLs.has(base)
        )
            throw new TypeError('External dynamic imports are disabled');
        const url = moduleURL(request, base);
        if (
            !dataScript.test(url) &&
            new URL(url).origin !== page.location.origin &&
            !libraryURLs.has(url)
        )
            throw new TypeError('External dynamic imports are disabled');
        await runModule({ src: url, href: url, integrity: '', imported: moduleText.has(parent) });
        return port.namespace(url);
    }

    async function runModule({ src, text, index, integrity, href, imported = false }) {
        const external = src !== null;
        const url = external ? href : page.baseURL;
        if (!url) throw new TypeError('The module URL was denied');
        const root = external ? url : 'lumen:module-' + index;
        const source = external ? await getModule(url, null, imported ? 'import' : 'root') : text;
        if (integrity) {
            const accepted =
                typeof source === 'string'
                    ? port.integrity(source, integrity)
                    : port.verifyModule(source, integrity);
            if (!accepted) throw new TypeError('The module failed its integrity check');
        }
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

    function queueImports(dependencies, index, base) {
        if (
            activeResource?.kind !== 'MODULE' ||
            pendingResources.length ||
            libraryURLs.has(base) ||
            !base.startsWith(page.location.origin + '/')
        )
            return;
        const end = Math.min(index + 12, dependencies.length);
        for (
            let i = index + 1;
            queueDependencies && i < end && activeRequests.size < LIMIT.transfers;
            i++
        ) {
            const specifier = dependencies[i];
            if (!/^(\.{1,2})?\//.test(specifier) || specifier.startsWith('//')) return;
            if (Object.hasOwn(importNames, specifier) || !/\.m?js$/.test(specifier)) return;
            const url = attempt(() => moduleURL(specifier, base));
            if (!url || !url.startsWith(page.location.origin + '/') || /[?#%]/.test(url)) return;
            if (moduleText.has(url)) continue;
            const pending = attempt(() => getModule(url, null, 'dependency'));
            if (!pending) return;
            pending.catch(() => {});
        }
    }

    async function evaluateGraph(root, url, source) {
        const links = Object.create(null);
        let count = 0;
        let stage = 1;

        async function collect(name, base, text, depth) {
            if (Object.hasOwn(links, name) || moduleRan.has(name)) return;
            if (depth > 12 || ++count > LIMIT.modules) throw new RangeError('Module graph exceeded');
            const imports = (links[name] = Object.create(null));
            let dependencies = moduleImports.get(name);
            if (!dependencies) {
                stage = 2;
                dependencies = port.prepare(text, name, base);
                if (dependencies.length > 1024 - importCount)
                    throw new RangeError('Too many module imports');
                importCount += dependencies.length;
                moduleImports.set(name, dependencies);
                if (text.length >= 512 && moduleText.has(name)) {
                    const bytes = port.moduleDigests(text);
                    if (bytes) moduleText.set(name, Promise.resolve(bytes));
                }
            }
            for (let i = 0; i < dependencies.length; i++) {
                const specifier = dependencies[i];
                stage = 3;
                if (specifier.includes('\0')) throw new TypeError('Invalid import');
                const target = moduleURL(specifier, base);
                imports[specifier] = target;
                stage = 4;
                if (!moduleRan.has(target) && !Object.hasOwn(links, target)) {
                    const content = getModule(target, null, 'dependency');
                    if (depth < 12) queueImports(dependencies, i, base);
                    await collect(target, target, await content, depth + 1);
                }
            }
        }

        try {
            await collect(root, url, source, 0);
            if (moduleRan.has(root)) return;
            stage = 5;
            const evaluation = port.module(root, links);
            for (const name of Object.keys(links)) {
                moduleRan.add(name);
                moduleImports.delete(name);
            }
            stage = 6;
            await evaluation;
            stats.modules++;
            if (finished) assetReport();
        } catch (error) {
            stats.moduleStage ||= stage;
            throw error;
        }
    }
