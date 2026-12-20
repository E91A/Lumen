    function installNavigator() {
        class Navigator {
            constructor() {
                throw new TypeError('Illegal constructor');
            }

            javaEnabled() {
                return false;
            }

            get [Symbol.toStringTag]() {
                return 'Navigator';
            }
        }

        const plugins = Object.freeze({
            length: 0,
            item: () => null,
            namedItem: () => null,
            [Symbol.iterator]: () => [][Symbol.iterator](),
        });
        const identity = Object.assign(Object.create(Navigator.prototype), {
            appCodeName: 'Mozilla',
            appName: 'Netscape',
            appVersion: '0.1',
            product: 'Gecko',
            productSub: '20030107',
            platform: 'Lumen',
            userAgent: 'Lumen/0.1',
            vendor: '',
            vendorSub: '',
            language: page.language,
            languages: Object.freeze(
                page.language === 'fr-FR' ? ['fr-FR', 'fr', 'en'] : ['en-US', 'en']
            ),
            onLine: !page.local,
            cookieEnabled: false,
            pdfViewerEnabled: false,
            maxTouchPoints: 0,
            plugins,
            mimeTypes: plugins,
        });
        define('Navigator', Navigator);
        define('navigator', Object.freeze(identity));
        define('origin', page.location.origin);
        define('isSecureContext', page.location.protocol === 'https:');
        define('name', '');
        define('frames', globalThis);
        define('length', 0);
    }
