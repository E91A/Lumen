    const NodeFilter = Object.freeze({
        FILTER_ACCEPT: 1,
        FILTER_REJECT: 2,
        FILTER_SKIP: 3,
        SHOW_ALL: 0xffffffff,
        SHOW_ELEMENT: 1,
        SHOW_ATTRIBUTE: 2,
        SHOW_TEXT: 4,
        SHOW_CDATA_SECTION: 8,
        SHOW_ENTITY_REFERENCE: 16,
        SHOW_ENTITY: 32,
        SHOW_PROCESSING_INSTRUCTION: 64,
        SHOW_COMMENT: 128,
        SHOW_DOCUMENT: 256,
        SHOW_DOCUMENT_TYPE: 512,
        SHOW_DOCUMENT_FRAGMENT: 1024,
        SHOW_NOTATION: 2048,
    });
    const liveIterators = new Set();
    const activeFilters = new WeakSet();

    class Traversal {
        constructor(root, whatToShow = NodeFilter.SHOW_ALL, filter = null) {
            if (!(root instanceof Node)) throw new TypeError('Expected a root node');
            Object.defineProperties(this, {
                root: { value: root, enumerable: true },
                whatToShow: { value: whatToShow >>> 0, enumerable: true },
                filter: { value: filter, enumerable: true },
            });
        }
    }

    function filterNode(cursor, node) {
        if (activeFilters.has(cursor))
            throw new DOMException('The node filter is already active', 'InvalidStateError');
        if (!(cursor.whatToShow & (1 << (node.nodeType - 1)))) return NodeFilter.FILTER_SKIP;
        const filter = cursor.filter;
        if (!filter) return NodeFilter.FILTER_ACCEPT;
        activeFilters.add(cursor);
        try {
            const value = typeof filter === 'function' ? filter(node) : filter.acceptNode(node);
            return Number(value) & 65535;
        } finally {
            activeFilters.delete(cursor);
        }
    }

    function siblingAfter(node, root, reverse = false) {
        while (node && node !== root) {
            const next = reverse ? node.previousSibling : node.nextSibling;
            if (next) return next;
            node = node.parentNode;
        }
        return null;
    }

    function preceding(node, root) {
        if (node === root) return null;
        let earlier = node.previousSibling;
        if (!earlier) return node.parentNode;
        while (earlier.lastChild) earlier = earlier.lastChild;
        return earlier;
    }

    function visibleChild(walker, first, root, reverse) {
        let node = first;
        while (node) {
            const result = filterNode(walker, node);
            if (result === NodeFilter.FILTER_ACCEPT) return (walker.currentNode = node);
            const child = reverse ? node.lastChild : node.firstChild;
            if (result === NodeFilter.FILTER_SKIP && child) node = child;
            else node = siblingAfter(node, root, reverse);
        }
        return null;
    }

    function visibleSibling(walker, reverse) {
        for (let node = walker.currentNode; node && node !== walker.root; node = node.parentNode) {
            const first = reverse ? node.previousSibling : node.nextSibling;
            const found = visibleChild(walker, first, node.parentNode, reverse);
            if (found) return found;
            if (!node.parentNode || filterNode(walker, node.parentNode) === NodeFilter.FILTER_ACCEPT)
                break;
        }
        return null;
    }

    class TreeWalker extends Traversal {
        constructor(...args) {
            super(...args);
            this.currentNode = this.root;
        }

        get currentNode() {
            return this._current;
        }

        set currentNode(node) {
            if (!(node instanceof Node)) throw new TypeError('Expected a node');
            this._current = node;
        }

        parentNode() {
            let node = this.currentNode;
            while (node && node !== this.root) {
                node = node.parentNode;
                if (node && filterNode(this, node) === NodeFilter.FILTER_ACCEPT)
                    return (this.currentNode = node);
            }
            return null;
        }

        firstChild() {
            return visibleChild(this, this.currentNode.firstChild, this.currentNode, false);
        }

        lastChild() {
            return visibleChild(this, this.currentNode.lastChild, this.currentNode, true);
        }

        nextSibling() {
            return visibleSibling(this, false);
        }

        previousSibling() {
            return visibleSibling(this, true);
        }

        nextNode() {
            const node = this.currentNode;
            return visibleChild(
                this,
                node.firstChild || siblingAfter(node, this.root),
                this.root,
                false
            );
        }

        previousNode() {
            let node = this.currentNode;
            while (node && node !== this.root) {
                if (node.previousSibling) {
                    node = node.previousSibling;
                    let result = filterNode(this, node);
                    while (result !== NodeFilter.FILTER_REJECT && node.lastChild) {
                        node = node.lastChild;
                        result = filterNode(this, node);
                    }
                    if (result === NodeFilter.FILTER_ACCEPT) return (this.currentNode = node);
                } else {
                    node = node.parentNode;
                    if (node && filterNode(this, node) === NodeFilter.FILTER_ACCEPT)
                        return (this.currentNode = node);
                }
            }
            return null;
        }
    }

    function visitIterators(visit) {
        for (const handle of liveIterators) {
            const cursor = handle.deref();
            if (cursor) visit?.(cursor);
            else liveIterators.delete(handle);
        }
    }

    function removingSubtree(child) {
        visitIterators(cursor => {
            if (!child.contains(cursor._reference) || child.contains(cursor.root)) return;
            if (cursor._before) {
                const next = siblingAfter(child, cursor.root);
                if (next) {
                    cursor._reference = next;
                    return;
                }
            }
            cursor._before = false;
            cursor._reference = preceding(child, cursor.root);
        });
    }

    function removingChildren(parent) {
        visitIterators(cursor => {
            if (
                cursor._reference === parent ||
                !cursor.root.contains(parent) ||
                !parent.contains(cursor._reference)
            )
                return;
            cursor._before = false;
            cursor._reference = parent;
        });
    }

    function iterate(cursor, forward) {
        let node = cursor._reference;
        if (cursor._before !== forward) node = advance(node);
        while (node) {
            if (filterNode(cursor, node) === NodeFilter.FILTER_ACCEPT) {
                cursor._reference = node;
                cursor._before = !forward;
                return node;
            }
            node = advance(node);
        }
        return null;

        function advance(current) {
            return forward
                ? current.firstChild || siblingAfter(current, cursor.root)
                : preceding(current, cursor.root);
        }
    }

    class NodeIterator extends Traversal {
        constructor(...args) {
            super(...args);
            this._reference = this.root;
            this._before = true;
            if (typeof WeakRef === 'function') {
                if (liveIterators.size >= 128) visitIterators();
                if (liveIterators.size >= 128) throw new RangeError('Too many live node iterators');
                liveIterators.add(new WeakRef(this));
            }
        }

        get referenceNode() {
            return this._reference;
        }

        get pointerBeforeReferenceNode() {
            return this._before;
        }

        nextNode() {
            return iterate(this, true);
        }

        previousNode() {
            return iterate(this, false);
        }

        detach() {}
    }

    Object.assign(Document.prototype, {
        createTreeWalker(root, whatToShow, filter) {
            return new TreeWalker(root, whatToShow, filter);
        },
        createNodeIterator(root, whatToShow, filter) {
            return new NodeIterator(root, whatToShow, filter);
        },
    });
    define('NodeFilter', NodeFilter);
    define('TreeWalker', TreeWalker);
    define('NodeIterator', NodeIterator);
