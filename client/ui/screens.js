'use strict';

const options = () => library.options || {};
const listening = () => library.listens || [];
const libraryPages = ['artists', 'history', 'stats'];
const settingsPages = ['appearance', 'playback', 'privacy'];
function pageTitle(id) {
    return {
        library: tr('nav.library'),
        search: tr('nav.search'),
        artists: tr('artists.title'),
        history: tr('history.title'),
        stats: tr('stats.title'),
        appearance: tr('settings.appearance'),
        playback: tr('settings.playback'),
        privacy: tr('settings.privacy'),
    }[id];
}
function credits(track) {
    const t = shown(track);
    if (source(t.source)?.manifest.live) return [];
    if (t.artists?.length) return [...new Set(t.artists.map((name) => name.trim()).filter(Boolean))];
    if (t.source === 'device' && t.artist === 'On this device') return [];
    return t.artist.trim() ? [t.artist.trim()] : [];
}
const artistName = (t) => credits(t)[0] || '';
const artistLabel = (t) =>
    t.source === 'device' && !artistName(t) ? tr('library.device') : shown(t).artist;
const trackLabel = (t) => artistLabel(t) + (t.album ? ' · ' + t.album : '');
function openArtist(track) {
    const from = route === 'artist' ? argument.from : route;
    const previous = route === 'artist' ? argument.previous : argument;
    const go = (name) => navigate('artist', { track, name, from, previous });
    const names = credits(track);
    if (names.length === 1) return go(names[0]);
    sheet(tr('artists.title'), ...names.map((name) => button(name, 'artists', 'menu', () => go(name))));
}
function artistCredit(track) {
    return button(trackLabel(track), null, 'artist-credit', () => openArtist(track));
}
const identity = (t) => JSON.stringify(mediaId(t));

function libraryLinks() {
    return el(
        'div',
        'library-links',
        ...libraryPages.map((id) =>
            button(id === 'stats' ? tr('stats.short') : pageTitle(id), id, '', () => navigate(id)),
        ),
    );
}

function browseFilter(placeholder, render) {
    const input = el('input');
    input.type = 'search';
    input.placeholder = placeholder;
    input.setAttribute('aria-label', placeholder);
    const list = el('div', 'browse-list');
    const update = () => {
        const term = input.value.trim().toLowerCase();
        list.replaceChildren(render(term) || hint(tr('search.none')));
    };
    input.oninput = update;
    update();
    screen.append(input, list);
}

function clearHistory() {
    sheet(
        tr('history.confirm'),
        hint(tr('history.warning')),
        actions(
            button(tr('common.cancel'), null, 'soft', closeSheet),
            button(tr('common.clear'), 'trash', 'primary', async () => {
                await change('clear_history');
                navigate(route, argument);
            }),
        ),
    );
}

function historyScreen() {
    const tracks = library.recent;
    header(
        tr('history.title'),
        tracks.length ? [trackLayout(), circle(tr('privacy.clear'), 'trash', clearHistory, 'tonal')] : [],
        true,
    );
    if (options().no_history) screen.append(hint(tr('history.paused')));
    if (!tracks.length)
        return screen.append(
            el(
                'div',
                'empty',
                glyph('history'),
                hint(tr('history.empty')),
                button(tr('history.settings'), 'tune', 'tonal', () =>
                    navigate('privacy', { from: 'history' }),
                ),
            ),
        );
    screen.append(
        el(
            'div',
            'bar browse-summary',
            hint(tr('history.order', { tracks: count(tracks.length) })),
            button(tr('library.play'), 'play', 'primary', () => change('play', { tracks, index: 0 })),
        ),
    );
    browseFilter(tr('history.filter'), (term) => {
        const matches = tracks.filter((t) => trackMatches(t, term));
        if (matches.length) return rows(matches);
    });
}

function artistIndex() {
    const artists = new Map();
    const seen = new Set();
    for (const list of [
        library.favorites,
        data.device,
        ...library.playlists.map((p) => p.tracks),
        library.recent,
        listening(),
        library.queue.tracks,
    ]) {
        for (const t of list) {
            const id = identity(t);
            if (seen.has(id)) continue;
            seen.add(id);
            for (const name of credits(t)) {
                if (!artists.has(name)) artists.set(name, []);
                artists.get(name).push(t);
            }
        }
    }
    return artists;
}

