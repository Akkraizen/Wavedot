const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const { parseHTML } = require('linkedom');
const { window, document } = parseHTML(fs.readFileSync('client/ui/index.html', 'utf8'));
const $ = (q) => document.querySelector(q);
const dialog = $('dialog');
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
const library = { queue, recent: [], favorites: [], playlists: {}, mode: 'dark', accent: '' };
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
const response = async (path, body) => {
    if (path === 'state') return { library, device: [], plugins: [plugin] };
    if (path === 'list') return { tracks: [song(1), song(2)] };
    if (path === 'settings') {
        plugin.enabled = body.enabled;
        plugin.status = body.enabled ? 'Ready' : 'Disabled';
        return plugin;
    }
    if (path === 'resolve') return { stream: 'media/' + 'a'.repeat(40) };
    if (path === 'change') {
        if (body.op === 'favorite') library.favorites.push(body.track);
        if (body.op === 'play') Object.assign(queue, { tracks: body.tracks, index: body.index });
        if (body.op === 'advance') queue.index++;
        if (body.op === 'create') library.playlists[body.name] = [];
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
for (const f of ['icons', 'player', 'app'])
    vm.runInContext(fs.readFileSync('client/ui/' + f + '.js', 'utf8'), ctx, { filename: f });
const tick = () => new Promise((resolve) => setImmediate(resolve));
async function click(q) {
    assert.ok($(q), q);
    $(q).click();
    await tick();
}
(async () => {
    await tick();
    assert.match($('main').textContent, /My music/);
    await click('nav [title="Fresh"]');
    assert.match($('main').textContent, /Title 2/);
    await click('.row .info');
    assert.deepEqual(
        bridge.map((c) => c[0]),
        ['begin', 'stream'],
    );
    window.androidPlayback(1, 'loadedmetadata', 0, 90000);
    window.androidPlayback(1, 'playing', 0, 90000);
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
    await click('main .row[title="New plugin"]');
    await click('dialog [title=Disable]');
    assert.equal($('nav [title=Fresh]'), null);
    await click('nav [title=Library]');
    assert.doesNotMatch($('main').textContent, /My music/);
    await click('.like');
    assert.match($('main').textContent, /Title 1/);
    console.log('UI extensions, playback and disable passed');
    process.exit(0);
})().catch((err) => {
    console.error(err, $('output').textContent);
    process.exit(1);
});
