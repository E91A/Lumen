    const clicking = new WeakSet();

    function labelable(e) {
        if (e.nodeType !== 1) return false;
        if (e.localName === 'input') return e.type.toLowerCase() !== 'hidden';
        return ['button', 'select', 'textarea', 'output', 'progress', 'meter'].includes(e.localName);
    }

    function labeledControl(label) {
        if (!label.hasAttribute('for')) return walk(label, node => !labelable(node));
        const id = label.htmlFor;
        if (!id) return null;
        const root = treeRoot(label);
        const first = walk(root, node => node.nodeType !== 1 || node.id !== id);
        return first && labelable(first) ? first : null;
    }

    function controlLabels(control) {
        const labels = [];
        if (!labelable(control)) return labels;
        const root = treeRoot(control);
        const id = control.id;
        const first = id && walk(root, node => node.nodeType !== 1 || node.id !== id);

        function collect(label) {
            if (label.localName !== 'label') return;
            if (
                label.hasAttribute('for')
                    ? first === control && label.htmlFor === id
                    : label.contains(control) && labeledControl(label) === control
            )
                labels.push(label);
        }

        collect(root);
        walk(root, collect);
        return labels;
    }

    const captions = new WeakMap();
    for (const cls of [HTMLButtonElement, HTMLInputElement, HTMLSelectElement, HTMLTextAreaElement]) {
        Object.defineProperty(cls.prototype, 'labels', {
            configurable: true,
            get() {
                if (!labelable(this)) return null;
                if (!captions.has(this))
                    captions.set(
                        this,
                        liveCollection(() => controlLabels(this), new NodeList())
                    );
                return captions.get(this);
            },
        });
    }

    function canDisable(e) {
        return ['button', 'input', 'textarea', 'select', 'option', 'optgroup', 'fieldset'].includes(
            e.localName
        );
    }

    function controlDisabled(e) {
        if (e.disabled) return true;
        if (e.localName === 'option') return inactiveOption(e);
        if (!['input', 'select', 'textarea', 'button'].includes(e.localName)) return false;
        let level = 0;
        for (
            let parent = e.parentElement;
            parent && ++level <= LIMIT.depth;
            parent = parent.parentElement
        ) {
            if (parent.localName !== 'fieldset' || !parent.disabled) continue;
            const legend = parent.childNodes.find(n => n.localName === 'legend');
            if (!legend?.contains(e)) return true;
        }
        return false;
    }

    function radioPeer(e, other) {
        return (
            other !== e &&
            other.localName === 'input' &&
            other.type.toLowerCase() === 'radio' &&
            e.name &&
            e.name === other.name &&
            e.form === other.form &&
            treeRoot(e) === treeRoot(other)
        );
    }

    function precheck(e) {
        if (e.localName !== 'input') return null;
        const type = e.type.toLowerCase();
        if (type === 'checkbox') {
            const checked = e.checked,
                mixed = e.indeterminate;
            e.checked = !checked;
            e.indeterminate = false;
            return () => {
                e.checked = checked;
                e.indeterminate = mixed;
            };
        }
        if (type !== 'radio' || e.checked) return null;
        const previous =
            e.name && walk(treeRoot(e), n => n.localName !== 'input' || !n.checked || !radioPeer(e, n));
        if (previous) previous.checked = false;
        e.checked = true;
        return () => {
            e.checked = false;
            if (previous && radioPeer(e, previous)) previous.checked = true;
        };
    }

    function forwardLabel(e, byKey, trusted) {
        const control = labeledControl(e);
        if (!control || !['button', 'input', 'select', 'textarea'].includes(control.localName)) return;
        if (control.localName === 'input' && ['password', 'file'].includes(control.type.toLowerCase()))
            return;
        if (activeDialog() && !activeDialog().contains(control)) return;
        const visible = rendered(control);
        if (
            !visible &&
            !(
                control.localName === 'input' &&
                ['checkbox', 'radio'].includes(control.type.toLowerCase())
            )
        )
            return;
        activate(control, undefined, byKey, trusted && visible && control.localName === 'select');
    }

    function activate(e, at, byKey = false, trusted = false, pointer = null) {
        if (!e || !e.isConnected || clicking.has(e) || controlDisabled(e)) return;
        if (trusted && activeDialog() && !activeDialog().contains(e)) return;
        clicking.add(e);
        try {
            activateElement(e, at, byKey, trusted, pointer);
        } finally {
            clicking.delete(e);
        }
    }

    function activateElement(e, at, byKey, trusted, pointer) {
        if (trusted && openPopovers.size) dismissPopovers(e, 'outside');

        function focusControl() {
            if (e.localName !== 'label' && (trusted || rendered(e))) focus(e, byKey);
            if (at !== undefined && editable(e)) selectRange(e, at, at);
        }

        if (pointer) pressPointer(e, pointer, focusControl);
        else focusControl();
        if (!e.isConnected || controlDisabled(e)) return;
        const undo = precheck(e);
        if (!e.dispatchEvent(clickEvent(pointer))) {
            if (undo) undo();
            return;
        }
        if (!e.isConnected) return;
        if (e.localName === 'label') {
            forwardLabel(e, byKey, trusted);
            return;
        }
        if (trusted && e.localName === 'a') revealFragment(localFragment(e.href));
        if (trusted && e.localName === 'button' && e.id === 'search') submitHome();
        if (undo) {
            e.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
            e.dispatchEvent(new Event('change', { bubbles: true }));
        }
        if (
            trusted &&
            e.localName === 'select' &&
            e.isConnected &&
            !e.disabled &&
            e.options.length &&
            e === focusTarget
        )
            beginPicker(e);
        const details = e.parentElement;
        if (
            e.localName === 'summary' &&
            details?.localName === 'details' &&
            details.childNodes.find(n => n.localName === 'summary') === e
        ) {
            details.open = !details.open;
            const name = details.getAttribute('name');
            if (details.open && name)
                for (const other of document.querySelectorAll('details[open]'))
                    if (other !== details && other.getAttribute('name') === name) other.open = false;
            page.stylesDirty = true;
        }
        if (!invokePopover(e) && submitButton(e)) submitForm(e, trusted);
        dirty();
    }