function artistCover(name, tracks) {
    const track = tracks.find((t) => shown(t).cover) || tracks[0];
    const node = cover(track, 'portrait');
    const words = name.split(/\s+/);
    const initials = [...words[0]][0] + (words.length > 1 ? [...words[words.length - 1]][0] : '');
    node.firstElementChild.replaceWith(el('span', 'initials', initials.toUpperCase()));
    return node;
}

function artistLink(name, tracks) {
    const item = button(name, null, 'artist-link', () => navigate('artist', { name, from: 'artists' }), true);
    item.append(artistCover(name, tracks), meta(name, count(tracks.length)));
    return item;
}

function artistsScreen() {
    header(tr('artists.title'), [], true);
    const artists = [...artistIndex()].sort(([a], [b]) => a.localeCompare(b, locale));
    if (!artists.length)
        return screen.append(
            el(
                'div',
                'empty',
                glyph('artists'),
                hint(tr('artists.empty')),
                button(tr('artists.find'), 'search', 'primary', () => navigate('search')),
            ),
        );
    browseFilter(tr('artists.filter'), (term) => {
        const matches = artists.filter(([name]) => name.toLowerCase().includes(term));
        if (matches.length)
            return el('div', 'artist-grid', ...matches.map(([name, tracks]) => artistLink(name, tracks)));
    });
}

function artistScreen(arg) {
    const { name, from, track } = arg;
    const tracks = artistIndex().get(name) || [];
    if (track && !tracks.some((t) => same(t, track))) tracks.unshift(track);
    header(name, tracks.length ? [trackLayout()] : [], () => navigate(from || 'artists', arg.previous));
    if (!tracks.length) return screen.append(hint(tr('artists.none')));
    const total = listening().filter((t) => credits(t).includes(name)).length;
    const liked = tracks.filter(favorite);
    const hero = el(
        'div',
        'artist-hero',
        artistCover(name, tracks),
        el(
            'div',
            '',
            el('h2', '', count(tracks.length)),
            el('p', 'hint artist-plays', plural('recent', total)),
            button(tr('library.play'), 'play', 'primary', () => change('play', { tracks, index: 0 })),
        ),
    );
    screen.append(hero);
    const extra = extensions('artist');
    if (extra) screen.append(extra);
    const catalog = el('div', 'artist-catalog');
    const eligible = (p) => active(p) && p.manifest.search && !p.manifest.live;
    if (data.plugins.some(eligible)) {
        const find = button(tr('artists.more'), 'search', 'tonal', () => openSources(load, eligible));
        const results = el('div');
        function load(p) {
            find.textContent = tr('artists.change');
            results.replaceChildren(heading(p.manifest.name));
            const list = el('div');
            results.append(list);
            const key = name.toLowerCase();
            return feed(list, p, { kind: 'search', term: name }, false, (t) =>
                credits(t).some((a) => a.toLowerCase() === key),
            );
        }
        catalog.append(find, results);
        screen.append(catalog);
    }
    const tabs = group();
    const local = el('div');
    function show(key) {
        const items = key === 'likes' ? liked : tracks;
        local.replaceChildren(rows(items));
        for (const b of tabs.children) {
            b.className = b.dataset.kind === key ? 'picked' : 'soft';
            b.setAttribute('aria-pressed', String(b.dataset.kind === key));
        }
    }
    for (const [id, title] of [
        ['all', tr('stats.tracks')],
        ['likes', tr('library.favorites')],
    ]) {
        if (id === 'likes' && !liked.length) continue;
        const b = button(title, null, '', () => show(id));
        b.dataset.kind = id;
        tabs.append(b);
    }
    screen.append(heading(tr('nav.library'), liked.length ? tabs : null), local);
    show('all');
}

function rankPlays(plays, key) {
    const totals = new Map();
    for (const track of plays) {
        const id = key(track);
        if (!id) continue;
        if (!totals.has(id)) totals.set(id, { id, track, n: 0 });
        totals.get(id).n++;
    }
    return [...totals.values()].sort((a, b) => b.n - a.n);
}

