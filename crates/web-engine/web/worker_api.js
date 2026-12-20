    const workers = lazyFeature('workers', () => ({
        DOMException,
        Event,
        EventTarget,
        MessageEvent,
        TextDecoder,
        cloneData,
        later,
        objectURLs,
        noncopyable,
        page,
        timers,
        permitted: () => page.scripts && !!(allowed & rights.workerBlob),
        open: port.workerOpen,
        step: port.workerStep,
        stop: port.workerStop,
    }));
    exposeFeature(workers, ['Worker']);

    const messagePorts = lazyFeature('ports', () => ({
        DOMException,
        EventTarget,
        MessageEvent,
        cloneData,
        later,
        noncopyable,
    }));
    exposeFeature(messagePorts, ['MessageChannel', 'MessagePort']);
