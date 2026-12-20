    function lazyFeature(name, dependencies) {
        let value,
            loading = false;
        const load = () => {
            if (value !== undefined) return value;
            if (loading) throw new TypeError('Recursive feature initialization');
            loading = true;
            try {
                value = port.feature(name)(dependencies());
                return value;
            } finally {
                loading = false;
            }
        };
        load.current = () => value;
        return load;
    }

    function exposeFeature(load, names) {
        for (const name of names) {
            Object.defineProperty(globalThis, name, {
                configurable: true,
                enumerable: true,
                get() {
                    const value = load()[name];
                    define(name, value);
                    return value;
                },
                set(value) {
                    define(name, value);
                },
            });
        }
    }
