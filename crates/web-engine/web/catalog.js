    function publicCatalog(url) {
        if (
            !moduleAttempts ||
            !libraryOrigin ||
            !page.protected ||
            !permitNetwork('FETCH') ||
            url.href.length > 256 ||
            /[%#]/.test(url.href)
        )
            return false;
        if (url.origin === libraryOrigin) {
            const path = url.pathname;
            return (
                /\/(?:translations|locale|locales|i18n|lang)\//.test(path) &&
                /^(?:\/[a-z\d-]{1,24}){1,4}\/[a-z]{2,3}(?:[-_][a-zA-Z]{2})?\.json$/.test(path) &&
                (!url.search || /^\?v=\d{10}(?:\d{3})?$/.test(url.search))
            );
        }

        const site = page.location.hostname.replace(/^www\./, '');
        const prefix = url.hostname.split('.')[0];
        if (
            !['api', 'catalog', 'content', 'data', 'public', 'services', 'sls'].includes(prefix) ||
            url.hostname !== prefix + '.' + site
        )
            return false;
        if (
            /^\/locales?\/(?:country|countries|languages?|currency|currencies)(?:\.json)?$/.test(
                url.pathname
            )
        )
            return activated && (!url.search || /^\?include_inactive=[01]$/.test(url.search));
        if (
            !/^(?:\/(?:api|public|shop|catalog|store|offer|offers|products?|content|navigation|directory|v\d{1,3})){1,4}\/(?:category|categories|menu|navigation|taxonomy)(?:\.json)?$/.test(
                url.pathname
            )
        )
            return false;
        let locale = false;
        let version = false;
        for (const [key, value] of url.searchParams) {
            if (
                !locale &&
                ['lang', 'language', 'locale'].includes(key) &&
                /^[a-z]{2,3}(?:[-_][a-zA-Z]{2})?$/.test(value)
            )
                locale = true;
            else if (
                !version &&
                ['tree_version', 'version', 'v'].includes(key) &&
                /^v?\d{1,3}$/.test(value)
            )
                version = true;
            else return false;
        }
        return true;
    }
