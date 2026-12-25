const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const { parseHTML } = require('linkedom');
const { window, document } = parseHTML(fs.readFileSync('client/ui/index.html', 'utf8'));
const $ = (q) => document.querySelector(q);
const dialog = $('dialog');
const manager = $('#sources');
manager.showModal = () => (manager.open = true);
manager.close = () => {
    manager.open = false;
    manager.dispatchEvent(new window.Event('close'));
};
const picker = $('#picker');
picker.showModal = () => (picker.open = true);
picker.close = () => (picker.open = false);
dialog.showModal = () => (dialog.open = true);
dialog.close = () => (dialog.open = false);
const bridge = [];
window.WavedotAndroid = Object.fromEntries(
    ['begin', 'control', 'stream'].map((key) => [key, (...args) => bridge.push([key, ...args])]),
);
const song = (n) => ({
    source: 'private',
    key: String(n),
    title: 'Title ' + n,
    artist: 'Artist',
    duration: 90,
});
const queue = { tracks: [], index: 0, repeat: 'Off', position: 0 };
const library = { queue, recent: [], favorites: [], playlists: [], edits: [], mode: 'dark', accent: '' };
const plugin = {
    enabled: true,
    status: 'Ready',
    values: {},
    provided: [],
    manifest: {
        id: 'private',
        name: 'New plugin',
        version: '1',
        description: 'Podcast',
        screen: 'Fresh',
        section: 'My music',
        action: 'Related',
        fields: [],
        accent: '#f43212',
        search: true,
    },
};
const sample = {
    id: 'wasm-demo',
    name: 'Demo',
    version: '1',
    hosts: ['music.example.org'],
    description: 'Sample',
};
let installed = false;
const feedback = [];
let extraBatch, releaseBatch;
let cancelled = false;
let polls = 0;
let rejectSettings = false;
const response = async (path, body) => {
    if (['en.json', 'ru.json'].includes(path))
        return JSON.parse(fs.readFileSync('client/ui/locales/' + path, 'utf8'));
    if (path === 'login/start') return { id: 'public', user_code: '100200', expires_in: 300, retry_ms: 5000 };
    if (path === 'login/cancel') {
        cancelled = true;
        return {};
    }
    if (path === 'login/poll') {
        polls++;
        assert.equal(body.id, 'public');
        assert.equal(body.remember, true);
        if (polls === 1) return { retry_ms: 5000 };
        plugin.status = 'Ready';
        plugin.account = 'Alice';
        plugin.provided = ['key'];
        return { plugin };
    }
    if (path === 'plugins/inspect') return { id: 'approval', plugin: sample, sha256: '123' };
    if (path === 'plugins/install' || path === 'plugins/remove') {
        installed = path === 'plugins/install';
        assert.equal(body.id, installed ? 'approval' : sample.id);
        return {};
    }
    if (path === 'state') {
        const plugins = [plugin];
        if (installed)
            plugins.push({
                enabled: true,
                status: 'Ready',
                installed: sample,
                provided: [],
                values: {},
                manifest: { ...sample, fields: [], section: sample.name },
            });
        return { library, device: [], plugins };
    }
    if (path === 'list') return { tracks: [song(1), song(2)] };
    if (path === 'settings') {
        if (rejectSettings) throw new Error('Could not save');
        assert.equal(body.source, plugin.manifest.id);
        Object.assign(plugin.values, body.values);
        plugin.enabled = body.enabled;
        plugin.status = body.enabled ? 'Ready' : 'Disabled';
        if (body.sign_out) {
            plugin.account = null;
            plugin.provided = [];
            plugin.status = 'Setup required';
        }
        return plugin;
    }
    if (path === 'station/next') {
        if (body.session) {
            assert.equal(body.session, 'mix');
            if (extraBatch) return extraBatch;
            return { session: 'mix', tracks: [song(6), song(7)] };
        }
        return { session: 'mix', tracks: [song(3), song(4), song(5)] };
    }
    if (path === 'station/feedback') {
        feedback.push(body);
        return {};
    }
    if (path === 'resolve') return { stream: 'media/' + 'a'.repeat(40) };
    if (path === 'change') {
        if (body.op === 'options') library.options = body.options;
        if (body.op === 'clear_history') library.recent = library.listens = [];
        if (body.op === 'import') library.favorites = body.tracks;
        if (body.op === 'favorite') library.favorites.push(body.track);
        if (body.op === 'play') Object.assign(queue, { tracks: body.tracks, index: body.index });
        if (body.op === 'extend') queue.tracks.push(...body.tracks);
        if (body.op === 'advance') queue.index++;
        if (body.op === 'create')
            library.playlists.unshift({
                id: 'p' + library.playlists.length,
                title: body.name,
                cover: null,
                tracks: body.tracks,
            });
        if (body.op === 'move_track') {
            const { tracks } = library.playlists.find((p) => p.id === body.playlist);
            const from = tracks.findIndex((t) => t.key === body.id.key);
            tracks.splice(body.to, 0, ...tracks.splice(from, 1));
        }
        if (body.op === 'restore') library.edits = [];
        if (body.op === 'edit')
            library.edits = [
                {
                    source: body.track.source,
                    key: body.track.key,
                    title: body.title,
                    artist: body.artist,
                    cover: body.cover.use || null,
                },
            ];
        return { library, play: ['advance', 'play'].includes(body.op) };
    }
    throw Error(path);
};
const ctx = vm.createContext({
    window,
    document,
    console,
    setTimeout,
    clearTimeout,
    matchMedia: () => ({ matches: false }),
    fetch: async (path, options) => ({
        ok: true,
        json: async () =>
            structuredClone(await response(path, options.body ? JSON.parse(options.body) : null)),
    }),
});
const scripts = [
    'i18n',
    'picker',
    'icons',
    'station',
    'player',
    'colors',
    'login',
    'modules',
    'screens',
    'preferences',
    'sources',
    'app',
];
function loadClient(context) {
    for (const f of scripts)
        vm.runInContext(fs.readFileSync('client/ui/' + f + '.js', 'utf8'), context, { filename: f });
}
loadClient(ctx);
const tick = () => new Promise((resolve) => setImmediate(resolve));
async function desktopVolume() {
    const { document } = parseHTML(fs.readFileSync('client/ui/index.html', 'utf8'));
    const desktop = vm.createContext({ ...ctx, window: new window.EventTarget(), navigator: {}, document });
    let labels;
    desktop.window.ipc = { postMessage: (json) => (labels = JSON.parse(json)) };
    loadClient(desktop);
    await tick();
    assert.deepEqual(labels, ['Show Wavedot', 'Previous', 'Play / Pause', 'Next', 'Quit Wavedot']);
    vm.runInContext("library.options = { language: 'ru' }; applyLanguage()", desktop);
    assert.equal(labels[4], 'Выйти из Wavedot');
    vm.runInContext("library.options = { language: 'en' }; applyLanguage()", desktop);
    const audio = document.querySelector('audio');
    const slider = () => document.querySelector('.tools input');
    const speaker = () => document.querySelector('.tools .volume');
    function adjust(value) {
        slider().value = value;
        slider().oninput();
    }
    adjust(37);
    assert.equal(audio.volume, 0.37);
    await speaker().onclick();
    assert.equal(audio.muted, true);
    assert.equal(speaker().title, 'Unmute');
    vm.runInContext('drawPlayer()', desktop);
    assert.equal(slider().value, '0');
    await speaker().onclick();
    assert.equal(audio.volume, 0.37);
    assert.equal(audio.muted, false);
    assert.equal(speaker().title, 'Mute');
    vm.runInContext(
        'library.queue.tracks = [{source:"private",key:"1",title:"Test"}]; loaded = playing = true; drawPlayer()',
        desktop,
    );
    const calls = [];
    audio.paused = false;
    audio.pause = () => {
        calls.push(['pause', audio.muted, audio.volume]);
        audio.paused = true;
    };
    audio.play = () => {
        calls.push(['play', audio.muted, audio.volume]);
        audio.paused = false;
    };
    await document.querySelector('footer [title=Pause]').onclick();
    assert.deepEqual(calls.at(-1), ['pause', true, 0]);
    vm.runInContext('toggle()', desktop);
    assert.deepEqual(calls.at(-1), ['play', false, 0.37]);
    const output = { gain: {}, connect() {} };
    const source = { connect: (node) => assert.equal(node, output) };
    desktop.AudioContext = desktop.window.AudioContext = class {
        resume() {
            this.state = 'running';
        }
        createGain() {
            return output;
        }
        createMediaElementSource(element) {
            assert.equal(element, audio);
            return source;
        }
    };
    adjust(68);
    await tick();
    assert.equal(output.gain.value, 0.68);
    assert.equal(audio.volume, 1);
    adjust(0);
    assert.equal(output.gain.value, 0);
    await speaker().onclick();
    assert.equal(output.gain.value, 0.68);
    await speaker().onclick();
    adjust(21);
    assert.equal(audio.muted, false);
    assert.equal(output.gain.value, 0.21);
    assert.equal(slider().style.getPropertyValue('--fill'), '21%');
    vm.runInContext('toggle()', desktop);
    assert.deepEqual(calls.at(-1), ['pause', true, 1]);
    assert.equal(output.gain.value, 0);
    adjust(43);
    assert.equal(output.gain.value, 0);
    vm.runInContext('toggle()', desktop);
    assert.deepEqual(calls.at(-1), ['play', false, 1]);
    assert.equal(output.gain.value, 0.43);
    await speaker().onclick();
    vm.runInContext('toggle(); toggle()', desktop);
    assert.equal(audio.muted, true);
    assert.equal(output.gain.value, 0);
}
async function click(q) {
    assert.ok($(q), q);
    $(q).click();
    await tick();
}
(async () => {
    await tick();
    await desktopVolume();
    assert.match($('main').textContent, /My music/);
    await click('nav [title="Fresh"]');
    assert.match($('main').textContent, /Title 2/);
    assert.ok($('main .track-grid .info .cover'));
    await click('.row .info');
    assert.deepEqual(
        bridge.map((c) => c[0]),
        ['begin', 'stream'],
    );
    window.androidPlayback(1, 'loadedmetadata', 0, 90000);
    window.androidPlayback(1, 'playing', 0, 90000);
    assert.equal($('.tools .volume'), null);
    const seek = $('footer .seek input');
    seek.value = 500;
    seek.oninput();
    assert.equal($('.seek').style.getPropertyValue('--fill'), '50%');
    assert.equal(seek.getAttribute('aria-valuetext'), '0:45');
    seek.onchange();
    assert.deepEqual(bridge.at(-1), ['control', 1, 'seek', 45000]);
    window.androidPlayback(1, 'timeupdate', 18000, 90000);
    assert.equal($('.seek').style.getPropertyValue('--fill'), '20%');
    let permission = false;
    const analysis = [];
    window.WavedotAndroid.canAnalyze = () => permission;
    window.WavedotAndroid.requestAnalysis = () => window.analysisPermission(permission);
    window.WavedotAndroid.analyze = (value) => analysis.push(value);
    await click('nav [title=Settings]');
    await click('main [title=Appearance]');
    assert.ok($('.snowfall svg'));
    await click('main [title=Snowflakes]');
    assert.equal(library.options.hide_snow, true);
    assert.equal($('.snowfall'), null);
    await click('main [title=Snowflakes]');
    assert.ok($('.snowfall svg'));
    await click('.color-choice');
    await click('#picker [title="Slow drift"]');
    assert.equal(library.options.color_effect, 'flow');
    const accent = () => document.documentElement.style.getPropertyValue('--accent');
    assert.match(accent(), /oklch/);
    await click('.color-choice');
    await click('#picker [title="To the beat"]');
    assert.equal(library.options.color_effect, 'flow');
    assert.equal(analysis.length, 0);
    permission = true;
    await click('.color-choice');
    await click('#picker [title="To the beat"]');
    assert.equal(library.options.color_effect, 'beat');
    assert.deepEqual(analysis, [true]);
    window.androidBass(1, 0);
    const quiet = accent();
    window.androidBass(2, 0.8);
    assert.equal(accent(), quiet);
    window.androidBass(1, 0.8);
    assert.notEqual(accent(), quiet);
    const root = document.documentElement;
    const tint = (name) => root.style.getPropertyValue(name);
    const theme = { background: '#0d1512', text: '#dfe9e3', accent: '#8fdcb4', muted: 'red' };
    const status = plugin.status;
    plugin.status = 'Ready';
    plugin.manifest.theme = { light: { text: '#111111' }, dark: theme };
    await vm.runInContext('refresh()', ctx);
    assert.equal(tint('--base'), '#0d1512');
    assert.equal(tint('--text'), '#dfe9e3');
    assert.ok(!tint('--muted'));
    library.options.black = true;
    await vm.runInContext('refresh()', ctx);
    assert.ok(!tint('--base'));
    assert.equal(tint('--text'), '#dfe9e3');
    library.options.black = false;
    plugin.status = 'Disabled';
    await vm.runInContext('refresh()', ctx);
    assert.ok(!tint('--base') && !tint('--text'));
    delete plugin.manifest.theme;
    plugin.status = status;
    await vm.runInContext('refresh()', ctx);
    await click('main [title="Reduce motion"]');
    assert.equal($('.snowfall'), null);
    assert.equal(analysis.at(-1), false);
    assert.ok(!accent());
    await click('main [title="Reduce motion"]');
    assert.ok($('.snowfall svg'));
    window.androidPlayback(1, 'pause', 0, 90000);
    assert.equal(analysis.at(-1), false);
    window.androidPlayback(1, 'playing', 0, 90000);
    assert.equal(analysis.at(-1), true);
    await click('.color-choice');
    await click('#picker [title=Static]');
    assert.equal(analysis.at(-1), false);
    assert.ok(!accent());
    await click('nav [title="Fresh"]');
    vm.runInContext('setSleep(15)', ctx);
    assert.equal(bridge.at(-1)[2], 'sleep');
    assert.ok(bridge.at(-1)[3] > 895000);
    vm.runInContext('setSleep(0)', ctx);
    assert.equal(bridge.at(-1)[3], 0);
    await click('footer [title=Pause]');
    assert.equal(bridge.at(-1)[2], 'pause');
    window.androidPlayback(1, 'ended', 90000, 90000);
    await tick();
    window.androidPlayback(1, 'error', 0, 0);
    assert.equal(bridge.at(-1)[1], 2);
    await click('main [data-favorite]');
    assert.equal(library.favorites.length, 1);
    await click('main [title=More]');
    assert.match(dialog.textContent, /Related/);
    window.playerBack();
    await click('nav [title=Settings]');
    await click('main .source-link');
    const control = '#sources [role=switch][aria-label="New plugin"]';
    assert.equal($(control).getAttribute('aria-checked'), 'true');
    rejectSettings = true;
    await click(control);
    assert.equal($('output').textContent, 'Could not save');
    assert.equal($(control).getAttribute('aria-checked'), 'true');
    rejectSettings = false;
    await click(control);
    assert.equal($(control).getAttribute('aria-checked'), 'false');
    assert.equal(bridge.at(-1)[2], 'clear');
    assert.equal($('nav [title=Fresh]'), null);
    assert.equal($('.swatches [title="New plugin"]'), null);
    if (manager.open) window.playerBack();
    await click('nav [title=Library]');
    assert.doesNotMatch($('main').textContent, /My music|Connect music|New plugin/);
    await click('nav [title=Search]');
    assert.doesNotMatch($('.filters').textContent, /New plugin/);
    await click('nav [title=Settings]');
    await click('main .source-link');
    assert.equal($(control).getAttribute('aria-checked'), 'false');
    await click(control);
    assert.equal($(control).getAttribute('aria-checked'), 'true');
    assert.ok($('nav [title=Fresh]'));
    if (manager.open) window.playerBack();
    await click('main [title="Appearance"]');
    assert.ok($('.swatches [title="New plugin"]'));
    window.playerBack();
    await click('main .source-link');
    await click('#sources .info[title="New plugin"]');
    await click('dialog [title=Disable]');
    assert.equal($('nav [title=Fresh]'), null);
    if (manager.open) window.playerBack();
    await click('nav [title=Library]');
    assert.doesNotMatch($('main').textContent, /My music/);
    await click('.like');
    assert.match($('main').textContent, /Title 1/);
    Object.assign(plugin, { enabled: true, status: 'Setup required' });
    Object.assign(plugin.manifest, {
        likes: true,
        device_login: { field: 'key', verification_url: 'https://example.test/verify' },
        fields: [
            { key: 'key', secret: true, choices: [] },
            { key: 'route', label: 'Route', choices: ['system', 'direct', 'proxy'], before_login: true },
            { key: 'endpoint', label: 'Endpoint', choices: [], before_login: true, visible_when: ['route', 'proxy'] },
        ],
    });
    await vm.runInContext('refresh()', ctx);
    await click('nav [title=Settings]');
    await click('main .source-link');
    await click('#sources .info[title="New plugin"]');
    assert.equal($('dialog input[type=password]'), null);
    const endpoint = $('dialog input[type=text]');
    assert.equal(endpoint.parentElement.hidden, true);
    await click('dialog [title=Route]');
    await click('#picker [title=proxy]');
    assert.equal(endpoint.parentElement.hidden, false);
    endpoint.value = 'http://localhost:8888';
    await click('dialog [title=Route]');
    await click('#picker [title=direct]');
    assert.equal(endpoint.parentElement.hidden, true);
    await click('dialog [title="Sign in"]');
    assert.equal(plugin.values.route, 'direct');
    assert.equal(plugin.values.endpoint, undefined);
    assert.equal($('.device-code').textContent, '100200');
    assert.equal($('.verification').href, 'https://example.test/verify');
    await click('dialog [title=Cancel]');
    assert.equal(cancelled, true);
    await click('dialog [title=Route]');
    await click('#picker [title=proxy]');
    $('dialog input[type=text]').value = 'http://localhost:8080';
    await click('dialog [title="Sign in"]');
    assert.equal(plugin.values.route, 'proxy');
    assert.equal(plugin.values.endpoint, 'http://localhost:8080');
    const art = 'https://images.example.org/album/1';
    const coverUrl = () => vm.runInContext(
        `cover({source:'private', title:'Title', cover:'${art}'}).querySelector('img').src`,
        ctx,
    );
    assert.equal(coverUrl(), art);
    vm.runInContext("source('private').routed_artwork = true", ctx);
    assert.equal(coverUrl(), 'artwork?source=private&url=' + encodeURIComponent(art));
    for (let i = 0; i < 2; i++) {
        document.dispatchEvent(new window.Event('visibilitychange'));
        await tick();
    }
    assert.equal(polls, 2);
    assert.equal(library.favorites.length, 2);
    assert.match(manager.textContent, /Alice/);
    plugin.manifest.station = 'Personal radio';
    await vm.runInContext('refresh()', ctx);
    if (manager.open) window.playerBack();
    await click('nav [title=Library]');
    plugin.mix = true;
    plugin.manifest.fields.push({
        key: 'mode',
        tuning: true,
        label: 'Mode',
        choices: ['Discovery', 'Library'],
    });
    await vm.runInContext('refresh()', ctx);
    assert.equal($('.mix-play small').textContent, 'Discovery');
    plugin.values.mode = 'Library';
    await vm.runInContext('refresh()', ctx);
    assert.equal($('.mix-play small').textContent, 'Library');
    plugin.mix = false;
    plugin.manifest.fields.pop();
    await vm.runInContext('refresh()', ctx);
    await click('.station-play');
    const signal = (event, ms) => window.androidPlayback(bridge.at(-1)[1], event, ms, 90000);
    signal('playing', 0);
    await tick();
    assert.equal(queue.tracks.length, 5);
    assert.equal(queue.tracks[0].key, '3');
    await click('footer [title="Now playing"]');
    assert.ok($('dialog [title=Shuffle]').disabled);
    await click('dialog [title=Close]');
    signal('pause', 4000);
    signal('playing', 4000);
    await tick();
    assert.equal(feedback.length, 1);
    await click('footer [title=Next]');
    signal('playing', 0);
    await tick();
    assert.equal(feedback[1].event, 'skipped');
    assert.equal(feedback[1].seconds, 4);
    assert.equal(feedback[2].key, '4');
    extraBatch = new Promise((resolve) => (releaseBatch = resolve));
    signal('ended', 90000);
    await tick();
    signal('playing', 0);
    await tick();
    assert.equal(feedback[3].event, 'finished');
    assert.equal(feedback[3].seconds, 90);
    assert.equal(queue.index, 2);
    await click('main .card');
    releaseBatch({ session: 'mix', tracks: [song(8)] });
    await tick();
    assert.equal(queue.index, 0);
    assert.equal(queue.tracks.length, 2);
    assert.equal(queue.tracks[0].key, '1');
    assert.equal(feedback.at(-1).event, 'skipped');
    const count = feedback.length;
    signal('playing', 0);
    await tick();
    assert.equal(feedback.length, count);
    await click('nav [title=Settings]');
    await click('main .source-link');
    await click('#sources .info[title="New plugin"]');
    await click('dialog [title="Sign out"]');
    assert.doesNotMatch(manager.textContent, /Alice/);
    assert.equal(library.favorites.length, 2);
    if (manager.open) window.playerBack();
    await click('nav [title=Library]');
    await click('.station-play');
    assert.ok($('dialog [title="Sign in"]'));
    await click('dialog [title=Disable]');
    assert.equal($('.station-play'), null);
    await click('nav [title=Settings]');
    assert.ok($('main [title="Add plugin"]'));
    await vm.runInContext('inspectModule("{}")', ctx);
    assert.match(dialog.textContent, /music.example.org/);
    await click('dialog [title=Cancel]');
    assert.equal(installed, false);
    await vm.runInContext('inspectModule("{}")', ctx);
    await click('dialog [title=Install]');
    await click('main .source-link');
    assert.ok($('#sources [title="Disable Demo"]'));
    await click('#sources [title="Demo"]');
    await click('dialog [title=Remove]');
    assert.equal(installed, true);
    await click('dialog [title=Remove]');
    assert.equal(installed, false);
    assert.equal($('#sources [title="Demo"]'), null);
    window.playerBack();
    await click('main [title="Playback"]');
    await click('main [title="Play next automatically"]');
    assert.equal(library.options.single, true);
    await click('main [title="Play next automatically"]');
    await click('main [title="Sleep timer"]');
    await click('dialog [title="15 min"]');
    assert.ok(vm.runInContext('sleepUntil>Date.now()', ctx));
    await click('main [title="Sleep timer"]');
    await click('dialog [title="Turn off"]');
    assert.equal(vm.runInContext('sleepUntil', ctx), 0);
    const before = queue.index;
    vm.runInContext('setSleep(-1); signal("ended",90,90)', ctx);
    await tick();
    assert.equal(vm.runInContext('sleepUntil', ctx), 0);
    assert.equal(queue.index, before);
    window.playerBack();
    await click('main [title="Library & privacy"]');
    await click('main [title="Local search first"]');
    await click('main [title="Save listening history"]');
    assert.equal(library.options.device_search, true);
    assert.equal(library.options.no_history, true);
    await click('nav [title=Search]');
    assert.ok($('.filters [title=Device].picked'));
    library.listens = [song(1), song(2), song(1)];
    library.recent = [song(2), song(1)];
    await vm.runInContext('refresh()', ctx);
    if (manager.open) window.playerBack();
    await click('nav [title=Library]');
    await click('main [title=Stats]');
    assert.equal($('.stats-hero strong').textContent, '3');
    assert.equal($('.ranked .total').textContent, '2');
    await click('main [title=Artists]');
    await click('main [title=Artist]');
    assert.equal($('main h1').textContent, 'Artist');
    await click('main [title=Back]');
    assert.ok($('.stats-hero'));
    if (manager.open) window.playerBack();
    await click('nav [title=Library]');
    await click('main [title=History]');
    assert.ok($('.browse-list .track-grid'));
    await click('main [title="Clear history"]');
    await click('dialog [title=Clear]');
    assert.equal(library.listens.length, 0);
    assert.equal(library.favorites.length, 2);
    await click('nav [title=Settings]');
    assert.equal($('select'), null);
    await click('main .language-choice');
    assert.equal(picker.open, true);
    window.playerBack();
    assert.equal(picker.open, false);
    await click('main .language-choice');
    await click('#picker [title="Русский"]');
    assert.equal(library.options.language, 'ru');
    assert.equal($('main h1').textContent, 'Настройки');
    assert.equal($('footer').getAttribute('aria-label'), 'Воспроизведение');
    assert.equal(vm.runInContext("hostText('Invalid choice')", ctx), 'Недопустимый вариант');
    assert.equal(vm.runInContext("tr('library.created',{name:'$&'})", ctx), 'Плейлист «$&» создан');
    assert.equal(vm.runInContext('count(1)', ctx), '1 трек');
    assert.equal(vm.runInContext('count(2)', ctx), '2 трека');
    assert.equal(vm.runInContext('count(11)', ctx), '11 треков');
    assert.equal(vm.runInContext('count(21)', ctx), '21 трек');
    await click('main [title="Медиатека и приватность"]');
    await click('main .choice-field');
    await click('#picker [title="Статистика"]');
    assert.equal(library.options.start, 'stats');
    window.playerBack();
    await click('main .language-choice');
    await click('#picker [title="English"]');
    assert.equal($('main h1').textContent, 'Settings');
    await click('nav [title=Library]');
    await click('main .tile.device');
    assert.equal(document.querySelectorAll('main [title="Add music"]').length, 1);
    plugin.enabled = true;
    plugin.status = 'Ready';
    plugin.manifest.panels = [
        {
            id: 'picks',
            label: 'Picks',
            blocks: ['player', 'timer', 'favorites', 'catalog'],
            slot: 'library',
            description: 'From our catalog',
        },
    ];
    library.favorites = [{ ...song(42), artist: 'Artist, Guest', artists: ['Artist', 'Guest'] }];
    await vm.runInContext('refresh()', ctx);
    await click('nav [title=Library]');
    await click('.extension-actions button');
    assert.equal($('main h1').textContent, 'Picks');
    assert.ok($('.panel-player .transport'));
    assert.ok($('main [title="Sleep timer"]'));
    assert.match($('main').textContent, /Title 1/);
    window.playerBack();
    await click('.tile.like');
    await click('main .artist-credit');
    await click('dialog [title=Guest]');
    assert.equal($('main h1').textContent, 'Guest');
    assert.ok($('main .track-grid .artist-credit'));
    assert.match($('main').textContent, /Title 42/);
    await click('.artist-catalog button');
    await click('#sources .source-pick');
    assert.equal($('.artist-catalog .row'), null);
    window.playerBack();
    assert.equal($('main h1').textContent, 'Favorites');
    await click('nav [title=Settings]');
    await click('main .source-link');
    const query = $('#sources input');
    query.value = 'missing';
    query.oninput();
    assert.equal($('#sources .plugin-setting'), null);
    query.value = 'podcast';
    query.oninput();
    assert.ok($('#sources .plugin-setting'));
    window.playerBack();
    assert.equal(manager.open, false);
    library.favorites = Array.from({ length: 25 }, (_, i) => song(i + 100));
    library.playlists.unshift({ id: 'mix', title: 'Mix', cover: null, tracks: library.favorites });
    await vm.runInContext('refresh()', ctx);
    await click('nav [title=Library]');
    await click('.tile.like');
    assert.equal(document.querySelectorAll('main .track-grid .row').length, 25);
    assert.equal($('main .track-grid .track-play'), null);
    await click('main .track-grid .info[title="Title 122"]');
    assert.equal(queue.index, 22);
    assert.equal(queue.tracks.length, 25);
    assert.ok($('main .track-grid .current [title="Title 122"]'));
    signal('playing', 0);
    await click('main .track-grid .current .info');
    assert.equal(bridge.at(-1)[2], 'pause');
    await click('main .track-grid .row [title=More]');
    assert.equal($('dialog h2').textContent, 'Title 100');
    assert.equal(queue.index, 22);
    window.playerBack();
    await click('footer .queue');
    assert.equal($('.queue-list .track-grid'), null);
    assert.equal(document.querySelectorAll('.queue-list .row').length, 25);
    window.playerBack();
    await click('main [title="Show compact list"]');
    assert.equal(library.options.compact, true);
    assert.equal($('main .track-grid'), null);
    await click('main [title=Back]');
    await click('.tile.custom[title=Mix]');
    assert.ok($('main .tracks .row'));
    assert.equal($('main .track-grid'), null);
    await click('main [title="Show track grid"]');
    assert.equal(library.options.compact, false);
    assert.equal(document.querySelectorAll('main .track-grid .row').length, 25);
    library.favorites = [{ ...song(1), album: 'Debut' }, song(2)];
    await vm.runInContext('refresh()', ctx);
    await click('nav [title=Library]');
    await click('.tile.like');
    assert.match($('main').textContent, /Artist · Debut/);
    await click('main .row [title=More]');
    await click('dialog [title="Edit details"]');
    const inputs = document.querySelectorAll('dialog label input');
    inputs[0].value = 'Renamed';
    inputs[1].value = 'One, Two';
    await click('dialog [title=Save]');
    assert.match($('main').textContent, /Renamed/);
    assert.equal(library.favorites[0].title, 'Title 1');
    assert.equal(vm.runInContext('trackMatches(library.favorites[0], "two debut")', ctx), true);
    await click('main .row .artist-credit');
    await click('dialog [title=Two]');
    assert.equal($('main h1').textContent, 'Two');
    window.playerBack();
    await click('main .row [title=More]');
    await click('dialog [title="Save to playlist"]');
    await click('dialog [title="New playlist"]');
    $('dialog input').value = 'Road';
    await click('dialog [title=Create]');
    assert.equal(library.playlists[0].tracks[0].key, '1');
    library.playlists[0].tracks.push(song(2));
    await vm.runInContext('refresh()', ctx);
    await click('nav [title=Library]');
    await click('main .tile.custom[title=Road]');
    assert.equal($('main h1').textContent, 'Road');
    assert.match($('main').textContent, /Renamed/);
    assert.equal($('main .rows .row').draggable, true);
    await click('main .row [title=More]');
    await click('dialog [title="Move down"]');
    assert.deepEqual(
        library.playlists[0].tracks.map((t) => t.key),
        ['2', '1'],
    );
    await click('main [title="Playlist options"]');
    assert.ok($('dialog [title="Edit playlist"]'));
    assert.equal($('dialog [title="Move earlier"]'), null);
    assert.ok($('dialog [title="Move later"]'));
    window.playerBack();
    await click('main .row:last-child [title=More]');
    await click('dialog [title="Edit details"]');
    await click('dialog [title="Restore original"]');
    assert.doesNotMatch($('main').textContent, /Renamed/);
    console.log(
        'UI, translation, editing, playlists, color effects, playback, stations, plugins, settings, timer, stats and history passed',
    );
    process.exit(0);
})().catch((err) => {
    console.error(err, $('output').textContent);
    process.exit(1);
});
