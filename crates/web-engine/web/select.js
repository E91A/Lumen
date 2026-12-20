    const selectedByControl = new WeakMap();
    const optionOverrides = new WeakMap();
    const optionLists = new WeakMap();
    const selectionLists = new WeakMap();

    function inactiveOption(option) {
        return (
            option.disabled ||
            (option.parentElement?.localName === 'optgroup' && option.parentElement.disabled)
        );
    }

    function selectedChoices(select) {
        const options = collectionItems(select.options);
        const chosen = selectedByControl.get(select);
        if (chosen) {
            if (!chosen.size) return [];
            const active = options.filter(option => chosen.has(option));
            if (active.length) return select.multiple ? active : [active[0]];
            selectedByControl.delete(select);
        }
        const specified = options.filter(
            option => optionOverrides.get(option) ?? option.defaultSelected
        );
        if (select.multiple) return specified;
        const current =
            specified.at(-1) || (select.size > 1 ? null : options.find(o => !inactiveOption(o)));
        return current ? [current] : [];
    }

    function setChoices(select, items) {
        selectedByControl.set(select, new Set(items));
        ++collectionVersion;
        if (interactions.checked) restyle(select);
        else dirty();
    }

    class HTMLSelectElement extends HTMLElement {
        get options() {
            let list = optionLists.get(this);
            if (!list) {
                list = liveCollection(() =>
                    this.querySelectorAll('option').filter(n => n.closest('select') === this)
                );
                optionLists.set(this, list);
            }
            return list;
        }

        get length() {
            return this.options.length;
        }

        get type() {
            return this.multiple ? 'select-multiple' : 'select-one';
        }

        get size() {
            return clamp(Math.floor(Number(this.getAttribute('size'))), 0, 65535);
        }

        set size(value) {
            this.setAttribute('size', clamp(Math.floor(Number(value)), 0, 65535));
        }

        get selectedIndex() {
            return collectionItems(this.options).indexOf(selectedChoices(this)[0]);
        }

        set selectedIndex(value) {
            const index = Number(value) | 0;
            const item = index >= 0 && index < this.length ? this.options[index] : null;
            setChoices(this, item ? [item] : []);
        }

        get value() {
            return selectedChoices(this)[0]?.value ?? '';
        }

        set value(input) {
            const value = String(input);
            const first = collectionItems(this.options).find(o => o.value === value);
            setChoices(this, first ? [first] : []);
        }

        get selectedOptions() {
            let list = selectionLists.get(this);
            if (!list) {
                list = liveCollection(() => selectedChoices(this));
                selectionLists.set(this, list);
            }
            return list;
        }

        item(index) {
            return this.options.item(index);
        }

        namedItem(name) {
            return this.options.namedItem(name);
        }

        add(option, before = null) {
            if (!['option', 'optgroup'].includes(option?.localName))
                throw new TypeError('Expected an option');
            const anchor = typeof before === 'number' ? this.item(before) : before;
            if (anchor && !this.contains(anchor)) throw new Error('Invalid option reference');
            (anchor?.parentNode ?? this).insertBefore(option, anchor ?? null);
        }

        remove(index) {
            if (!arguments.length) super.remove();
            else this.item(index)?.remove();
        }
    }

    class HTMLOptionElement extends HTMLElement {
        get text() {
            return this.textContent.replace(/[\t\n\r\f ]+/g, ' ').trim();
        }

        set text(value) {
            this.textContent = String(value);
        }

        get label() {
            return this.getAttribute('label') || this.text;
        }

        set label(value) {
            this.setAttribute('label', value);
        }

        get value() {
            return this.getAttribute('value') ?? this.text;
        }

        set value(value) {
            this.setAttribute('value', value);
        }

        get index() {
            const owner = this.closest('select');
            return owner ? collectionItems(owner.options).indexOf(this) : 0;
        }

        get defaultSelected() {
            return this.hasAttribute('selected');
        }

        set defaultSelected(value) {
            this.toggleAttribute('selected', !!value);
        }

        get selected() {
            const owner = this.closest('select');
            return owner
                ? selectedChoices(owner).includes(this)
                : (optionOverrides.get(this) ?? this.defaultSelected);
        }

        set selected(value) {
            optionOverrides.set(this, !!value);
            const owner = this.closest('select');
            if (!owner) return;
            const chosen =
                owner.multiple || !value ? selectedChoices(owner).filter(o => o !== this) : [];
            if (value) chosen.push(this);
            setChoices(owner, chosen);
        }
    }

    function optionElement(text = '', value, defaultSelected = false, selected = false) {
        if (!new.target) throw new TypeError('Use new Option()');
        const el = makeElement('option');
        el.text = text;
        if (arguments.length > 1) el.value = value;
        el.defaultSelected = defaultSelected;
        el.selected = selected;
        return el;
    }

    optionElement.prototype = HTMLOptionElement.prototype;
    define('Option', optionElement);
