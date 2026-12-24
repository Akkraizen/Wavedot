'use strict';

function settingsLinks() {
    const titles = [
        ['appearance', 'palette', tr('settings.appearanceHint')],
        ['playback', 'play', tr('settings.playbackHint')],
        ['privacy', 'privacy', tr('settings.privacyHint')],
    ];
    return el(
        'div',
        'settings-links',
        ...titles.map(([id, symbol, detail], i) => {
            const item = button(pageTitle(id), null, 'settings-link', () => navigate(id), true);
            item.append(
                el('span', 'cover c' + i, glyph(symbol)),
                meta(pageTitle(id), detail),
                glyph('right'),
            );
            return item;
        }),
    );
}

async function saveOptions(patch) {
    await change('options', { patch });
    if ('device_search' in patch) filter = patch.device_search ? 'device' : '';
}

function preference(title, description, key, invert = false) {
    const item = button(
        title,
        null,
        'row preference',
        async () => {
            if (item.disabled) return;
            item.disabled = true;
            try {
                await saveOptions({ [key]: !options()[key] });
                render();
            } finally {
                item.disabled = false;
            }
        },
        true,
    );
    item.setAttribute('role', 'switch');
    const control = el(
        'span',
        'plugin-switch',
        el('span', 'switch-track', el('span', 'switch-thumb', glyph('check'))),
    );
    control.setAttribute('aria-hidden', 'true');
    item.append(meta(title, description), control);
    function render() {
        const checked = String(!!options()[key] !== invert);
        item.setAttribute('aria-checked', checked);
        control.setAttribute('aria-checked', checked);
    }
    render();
    return item;
}

function appearanceScreen() {
    header(tr('settings.appearance'), [], 'settings');
    const preview = el(
        'div',
        'appearance-preview',
        art(false),
        el('div', '', el('b', '', 'Wavedot'), el('p', '', tr('theme.preview'))),
        glyph('stats'),
    );
    const modes = group();
    const swatches = el('div', 'swatches');
    const colors = [
        ['Wavedot', ''],
        [tr('theme.ocean'), '#2f6fed'],
        [tr('theme.teal'), '#008572'],
        [tr('theme.rose'), '#ce3964'],
        [tr('theme.amber'), '#ba5400'],
        [tr('theme.iris'), '#8845ac'],
        ...data.plugins
            .filter((p) => active(p) && p.manifest.accent)
            .map((p) => [p.manifest.name, p.manifest.accent]),
    ];
    async function apply(mode, accent) {
        await change('appearance', { mode, accent });
        theme();
        render();
    }
    function render() {
        modes.replaceChildren(
            ...['system', 'light', 'dark'].map((mode) => {
                const selected = mode === (library.mode || 'system');
                const b = button(tr('theme.' + mode), null, selected ? 'picked' : 'soft', () =>
                    apply(mode, library.accent),
                );
                b.setAttribute('aria-pressed', String(selected));
                return b;
            }),
        );
        swatches.replaceChildren();
        for (const [name, color] of colors) {
            if (color && !/^#[0-9a-f]{6}$/i.test(color)) continue;
            const on = color === library.accent;
            const b = circle(name, on ? 'check' : null, () => apply(library.mode || 'system', color));
            b.style.setProperty('--color', color || '#6247d6');
            b.setAttribute('aria-pressed', String(on));
            swatches.append(b);
        }
    }
    render();
    screen.append(
        preview,
        heading(tr('theme.title')),
        modes,
        heading(tr('theme.accent')),
        swatches,
        colorChoice(),
        el('p', 'hint color-hint', colorHint()),
        heading(tr('theme.display')),
        el(
            'div',
            'rows',
            preference(tr('theme.black'), tr('theme.blackHint'), 'black'),
            preference(tr('theme.round'), tr('theme.roundHint'), 'round_art'),
            preference(tr('theme.compact'), tr('theme.compactHint'), 'compact'),
            preference(tr('theme.snow'), tr('theme.snowHint'), 'hide_snow', true),
            preference(tr('theme.motion'), tr('theme.motionHint'), 'reduced_motion'),
        ),
    );
}

function privacyScreen() {
    header(pageTitle('privacy'), [], argument?.from || 'settings');
    const start = choiceField(
        tr('privacy.start'),
        ['library', 'search', ...libraryPages].map((id) => [id, pageTitle(id), id]),
        options().start || 'library',
        (value) => saveOptions({ start: value }),
        'library',
    );
    screen.append(
        start,
        heading(tr('nav.library')),
        el(
            'div',
            'rows',
            preference(tr('library.recent'), tr('privacy.recentHint'), 'hide_recent', true),
            preference(tr('privacy.feeds'), tr('privacy.feedsHint'), 'hide_feeds', true),
            preference(tr('privacy.art'), tr('privacy.artHint'), 'hide_art', true),
            preference(tr('privacy.local'), tr('privacy.localHint'), 'device_search'),
        ),
        heading(tr('history.title')),
        el('div', 'rows', preference(tr('privacy.history'), tr('privacy.historyHint'), 'no_history', true)),
        hint(tr('privacy.notice')),
        button(tr('privacy.clear'), 'trash', 'tonal', clearHistory),
    );
}

function playbackScreen() {
    header(tr('settings.playback'), [], 'settings');
    const timer = button(tr('timer.title'), null, 'timer-link', sleepSheet, true);
    timer.append(glyph('moon'), meta(tr('timer.title'), timerText()), glyph('right'));
    screen.append(
        timer,
        heading(tr('player.queue')),
        el(
            'div',
            'rows',
            preference(tr('playback.auto'), tr('playback.autoHint'), 'single', true),
            preference(tr('playback.previous'), tr('playback.previousHint'), 'skip_back', true),
            preference(tr('playback.resume'), tr('playback.resumeHint'), 'no_resume', true),
        ),
    );
}

let sleepUntil = 0,
    sleepHandle;
function timerText() {
    if (sleepUntil === -1) return tr('timer.end');
    if (!sleepUntil) return tr('timer.off');
    return tr('timer.at', {
        time: new Date(sleepUntil).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' }),
    });
}
function setSleep(minutes) {
    clearTimeout(sleepHandle);
    sleepUntil = minutes > 0 ? Date.now() + minutes * 60000 : minutes;
    if (minutes > 0) sleepHandle = setTimeout(checkSleep, minutes * 60000);
    if (android && (loaded || loading)) syncSleep();
    const label = $('.timer-link small');
    if (label) label.textContent = timerText();
}
function syncSleep() {
    android.control(generation, 'sleep', Math.max(0, sleepUntil - Date.now()));
}
function checkSleep() {
    if (sleepUntil <= 0 || Date.now() < sleepUntil) return false;
    setSleep(0);
    if (loading) stopPlayback();
    else if (playing) {
        if (android) android.control(generation, 'pause', 0);
        else pauseDesktop();
    }
    toast(tr('timer.done'));
    return true;
}
function sleepSheet() {
    const choices = el('div', 'sleep-grid');
    function select(n) {
        setSleep(n);
        closeSheet();
        if (route !== 'playback') toast(n ? timerText() : tr('timer.disabled'));
    }
    for (const n of [5, 15, 30, 45, 60, 90])
        choices.append(button(tr('timer.minutes', { n }), null, 'tonal', () => select(n)));
    const end = button(tr('timer.end'), 'moon', 'soft', () => select(-1));
    end.disabled = !current() || !!live();
    sheet(
        tr('timer.title'),
        hint(timerText()),
        choices,
        actions(sleepUntil ? button(tr('timer.disable'), null, '', () => select(0)) : null, end),
    );
}
