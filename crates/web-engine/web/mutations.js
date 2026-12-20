    const observers = new Set();
    class MutationObserver {
        constructor(callback) {
            if (typeof callback !== 'function') throw new TypeError('Expected observer callback');
            this._notify = callback;
            this._targets = new Map();
            this._records = [];
        }

        observe(target, settings = {}) {
            if (!(target instanceof Node)) throw new TypeError('Expected a node');
            const attrs =
                settings.attributeFilter !== undefined || settings.attributeOldValue !== undefined;
            const options = {
                childList: !!settings.childList,
                subtree: !!settings.subtree,
                attributes: settings.attributes ?? attrs,
                characterData: settings.characterData ?? settings.characterDataOldValue !== undefined,
                attributeOldValue: !!settings.attributeOldValue,
                characterDataOldValue: !!settings.characterDataOldValue,
                filter:
                    settings.attributeFilter === undefined
                        ? null
                        : new Set(arrayFrom(settings.attributeFilter, String)),
            };
            if (
                !(options.attributes || options.characterData || options.childList) ||
                (!options.attributes && (options.filter || options.attributeOldValue)) ||
                (!options.characterData && options.characterDataOldValue)
            )
                throw new TypeError('Invalid mutation options');
            if (
                (observers.size >= 32 && !observers.has(this)) ||
                (this._targets.size >= 64 && !this._targets.has(target))
            )
                throw new RangeError('Observer limit');
            this._targets.set(target, options);
            observers.add(this);
        }

        takeRecords() {
            const result = this._records;
            this._records = [];
            return result;
        }

        disconnect() {
            this._targets.clear();
            this._records = [];
            observers.delete(this);
        }
    }

    function resourceHint(node) {
        return (
            node.localName === 'link' &&
            !node.childNodes.length &&
            /^(?:preload|modulepreload|preconnect|dns-prefetch|prefetch)$/i.test(node.rel)
        );
    }

    function mutation(
        target,
        type,
        name = null,
        previous = null,
        added = noChildren,
        removed = noChildren,
        before = null,
        after = null
    ) {
        if (target.localName === 'canvas' && (name === 'width' || name === 'height'))
            resetCanvas(target);
        if (!page.parsed) return;
        if (type !== 'characterData') {
            ++collectionVersion;
            if (queryBody) queryMutation(target, type, name, added, removed);
        }
        if (shadowCount) shadowChanged(target, type, name);
        if (nodeDocument(target) !== document) return;
        if (target._ns === svgNamespace) invalidateVector(target);
        else if (target.nodeType === 3 && target.parentElement?._ns === svgNamespace)
            invalidateVector(target.parentElement);
        const changed =
            type !== 'attributes' ||
            previous !== target._attributes[name] ||
            (target.localName === 'canvas' && (name === 'width' || name === 'height'));
        const hintsOnly =
            type === 'childList' &&
            target === document.head &&
            !page.headSensitive &&
            page.layoutReady &&
            !pendingStyles &&
            document.documentElement.firstElementChild === target &&
            !removed.length &&
            added.every(resourceHint);
        const visibleChange = changed && !hintsOnly && target.isConnected;
        if (visibleChange) ++page.version;
        else if (hintsOnly) styleReads = null;
        if (modalStack.length && (removed.length || name === 'open')) checkDialogs();
        if (openPopovers.size && (removed.length || name === 'popover'))
            cleanupPopovers(name === 'popover' ? target : null);
        if (type === 'childList' || name === 'src' || name === 'width' || name === 'height')
            page.pictureCount = 0;
        if (page.scripts && visibleChange) {
            const textOnly =
                type === 'characterData' &&
                target.nodeType === 3 &&
                previous.length > 0 &&
                target.length > 0 &&
                target.parentElement?._ns !== svgNamespace;
            if (textOnly) dirty();
            else invalidateStyle(type === 'attributes' ? target : null);
        } else if (visibleChange) dirty();
        if (observers.size)
            for (const observer of observers) {
                if (observer._records.length >= 128) continue;
                let interested = false,
                    oldValue = null;
                for (
                    let node = target, depth = 0;
                    node && depth < LIMIT.depth + 2;
                    node = node.parentNode, depth++
                ) {
                    const opt = observer._targets.get(node);
                    if (
                        !opt ||
                        !opt[type] ||
                        (node !== target && !opt.subtree) ||
                        (type === 'attributes' && opt.filter && !opt.filter.has(name))
                    )
                        continue;
                    interested = true;
                    if (
                        (type === 'attributes' && opt.attributeOldValue) ||
                        (type === 'characterData' && opt.characterDataOldValue)
                    )
                        oldValue = previous;
                }
                if (!interested) continue;
                observer._records.push({
                    type,
                    target,
                    attributeName: name,
                    attributeNamespace: null,
                    oldValue,
                    addedNodes: NodeList.from(added),
                    removedNodes: NodeList.from(removed),
                    previousSibling: before,
                    nextSibling: after,
                });
                if (observer._records.length === 1)
                    Promise.resolve().then(() => {
                        if (observer._records.length)
                            observer._notify(observer.takeRecords(), observer);
                    });
            }
        if (
            type === 'attributes' &&
            name === 'open' &&
            ['dialog', 'details'].includes(target.localName)
        ) {
            page.stylesDirty = true;
            if (page.scripts && target.localName === 'details')
                Promise.resolve().then(() => target.dispatchEvent(new Event('toggle')));
        }
        if (!page.scripts) return;
        if (type === 'attributes') {
            if (visibleChange && target.hasAttribute(name)) {
                if (pendingAttributes.size) activateData(target, name);
                if (
                    name === 'id' ||
                    name === 'class' ||
                    (page.reduceStyles && (previous === null || name.startsWith('data-')))
                )
                    styleKeysChanged(target, name);
            }
            if (definitions.size) customAttribute(target, name, previous);
            if (
                (target.localName === 'img' &&
                    ['src', 'srcset', 'sizes', 'width', 'height', 'crossorigin'].includes(name)) ||
                (target.localName === 'video' && name === 'poster' && target.isConnected)
            ) {
                page.pictureCount = 0;
                updateImage(target, true);
            }
            if (target.localName === 'source' && ['media', 'type', 'srcset', 'sizes'].includes(name)) {
                page.pictureCount = 0;
                refreshPicture(target.parentElement);
            }
            if (target.localName === 'script' && name === 'src') connectedScript(target);
            if (
                ['link', 'style'].includes(target.localName) &&
                ['href', 'rel', 'media', 'type', 'disabled', 'integrity', 'crossorigin'].includes(name)
            )
                sheetChanged(target);
        } else {
            const el = target.nodeType === 3 ? target.parentElement : target;
            if (el?.localName === 'picture') refreshPicture(el);
            if (el?.localName === 'style') sheetChanged(el);
            if (el?.localName === 'script') connectedScript(el);
            for (const child of removed)
                if (child.nodeType === 1) {
                    if (definitions.size) disconnectElements(child);
                    if (child.localName === 'link') detachSheet(child);
                    if (child.localName === 'style' || child.localName === 'link')
                        page.sheetsChanged = true;
                    if (child.childNodes.length && child.querySelector('style,link')) {
                        page.sheetsChanged = true;
                        for (const link of child.querySelectorAll('link')) detachSheet(link);
                    }
                }
            for (const child of added)
                if (child.nodeType === 1 && child.isConnected) {
                    inserted(child);
                    if (shadowCount || child.childNodes.length) walkTree(child, inserted);
                }
        }
    }

    function inserted(el) {
        if (el.nodeType !== 1) return;
        if (pendingAttributes.size) for (const name in el._attributes) activateData(el, name);
        styleKeysChanged(el);
        if (definitions.size) upgradeElement(el);
        concealNonce(el);
        switch (el.localName) {
            case 'script':
                connectedScript(el);
                break;
            case 'link':
            case 'style':
                sheetChanged(el);
                break;
            case 'img':
            case 'video':
                updateImage(el, true);
                break;
        }
    }

    define('MutationObserver', MutationObserver);
