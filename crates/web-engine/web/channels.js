    const broadcasts = new Map();
    const destinations = new WeakMap();
    let channelCount = 0;

    class BroadcastChannel extends EventTarget {
        constructor(name) {
            super();
            if (!arguments.length) throw new TypeError('Expected a channel name');
            const key = String(name);
            if (channelCount >= 32 || key.length > 256)
                throw new DOMException('Too many channels', 'QuotaExceededError');
            if (!broadcasts.has(key)) broadcasts.set(key, new Set());
            const group = broadcasts.get(key);
            group.add(this);
            destinations.set(this, group);
            Object.defineProperty(this, 'name', { value: key, enumerable: true });
            channelCount++;
        }

        postMessage(value) {
            const group = destinations.get(this);
            if (!group) throw new DOMException('The channel is closed', 'InvalidStateError');
            const snapshot = cloneData(value);
            const recipients = [];
            for (const other of group) if (other !== this) recipients.push(other);
            if (!recipients.length) return;
            const origin = page.location.origin;
            const scheduled = later(
                () => {
                    for (const target of recipients) {
                        if (!group.has(target)) continue;
                        const event = new MessageEvent('message', {
                            data: cloneData(snapshot),
                            origin,
                        });
                        target.dispatchEvent(event);
                    }
                },
                1,
                false,
                []
            );
            if (!scheduled) throw new DOMException('Message queue is full', 'QuotaExceededError');
        }

        close() {
            const group = destinations.get(this);
            if (!group) return;
            group.delete(this);
            destinations.delete(this);
            if (!group.size) broadcasts.delete(this.name);
            channelCount--;
        }
    }

    define('BroadcastChannel', BroadcastChannel);
