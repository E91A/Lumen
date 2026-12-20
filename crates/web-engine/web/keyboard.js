    const modifierNames = [
        'AltGraph',
        'CapsLock',
        'Fn',
        'FnLock',
        'Hyper',
        'NumLock',
        'ScrollLock',
        'Super',
        'Symbol',
        'SymbolLock',
    ];

    function setModifiers(event, options) {
        event.altKey = !!options.altKey;
        event.ctrlKey = !!options.ctrlKey;
        event.metaKey = !!options.metaKey;
        event.shiftKey = !!options.shiftKey;
        let mask = 0;
        for (let i = 0; i < modifierNames.length; i++) {
            if (options['modifier' + modifierNames[i]]) mask |= 1 << i;
        }
        event._modifiers = mask;
    }

    function modifierState(event, key) {
        switch (String(key)) {
            case 'Alt':
                return event.altKey;
            case 'Control':
                return event.ctrlKey;
            case 'Meta':
                return event.metaKey;
            case 'Shift':
                return event.shiftKey;
            default: {
                const index = modifierNames.indexOf(key);
                return index >= 0 && !!(event._modifiers & (1 << index));
            }
        }
    }

    class KeyboardEvent extends UIEvent {
        constructor(type, options = {}) {
            super(type, options);
            setModifiers(this, options);
            this.key = String(options.key ?? '');
            this.code = String(options.code ?? '');
            this.location = options.location >>> 0;
            this.repeat = !!options.repeat;
            this.isComposing = !!options.isComposing;
            this.keyCode = options.keyCode >>> 0;
            this.charCode = options.charCode >>> 0;
            this.which = options.which >>> 0;
        }

        getModifierState(key) {
            return modifierState(this, key);
        }
    }

    for (const [index, name] of ['STANDARD', 'LEFT', 'RIGHT', 'NUMPAD'].entries()) {
        const key = 'DOM_KEY_LOCATION_' + name;
        const property = { value: index, enumerable: true };
        Object.defineProperty(KeyboardEvent, key, property);
        Object.defineProperty(KeyboardEvent.prototype, key, property);
    }

    function keyPosition(key, scan) {
        if (scan >= 2 && scan <= 11) return 'Digit' + ((scan - 1) % 10);
        if (scan >= 16 && scan <= 25) return 'Key' + 'QWERTYUIOP'[scan - 16];
        if (scan >= 30 && scan <= 38) return 'Key' + 'ASDFGHJKL'[scan - 30];
        if (scan >= 44 && scan <= 50) return 'Key' + 'ZXCVBNM'[scan - 44];
        switch (scan) {
            case 12:
                return 'Minus';
            case 13:
                return 'Equal';
            case 26:
                return 'BracketLeft';
            case 27:
                return 'BracketRight';
            case 39:
                return 'Semicolon';
            case 40:
                return 'Quote';
            case 41:
                return 'Backquote';
            case 43:
                return 'Backslash';
            case 51:
                return 'Comma';
            case 52:
                return 'Period';
            case 53:
                return 'Slash';
            case 86:
                return 'IntlBackslash';
            case 156:
                return 'NumpadEnter';
            case 181:
                return 'NumpadDivide';
        }
        if (key === ' ') return 'Space';
        if (/^[A-Za-z]$/.test(key)) return 'Key' + key.toUpperCase();
        if (/^\d$/.test(key)) return 'Digit' + key;
        return key.length > 1 ? key : '';
    }

    const legacyCodes = {
        Backspace: 8,
        Tab: 9,
        Enter: 13,
        NumpadEnter: 13,
        Escape: 27,
        Space: 32,
        PageUp: 33,
        PageDown: 34,
        End: 35,
        Home: 36,
        ArrowLeft: 37,
        ArrowUp: 38,
        ArrowRight: 39,
        ArrowDown: 40,
        Delete: 46,
        NumpadDivide: 111,
        Semicolon: 186,
        Equal: 187,
        Comma: 188,
        Minus: 189,
        Period: 190,
        Slash: 191,
        Backquote: 192,
        BracketLeft: 219,
        Backslash: 220,
        BracketRight: 221,
        Quote: 222,
        IntlBackslash: 226,
    };

    function legacyCode(key, code) {
        if (/^[a-zA-Z0-9]$/.test(key)) return key.toUpperCase().charCodeAt(0);
        if (/^Digit\d$/.test(code)) return code.charCodeAt(5);
        return legacyCodes[code] || 0;
    }

    define('KeyboardEvent', KeyboardEvent);
