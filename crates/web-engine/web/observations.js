    const renderObservers = new Set();
    const observerInfo = new WeakMap();
    let observationCount = 0;
    let measurePending = false;
    let notificationTimer = 0;

    function registerObserver(observer, callback, measure) {
        if (typeof callback !== 'function') throw new TypeError('Expected observer callback');
        observerInfo.set(observer, { callback, measure, targets: new Map(), pending: [] });
    }

    function trackElement(observer, target, options) {
        if (!(target instanceof Element)) throw new TypeError('Expected an Element');
        const info = observerInfo.get(observer);
        const link = info.targets.get(target);
        if (link && link.options === options) return;
        if (!link) {
            if (observationCount >= 512)
                throw new DOMException('Too many observed boxes', 'QuotaExceededError');
            observationCount++;
        }
        info.targets.set(target, { options });
        renderObservers.add(observer);
        measurePending = true;
    }

    function releaseElement(observer, target) {
        const info = observerInfo.get(observer);
        if (target === undefined) {
            observationCount -= info.targets.size;
            info.targets.clear();
            info.pending.length = 0;
        } else {
            if (!(target instanceof Element)) throw new TypeError('Expected an Element');
            if (info.targets.delete(target)) observationCount--;
        }
        if (!info.targets.size) renderObservers.delete(observer);
    }

    function observerRecords(observer) {
        const info = observerInfo.get(observer);
        const result = info.pending;
        info.pending = [];
        return result;
    }

    function notifyObservers() {
        notificationTimer = 0;
        for (const observer of [...renderObservers]) {
            const records = observerRecords(observer);
            if (!records.length) continue;
            const fn = observerInfo.get(observer).callback;
            attempt(() => fn.call(observer, records, observer));
        }
    }

    function collectObservations() {
        if (!measurePending || !page.layoutReady || page.waitForStyle) return;
        measurePending = false;
        if (!observationCount) return;
        const boxes = new Map();
        const read = element => {
            if (boxes.has(element)) return boxes.get(element);
            const metrics = boxMetrics(element);
            const box = metrics ? { metrics, rect: viewportRect(element, metrics) } : null;
            boxes.set(element, box);
            return box;
        };
        let notify = false;
        const time = documentTime();
        for (const observer of renderObservers) {
            const info = observerInfo.get(observer);
            for (const [element, link] of info.targets) {
                const record = info.measure(observer, element, link, read, time);
                if (record && info.pending.length < 512) info.pending.push(record);
            }
            if (info.pending.length) notify = true;
        }
        if (notify && !notificationTimer) {
            notificationTimer = later(notifyObservers, 1, false, []);
            if (!notificationTimer) measurePending = true;
        }
    }
