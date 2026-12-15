'use strict';

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
const main = $('main');
const dialog = $('dialog');
const mediaId = ({ source, key }) => ({ source, key });
const same = (a, b) => !!a && !!b && a.source === b.source && a.key === b.key;
const active = (p) => p.status === 'Ready';
const source = (id) => data.plugins.find((p) => p.manifest.id === id);
const count = (n) => n + (n === 1 ? ' track' : ' tracks');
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
        .catch((error) => toast(error.message || 'Something went wrong'));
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
    else document.body.append(node);
    node.hidden = false;
    node.textContent = message;
    clearTimeout(notice);
    notice = setTimeout(() => (node.hidden = true), 3600);
}
function closeSheet() {
    if (dialog.open) dialog.close();
}
function sheet(title, ...content) {
    if ($('output', dialog)) document.body.append($('output', dialog));
    dialog.replaceChildren(
        el('header', '', el('h2', '', title), circle('Close', 'close', closeSheet)),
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
    if (!response.ok) throw new Error((await response.text()).slice(0, 160) || 'Request failed');
    return response.json();
}
function change(op, payload = {}) {
    const promise = changes.then(async () => {
        const result = await api('change', { op, ...payload });
        library = result.library;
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
    data = await api('state');
    library = data.library;
    theme();
    drawPlayer();
    navigate(route, argument);
}
function theme() {
    const root = document.documentElement;
    const dark =
        library.mode === 'dark' ||
        ((!library.mode || library.mode === 'system') && matchMedia('(prefers-color-scheme: dark)').matches);
    root.classList.toggle('dark', dark);
    const color = library.accent;
    if (/^#[0-9a-f]{6}$/i.test(color)) {
        const mix = (base, amount) => 'color-mix(in srgb,' + color + ' ' + amount + '%, ' + base + ')';
        root.style.setProperty('--accent', dark ? mix('white', 53) : mix('black', 83));
        root.style.setProperty('--tone', dark ? mix('#211f26', 32) : mix('white', 21));
        root.style.setProperty('--on', dark ? '#15121d' : '#fff');
    } else for (const k of ['--accent', '--tone', '--on']) root.style.removeProperty(k);
}
function nav() {
    const brand = el('div', 'brand', 'Wavedot');
    const mark = el('img');
    mark.src = 'mark.svg';
    mark.alt = '';
    brand.prepend(mark);
    const links = [
        ['library', 'Library', 'library'],
        ['search', 'Search', 'search'],
    ];
    for (const p of data.plugins.filter(active)) {
        if (p.manifest.screen)
            links.push(['ext/' + p.manifest.id, p.manifest.screen, p.manifest.live ? 'air' : 'plugin']);
    }
    links.push(['settings', 'Settings', 'settings']);
    $('nav').replaceChildren(
        brand,
        ...links.map(([id, name, symbol]) => {
            const item = button(name, null, '', () => navigate(id));
            item.prepend(el('span', '', glyph(symbol)));
            if (id === route || (route === 'collection' && id === 'library'))
                item.setAttribute('aria-current', 'page');
            return item;
        }),
    );
}
function navigate(id, arg) {
    clearTimeout(searchTimer);
    closeSheet();
    route = id;
    argument = arg;
    nav();
    screen = el('section');
    main.replaceChildren(screen);
    main.scrollTop = 0;
    if (id === 'library') home();
    else if (id === 'settings') settings();
    else if (id === 'collection') collection(arg);
    else if (id === 'search') search();
    else if (id === 'action') {
        header(arg.p.manifest.action, [], true);
        feed(screen, arg.p, { kind: 'action', track: arg.track });
    } else {
        const p = source(id.slice(4));
        if (!p || !active(p)) return navigate('library');
        header(p.manifest.screen, [circle('Settings', 'settings', () => configure(p), 'tonal')]);
        feed(screen, p, { kind: 'section' });
    }
}
window.playerBack = () => {
    if (dialog.open) closeSheet();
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
                back ? circle('Back', 'back', () => navigate('library'), 'soft') : null,
                el('h1', '', title),
            ),
            actions(...buttons),
        ),
    );
}
function cover(track, extra = '') {
    const kind = track ? [...track.title].reduce((n, c) => n + c.charCodeAt(0), 0) % 3 : 0;
    const node = el('span', 'cover c' + kind + ' ' + extra, glyph('music'));
    if (track?.cover) {
        const img = el('img');
        img.alt = '';
        img.loading = 'lazy';
        img.referrerPolicy = 'no-referrer';
        img.onerror = () => img.remove();
        img.src = track.cover;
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
function tile(kind, title, tracks) {
    const node = button(title, null, 'tile ' + kind, () => navigate('collection', { kind, title }), true);
    node.append(
        el('div', '', el('b', '', title), el('small', '', count(tracks.length))),
        el('span', 'arrow', glyph('right')),
        kind === 'custom' ? cover(tracks[0], 'stack') : art(kind === 'like'),
    );
    return node;
}
const addFiles = () => button('Add music', 'upload', 'tonal', () => $('#files').click());
function home() {
    header('Library', [addFiles(), button('New playlist', 'plus', 'primary', () => newPlaylist())]);
    screen.append(
        el(
            'div',
            'tiles',
            tile('like', 'Favorites', library.favorites),
            tile('device', 'On this device', data.device),
        ),
    );
    const albums = Object.entries(library.playlists);
    if (albums.length)
        screen.append(
            heading('Playlists'),
            el('div', 'albums', ...albums.map(([name, tracks]) => tile('custom', name, tracks))),
        );
    if (library.recent.length) screen.append(heading('Recently played'), cards(library.recent));
    for (const p of data.plugins.filter(active)) {
        if (!p.manifest.section) continue;
        const node = el('div');
        screen.append(heading(p.manifest.section), node);
        feed(node, p, { kind: 'section' }, true);
    }
    const available = data.plugins.filter((p) => p.manifest.search && !active(p));
    if (available.length)
        screen.append(heading('Connect music'), el('div', 'rows', ...available.map(pluginRow)));
}
function cards(tracks) {
    return el(
        'div',
        'rail',
        ...tracks.slice(0, 20).map((t, index) => {
            const card = button(t.title, null, 'card', () => change('play', { tracks, index }), true);
            card.append(cover(t), meta(t.title, t.artist));
            return card;
        }),
    );
}
function newPlaylist(track) {
    const input = el('input');
    input.placeholder = 'Playlist name';
    input.maxLength = 80;
    const create = button('Create', 'plus', 'primary', async () => {
        const name = input.value.trim();
        if (!name) return input.focus();
        await change('create', { name });
        if (track) await change('add', { name, track });
        closeSheet();
        if (route === 'library') navigate(route);
        toast('Created ' + name);
    });
    input.onkeydown = (e) => {
        if (e.key === 'Enter') create.click();
    };
    sheet('New playlist', input, actions(create));
    input.focus();
}
function collection({ kind, title }) {
    const tracks =
        kind === 'like' ? library.favorites : kind === 'device' ? data.device : library.playlists[title];
    const controls = [];
    if (kind === 'device') controls.push(addFiles());
    if (kind === 'custom')
        controls.push(
            circle(
                'Delete playlist',
                'trash',
                () => {
                    sheet(
                        'Delete playlist?',
                        hint(title),
                        actions(
                            button('Cancel', null, '', closeSheet),
                            button('Delete', 'trash', 'primary', async () => {
                                await change('delete', { name: title });
                                navigate('library');
                            }),
                        ),
                    );
                },
                'tonal',
            ),
        );
    if (tracks.length)
        controls.push(button('Play all', 'play', 'primary', () => change('play', { tracks, index: 0 })));
    header(title, controls, true);
    if (tracks.length) screen.append(rows(tracks));
    else
        screen.append(
            el(
                'div',
                'empty',
                glyph(kind === 'like' ? 'favorite' : 'music'),
                hint(
                    kind === 'like'
                        ? 'Tap the heart on a track to save it here.'
                        : kind === 'device'
                          ? 'Add music files from this device.'
                          : 'Open a track menu to add music to this playlist.',
                ),
                kind === 'device'
                    ? addFiles()
                    : button('Search music', 'search', 'primary', () => navigate('search')),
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
        on ? 'Remove favorite' : 'Add favorite',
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
        b.title = liked ? 'Remove favorite' : 'Add favorite';
        b.setAttribute('aria-label', b.title);
        b.classList.toggle('active', liked);
        b.innerHTML = icon('favorite', liked);
    }
}
function rows(tracks, queue = false) {
    return el(
        'div',
        'rows',
        ...tracks.map((t, index) => {
            const info = button(
                t.title,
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
            info.append(cover(t), meta(t.title, t.artist));
            const provider = source(t.source)?.manifest;
            const node = el(
                'div',
                'row' + (same(t, current()) ? ' current' : ''),
                info,
                el('span', 'source', provider?.name || (t.source === 'device' ? 'Device' : t.source)),
                el('time', '', provider?.live ? 'Live' : t.duration ? clock(t.duration) : ''),
                heart(t),
                circle('More', 'more', () => trackMenu(t)),
            );
            node.dataset.id = JSON.stringify(mediaId(t));
            return node;
        }),
    );
}
function trackMenu(track) {
    const option = (label, symbol, task) =>
        button(label, symbol, 'menu', () => {
            closeSheet();
            return task();
        });
    const options = [
        option('Add to queue', 'queue', async () => {
            await change('enqueue', { track });
            toast('Added to queue');
        }),
        option('Save to playlist', 'plus', () =>
            sheet(
                'Save to playlist',
                option('New playlist', 'plus', () => newPlaylist(track)),
                ...Object.keys(library.playlists).map((name) =>
                    option(name, 'library', async () => {
                        await change('add', { name, track });
                        if (['library', 'collection'].includes(route)) navigate(route, argument);
                        toast('Added to ' + name);
                    }),
                ),
            ),
        ),
    ];
    if (route === 'collection' && argument.kind === 'custom')
        options.push(
            option('Remove from playlist', 'trash', async () => {
                await change('remove', { name: argument.title, id: mediaId(track) });
                navigate(route, argument);
            }),
        );
    if (data.plugins.some((p) => active(p) && p.manifest.lyrics) && !source(track.source)?.manifest.live)
        options.push(option('Lyrics', 'lyrics', () => lyrics(track)));
    const owner = source(track.source);
    if (owner && active(owner) && owner.manifest.likes) {
        options.push(
            option(
                (favorite(track) ? 'Like on ' : 'Unlike on ') + owner.manifest.name,
                'favorite',
                async () => {
                    await api('mirror', { id: mediaId(track), liked: favorite(track) });
                    toast('Updated on ' + owner.manifest.name);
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
    sheet(track.title, ...options);
}
async function feed(node, p, query, rail = false) {
    const target = el('div', '', hint('Loading…'));
    node.replaceChildren(target);
    let list = [];
    async function load(cursor) {
        try {
            const page = await api('list', { ...query, source: p.manifest.id, cursor });
            list = list.concat(page.tracks);
            if (!list.length) return target.replaceChildren(hint('No tracks found'));
            target.replaceChildren(rail ? cards(list) : rows(list));
            if (page.next && !rail && page.tracks.length) {
                const more = button('More', null, 'tonal', () => {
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
                    hint(p.manifest.name + ' is unavailable'),
                    button('Retry', null, 'soft', () => feed(node, p, query, rail)),
                ),
            );
        }
    }
    await load(null);
}
function search() {
    header('Search');
    const input = el('input');
    input.type = 'search';
    input.placeholder = 'Tracks and artists';
    input.value = searchText;
    const filters = el('div', 'filters'),
        results = el('div');
    screen.append(input, filters, results);
    const services = data.plugins.filter((p) => active(p) && p.manifest.search);
    const items = [
        ['', 'All'],
        ['device', 'Device'],
        ...services.map((p) => [p.manifest.id, p.manifest.name]),
    ];
    if (!items.some(([id]) => id === filter)) filter = '';
    function update() {
        clearTimeout(searchTimer);
        filters.replaceChildren(
            ...items.map(([id, name]) =>
                button(name, id === filter ? 'check' : null, id === filter ? 'picked' : 'soft', () => {
                    filter = id;
                    update();
                }),
            ),
        );
        const term = searchText.trim();
        results.replaceChildren();
        const match = (t) => (t.title + ' ' + t.artist).toLowerCase().includes(term.toLowerCase());
        if (!filter || filter === 'device') {
            const local = data.device.filter(match);
            if (local.length) results.append(heading('On this device'), rows(local));
        }
        if (term)
            for (const p of services.filter((p) => !filter || p.manifest.id === filter)) {
                const node = el('div');
                results.append(heading(p.manifest.name), node);
                feed(node, p, { kind: 'search', term });
            }
        if (!results.children.length)
            results.append(hint(term ? 'No matches' : 'Type a title or artist to search your sources.'));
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
        el('small', active(p) ? 'active' : '', p.status),
        glyph('right'),
    );
    return node;
}
function settings() {
    header('Settings');
    const choices = ['system', 'light', 'dark'];
    async function apply(mode, accent) {
        await change('appearance', { mode, accent });
        theme();
        navigate('settings');
    }
    const groupMode = group(
        ...choices.map((m) =>
            button(
                m[0].toUpperCase() + m.slice(1),
                null,
                m === (library.mode || 'system') ? 'picked' : 'soft',
                () => apply(m, library.accent),
            ),
        ),
    );
    const swatches = el('div', 'swatches');
    const colors = [
        ['Wavedot', ''],
        ['Ocean', '#2f6fed'],
        ['Teal', '#008572'],
        ['Rose', '#ce3964'],
        ...data.plugins
            .filter((p) => active(p) && p.manifest.accent)
            .map((p) => [p.manifest.name, p.manifest.accent]),
    ];
    for (const [label, color] of colors) {
        if (color && !/^#[0-9a-f]{6}$/i.test(color)) continue;
        const b = circle(label, color === library.accent ? 'check' : null, () =>
            apply(library.mode || 'system', color),
        );
        b.style.setProperty('--color', color || '#6247d6');
        swatches.append(b);
    }
    screen.append(heading('Appearance'), groupMode, heading('Accent'), swatches, heading('Plugins'));
    for (const [title, group] of [
        ['Sources', data.plugins.filter((p) => !p.manifest.lyrics)],
        ['Lyrics', data.plugins.filter((p) => p.manifest.lyrics)],
    ]) {
        if (group.length) screen.append(heading(title), el('div', 'rows', ...group.map(pluginRow)));
    }
    if (!data.plugins.length)
        screen.append(hint('This build has no bundled plugins. Local music is available.'));
}
function configure(p) {
    const m = p.manifest;
    const inputs = new Map();
    const nodes = [hint(m.description + ' · ' + m.version), el('p', '', p.status)];
    for (const f of m.fields) {
        const input = el(f.choices.length ? 'select' : 'input');
        input.autocomplete = 'off';
        if (f.choices.length)
            for (const choice of f.choices) {
                const option = el('option', '', choice);
                option.value = choice;
                option.selected = p.values[f.key] === choice;
                input.append(option);
            }
        else {
            input.type = f.secret ? 'password' : 'text';
            input.value = p.values[f.key] || '';
            if (f.secret)
                input.placeholder = p.provided.includes(f.key) ? 'Set for this session' : 'Session only';
        }
        inputs.set(f.key, input);
        nodes.push(el('label', '', el('span', '', f.label), input));
    }
    async function update(enabled, forget = false, save = false) {
        const values = save
            ? Object.fromEntries([...inputs].map(([key, input]) => [key, input.value.trim()]))
            : {};
        const info = await api('settings', { source: m.id, enabled, forget, values });
        if (current()?.source === m.id) stopPlayback();
        closeSheet();
        await refresh();
        if (enabled && !active(info)) toast(info.status);
        if (enabled && active(info) && m.likes && save) await importLikes(info);
    }
    if (m.fields.some((f) => f.secret))
        nodes.push(
            hint('Secrets stay in memory until you quit. Saving imports liked tracks when available.'),
        );
    if (m.likes && active(p))
        nodes.push(
            button('Import favorites', 'favorite', 'tonal', () => {
                closeSheet();
                return importLikes(p);
            }),
        );
    nodes.push(
        actions(
            p.provided.length ? button('Forget', null, '', () => update(false, true)) : null,
            button(p.enabled ? 'Disable' : 'Enable', null, 'soft', () => update(!p.enabled)),
            m.fields.length
                ? button('Save & enable', 'check', 'primary', () => update(true, false, true))
                : null,
        ),
    );
    sheet(m.name, ...nodes);
}
async function importLikes(p) {
    toast('Importing favorites…');
    const page = await api('list', { kind: 'likes', source: p.manifest.id });
    await change('import', { tracks: page.tracks });
    navigate(route, argument);
    toast('Imported ' + count(page.tracks.length));
}
$('#files').onchange = () =>
    run(async () => {
        const input = $('#files');
        const files = [...input.files];
        input.value = '';
        if (!files.length) return;
        let added = 0;
        for (const file of files) {
            toast('Adding ' + file.name);
            const result = await fetch('files?name=' + encodeURIComponent(file.name), {
                method: 'POST',
                body: file,
                headers: { 'Content-Type': 'application/octet-stream' },
            });
            if (result.ok) added++;
        }
        await refresh();
        navigate('collection', { kind: 'device', title: 'On this device' });
        toast('Added ' + added + ' of ' + files.length + ' files');
    });
matchMedia('(prefers-color-scheme: dark)').addEventListener?.('change', () => library && theme());
document.addEventListener('keydown', (e) => {
    if (dialog.open || e.target.matches('input,button,select')) return;
    if (e.code === 'Space') {
        e.preventDefault();
        run(toggle);
    }
    if (e.key === 'Escape') window.playerBack();
});
run(refresh);
