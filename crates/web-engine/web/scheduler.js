    const turnLimit = Object.freeze({
        timerBatch: 100,
        scriptStart: 500,
        styleStart: 800,
        styleSlice: 1200,
        framePauses: 8,
    });
    const timers = new Map();
    let lastTimer = 0;

    function later(fn, ms, repeat, args) {
        if (typeof fn !== 'function' || timers.size >= LIMIT.timers) return 0;
        const id = ++lastTimer;
        const delay = clamp(ms, 1, 3600000);
        timers.set(id, { fn, args, due: port.now() + delay, repeat: repeat ? delay : 0 });
        return id;
    }

    function runTimers() {
        const now = port.now();
        if (summaryDeadline && now >= summaryDeadline) dirty();
        if (runningAnimations.size) runAnimations(now);
        for (const [id, timer] of [...timers]) {
            if (timer.due > now || !timers.has(id)) continue;
            timers.delete(id);
            if (timer.repeat) {
                timer.due = now + timer.repeat;
                timers.set(id, timer);
            }
            attempt(() => timer.fn(...timer.args));
            if (port.now() - now >= turnLimit.timerBatch) break;
        }
    }

    let paintDeadline = 0;
    let turnStarted = 0;
    let framePending = false;
    let framePauses = 0;
    let resumeScript = null;
    const ScriptPromise = Promise;

    let batchUntil = 0;
    let inputTurn = false;

    function batchResources() {
        if (
            !page.dirty ||
            !page.layoutReady ||
            page.local ||
            !page.scripts ||
            !activeResource ||
            moduleAttempts < 3 ||
            lastId < 1024 ||
            inputTurn ||
            activated ||
            framePauses ||
            pendingStyles ||
            page.modal ||
            information.visible
        ) {
            if (paintDeadline === batchUntil) paintDeadline = 0;
            batchUntil = 0;
            return;
        }
        const now = port.now();
        if (!batchUntil) batchUntil = now + (lastId > 4096 ? 420 : 160);
        if (now >= batchUntil) batchUntil = 0;
        paintDeadline = batchUntil;
    }

    function beginTurn() {
        inputTurn = false;
        turnStarted = port.now();
        reclaimNodes(turnStarted);
    }

    function finishTurn() {
        framePending = false;
        readRules = null;
        batchResources();
        draw();
        if (!framePending) {
            framePauses = 0;
            if (page.scripts) collectObservations();
        }
        armTimers();
    }

    function nextScriptTurn() {
        return new ScriptPromise(resolve => {
            resumeScript = resolve;
        });
    }

    function wakePage() {
        if (resumeScript) {
            const resume = resumeScript;
            resumeScript = null;
            resume();
        } else if (!framePending) runTimers();
    }

    function pauseFrame(budget, advanced = false) {
        if (!advanced && framePauses >= turnLimit.framePauses) return false;
        if (port.now() - turnStarted < budget) return false;
        if (framePauses < turnLimit.framePauses) framePauses++;
        framePending = true;
        return true;
    }

    function deferPaint(delay) {
        if (!paintDeadline) paintDeadline = port.now() + delay;
    }

    function armTimers() {
        if (framePending || resumeScript) {
            port.schedule(1);
            return;
        }
        if (!timers.size && !runningAnimations.size && !paintDeadline && !summaryDeadline) {
            port.schedule(0);
            return;
        }
        let next = Math.min(paintDeadline || Infinity, summaryDeadline || Infinity);
        if (runningAnimations.size) next = Math.min(next, animationDeadline());
        for (const timer of timers.values()) next = Math.min(next, timer.due);
        port.schedule(Math.max(1, Math.ceil(next - port.now())));
    }

    define('setTimeout', (fn, delay = 0, ...args) => later(fn, delay, false, args));
    define('setInterval', (fn, delay = 0, ...args) => later(fn, delay, true, args));
    define('requestAnimationFrame', fn => later(() => fn(documentTime()), 16, false, []));
    define('requestIdleCallback', (callback, options = {}) => {
        if (typeof callback !== 'function') throw new TypeError('Expected a callback');
        const timeout = Number(options?.timeout);
        const expires = timeout > 0 ? port.now() + timeout : Infinity;
        return later(
            () => {
                const now = port.now();
                const didTimeout = now >= expires;
                const end = Math.min(now + 16, turnStarted + turnLimit.timerBatch);
                callback({
                    didTimeout,
                    timeRemaining: () => (didTimeout ? 0 : Math.max(0, end - port.now())),
                });
            },
            Math.min(16, timeout > 0 ? timeout : 16),
            false,
            []
        );
    });
    define('cancelIdleCallback', id => timers.delete(Number(id)));
    for (const name of ['clearTimeout', 'clearInterval', 'cancelAnimationFrame'])
        define(name, id => {
            timers.delete(Number(id));
        });
    define('queueMicrotask', fn => Promise.resolve().then(fn));
