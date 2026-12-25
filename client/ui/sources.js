'use strict';

const sourcesWindow = document.querySelector('#sources');
let repaintSources;
function openSources(choose = null, accept = () => true) {
    const input = el('input');
    input.type = 'search';
    input.placeholder = tr('sources.find');
    input.setAttribute('aria-label', input.placeholder);
    const list = el('div', 'source-results');
    const tabs = group();
    let mode = 'all';
    const title = el('h2', '', tr('plugin.sources'));
    title.id = 'sources-title';
    const close = circle(tr('common.close'), 'close', () => sourcesWindow.close());
    const head = el(
        'header',
        '',
        title,
        choose ? null : circle(tr('plugin.add'), 'plus', () => $('#module-file').click(), 'tonal'),
        close,
    );
    const field = el('div', 'source-find', glyph('search'), input);
    const modes = [
        ['all', tr('search.all')],
        ['on', tr('sources.on')],
        ['off', tr('sources.off')],
        ['installed', tr('plugin.installed')],
    ];
    function paint() {
        const term = input.value.trim().toLowerCase();
        const matches = data.plugins
            .filter(accept)
            .filter((p) => {
                if (
                    (mode === 'installed' && !p.installed) ||
                    (mode === 'on' && !p.enabled) ||
                    (mode === 'off' && p.enabled)
                )
                    return false;
                const m = p.manifest;
                return [m.id, m.name, p.baseName, m.description, m.station, m.section, m.screen].some((s) =>
                    s?.toLowerCase().includes(term),
                );
            })
            .sort((a, b) => a.manifest.name.localeCompare(b.manifest.name, locale));
        const rows = el('div', 'rows');
        for (const p of matches) {
            const m = p.manifest;
            if (choose) {
                const row = button(
                    m.name,
                    null,
                    'row source-pick',
                    () => {
                        sourcesWindow.close();
                        return choose(p);
                    },
                    true,
                );
                row.append(glyph('plugin'), meta(m.name, m.description), glyph('right'));
                rows.append(row);
            } else rows.append(pluginSetting(p));
        }
        const scroll = list.scrollTop;
        list.replaceChildren(matches.length ? rows : hint(tr('search.none')));
        list.scrollTop = scroll;
    }
    function filterBy(id) {
        mode = id;
        for (const tab of tabs.children) {
            const on = tab.dataset.mode === mode;
            tab.className = on ? 'picked' : 'soft';
            tab.setAttribute('aria-pressed', String(on));
        }
        list.scrollTop = 0;
        paint();
    }
    for (const [id, label] of modes) {
        const tab = button(label, null, '', () => filterBy(id));
        tab.dataset.mode = id;
        tabs.append(tab);
    }
    input.oninput = () => {
        list.scrollTop = 0;
        paint();
    };
    input.onkeydown = (e) => {
        if (e.key === 'ArrowDown') $('button', list)?.focus();
        if (e.key === 'Enter' && choose && $$('.row', list).length === 1) $('button', list)?.click();
    };
    repaintSources = paint;
    sourcesWindow.replaceChildren(...[head, field, choose ? null : tabs, list].filter(Boolean));
    filterBy('all');
    sourcesWindow.showModal();
    if (!matchMedia('(max-width:740px)').matches) input.focus();
}
sourcesWindow.addEventListener('close', () => {
    repaintSources = null;
    if ($('output', sourcesWindow)) document.body.append($('output', sourcesWindow));
});
sourcesWindow.addEventListener('click', (e) => {
    if (e.target !== sourcesWindow) return;
    const rect = sourcesWindow.getBoundingClientRect();
    if (e.clientX < rect.left || e.clientX > rect.right || e.clientY < rect.top || e.clientY > rect.bottom)
        sourcesWindow.close();
});

function openSource(p) {
    sourcesWindow.close();
    const m = p.manifest;
    if (m.station || m.screen || m.section) navigate('ext/' + m.id, { from: route, previous: argument });
    else if (m.search) navigate('search', { source: m.id });
    else configure(p);
}

function extensionButtons(slot) {
    const buttons = [];
    for (const p of data.plugins.filter(active)) {
        for (const item of p.manifest.panels || []) {
            if (item.slot !== slot) continue;
            const label = item.label + ' · ' + p.manifest.name;
            const go = () =>
                navigate('panel', { source: p.manifest.id, id: item.id, from: route, previous: argument });
            buttons.push(
                button(label, 'plugin', slot === 'track' || slot === 'player' ? 'menu' : 'tonal', go),
            );
        }
    }
    return buttons;
}

function extensions(slot) {
    const buttons = extensionButtons(slot);
    return buttons.length ? el('div', 'extension-actions', ...buttons) : null;
}

function panelScreen(arg) {
    const p = source(arg.source);
    const panel = p?.manifest.panels?.find((item) => item.id === arg.id);
    if (!panel || !active(p)) return navigate('library');
    header(panel.label, [], () => navigate(arg.from, arg.previous));
    screen.append(hint(p.manifest.name));
    if (panel.description) screen.append(el('p', 'panel-description', panel.description));
    for (const block of panel.blocks?.length ? panel.blocks : ['catalog']) {
        const node = el('div', 'panel-block');
        node.dataset.block = block;
        screen.append(node);
        if (block === 'catalog') feed(node, p, { kind: 'panel', term: panel.id });
        if (block === 'timer') node.append(button(tr('timer.title'), 'moon', 'tonal', sleepSheet));
        if (block === 'artists')
            node.append(button(tr('artists.title'), 'artists', 'tonal', () => navigate('artists')));
        if (block === 'search')
            node.append(button(tr('nav.search'), 'search', 'tonal', () => navigate('search')));
    }
    drawBlocks();
}

function drawBlocks() {
    if (route !== 'panel') return;
    for (const node of $$('.panel-block', screen)) {
        const key = node.dataset.block;
        if (key === 'player') {
            const t = current();
            node.replaceChildren(
                el(
                    'div',
                    'panel-player',
                    el(
                        'div',
                        'line',
                        cover(t),
                        meta(shown(t)?.title || tr('player.idle'), t ? artistLabel(t) : tr('player.choose')),
                    ),
                    transport(),
                    timeline(),
                ),
            );
        }
        if (key === 'queue') node.replaceChildren(button(tr('player.queue'), 'queue', 'tonal', queueSheet));
        if (key === 'favorites' || key === 'recent') {
            const tracks =
                key === 'favorites' ? library.favorites : options().hide_recent ? [] : library.recent;
            node.hidden = !tracks.length;
            node.replaceChildren(
                heading(tr(key === 'favorites' ? 'library.favorites' : 'library.recent')),
                cards(tracks),
            );
        }
    }
    progress(seconds, duration);
}