function statsScreen() {
    const plays = listening();
    screen.classList.add('stats-page');
    header(
        pageTitle('stats'),
        [circle(tr('history.settings'), 'tune', () => navigate('privacy', { from: 'stats' }), 'tonal')],
        true,
    );
    const artists = rankPlays(plays, artistName);
    const tracks = rankPlays(plays, identity);
    const sources = rankPlays(plays, (t) => t.source);
    const hero = el(
        'div',
        'stats-hero',
        el(
            'div',
            '',
            el('strong', '', String(plays.length)),
            el('b', '', plural('starts', plays.length)),
            el('p', '', count(tracks.length) + ' · ' + plural('artists', artists.length)),
        ),
        art(false),
    );
    screen.append(hero, hint(options().no_history ? tr('stats.paused') : tr('stats.detail')));
    if (!plays.length)
        return screen.append(
            el(
                'div',
                'empty',
                glyph('stats'),
                hint(tr('stats.empty')),
                button(tr('stats.library'), 'library', 'tonal', () => navigate('library')),
            ),
        );
    const top = el('div', 'rows');
    const tabs = group();
    function show(key) {
        const byTrack = key === tr('stats.tracks');
        for (const tab of $$('button', tabs)) {
            tab.className = tab.title === key ? 'picked' : 'soft';
            tab.setAttribute('aria-pressed', String(tab.title === key));
        }
        const entries = (byTrack ? tracks : artists).slice(0, 10);
        if (!entries.length) return top.replaceChildren(hint(tr('stats.unknown')));
        top.replaceChildren(
            ...entries.map(({ track, id, n }, index) => {
                const b = button(
                    byTrack ? shown(track).title : id,
                    null,
                    'row ranked',
                    () =>
                        byTrack
                            ? change('play', { tracks: entries.map((e) => e.track), index })
                            : navigate('artist', { name: id, from: 'stats' }),
                    true,
                );
                b.append(
                    el('span', 'rank', String(index + 1)),
                    cover(track),
                    meta(
                        byTrack ? shown(track).title : id,
                        byTrack ? shown(track).artist : count(artistIndexForStats.get(id)?.length || 0),
                    ),
                    el('b', 'total', String(n)),
                    glyph(byTrack ? 'play' : 'right'),
                );
                return b;
            }),
        );
    }
    const artistIndexForStats = artistIndex();
    for (const key of [tr('stats.tracks'), tr('artists.title')]) {
        const tab = button(key, null, '', () => show(key));
        if (key === tr('artists.title')) tab.dataset.artists = '';
        tabs.append(tab);
    }
    show(tr('stats.tracks'));
    const chart = el('div', 'sources-chart');
    for (const { id, n } of sources) {
        const bar = el('span', 'bar-fill');
        bar.style.setProperty('--share', (n / plays.length) * 100 + '%');
        const label = source(id)?.manifest.name || (id === 'device' ? tr('library.device') : id);
        chart.append(
            el(
                'div',
                'source-share',
                el('div', 'line', el('b', '', label), el('span', '', String(n))),
                el('div', 'meter', bar),
            ),
        );
    }
    const left = el('div', '', heading(tr('stats.top'), tabs), top);
    const right = el('div', '', heading(tr('plugin.sources')), chart);
    screen.append(el('div', 'stats-columns', left, right));
}

function refreshListening() {
    if (route === 'artist') {
        const played = $('.artist-plays', screen);
        if (played)
            played.textContent = plural(
                'recent',
                listening().filter((t) => credits(t).includes(argument.name)).length,
            );
        return;
    }
    const input = $('input[type=search]', screen);
    const scroll = main.scrollTop;
    const focused = input && document.activeElement === input;
    const artists = $('.stats-columns [data-artists]', screen)?.getAttribute('aria-pressed') === 'true';
    screen.replaceChildren();
    if (route === 'stats') {
        statsScreen();
        if (artists) $('.stats-columns [data-artists]', screen)?.click();
    } else if (route === 'history') historyScreen();
    else artistsScreen();
    const next = $('input[type=search]', screen);
    if (input && next) {
        next.value = input.value;
        next.oninput();
        if (focused) next.focus({ preventScroll: true });
    }
    main.scrollTop = scroll;
    markCurrent();
}
