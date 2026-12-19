'use strict';

function modulePermissions(info) {
    if (!info.hosts.length) return hint(tr('module.offline'));
    return el(
        'div',
        'module-permissions',
        el('b', '', tr('module.access')),
        ...info.hosts.map((host) => el('code', '', host)),
        el('p', '', info.search ? tr('module.search') : tr('module.browse')),
    );
}

async function changeModule(op, id, info) {
    const confirm = $('dialog .primary');
    confirm.disabled = true;
    try {
        await api('plugins/' + op, { id });
        if (current()?.source === info.id) stopPlayback();
        if (confirm.isConnected) closeSheet();
        await refresh();
        toast(tr(op === 'remove' ? 'module.removed' : 'module.installed', { name: info.name }));
    } finally {
        confirm.disabled = false;
    }
}

function removeModule(info) {
    sheet(
        tr('module.remove'),
        el('p', 'module-details', tr('module.warning', { name: info.name })),
        actions(
            button(tr('common.cancel'), null, 'soft', closeSheet),
            button(tr('common.remove'), 'trash', 'primary', () => changeModule('remove', info.id, info)),
        ),
    );
}

async function inspectModule(file) {
    if (!file) return;
    if (file.size > 1024 * 1024) return toast(tr('module.size'));
    const busy = hint(tr('module.verify'));
    sheet(tr('plugin.add'), busy);
    try {
        const response = await fetch('plugins/inspect', {
            method: 'POST',
            body: file,
            headers: { 'Content-Type': 'application/wasm' },
        });
        if (!response.ok)
            throw new Error(hostText((await response.text()).slice(0, 160) || tr('module.failed')));
        const { id, plugin, previous, sha256 } = await response.json();
        if (!busy.isConnected || !dialog.open) return;
        const hash = el('details', 'module-hash', el('summary', '', 'SHA-256'), el('code', '', sha256));
        sheet(
            previous ? tr('module.replaceTitle') : tr('module.installTitle'),
            el(
                'div',
                'module-details',
                el(
                    'div',
                    'line',
                    el('span', 'cover', glyph('plugin')),
                    el(
                        'div',
                        '',
                        el('b', '', plugin.name),
                        el('small', '', plugin.id + ' · ' + plugin.version),
                    ),
                ),
                el('p', '', plugin.description),
                previous
                    ? el('p', '', tr('module.previous', { name: previous.name, version: previous.version }))
                    : null,
                modulePermissions(plugin),
                hash,
                hint(tr('module.trust')),
            ),
            actions(
                button(tr('common.cancel'), null, 'soft', closeSheet),
                button(previous ? tr('module.replace') : tr('module.install'), 'check', 'primary', () =>
                    changeModule('install', id, plugin),
                ),
            ),
        );
    } catch (error) {
        if (busy.isConnected && dialog.open) {
            busy.textContent = error.message;
            dialog.append(
                actions(button(tr('module.another'), 'upload', 'tonal', () => $('#module-file').click())),
            );
        }
    }
}

document.querySelector('#module-file').onchange = (event) => {
    const file = event.target.files[0];
    event.target.value = '';
    run(() => inspectModule(file));
};
