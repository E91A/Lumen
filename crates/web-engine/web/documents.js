    const detachedOwners = new WeakMap();

    function nodeDocument(node) {
        return node.nodeType === 9 ? node : detachedOwners.get(node) || document;
    }

    function adoptTree(root, owner) {
        if (!document || nodeDocument(root) === owner) return root;
        const previous = nodeDocument(root);
        const adopted = definitions.size ? [] : null;
        const stack = [root];
        let count = 0;
        while (stack.length) {
            if (++count > LIMIT.nodes + textLeaves) throw new RangeError('Node adoption limit');
            const node = stack.pop();
            if (adopted && definedNodes.get(node)?.adoptedCallback) adopted.push(node);
            if (owner === document) detachedOwners.delete(node);
            else detachedOwners.set(node, owner);
            if (node.localName === 'template' && node.content) stack.push(node.content);
            const shadow = shadowCount && shadowByHost.get(node);
            if (shadow) stack.push(shadow);
            for (const child of node.childNodes) stack.push(child);
        }
        if (adopted)
            for (const node of adopted)
                customReaction(node, definedNodes.get(node).adoptedCallback, previous, owner);
        return root;
    }

    function copySubtree(source, owner, deep) {
        if (source.nodeType === 9 || shadowByRoot.has(source))
            throw new TypeError('Cannot clone a document or shadow root');
        if (source.nodeType === 10) return adoptTree(new DocumentType(), owner);
        if (source.nodeType === 3) return adoptTree(new Text(source.data), owner);
        if (source.nodeType === 8) return adoptTree(new Comment(source.data), owner);
        const copy =
            source.nodeType === 11
                ? new DocumentFragment()
                : source._ns
                  ? owner.createElementNS(source._ns, source.localName)
                  : makeElement(source.localName);
        adoptTree(copy, owner);
        if (source.localName === 'script' && handledScripts.has(source)) handledScripts.add(copy);
        if (deep && source.localName === 'template')
            copy.content = copySubtree(source.content, owner, true);
        if (source._attributes)
            for (const [k, v] of Object.entries(source._attributes)) copy.setAttribute(k, v);
        if (nonceValues.has(source)) nonceValues.set(copy, nonceValues.get(source));
        if (invalidNonces.has(source)) invalidNonces.add(copy);
        if (invalidAssets.has(source)) invalidAssets.add(copy);
        if (deep) for (const n of source.childNodes) copy.appendChild(copySubtree(n, owner, true));
        if (definitions.size && owner === document && copy.nodeType === 1) upgradeElement(copy);
        return copy;
    }

    class DocumentType extends Node {
        constructor() {
            super(10, 'html');
            this.name = 'html';
            this.publicId = this.systemId = '';
        }
    }

    function inactiveDocument(doctype) {
        const doc = new Document();
        doc.readyState = 'complete';
        if (doctype) doc.doctype = doc.insertBefore(new DocumentType(), doc.documentElement);
        return doc;
    }

    class DOMImplementation {
        createHTMLDocument(title) {
            const doc = inactiveDocument(true);
            if (title !== undefined) doc.title = String(title);
            return doc;
        }
    }

    class DOMParser {
        parseFromString(input, type) {
            if (type !== 'text/html') throw new TypeError('Expected text/html');
            const source = String(input);
            if (source.length > 160 * 1024) throw new RangeError('HTML document limit');
            const doc = inactiveDocument(/^\s*<!doctype\s+html\s*>/i.test(source));
            parseHTML(source, doc.body);
            return doc;
        }
    }

    Object.defineProperty(Document.prototype, 'implementation', {
        get() {
            const value = new DOMImplementation();
            Object.defineProperty(this, 'implementation', { value });
            return value;
        },
        configurable: true,
    });

    Object.defineProperty(Document.prototype, 'adoptNode', {
        value(node) {
            if (!(node instanceof Node) || node.nodeType === 9 || shadowByRoot.has(node))
                throw new TypeError('Invalid adoption');
            node.remove();
            return adoptTree(node, this);
        },
        writable: true,
        configurable: true,
    });

    for (const cls of [DocumentType, DOMImplementation, DOMParser]) define(cls.name, cls);
