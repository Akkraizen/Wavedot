'use strict';

const android = window.WavedotAndroid;
const audio = document.querySelector('audio');
let audioGraph,
    outputPaused = false,
    volume = 100,
    lastVolume = 100;

function applyVolume() {
    const level = outputPaused ? 0 : volume / 100;
    if (audioGraph?.output) audioGraph.output.gain.value = level;
    else audio.volume = level;
    audio.muted = !level;
}

function pauseDesktop() {
    outputPaused = true;
    applyVolume();
    audio.pause();
}

function playDesktop() {
    outputPaused = false;
    applyVolume();
    return audio.play();
}

async function desktopAudio() {
    if (!audioGraph) audioGraph = { context: new AudioContext({ latencyHint: 'interactive' }) };
    const { context } = audioGraph;
    await context.resume();
    if (!audioGraph.source) {
        const output = context.createGain();
        output.gain.value = 0;
        output.connect(context.destination);
        const source = context.createMediaElementSource(audio);
        source.connect(output);
        Object.assign(audioGraph, { source, output });
        audio.volume = 1;
        applyVolume();
    }
    return audioGraph;
}

function volumeControls() {
    const slider = el('input');
    slider.type = 'range';
    slider.min = 0;
    slider.max = 100;
    slider.setAttribute('aria-label', tr('player.volume'));
    const speaker = circle('', null, () => setVolume(volume ? 0 : lastVolume), 'volume');
    function render() {
        slider.value = volume;
        slider.style.setProperty('--fill', volume + '%');
        const label = volume ? tr('player.mute') : tr('player.unmute');
        if (speaker.title === label) return;
        speaker.title = label;
        speaker.setAttribute('aria-label', label);
        speaker.replaceChildren(glyph(volume ? 'volume' : 'muted'));
    }
    function setVolume(value) {
        volume = value;
        if (volume) lastVolume = volume;
        applyVolume();
        if (window.AudioContext && audioGraph?.context.state !== 'running')
            desktopAudio().catch(() => {});
        render();
    }
    slider.oninput = () => setVolume(Number(slider.value));
    render();
    return [speaker, slider];
}

let generation = 0,
    playing = false,
    loading = false,
    loaded = false,
    seconds = 0,
    duration = 0;
let saved = 0,
    seekPending = 0,
    recorded = 0;
