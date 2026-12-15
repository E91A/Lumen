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

    function beginTurn() {
        turnStarted = port.now();
    }

    function finishTurn() {
        framePending = false;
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

    function pauseFrame(budget) {
        if (framePauses >= turnLimit.framePauses || port.now() - turnStarted < budget) return false;
        framePauses++;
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
        if (!timers.size && !paintDeadline && !summaryDeadline) {
            port.schedule(0);
            return;
        }
        let next = Math.min(paintDeadline || Infinity, summaryDeadline || Infinity);
        for (const timer of timers.values()) next = Math.min(next, timer.due);
        port.schedule(Math.max(1, Math.ceil(next - port.now())));
    }

    define('setTimeout', (fn, delay = 0, ...args) => later(fn, delay, false, args));
    define('setInterval', (fn, delay = 0, ...args) => later(fn, delay, true, args));
    define('requestAnimationFrame', fn => later(() => fn(port.now()), 16, false, []));
    for (const name of ['clearTimeout', 'clearInterval', 'cancelAnimationFrame'])
        define(name, id => {
            timers.delete(Number(id));
        });
    define('queueMicrotask', fn => Promise.resolve().then(fn));
    define('performance', Object.freeze({ now: () => port.now() }));
