    function characterOffset(node, value) {
        const offset = value >>> 0;
        if (offset > node.length)
            throw new DOMException('Offset exceeds the length of the node', 'IndexSizeError');
        return offset;
    }

    class CharacterData extends Node {
        constructor(kind, name, value) {
            if (new.target === CharacterData) throw new TypeError('Illegal constructor');
            super(kind, name);
            this._text = String(value);
        }

        get data() {
            return this._text;
        }

        set data(value) {
            const old = this._text;
            this._text = String(value ?? '');
            mutation(this, 'characterData', null, old);
        }

        get nodeValue() {
            return this.data;
        }

        set nodeValue(value) {
            this.data = value;
        }

        get length() {
            return this._text.length;
        }

        substringData(offset, count) {
            const start = characterOffset(this, offset);
            return this._text.slice(start, start + (count >>> 0));
        }

        replaceData(offset, count, value) {
            const start = characterOffset(this, offset);
            const end = start + (count >>> 0);
            this.data = this._text.slice(0, start) + String(value) + this._text.slice(end);
        }

        appendData(value) {
            this.replaceData(this.length, 0, value);
        }

        insertData(offset, value) {
            this.replaceData(offset, 0, value);
        }

        deleteData(offset, count) {
            this.replaceData(offset, count, '');
        }
    }

    class Comment extends CharacterData {
        constructor(value = '') {
            super(8, '#comment', value);
        }
    }

    class Text extends CharacterData {
        constructor(value = '') {
            super(3, '#text', value);
        }

        splitText(offset) {
            const index = characterOffset(this, offset);
            const sibling = adoptTree(new Text(this._text.slice(index)), nodeDocument(this));
            if (this.parentNode) this.parentNode.insertBefore(sibling, this.nextSibling);
            this.deleteData(index, this.length - index);
            return sibling;
        }

        get wholeText() {
            const siblings = this.parentNode?.childNodes;
            if (!siblings) return this.data;
            let index = siblings.indexOf(this);
            if (index < 0) return this.data;
            while (index && siblings[index - 1].nodeType === 3) --index;
            let value = '';
            while (index < siblings.length && siblings[index].nodeType === 3)
                value += siblings[index++].data;
            return value;
        }
    }

    for (const cls of [CharacterData, Text, Comment]) define(cls.name, cls);
