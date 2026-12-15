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
                        : new Set(Array.from(settings.attributeFilter, String)),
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

    function mutation(
        target,
        type,
        name = null,
        previous = null,
        added = [],
        removed = [],
        before = null,
        after = null
    ) {
        if (!page.parsed) return;
        if (shadowCount) shadowChanged(target, type, name);
        if (nodeDocument(target) !== document) return;
        ++page.version;
        if (modalStack.length && (removed.length || name === 'open')) checkDialogs();
        if (openPopovers.size && (removed.length || name === 'popover'))
            cleanupPopovers(name === 'popover' ? target : null);
        if (type === 'childList' || name === 'src' || name === 'width' || name === 'height')
            page.pictureCount = 0;
        if (page.scripts && target.isConnected) invalidateStyle();
        else dirty();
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
                    if (observer._records.length) observer._notify(observer.takeRecords(), observer);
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
        if (
            (type === 'attributes' &&
                (name === 'id' ||
                    name === 'class' ||
                    (page.reduceStyles && (previous === null || !target.hasAttribute(name))))) ||
            (type === 'childList' &&
                (added.some(n => n.nodeType === 1) || removed.some(n => n.nodeType === 1)))
        )
            styleKeysChanged();
        if (type === 'attributes') {
            if (definitions.size) customAttribute(target, name, previous);
            if (pendingAttributes.size && target.hasAttribute(name)) activateData(target, name);
            if (
                target.localName === 'img' &&
                ['src', 'srcset', 'sizes', 'width', 'height', 'crossorigin'].includes(name)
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
        if (definitions.size) upgradeElement(el);
        concealNonce(el);
        if (pendingAttributes.size) for (const name in el._attributes) activateData(el, name);
        switch (el.localName) {
            case 'script':
                connectedScript(el);
                break;
            case 'link':
            case 'style':
                sheetChanged(el);
                break;
            case 'img':
                updateImage(el, true);
                break;
        }
    }

    define('MutationObserver', MutationObserver);