const current = () => library.queue.tracks[library.queue.index];
const live = () => source(current()?.source)?.manifest.live;
function clock(time) {
    const n = Number.isFinite(time) ? Math.max(Math.floor(time), 0) : 0;
    return Math.floor(n / 60) + ':' + String(n % 60).padStart(2, '0');
}
function progress(pos, len) {
    seconds = pos;
    duration = len;
    for (const node of $$('.progress')) {
        const input = $('input', node);
        input.disabled = !duration || !!live();
        if (!input.matches(':active')) {
            input.value = duration ? Math.round((seconds * 1000) / duration) : 0;
            updateTimeline(input);
        }
        $('time', node).textContent = clock(seconds);
        $('time:last-child', node).textContent = live() ? tr('player.live') : clock(duration);
    }
    const lines = $$('.lyric[data-time]');
    if (lines.length) {
        const active = lines.filter((line) => Number(line.dataset.time) <= seconds + 0.15).pop();
        if (active && !active.classList.contains('active')) {
            lines.forEach((line) => line.classList.toggle('active', line === active));
            active.scrollIntoView({
                block: 'center',
                behavior:
                    options().reduced_motion || matchMedia('(prefers-reduced-motion: reduce)').matches
                        ? 'instant'
                        : 'smooth',
            });
        }
    }
    if (playing && !options().no_resume && Math.abs(seconds - saved) > 10 && current()) savePosition();
}
function savePosition() {
    if (!current() || !loaded || live() || options().no_resume) return;
    saved = seconds;
    run(() => change('progress', { id: mediaId(current()), position: Math.floor(saved) }));
}
function seek(time) {
    if (!loaded || !duration || live()) return;
    time = Math.max(0, Math.min(time, duration));
    if (android) android.control(generation, 'seek', Math.round(time * 1000));
    else audio.currentTime = time;
    progress(time, duration);
}
function stopPlayback() {
    if (android && generation) android.control(generation, 'clear', 0);
    generation++;
    loaded = loading = playing = false;
    seconds = duration = 0;
    if (!android) {
        pauseDesktop();
        audio.removeAttribute('src');
        audio.load();
    }
    drawPlayer();
}
async function startTrack() {
    const t = current();
    if (!t) return;
    const id = ++generation;
    loaded = playing = false;
    loading = true;
    seekPending = options().no_resume ? 0 : library.queue.position;
    seconds = saved = seekPending;
    duration = t.duration || 0;
    if (android) {
        android.begin(id, shown(t).title, artistLabel(t));
        if (sleepUntil > 0) syncSleep();
    } else {
        pauseDesktop();
        audio.removeAttribute('src');
        audio.load();
    }
    drawPlayer();
    try {
        const response = await api('resolve', mediaId(t));
        if (id !== generation) return;
        if (android) android.stream(id, response.stream, 1);
        else {
            audio.src = response.stream;
            await playDesktop();
        }
    } catch (e) {
        if (id !== generation || e.name === 'AbortError') return;
        stopPlayback();
        toast(e.message);
    }
}
function toggle() {
    if (!current()) return navigate('library');
    if (loading) return stopPlayback();
    if (!loaded) return startTrack();
    if (android) android.control(generation, playing ? 'pause' : 'play', 0);
    else if (audio.paused) return playDesktop();
    else pauseDesktop();
}
function prev() {
    if (!options().skip_back && seconds > 4 && !live()) return seek(0);
    return run(() => change('advance', { previous: true, ended: false }));
}
function next(ended = false) {
    return run(() => advanceStation(ended));
}
function signal(event, pos, len) {
    if (!library || !current()) return;
    if (event === 'sleep') {
        if (sleepUntil > 0 && Date.now() >= sleepUntil - 1000) setSleep(0);
        return;
    }
    if (event === 'timeupdate' && checkSleep()) return;
    if (event === 'error') {
        stopPlayback();
        return toast(tr('player.failed'));
    }
    if (event === 'loadedmetadata') {
        loaded = true;
        duration = len;
        if (seekPending && seekPending < len) seek(seekPending);
        seekPending = 0;
    }
    if (event === 'playing') {
        loaded = playing = true;
        loading = false;
        if (recorded !== generation) {
            recorded = generation;
            stationEvent('started');
            if (!options().single && sleepUntil !== -1) prefetchStation();
            const id = mediaId(current());
            run(() => change('played', { id }));
        }
    }
    if (event === 'ended') {
        stationEvent('finished', pos || len);
        playing = loading = false;
        loaded = false;
        const due = sleepUntil === -1 || (sleepUntil > 0 && Date.now() >= sleepUntil);
        if (options().single || due) {
            if (due) setSleep(0);
            if (android) android.control(generation, 'pause', 0);
            const id = mediaId(current());
            run(() => change('progress', { id, position: 0 }));
            progress(0, len);
            drawPlayer();
            return;
        }
        if (
            android &&
            !station &&
            library.queue.index === library.queue.tracks.length - 1 &&
            library.queue.repeat === 'Off'
        )
            android.control(generation, 'pause', 0);
        next(true);
    }
    if (event === 'pause' && loaded) {
        playing = false;
        loading = false;
        seconds = pos;
        savePosition();
    }
    if (['playing', 'pause', 'ended'].includes(event)) drawPlayer();
    progress(pos, len || current()?.duration || 0);
}
if (android) {
    window.androidPlayback = (id, event, pos, len) => {
        if (generation === id) signal(event, pos / 1000, len / 1000);
    };
} else {
    for (const event of ['loadedmetadata', 'timeupdate', 'playing', 'pause', 'seeked', 'ended', 'error']) {
        audio.addEventListener(event, () => {
            if (!audio.src || (event === 'error' && !audio.error)) return;
            if (event === 'pause' && (audio.ended || !audio.paused)) return;
            if (event === 'playing' && audio.paused) return;
            if (event === 'playing' && outputPaused) {
                outputPaused = false;
                applyVolume();
            }
            signal(event, audio.currentTime, Number.isFinite(audio.duration) ? audio.duration : 0);
        });
    }
}
function transport() {
    const q = library.queue;
    const shuffle = circle(
        tr('player.shuffle'),
        'shuffle',
        () => change('shuffle'),
        q.original ? 'active' : '',
    );
    shuffle.disabled = !!station;
    return el(
        'div',
        'transport',
        shuffle,
        circle(tr('player.previous'), 'previous', prev),
        circle(
            loading ? tr('player.cancel') : playing ? tr('player.pause') : tr('player.play'),
            loading ? 'close' : playing ? 'pause' : 'play',
            toggle,
            'primary',
        ),
        circle(tr('player.next'), 'next', () => next(), 'skip'),
        circle(
            tr('player.repeat' + q.repeat),
            'repeat',
            () => change('repeat'),
            q.repeat !== 'Off' ? 'active' : '',
        ),
    );
}
function updateTimeline(input) {
    input.parentElement.style.setProperty('--fill', input.value / 10 + '%');
    input.setAttribute('aria-valuetext', clock((duration * input.value) / 1000));
}
function timeline() {
    const input = el('input');
    input.type = 'range';
    input.min = 0;
    input.max = 1000;
    input.setAttribute('aria-label', tr('player.seek'));
    input.oninput = () => updateTimeline(input);
    input.onchange = () => seek((duration * input.value) / 1000);
    return el('div', 'progress', el('time'), el('div', 'seek', input), el('time'));
}
function drawPlayer() {
    syncColors();
    drawStations();
    drawBlocks();
    const track = current();
    const info = button(
        tr('player.now'),
        null,
        'info',
        () => (track ? nowPlaying() : navigate('library')),
        true,
    );
    info.append(
        cover(track),
        meta(
            shown(track)?.title || tr('player.idle'),
            loading ? tr('common.loading') : (track && artistLabel(track)) || tr('player.choose'),
        ),
    );
    const tools = el(
        'div',
        'line tools',
        circle(tr('player.queue'), 'queue', queueSheet, 'queue'),
        track ? circle(tr('player.options'), 'more', () => trackMenu(track)) : null,
    );
    if (!android) tools.append(...volumeControls());
    document.body.classList.toggle('playing', playing);
    $('footer').replaceChildren(
        el('div', 'line', info, track ? heart(track) : null),
        el('div', 'controls', transport(), timeline()),
        tools,
    );
    if (dialog.open && $('.poster', dialog)) {
        if (track) nowPlaying();
        else closeSheet();
    }
    if (dialog.open && $('.queue-list', dialog)) queueSheet();
    if (track && !android && 'mediaSession' in navigator && window.MediaMetadata) {
        try {
            navigator.mediaSession.metadata = new MediaMetadata({
                title: shown(track).title,
                artist: shown(track).artist,
            });
            navigator.mediaSession.setActionHandler('nexttrack', () => next());
            navigator.mediaSession.setActionHandler('previoustrack', prev);
        } catch {}
    }
    for (const node of $$('.transport')) {
        if (!track) for (const b of $$('button', node)) b.disabled = true;
        if (library.queue.repeat === 'One' && !node.classList.contains('extras'))
            node.lastElementChild.append('1');
    }
    progress(seconds, duration);
}
function nowPlaying() {
    const track = current();
    if (!track) return;
    sheet(
        tr('player.now'),
        cover(track, 'poster'),
        el(
            'div',
            'meta',
            el('b', '', shown(track).title),
            artistName(track) ? artistCredit(track) : el('small', '', artistLabel(track)),
        ),
        timeline(),
        transport(),
        el(
            'div',
            'transport extras',
            heart(track),
            circle(tr('player.queue'), 'queue', queueSheet),
            circle(tr('timer.title'), 'moon', sleepSheet, sleepUntil ? 'active' : ''),
            circle(tr('common.more'), 'more', () => trackMenu(track)),
        ),
        ...extensionButtons('player'),
    );
    progress(seconds, duration);
}
function queueSheet() {
    const tracks = library.queue.tracks;
    sheet(
        source(station?.source)?.manifest.station || tr('player.queue'),
        el('div', 'queue-list', tracks.length ? rows(tracks, true) : hint(tr('player.empty'))),
        tracks.length
            ? actions(
                  button(tr('player.clear'), 'trash', 'tonal', async () => {
                      setSleep(0);
                      stationEvent('skipped', seconds);
                      stopPlayback();
                      await change('clear');
                      closeSheet();
                  }),
              )
            : null,
    );
}
async function lyrics(track) {
    const target = el('div', '', hint(tr('common.loading')));
    sheet(tr('track.lyrics'), target);
    try {
        const response = await api('lyrics', track);
        if (!response.text) return target.replaceChildren(hint(tr('player.noLyrics')));
        target.replaceChildren(
            hint(
                data.plugins.find((p) => p.baseName === response.provider)?.manifest.name ||
                    response.provider,
            ),
        );
        for (const line of response.text.split('\n')) {
            const match = line.match(/^\[(\d+):(\d+(?:\.\d+)?)\]\s*(.*)$/);
            if (match && same(track, current())) {
                const time = Number(match[1]) * 60 + Number(match[2]);
                const item = button(match[3], null, 'lyric', () => seek(time));
                item.dataset.time = time;
                target.append(item);
            } else target.append(el('p', 'lyric', match ? match[3] : line));
        }
    } catch {
        target.replaceChildren(hint(tr('player.unavailable')));
    }
}
