    const shadowByHost = new WeakMap();
    const shadowByRoot = new WeakMap();
    const slotContents = new WeakMap();
    const nodeSlot = new WeakMap();
    const changingSlots = new WeakSet();
    let shadowCount = 0;
    let hasClosedRoots = false;

    function logicalParent(node) {
        return node.parentNode || shadowByRoot.get(node)?.host || null;
    }

    function includesHost(parent, node) {
        for (let i = 0; node && i <= LIMIT.depth * 2 + 2; ++i, node = logicalParent(node)) {
            if (parent === node) return true;
        }
        return !!node;
    }

    function treeRoot(node, composed = false) {
        for (let i = 0; i <= LIMIT.depth * 2 + 2; i++) {
            const parent = composed ? logicalParent(node) : node.parentNode;
            if (!parent) break;
            node = parent;
        }
        return node;
    }

    function treeChildren(node) {
        const root = shadowByHost.get(node);
        return root ? [root, ...node.childNodes] : node.childNodes;
    }

    function flatChildren(node) {
        if (!shadowCount) return node.childNodes;
        const root = shadowByHost.get(node);
        if (root) return root.childNodes;
        return slotContents.get(node)?.length ? slotContents.get(node) : node.childNodes;
    }

    function flatParent(node) {
        if (!shadowCount) return node.parentElement;
        return nodeSlot.get(node) || shadowByRoot.get(node.parentNode)?.host || node.parentElement;
    }

    function walkTree(root, visit, children = treeChildren) {
        if (!shadowCount) return walk(root, visit);
        const stack = [...children(root)].reverse();
        let count = 0;
        while (stack.length && ++count <= nodeLimit()) {
            const node = stack.pop();
            if (visit(node) === false) return node;
            if (node.nodeType === 3 || node.nodeType === 8) continue;
            const list = children(node);
            for (let i = list.length - 1; i >= 0; i--) stack.push(list[i]);
        }
        return null;
    }

    function changedSlot(slot) {
        if (changingSlots.has(slot)) return;
        changingSlots.add(slot);
        Promise.resolve().then(() => {
            changingSlots.delete(slot);
            slot.dispatchEvent(new Event('slotchange', { bubbles: true }));
        });
    }

    function distribute(root) {
        const info = shadowByRoot.get(root);
        if (!info) return;
        const named = new Map(),
            slots = new Map();
        walk(root, node => {
            if (node.localName !== 'slot') return;
            const name = node.getAttribute('name') || '';
            if (!named.has(name)) named.set(name, node);
            slots.set(node, []);
        });
        for (const slot of info.slots) {
            for (const node of slotContents.get(slot) || [])
                if (nodeSlot.get(node) === slot) nodeSlot.delete(node);
            if (!slots.has(slot)) {
                if (slotContents.get(slot)?.length) changedSlot(slot);
                slotContents.delete(slot);
            }
        }
        for (const child of info.host.childNodes) {
            if (child.nodeType !== 1 && child.nodeType !== 3) continue;
            const slot = named.get(child.nodeType === 3 ? '' : child.getAttribute('slot') || '');
            if (!slot) continue;
            slots.get(slot).push(child);
            nodeSlot.set(child, slot);
        }
        info.slots = [];
        for (const [slot, nodes] of slots) {
            const before = slotContents.get(slot) || [];
            if (before.length !== nodes.length || nodes.some((node, i) => node !== before[i]))
                changedSlot(slot);
            slotContents.set(slot, nodes);
            info.slots.push(slot);
        }
    }

    function shadowChanged(target, type, name) {
        if (type === 'childList') {
            const own = shadowByHost.get(target);
            if (own) distribute(own);
            const root = treeRoot(target);
            if (shadowByRoot.has(root)) {
                distribute(root);
                if (target.localName === 'slot' && !slotContents.get(target)?.length)
                    changedSlot(target);
            }
        } else if (type === 'attributes' && name === 'slot') {
            distribute(shadowByHost.get(target.parentNode));
        } else if (type === 'attributes' && name === 'name' && target.localName === 'slot') {
            distribute(treeRoot(target));
        }
    }

    class HTMLSlotElement extends HTMLElement {
        assignedNodes(options = {}) {
            if (!options?.flatten) return [...(slotContents.get(this) || [])];
            const result = [];

            function gather(slot, level) {
                if (level > LIMIT.depth) throw new RangeError('Slot nesting limit');
                for (const node of flatChildren(slot)) {
                    if (node.localName === 'slot' && slotContents.has(node)) gather(node, level + 1);
                    else if (node.nodeType === 1 || node.nodeType === 3) result.push(node);
                }
            }

            gather(this, 0);
            return result;
        }

        assignedElements(options = {}) {
            return this.assignedNodes(options).filter(node => node.nodeType === 1);
        }
    }

    class ShadowRoot extends DocumentFragment {
        constructor(key, host, mode) {
            if (key !== shadowByHost) throw new TypeError('Illegal constructor');
            super();
            shadowByRoot.set(this, {
                host,
                mode,
                declarative: false,
                slots: [],
                sheets: [],
                rules: [],
                hostRules: [],
                slotRules: [],
            });
        }

        get host() {
            return shadowByRoot.get(this).host;
        }

        get mode() {
            return shadowByRoot.get(this).mode;
        }

        get slotAssignment() {
            return 'named';
        }

        get activeElement() {
            return focusInside(this);
        }

        get styleSheets() {
            return this.querySelectorAll('style,link')
                .map(n => n.sheet)
                .filter(Boolean);
        }

        get adoptedStyleSheets() {
            return shadowByRoot.get(this).sheets;
        }

        set adoptedStyleSheets(list) {
            shadowByRoot.get(this).sheets = sheetList(list);
            invalidateSheets();
        }
    }

    Object.defineProperty(
        ShadowRoot.prototype,
        'innerHTML',
        Object.getOwnPropertyDescriptor(Element.prototype, 'innerHTML')
    );

    Object.defineProperties(Element.prototype, {
        shadowRoot: {
            get() {
                const root = shadowByHost.get(this);
                return shadowByRoot.get(root)?.mode === 'open' ? root : null;
            },
            configurable: true,
        },
        attachShadow: {
            value(options) {
                const host = this.localName,
                    mode = options?.mode;
                const current = shadowByHost.get(this);
                const info = shadowByRoot.get(current);
                if (
                    info?.declarative &&
                    info.mode === mode &&
                    (options.slotAssignment === undefined || options.slotAssignment === 'named')
                ) {
                    info.declarative = false;
                    current.replaceChildren();
                    invalidateSheets();
                    return current;
                }
                if (
                    (mode !== 'open' && mode !== 'closed') ||
                    (options.slotAssignment !== undefined && options.slotAssignment !== 'named') ||
                    this.namespaceURI !== htmlNamespace ||
                    current ||
                    !(
                        customName(host) ||
                        /^(?:article|aside|blockquote|body|div|footer|h[1-6]|header|main|nav|p|section|span)$/.test(
                            host
                        )
                    )
                )
                    throw new DOMException('Unsupported shadow host or mode', 'NotSupportedError');
                if (shadowCount >= LIMIT.shadowRoots) throw new RangeError('Shadow tree limit');
                const root = adoptTree(new ShadowRoot(shadowByHost, this, mode), nodeDocument(this));
                shadowByHost.set(this, root);
                shadowCount++;
                if (mode === 'closed') hasClosedRoots = true;
                if (this.isConnected) invalidateStyle();
                return root;
            },
            writable: true,
            configurable: true,
        },
    });

    function attachTemplate(template) {
        const host = template.parentElement;
        if (!host || shadowByHost.has(host) || !host.isConnected) return;
        if (shadowCount >= LIMIT.shadowRoots || lastId >= idLimit() - 8) {
            page.incomplete = true;
            return;
        }
        const index = host.childNodes.indexOf(template);
        if (index < 0) return;
        const root = attempt(() => host.attachShadow({ mode: template.shadowRootMode }));
        if (!root) return;
        shadowByRoot.get(root).declarative = true;
        host.childNodes.splice(index, 1);
        template.parentNode = null;
        root.childNodes = template.content.childNodes;
        template.content.childNodes = [];
        for (const node of root.childNodes) node.parentNode = root;
        distribute(root);
    }

    for (const prototype of [Element.prototype, Text.prototype])
        Object.defineProperty(prototype, 'assignedSlot', {
            get() {
                const slot = nodeSlot.get(this);
                return slot && shadowByRoot.get(treeRoot(slot))?.mode === 'open' ? slot : null;
            },
            configurable: true,
        });

    constructors.slot = HTMLSlotElement;
    defineInterface(ShadowRoot);
    defineInterface(HTMLSlotElement);

    let focusTarget = null;

    function focusInside(root) {
        if (!shadowCount) return focusTarget;
        let item = focusTarget;
        for (let i = 0; item && i <= LIMIT.depth; i++) {
            const owner = treeRoot(item);
            if (owner === root) return item;
            item = shadowByRoot.get(owner)?.host;
        }
        return null;
    }

    function closedAncestors(node) {
        const closed = [];
        for (let i = 0; node && i <= LIMIT.depth; i++) {
            const root = treeRoot(node);
            const info = shadowByRoot.get(root);
            if (!info) break;
            if (info.mode === 'closed') closed.push(root);
            node = info.host;
        }
        return closed;
    }

    function relatedFor(related, listener) {
        for (let i = 0; i <= LIMIT.depth; i++) {
            const root = treeRoot(related);
            const info = shadowByRoot.get(root);
            if (!info || includesHost(root, listener)) return related;
            related = info.host;
        }
        return null;
    }

    function componentPath(origin, event) {
        const path = [origin];
        let node = origin,
            target = origin;
        const targets = (path.targets = new Map([[node, target]]));
        const other = event.relatedTarget;
        if (other instanceof Node) path.related = new Map([[node, relatedFor(other, node)]]);
        for (let i = 0; i < LIMIT.depth * 2 + 3; i++) {
            const root = shadowByRoot.get(node);
            if (root) {
                if (treeRoot(target) === node) {
                    if (!event.composed) break;
                    target = root.host;
                }
                node = root.host;
            } else {
                node =
                    node === document
                        ? globalThis
                        : node === globalThis
                          ? null
                          : nodeSlot.get(node) || node.parentNode;
            }
            if (!node || targets.has(node)) break;
            if (path.related) {
                const related = relatedFor(other, node);
                if (related === target) break;
                path.related.set(node, related);
            }
            path.push(node);
            targets.set(node, target);
        }
        if (hasClosedRoots) {
            path.hidden = new Map();
            for (const item of path) path.hidden.set(item, closedAncestors(item));
        }
        return path;
    }
