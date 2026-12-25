'use strict';

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
const main = $('main');
const dialog = $('dialog');
const mediaId = ({ source, key }) => ({ source, key });
const same = (a, b) => !!a && !!b && a.source === b.source && a.key === b.key;
const active = (p) => p.status === 'Ready';
const source = (id) => data.plugins.find((p) => p.manifest.id === id);
const count = (n) => plural('tracks', n);
let data,
    library,
    route = 'library',
    argument,
    screen,
    searchText = '',
    filter = '',
    notice,
    searchTimer;
let changes = Promise.resolve();

function el(tag, cls, ...children) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    node.append(...children.filter((c) => c != null));
    return node;
}
function glyph(name, filled) {
    const wrap = el('span');
    wrap.innerHTML = icon(name, filled);
    return wrap.firstElementChild;
}
function run(action) {
    return Promise.resolve()
        .then(action)
        .catch((error) => toast(error.message || tr('common.error')));
}
function button(label, symbol, cls, action, only = false) {
    const node = el('button', cls, symbol ? glyph(symbol) : null, only ? null : label);
    node.type = 'button';
    node.title = label;
    node.setAttribute('aria-label', label);
    node.onclick = () => run(action);
    return node;
}
const circle = (label, symbol, action, cls = '') => button(label, symbol, 'round ' + cls, action, true);
const actions = (...items) => el('div', 'actions', ...items);
const group = (...items) => el('div', 'group', ...items);
const hint = (text) => el('p', 'hint', text);
const heading = (title, action) => el('div', 'bar', el('h2', '', title), action);
function toast(message) {
    const node = $('output');
    if (dialog.open) dialog.append(node);
    else if (sourcesWindow.open) sourcesWindow.append(node);
    else document.body.append(node);
    node.hidden = false;
    node.textContent = message;
    clearTimeout(notice);
    notice = setTimeout(() => (node.hidden = true), 3600);
}
dialog.addEventListener('close', () => {
    if (!dialog.open) cancelSignIn?.();
});
function closeSheet() {
    closePicker();
    cancelSignIn?.();
    if (dialog.open) dialog.close();
}
function sheet(title, ...content) {
    closePicker();
    cancelSignIn?.();
    if ($('output', dialog)) document.body.append($('output', dialog));
    dialog.replaceChildren(
        el('header', '', el('h2', '', title), circle(tr('common.close'), 'close', closeSheet)),
        ...content.filter((item) => item != null),
    );
    if (!dialog.open) dialog.showModal();
    dialog.scrollTop = 0;
}
dialog.addEventListener('click', (e) => {
    if (e.target !== dialog) return;
    const rect = dialog.getBoundingClientRect();
    if (e.clientY < rect.top || e.clientY > rect.bottom || e.clientX < rect.left || e.clientX > rect.right)
        closeSheet();
});
async function api(path, body) {
    const response = await fetch(
        path,
        body === undefined
            ? {}
            : {
                  method: 'POST',
                  headers: { 'Content-Type': 'application/json' },
                  body: JSON.stringify(body),
              },
    );
    if (!response.ok)
        throw new Error(hostText((await response.text()).slice(0, 160) || tr('common.request')));
    return response.json();
}
function change(op, payload = {}, owner = null) {
    if (!owner && (op === 'play' || op === 'clear')) startingStation = null;
    const promise = changes.then(async () => {
        if (owner && owner !== (op === 'play' ? startingStation : station)) return;
        if (op === 'options') payload = { options: { ...options(), ...payload.patch } };
        const result = await api('change', { op, ...payload });
        if (result.play || op === 'clear') {
            stationEvent('skipped', seconds);
            if (sleepUntil === -1) setSleep(0);
        }
        if (op === 'play' || op === 'clear') station = owner;

        library = result.library;
        if (op === 'options') theme();
        if (
            op === 'played' &&
            !options().no_history &&
            ['stats', 'history', 'artists', 'artist'].includes(route)
        )
            refreshListening();
        if (op === 'played' && route === 'panel') drawBlocks();
        if (result.play) run(() => startTrack());
        if (!['progress', 'played'].includes(op)) {
            drawPlayer();
            markCurrent();
        }
    });
    changes = promise.catch(() => {});
    return promise;
}
async function refresh() {
    await changes;
    const initial = !data;
    data = await api('state');
    library = data.library;
    applyLanguage();
    theme();
    drawPlayer();
    if (initial && options().start) route = options().start;
    navigate(route, argument);
    if (sourcesWindow.open) repaintSources?.();
}
function snowfall() {
    const layer = el('div', 'snowfall');
    layer.setAttribute('aria-hidden', 'true');
    for (let i = 0; i < 32; i++) {
        const flake = glyph('snow');
        const duration = 12 + Math.random() * 14;
        flake.style.left = ((i * 13) % 32 + Math.random()) * 100 / 32 + '%';
        flake.style.width = 9 + Math.random() * 12 + 'px';
        flake.style.animationDuration = duration + 's';
        flake.style.animationDelay = -Math.random() * duration + 's';
        layer.append(flake);
    }
    document.body.append(layer);
}
function theme() {
    const root = document.documentElement;
    const dark =
        library.mode === 'dark' ||
        ((!library.mode || library.mode === 'system') && matchMedia('(prefers-color-scheme: dark)').matches);
    root.classList.toggle('dark', dark);
    for (const key of ['black', 'round_art', 'compact', 'reduced_motion'])
        root.classList.toggle(key, !!options()[key]);
    for (const list of $$('.tracks')) list.classList.toggle('track-grid', !options().compact);
    pluginTheme();
    const snow = $('.snowfall');
    if (options().hide_snow || options().reduced_motion) snow?.remove();
    else if (!snow) snowfall();
    syncColors();
}
const tintNames = {
    background: '--base',
    surface: '--panel',
    raised: '--high',
    text: '--text',
    muted: '--muted',
    mint: '--mint',
    on_mint: '--pine',
    berry: '--berry',
    on_berry: '--jam',
};
function pluginColors() {
    const theme = data?.plugins.find((p) => p.status === 'Ready' && p.manifest.theme)?.manifest.theme;
    const dark = document.documentElement.classList.contains('dark');
    const colors = Object.entries(theme?.[dark ? 'dark' : 'light'] || {});
    return Object.fromEntries(colors.filter(([, color]) => /^#[0-9a-f]{6}$/i.test(color)));
}
function pluginTheme() {
    const { style, classList } = document.documentElement;
    const colors = pluginColors();
    const black = classList.contains('dark') && classList.contains('black');
    for (const [key, name] of Object.entries(tintNames)) {
        if (colors[key] && !(black && ['background', 'surface', 'raised'].includes(key)))
            style.setProperty(name, colors[key]);
        else style.removeProperty(name);
    }
}
function staticAccent() {
    const root = document.documentElement;
    const dark = root.classList.contains('dark');
    const color = library.accent;
    if (/^#[0-9a-f]{6}$/i.test(color)) {
        const mix = (base, amount) => 'color-mix(in srgb,' + color + ' ' + amount + '%, ' + base + ')';
        root.style.setProperty('--accent', dark ? mix('white', 53) : mix('black', 83));
        root.style.setProperty('--tone', dark ? mix('#211f26', 32) : mix('white', 21));
        root.style.setProperty('--on', dark ? '#15121d' : '#fff');
    } else {
        const colors = pluginColors();
        for (const [key, name] of [
            ['accent', '--accent'],
            ['tone', '--tone'],
            ['on_accent', '--on'],
        ]) {
            if (colors[key]) root.style.setProperty(name, colors[key]);
            else root.style.removeProperty(name);
        }
    }
}
function nav() {
    const brand = el('div', 'brand', 'Wavedot');
    const mark = el('img');
    mark.src = 'mark.svg';
    mark.alt = '';
    brand.prepend(mark);
    const links = [
        ['library', tr('nav.library'), 'library'],
        ['search', tr('nav.search'), 'search'],
    ];
    const destinations = data.plugins.filter((p) => active(p) && p.manifest.screen);
    if (destinations.length === 1 && data.plugins.length <= 6) {
        const m = destinations[0].manifest;
        links.push(['ext/' + m.id, m.screen, m.live ? 'air' : 'plugin']);
    } else if (data.plugins.length) links.push(['sources', tr('plugin.sources'), 'plugin']);
    links.push(['settings', tr('nav.settings'), 'settings']);
    $('nav').replaceChildren(
        brand,
        ...links.map(([id, name, symbol]) => {
            const item = button(name, null, '', () => (id === 'sources' ? openSources() : navigate(id)));
            item.prepend(el('span', '', glyph(symbol)));
            if (
                id === route ||
                (id === 'sources' && route.startsWith('ext/')) ||
                (['collection', 'artist', ...libraryPages].includes(route) && id === 'library') ||
                (settingsPages.includes(route) && id === 'settings')
            )
                item.setAttribute('aria-current', 'page');
            return item;
        }),
    );
}
function navigate(id, arg) {
    clearTimeout(searchTimer);
    closeSheet();
    if (id === 'search' && arg?.source) filter = arg.source;
    else if (id === 'search' && options().device_search) filter = 'device';
    route = id;
    argument = arg;
    nav();
    screen = el('section');
    main.replaceChildren(screen);
    main.scrollTop = 0;
    if (id === 'library') home();
    else if (id === 'settings') settings();
    else if (id === 'artists') artistsScreen();
    else if (id === 'artist') artistScreen(arg);
    else if (id === 'history') historyScreen();
    else if (id === 'stats') statsScreen();
    else if (id === 'appearance') appearanceScreen();
    else if (id === 'playback') playbackScreen();
    else if (id === 'privacy') privacyScreen();
    else if (id === 'collection') collection(arg);
    else if (id === 'search') search();
    else if (id === 'panel') panelScreen(arg);
    else if (id === 'action') {
        header(arg.p.manifest.action, [trackLayout()], true);
        const list = el('div');
        screen.append(list);
        feed(list, arg.p, { kind: 'action', track: arg.track });
    } else {
        const p = source(id.slice(4));
        if (!p || !active(p)) return navigate('library');
        const m = p.manifest;
        const buttons = [circle(tr('nav.settings'), 'settings', () => configure(p), 'tonal')];
        if (m.screen || m.section) buttons.unshift(trackLayout());
        if (m.search)
            buttons.unshift(
                circle(tr('nav.search'), 'search', () => navigate('search', { source: m.id }), 'tonal'),
            );
        header(m.screen || m.name, buttons, arg?.from ? () => navigate(arg.from, arg.previous) : true);
        if (m.station) {
            screen.append(stationCard(p));
            drawStations();
        }
        if (m.screen || m.section) {
            const list = el('div');
            screen.append(list);
            feed(list, p, { kind: 'section' });
        }
    }
}
window.playerBack = () => {
    if (picker.open) closePicker();
    else if (dialog.open) closeSheet();
    else if (sourcesWindow.open) sourcesWindow.close();
    else if (route === 'panel' || (route.startsWith('ext/') && argument?.from))
        navigate(argument.from, argument.previous);
    else if (settingsPages.includes(route)) navigate(argument?.from || 'settings');
    else if (route === 'artist') navigate(argument.from || 'artists', argument.previous);
    else if (route !== 'library') navigate('library');
    else return false;
    return true;
};
function header(title, buttons = [], back = false) {
    screen.append(
        el(
            'header',
            '',
            el(
                'div',
                'line',
                back
                    ? circle(
                          tr('common.back'),
                          'back',
                          typeof back === 'function'
                              ? back
                              : () => navigate(back === true ? 'library' : back),
                          'soft',
                      )
                    : null,
                el('h1', '', title),
            ),
            actions(...buttons),
        ),
    );
}
let editList, editMap;
function shown(track) {
    if (!track || !library) return track;
    if (editList !== library.edits) {
        editList = library.edits;
        editMap = new Map((editList || []).map((e) => [JSON.stringify(mediaId(e)), e]));
    }
    const edit = editMap?.get(JSON.stringify(mediaId(track)));
    if (!edit) return track;
    return {
        ...track,
        title: edit.title ?? track.title,
        artist: edit.artist ?? track.artist,
        artists: edit.artist ? edit.artist.split(', ') : track.artists,
        cover: edit.cover ?? track.cover,
    };
}
const playlistById = (id) => library.playlists.find((p) => p.id === id);
const field = (label, input) => el('label', '', el('span', '', label), input);
const menu = (label, symbol, task) =>
    button(label, symbol, 'menu', () => {
        closeSheet();
        return task();
    });
function trackMatches(track, term) {
    const view = shown(track);
    return [view.title, view.artist, view.album].join(' ').toLowerCase().includes(term.toLowerCase());
}
function cover(item, extra = '') {
    const track = shown(item);
    const kind = track ? [...track.title].reduce((n, c) => n + c.charCodeAt(0), 0) % 3 : 0;
    const node = el('span', 'cover c' + kind + ' ' + extra, glyph('music'));
    if (track?.cover && !options().hide_art) {
        const img = el('img');
        img.alt = '';
        img.loading = 'lazy';
        img.referrerPolicy = 'no-referrer';
        img.onerror = () => img.remove();
        const local = /^(artwork|covers)\//.test(track.cover);
        img.src = !local && source(track.source)?.routed_artwork
            ? 'artwork?source=' + encodeURIComponent(track.source) + '&url=' + encodeURIComponent(track.cover)
            : track.cover;
        node.append(img);
    }
    return node;
}
function meta(name, sub) {
    return el('span', 'meta', el('b', '', name), el('small', '', sub));
}
function art(heart) {
    const box = el('span');
    let picture = '';
    if (heart) {
        ['#9674ff', '#f0c4ff', '#ad7deb', '#fa96be', '#ffdfeb'].forEach((color, i) => {
            picture +=
                '<path transform="translate(100 98) scale(' +
                (1 - i * 0.17) +
                ') translate(-100 -98)" fill="' +
                color +
                '" d="M100 183C79 166 4 120 4 63C4 11 66 -4 100 42C134 -4 196 11 196 63C196 120 121 166 100 183Z"/>';
        });
    } else {
        picture = '<circle cx="100" cy="100" r="95" fill="#11453f"/>';
        for (let i = 40; i < 94; i += 4)
            picture +=
                '<circle cx="100" cy="100" r="' + i + '" stroke="#63d2b9" stroke-opacity=".44" fill="none"/>';
        picture +=
            '<path fill="#8debd9" opacity=".34" d="M100 100 23 44Q46 12 86 6ZM100 100l77 56q-23 32-63 38Z"/><circle cx="100" cy="100" r="37" fill="#f3e998"/><circle cx="100" cy="100" r="9" fill="#124b42"/>';
    }
    box.innerHTML = '<svg class="art" viewBox="0 0 200 200" aria-hidden="true">' + picture + '</svg>';
    return box.firstElementChild;
}
function tile(kind, title, tracks, playlist) {
    const target = playlist ? { kind, id: playlist.id } : { kind, title };
    const node = button(title, null, 'tile ' + kind, () => navigate('collection', target), true);
    node.append(
        el('div', '', el('b', '', title), el('small', '', count(tracks.length))),
        el('span', 'arrow', glyph('right')),
        playlist
            ? cover(playlist.cover ? { title, cover: playlist.cover } : tracks[0], 'stack')
            : art(kind === 'like'),
    );
    return node;
}
function sortable(container, move) {
    const items = [...container.children];
    let from = -1;
    const clear = () => items.forEach((node) => node.classList.remove('dragging', 'drop'));
    items.forEach((node, index) => {
        node.draggable = true;
        node.ondragstart = (e) => {
            from = index;
            e.dataTransfer.effectAllowed = 'move';
            e.dataTransfer.setData('text/plain', String(index));
            node.classList.add('dragging');
        };
        node.ondragend = () => {
            from = -1;
            clear();
        };
        node.ondragover = (e) => {
            if (from < 0) return;
            e.preventDefault();
            items.forEach((item) => item.classList.toggle('drop', item === node && index !== from));
        };
        node.ondrop = (e) => {
            e.preventDefault();
            const start = from;
            from = -1;
            clear();
            if (start >= 0 && start !== index) run(() => move(start, index));
        };
    });
    return container;
}
const addFiles = () => button(tr('library.import'), 'upload', 'tonal', () => $('#files').click());
function home() {
    screen.classList.add('home');
    header(tr('nav.library'), [
        addFiles(),
        button(tr('library.playlist'), 'plus', 'primary', () => newPlaylist()),
    ]);
    const stations = data.plugins.filter(
        (p) => p.enabled && p.manifest.station && p.status !== 'Unsupported API',
    );
    for (const p of stations.slice(0, 3)) screen.append(stationCard(p));
    drawStations();
    screen.append(
        el(
            'div',
            'tiles',
            tile('like', tr('library.favorites'), library.favorites),
            tile('device', tr('library.device'), data.device),
        ),
    );
    screen.append(libraryLinks());
    const extra = extensions('library');
    if (extra) screen.append(extra);
    if (data.plugins.length) screen.append(sourceLink());
    const albums = library.playlists;
    if (albums.length)
        screen.append(
            heading(tr('library.playlists')),
            sortable(
                el('div', 'albums', ...albums.map((p) => tile('custom', p.title, p.tracks, p))),
                async (from, to) => {
                    await change('move_playlist', { playlist: albums[from].id, to });
                    navigate('library');
                },
            ),
        );
    if (library.recent.length && !options().hide_recent)
        screen.append(heading(tr('library.recent')), cards(library.recent));
    for (const p of data.plugins
        .filter((p) => active(p) && p.manifest.section && !options().hide_feeds)
        .slice(0, 3)) {
        const node = el('div');
        screen.append(heading(p.manifest.section), node);
        feed(node, p, { kind: 'section' }, true);
    }
    const available = data.plugins.filter(
        (p) => p.enabled && p.manifest.search && !p.manifest.station && !active(p),
    );
    if (available.length)
        screen.append(
            heading(tr('library.connect')),
            el('div', 'rows', ...available.slice(0, 3).map(pluginRow)),
        );
}
function cards(tracks) {
    return el(
        'div',
        'rail',
        ...tracks.slice(0, 20).map((t, index) => {
            const view = shown(t);
            const card = button(view.title, null, 'card', () => change('play', { tracks, index }), true);
            card.append(cover(t), meta(view.title, trackLabel(t)));
            return card;
        }),
    );
}
function newPlaylist(track) {
    const input = el('input');
    input.placeholder = tr('library.name');
    input.maxLength = 100;
    const create = button(tr('library.create'), 'plus', 'primary', async () => {
        const name = input.value.trim();
        if (!name) return input.focus();
        await change('create', { name, tracks: track ? [track] : [] });
        closeSheet();
        if (route === 'library') navigate(route);
        toast(tr('library.created', { name }));
    });
    input.onkeydown = (e) => {
        if (e.key === 'Enter') create.click();
    };
    sheet(tr('library.playlist'), input, actions(create));
    input.focus();
}
function trackLayout() {
    const item = circle('', null, toggleLayout, 'soft track-layout');
    async function toggleLayout() {
        item.disabled = true;
        try {
            await saveOptions({ compact: !options().compact });
            render();
        } finally {
            item.disabled = false;
        }
    }
    function render() {
        const compact = options().compact;
        item.title = compact ? tr('library.grid') : tr('library.list');
        item.setAttribute('aria-label', item.title);
        item.replaceChildren(glyph(compact ? 'grid' : 'list'));
    }
    render();
    return item;
}
function collection({ kind, title, id }) {
    const playlist = kind === 'custom' ? playlistById(id) : null;
    if (kind === 'custom' && !playlist) return navigate('library');
    const tracks = playlist ? playlist.tracks : kind === 'like' ? library.favorites : data.device;
    const controls = tracks.length ? [trackLayout()] : [];
    if (kind === 'device' && tracks.length) controls.push(addFiles());
    if (playlist)
        controls.push(circle(tr('library.options'), 'more', () => playlistMenu(playlist), 'tonal'));
    if (tracks.length)
        controls.push(
            button(tr('library.play'), 'play', 'primary', () => change('play', { tracks, index: 0 })),
        );
    header(playlist ? playlist.title : title, controls, true);
    if (tracks.length && playlist)
        screen.append(
            sortable(rows(tracks), async (from, to) => {
                await change('move_track', { playlist: playlist.id, id: mediaId(tracks[from]), to });
                navigate(route, argument);
            }),
        );
    else if (tracks.length) screen.append(rows(tracks));
    else
        screen.append(
            el(
                'div',
                'empty',
                glyph(kind === 'like' ? 'favorite' : 'music'),
                hint(
                    kind === 'like'
                        ? tr('library.emptyLikes')
                        : kind === 'device'
                          ? tr('library.emptyDevice')
                          : tr('library.emptyList'),
                ),
                kind === 'device'
                    ? addFiles()
                    : button(tr('library.search'), 'search', 'primary', () => navigate('search')),
            ),
        );
}
function playlistMenu(playlist) {
    const index = library.playlists.indexOf(playlist);
    const move = (to) => async () => {
        await change('move_playlist', { playlist: playlist.id, to });
        navigate(route, argument);
    };
    sheet(
        playlist.title,
        menu(tr('library.edit'), 'edit', () => editPlaylist(playlist)),
        index > 0 ? menu(tr('library.earlier'), 'up', move(index - 1)) : null,
        index < library.playlists.length - 1 ? menu(tr('library.later'), 'lower', move(index + 1)) : null,
        menu(tr('library.delete'), 'trash', () =>
            sheet(
                tr('library.confirm'),
                hint(playlist.title),
                actions(
                    button(tr('common.cancel'), null, '', closeSheet),
                    button(tr('common.delete'), 'trash', 'primary', async () => {
                        await change('delete', { playlist: playlist.id });
                        navigate('library');
                    }),
                ),
            ),
        ),
    );
}
let pasteTarget;
function artworkField(override, fallback) {
    let choice = 'keep',
        picked = override;
    const preview = el('span', 'preview');
    const input = el('input');
    input.type = 'file';
    input.accept = 'image/png,image/jpeg,image/webp,image/gif';
    input.hidden = true;
    const remove = button(tr('edit.removeImage'), 'trash', 'soft', () => {
        choice = 'reset';
        picked = null;
        draw();
    });
    async function use(blob) {
        if (!blob) return;
        const response = await fetch('artwork', {
            method: 'POST',
            body: blob,
            headers: { 'Content-Type': 'application/octet-stream' },
        });
        if (!response.ok)
            throw new Error(hostText((await response.text()).slice(0, 160) || tr('common.request')));
        picked = (await response.json()).cover;
        choice = { use: picked };
        draw();
    }
    input.onchange = () =>
        run(() => {
            const file = input.files[0];
            input.value = '';
            return use(file);
        });
    const paste = button(tr('edit.paste'), 'paste', 'soft', async () => {
        if (!navigator.clipboard?.read) throw new Error(tr('edit.shortcut'));
        for (const item of await navigator.clipboard.read()) {
            const type = item.types.find((t) => t.startsWith('image/'));
            if (type) return use(await item.getType(type));
        }
        throw new Error(tr('edit.clipboard'));
    });
    function draw() {
        preview.replaceChildren(cover(picked ? { title: '', cover: picked } : fallback));
        remove.hidden = !picked;
    }
    draw();
    const node = el(
        'div',
        'artwork',
        preview,
        el(
            'div',
            'choices',
            button(tr('edit.image'), 'image', 'tonal', () => input.click()),
            paste,
            remove,
        ),
        input,
    );
    pasteTarget = { node, use };
    return { node, value: () => choice };
}
document.addEventListener('paste', (e) => {
    if (!dialog.open || !pasteTarget || !dialog.contains(pasteTarget.node)) return;
    const image = [...(e.clipboardData?.files || [])].find((file) => file.type.startsWith('image/'));
    if (!image) return;
    e.preventDefault();
    run(() => pasteTarget.use(image));
});
function editPlaylist(playlist) {
    const input = el('input');
    input.value = playlist.title;
    input.placeholder = tr('library.name');
    input.maxLength = 100;
    const artwork = artworkField(playlist.cover, playlist.tracks[0]);
    sheet(
        tr('library.edit'),
        field(tr('library.name'), input),
        artwork.node,
        actions(
            button(tr('common.save'), 'check', 'primary', async () => {
                await change('update', { playlist: playlist.id, name: input.value, cover: artwork.value() });
                navigate(route, argument);
            }),
        ),
    );
}
function editTrack(track) {
    const edit = (library.edits || []).find((e) => same(e, track));
    const view = shown(track);
    const title = el('input');
    title.value = view.title;
    title.maxLength = 200;
    const artist = el('input');
    artist.value = view.artist;
    artist.placeholder = tr('edit.commas');
    const artwork = artworkField(edit?.cover, track);
    const done = () => navigate(route, argument);
    sheet(
        tr('track.edit'),
        field(tr('edit.title'), title),
        field(tr('edit.artists'), artist),
        artwork.node,
        actions(
            edit
                ? button(tr('edit.restore'), 'undo', '', async () => {
                      await change('restore', { id: mediaId(track) });
                      done();
                  })
                : null,
            button(tr('common.save'), 'check', 'primary', async () => {
                await change('edit', {
                    track,
                    title: title.value,
                    artist: artist.value,
                    cover: artwork.value(),
                });
                done();
            }),
        ),
    );
}
let favoriteTracks, favoriteIds;
function favorite(t) {
    if (favoriteTracks !== library.favorites) {
        favoriteTracks = library.favorites;
        favoriteIds = new Set(favoriteTracks.map((f) => JSON.stringify(mediaId(f))));
    }
    return favoriteIds.has(JSON.stringify(mediaId(t)));
}
function heart(t) {
    const on = favorite(t);
    const b = circle(
        on ? tr('track.unlike') : tr('track.like'),
        'favorite',
        async () => {
            await change('favorite', { track: t });
            if (route === 'collection' && argument.kind === 'like') navigate(route, argument);
            else if (route === 'library') navigate(route);
            else markCurrent();
        },
        on ? 'active' : '',
    );
    b.dataset.favorite = JSON.stringify(mediaId(t));
    b.setAttribute('aria-pressed', String(on));
    b.innerHTML = icon('favorite', on);
    return b;
}
function markCurrent() {
    for (const node of $$('.row[data-id]'))
        node.classList.toggle('current', same(JSON.parse(node.dataset.id), current()));
    for (const b of $$('[data-favorite]')) {
        const liked = favorite(JSON.parse(b.dataset.favorite));
        if (String(liked) === b.getAttribute('aria-pressed')) continue;
        b.setAttribute('aria-pressed', String(liked));
        b.title = liked ? tr('track.unlike') : tr('track.like');
        b.setAttribute('aria-label', b.title);
        b.classList.toggle('active', liked);
        b.innerHTML = icon('favorite', liked);
    }
}
function rows(tracks, queue = false) {
    return el(
        'div',
        queue ? 'rows' : options().compact ? 'rows tracks' : 'rows tracks track-grid',
        ...tracks.map((t, index) => {
            const view = shown(t);
            const info = button(
                view.title,
                null,
                'info',
                () => {
                    if (queue) {
                        closeSheet();
                        return change('select', { index });
                    }
                    if (same(t, current())) return toggle();
                    return change('play', { tracks, index });
                },
                true,
            );
            const linked = artistName(t);
            info.append(cover(t), meta(view.title, linked ? '' : trackLabel(t)));
            const details = linked ? el('div', 'track-main', info, artistCredit(t)) : info;
            const provider = source(t.source)?.manifest;
            const node = el(
                'div',
                'row' + (same(t, current()) ? ' current' : ''),
                details,
                el(
                    'span',
                    'track-origin',
                    el(
                        'span',
                        'source',
                        provider?.name || (t.source === 'device' ? tr('search.device') : t.source),
                    ),
                    el('time', '', provider?.live ? tr('player.live') : t.duration ? clock(t.duration) : ''),
                ),
                heart(t),
                circle(tr('common.more'), 'more', () => trackMenu(t)),
            );
            node.dataset.id = JSON.stringify(mediaId(t));
            return node;
        }),
    );
}
function trackMenu(track) {
    const option = menu;
    const options = [
        option(tr('track.enqueue'), 'queue', async () => {
            await change('enqueue', { track });
            toast(tr('track.queued'));
        }),
        option(tr('track.save'), 'plus', () =>
            sheet(
                tr('track.save'),
                option(tr('library.playlist'), 'plus', () => newPlaylist(track)),
                ...library.playlists.map((p) =>
                    option(p.title, 'library', async () => {
                        await change('add', { playlist: p.id, track });
                        if (['library', 'collection'].includes(route)) navigate(route, argument);
                        toast(tr('library.added', { name: p.title }));
                    }),
                ),
            ),
        ),
        option(tr('track.edit'), 'edit', () => editTrack(track)),
    ];
    if (artistName(track)) options.push(option(tr('track.artist'), 'artists', () => openArtist(track)));
    const playlist = route === 'collection' && argument.kind === 'custom' && playlistById(argument.id);
    const position = playlist ? playlist.tracks.findIndex((t) => same(t, track)) : -1;
    if (position >= 0) {
        const move = (to) => async () => {
            await change('move_track', { playlist: playlist.id, id: mediaId(track), to });
            navigate(route, argument);
        };
        if (position > 0) options.push(option(tr('track.up'), 'up', move(position - 1)));
        if (position < playlist.tracks.length - 1)
            options.push(option(tr('track.down'), 'lower', move(position + 1)));
        options.push(
            option(tr('track.remove'), 'trash', async () => {
                await change('remove', { playlist: playlist.id, id: mediaId(track) });
                navigate(route, argument);
            }),
        );
    }
    if (data.plugins.some((p) => active(p) && p.manifest.lyrics) && !source(track.source)?.manifest.live)
        options.push(option(tr('track.lyrics'), 'lyrics', () => lyrics(track)));
    const owner = source(track.source);
    if (owner && active(owner) && owner.manifest.likes) {
        options.push(
            option(
                tr(favorite(track) ? 'track.mirrorOn' : 'track.mirrorOff', { name: owner.manifest.name }),
                'favorite',
                async () => {
                    await api('mirror', { id: mediaId(track), liked: favorite(track) });
                    toast(tr('track.synced', { name: owner.manifest.name }));
                },
            ),
        );
    }
    for (const p of data.plugins.filter(active))
        if (p.manifest.action)
            options.push(
                option(p.manifest.action + ' · ' + p.manifest.name, 'plugin', () =>
                    navigate('action', { p, track }),
                ),
            );
    sheet(shown(track).title, ...options, ...extensionButtons('track'));
}
async function feed(node, p, query, rail = false, accept = null) {
    const target = el('div', '', hint(tr('common.loading')));
    node.replaceChildren(target);
    let list = [];
    async function load(cursor) {
        try {
            const page = await api('list', { ...query, source: p.manifest.id, cursor });
            if (accept) {
                const seen = new Set(list.map(identity));
                for (const t of page.tracks)
                    if (accept(t) && !seen.has(identity(t))) {
                        seen.add(identity(t));
                        list.push(t);
                    }
            } else list = list.concat(page.tracks);
            target.replaceChildren(!list.length ? hint(tr('search.empty')) : rail ? cards(list) : rows(list));
            if (page.next && !rail && page.tracks.length) {
                const more = button(tr('common.more'), null, 'tonal', () => {
                    more.disabled = true;
                    return load(page.next);
                });
                target.append(more);
            }
        } catch {
            target.replaceChildren(
                el(
                    'div',
                    'line',
                    hint(tr('plugin.unavailable', { name: p.manifest.name })),
                    button(tr('common.retry'), null, 'soft', () => feed(node, p, query, rail, accept)),
                ),
            );
        }
    }
    await load(null);
}
function search() {
    header(tr('nav.search'), [trackLayout()]);
    const input = el('input');
    input.type = 'search';
    input.placeholder = tr('search.placeholder');
    input.value = searchText;
    const filters = el('div', 'filters'),
        results = el('div');
    screen.append(el('div', 'pinned-search', input, filters), results);
    const services = data.plugins.filter((p) => active(p) && p.manifest.search);
    const items = [
        ['', tr('search.all')],
        ['device', tr('search.device')],
        ...services.map((p) => [p.manifest.id, p.manifest.name]),
    ];
    if (!items.some(([id]) => id === filter)) filter = '';
    function update() {
        clearTimeout(searchTimer);
        filters.replaceChildren(
            ...items.slice(0, services.length > 3 ? 2 : items.length).map(([id, name]) =>
                button(name, id === filter ? 'check' : null, id === filter ? 'picked' : 'soft', () => {
                    filter = id;
                    update();
                }),
            ),
        );
        if (services.length > 3) {
            const selected = source(filter);
            filters.append(
                button(
                    selected?.manifest.name || tr('plugin.sources'),
                    'plugin',
                    selected ? 'picked' : 'soft',
                    () =>
                        openSources(
                            (p) => {
                                filter = p.manifest.id;
                                update();
                            },
                            (p) => active(p) && p.manifest.search,
                        ),
                ),
            );
        }
        const term = searchText.trim();
        results.replaceChildren();
        if (!filter || filter === 'device') {
            const local = data.device.filter((t) => trackMatches(t, term));
            if (local.length) results.append(heading(tr('library.device')), rows(local));
        }
        if (term) {
            const pending = services.filter((p) => !filter || p.manifest.id === filter);
            function batch() {
                for (const p of pending.splice(0, 4)) {
                    const node = el('div');
                    results.append(heading(p.manifest.name), node);
                    feed(node, p, { kind: 'search', term });
                }
                if (pending.length) {
                    const more = button(tr('sources.more'), 'plus', 'tonal', () => {
                        more.remove();
                        batch();
                    });
                    results.append(more);
                }
            }
            batch();
        }
        if (!results.children.length) results.append(hint(term ? tr('search.none') : tr('search.prompt')));
    }
    input.oninput = () => {
        searchText = input.value;
        clearTimeout(searchTimer);
        searchTimer = setTimeout(update, 350);
    };
    input.onkeydown = (e) => {
        if (e.key === 'Enter') {
            update();
            input.blur();
        }
    };
    update();
    input.focus();
}
function pluginRow(p) {
    const m = p.manifest;
    const node = button(m.name, null, 'row', () => configure(p), true);
    node.append(
        el('span', 'cover', glyph(m.live ? 'air' : m.lyrics ? 'lyrics' : 'plugin')),
        meta(m.name, m.description),
        el('small', active(p) ? 'active' : '', hostText(p.status)),
        glyph('right'),
    );
    return node;
}
async function updatePlugin(p, enabled, forget = false, values = {}, sign_out = false) {
    const source = p.manifest.id;
    const info = await api('settings', { source, enabled, forget, values, sign_out });
    disconnectStation(source);
    if (current()?.source === source) stopPlayback();
    return localizePlugin(info);
}
function pluginSetting(p) {
    const m = p.manifest;
    const details = button(m.name, null, 'info', () => configure(p), true);
    const status = el('small');
    status.setAttribute('aria-live', 'polite');
    details.append(
        el('span', 'cover', glyph(m.live ? 'air' : m.lyrics ? 'lyrics' : 'plugin')),
        el('span', 'meta', el('b', '', m.name), status),
        glyph('settings'),
    );
    const control = button(m.name, null, 'plugin-switch', togglePlugin, true);
    control.setAttribute('role', 'switch');
    control.append(el('span', 'switch-track', el('span', 'switch-thumb', glyph('check'))));
    const launch = circle(tr('sources.open', { name: m.name }), 'right', () => openSource(p), 'tonal');
    const row = el('div', 'row plugin-setting', details, launch, control);
    function render() {
        launch.hidden = !(active(p) && (m.screen || m.station || m.section || m.search));
        control.setAttribute('aria-checked', String(p.enabled));
        control.title = tr(p.enabled ? 'plugin.disableName' : 'plugin.enableName', { name: m.name });
        status.textContent = active(p) && p.account ? p.account : hostText(p.status);
        status.classList.toggle('active', active(p));
        row.classList.toggle('off', !p.enabled);
    }
    async function togglePlugin() {
        if (control.getAttribute('aria-busy') === 'true') return;
        const enabled = !p.enabled;
        control.setAttribute('aria-busy', 'true');
        details.disabled = true;
        status.textContent = enabled ? tr('plugin.enabling') : tr('plugin.disabling');
        try {
            const info = await updatePlugin(p, enabled);
            if (!row.isConnected) return refresh();
            Object.assign(p, info);
            if (
                route.startsWith('ext/') ||
                route === 'panel' ||
                route === 'library' ||
                route === 'search' ||
                route === 'settings'
            )
                navigate(route, argument);
            else nav();
            repaintSources?.();
        } finally {
            details.disabled = false;
            control.removeAttribute('aria-busy');
            render();
        }
    }
    render();
    return row;
}
function settings() {
    header(tr('nav.settings'));
    screen.append(
        settingsLinks(),
        languageChoice(),
        heading(
            tr('plugin.title'),
            button(tr('plugin.add'), 'plus', 'primary', () => $('#module-file').click()),
        ),
    );
    screen.append(sourceLink());
    const extra = extensions('settings');
    if (extra) screen.append(extra);
    if (!data.plugins.length) screen.append(hint(tr('plugin.empty')));
}
function sourceLink() {
    const b = button(tr('plugin.sources'), null, 'source-link', () => openSources(), true);
    b.append(
        glyph('plugin'),
        el('b', '', tr('plugin.sources')),
        el(
            'small',
            '',
            tr('sources.count', {
                n: data.plugins.filter((p) => p.enabled).length,
                total: data.plugins.length,
            }),
        ),
        glyph('right'),
    );
    return b;
}
function configure(p, tuning = false) {
    const m = p.manifest;
    const nodes = tuning ? [] : [hint(m.description + ' · ' + m.version), el('p', '', hostText(p.status))];
    const login = m.device_login;
    const fields = m.fields.filter(
        (f) => f.key !== login?.field && (!login || p.account || f.before_login) && (!tuning || f.tuning),
    );
    const controls = new Map();
    function showFields(key, value) {
        const selected = (id) => (key === id ? value : controls.get(id)?.input.value);
        for (const f of fields) {
            const [parent, expected] = f.visible_when || [];
            const { node, help } = controls.get(f.key);
            node.hidden = !!parent && selected(parent) !== expected;
            if (help) {
                help.textContent = f.hints?.[selected(f.key)] || f.hint || '';
                help.hidden = node.hidden || !help.textContent;
            }
        }
    }
    function settingsValues() {
        return Object.fromEntries(
            [...controls]
                .filter(([, control]) => !control.node.hidden)
                .map(([key, { input }]) => [key, input.value.trim()]),
        );
    }
    if (p.mix && tuning) {
        const catalogs = data.plugins
            .filter((p) => active(p) && p.manifest.discovery)
            .map((p) => p.manifest.name);
        nodes.push(
            hint(m.description),
            hint(catalogs.length ? tr('mix.catalog', { names: catalogs.join(', ') }) : tr('mix.none')),
        );
    }
    if (p.installed) nodes.push(modulePermissions(p.installed));
    if (login && !tuning && p.account) {
        nodes.push(
            el('p', 'account', tr('login.account', { name: p.account })),
            button(tr('login.out'), null, 'soft', async () => {
                await updatePlugin(p, p.enabled, false, {}, true);
                await refresh();
                toast(tr('login.signedOut'));
            }),
        );
    }
    for (const f of fields) {
        let input, node;
        if (f.choices.length) {
            const values = f.choices.map((value) => [value, f.labels?.[value] || value]);
            node = input = choiceField(f.label, values, p.values[f.key], (value) => showFields(f.key, value));
        } else {
            input = el('input');
            input.autocomplete = 'off';
            input.type = f.secret ? 'password' : 'text';
            input.value = p.values[f.key] || '';
            if (f.secret)
                input.placeholder = p.provided.includes(f.key) ? tr('plugin.sessionSet') : tr('plugin.session');
            node = el('label', '', el('span', '', f.label), input);
        }
        const help = f.hint || Object.values(f.hints || {}).some(Boolean) ? hint('') : null;
        controls.set(f.key, { input, node, help });
        nodes.push(node, help);
    }
    showFields();
    if (login && !p.account && p.enabled && !tuning) {
        nodes.push(
            button(tr('login.in'), null, 'primary', async () => {
                const values = settingsValues();
                const changed = Object.keys(values).some((key) => values[key] !== p.values[key]);
                signIn(changed ? await updatePlugin(p, true, false, values) : p);
            }),
        );
    }
    async function update(enabled, forget = false, save = false) {
        const values = save ? settingsValues() : {};
        const info = await updatePlugin(p, enabled, forget, values);
        closeSheet();
        await refresh();
        if (enabled && !active(info)) toast(hostText(info.status));
        if (enabled && active(info) && m.likes && save && !login && !tuning) await importLikes(info);
    }
    if (tuning) {
        nodes.push(
            actions(
                button(tr('common.cancel'), null, 'soft', closeSheet),
                button(tr('player.play'), 'play', 'primary', async () => {
                    await update(true, false, true);
                    const provider = source(m.id);
                    if (active(provider)) await startStation(provider);
                }),
            ),
        );
        return sheet(m.station, ...nodes);
    }
    if (fields.some((f) => f.secret)) nodes.push(hint(tr('plugin.secret')));
    if (m.likes && active(p))
        nodes.push(
            button(tr('plugin.import'), 'favorite', 'tonal', () => {
                closeSheet();
                return importLikes(p);
            }),
        );
    nodes.push(
        actions(
            p.installed ? button(tr('common.remove'), 'trash', '', () => removeModule(p.installed)) : null,
            p.provided.length && !login
                ? button(tr('plugin.forget'), null, '', () => update(false, true))
                : null,
            button(p.enabled ? tr('plugin.off') : tr('plugin.on'), null, 'soft', () => update(!p.enabled)),
            fields.length
                ? button(login && p.enabled ? tr('common.save') : tr('plugin.save'), 'check', 'primary', () =>
                      update(true, false, true),
                  )
                : null,
        ),
    );
    sheet(m.name, ...nodes);
}
async function importLikes(p) {
    toast(tr('plugin.importing'));
    const page = await api('list', { kind: 'likes', source: p.manifest.id });
    await change('import', { tracks: page.tracks });
    navigate(route, argument);
    toast(tr('plugin.imported', { tracks: count(page.tracks.length) }));
}
$('#files').onchange = () =>
    run(async () => {
        const input = $('#files');
        const files = [...input.files];
        input.value = '';
        if (!files.length) return;
        let added = 0;
        for (const file of files) {
            toast(tr('library.adding', { name: file.name }));
            const result = await fetch('files?name=' + encodeURIComponent(file.name), {
                method: 'POST',
                body: file,
                headers: { 'Content-Type': 'application/octet-stream' },
            });
            if (result.ok) added++;
        }
        await refresh();
        navigate('collection', { kind: 'device', title: tr('library.device') });
        toast(tr('library.files', { done: added, total: files.length }));
    });
matchMedia('(prefers-color-scheme: dark)').addEventListener?.('change', () => library && theme());
document.addEventListener('keydown', (e) => {
    if (dialog.open || picker.open || sourcesWindow.open) return;
    if (e.key === 'Escape') return window.playerBack();
    if (e.target.matches('input,button')) return;
    if (e.code === 'Space') {
        e.preventDefault();
        run(toggle);
    }
});
run(startClient);
