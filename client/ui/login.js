'use strict';

let cancelSignIn;

function signIn(p) {
    const source = p.manifest.id;
    const url = p.manifest.device_login.verification_url;
    const body = el('div', 'device-login', hint(tr('login.request')));
    sheet(tr('login.title', { name: p.manifest.name }), body);
    let id,
        timer,
        deadline,
        busy = false,
        cancelled = false;
    const remember = el('input');
    remember.type = 'checkbox';
    remember.checked = true;
    const activeDialog = () => !cancelled && dialog.open && body.isConnected;
    const cancelRequest = () => api('login/cancel', { source, id }).catch(() => {});
    function finish() {
        clearTimeout(timer);
        document.removeEventListener('visibilitychange', onReturn);
        if (cancelSignIn === cancel) cancelSignIn = null;
    }
    function cancel() {
        cancelled = true;
        finish();
        if (id) cancelRequest();
    }
    function failed(error) {
        if (!activeDialog()) return;
        cancel();
        body.replaceChildren(
            hint(error.message),
            actions(
                button(tr('common.back'), null, 'soft', () => configure(p)),
                button(tr('common.again'), null, 'primary', () => signIn(p)),
            ),
        );
    }
    function schedule(ms) {
        clearTimeout(timer);
        timer = setTimeout(poll, Math.max(1, Math.min(ms, deadline - Date.now())));
    }
    function onReturn() {
        if (!document.hidden && !busy) poll();
    }
    async function poll() {
        if (!activeDialog() || busy) return;
        if (Date.now() >= deadline) return failed(new Error(tr('login.expired')));
        busy = true;
        remember.disabled = true;
        clearTimeout(timer);
        try {
            const result = await api('login/poll', { source, id, remember: remember.checked });
            if (result.plugin) {
                finish();
                await refresh();
                toast(tr('login.account', { name: result.plugin.account }));
                if (result.plugin.manifest.likes) {
                    try {
                        await importLikes(result.plugin);
                    } catch {
                        toast(tr('login.importFailed'));
                    }
                }
            } else if (activeDialog()) schedule(result.retry_ms);
        } catch (error) {
            failed(error);
        } finally {
            busy = false;
            remember.disabled = false;
        }
    }
    cancelSignIn = cancel;
    run(async () => {
        try {
            const code = await api('login/start', { source });
            id = code.id;
            if (!activeDialog()) return cancelRequest();
            deadline = Date.now() + code.expires_in * 1000;
            const link = el('a', 'verification', url);
            link.href = url;
            link.rel = 'noreferrer';
            const copy = (value) => async () => {
                try {
                    await navigator.clipboard.writeText(value);
                    toast(tr('login.copied'));
                } catch {
                    toast(tr('login.manual'));
                }
            };
            const wait = hint(tr('login.wait'));
            wait.setAttribute('role', 'status');
            body.replaceChildren(
                hint(tr('login.instructions')),
                link,
                el('strong', 'device-code', code.user_code),
                actions(
                    button(tr('login.copyCode'), null, 'tonal', copy(code.user_code)),
                    button(tr('login.copyLink'), null, 'soft', copy(url)),
                ),
                el('label', 'remember', remember, tr('login.remember')),
                wait,
                actions(button(tr('common.cancel'), null, 'soft', () => configure(p))),
            );
            document.addEventListener('visibilitychange', onReturn);
            schedule(code.retry_ms);
        } catch (error) {
            failed(error);
        }
    });
}
