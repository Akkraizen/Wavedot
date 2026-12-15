'use strict';

const android = window.WavedotAndroid;
const audio = document.querySelector('audio');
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
        if (input !== document.activeElement || !input.matches(':active')) {
            input.value = duration ? Math.round((seconds * 1000) / duration) : 0;
            input.style.setProperty('--fill', input.value / 10 + '%');
        }
        $('time', node).textContent = clock(seconds);
        $('time:last-child', node).textContent = live() ? 'Live' : clock(duration);
    }
    const lines = $$('.lyric[data-time]');
    if (lines.length) {
        const active = lines.filter((line) => Number(line.dataset.time) <= seconds + 0.15).pop();
        if (active && !active.classList.contains('active')) {
            lines.forEach((line) => line.classList.toggle('active', line === active));
            active.scrollIntoView({
                block: 'center',
                behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth',
            });
        }
    }
    if (playing && Math.abs(seconds - saved) > 10 && current()) savePosition();
}
function savePosition() {
    if (!current() || !loaded || live()) return;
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
        audio.pause();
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
    seekPending = library.queue.position;
    seconds = saved = seekPending;
    duration = t.duration || 0;
    if (android) android.begin(id, t.title, t.artist);
    else {
        audio.pause();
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
            await audio.play();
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
    else if (playing) audio.pause();
    else return audio.play();
}
function prev() {
    if (seconds > 4 && !live()) return seek(0);
    return run(() => change('advance', { previous: true, ended: false }));
}
function next(ended = false) {
    return run(() => change('advance', { previous: false, ended }));
}
function signal(event, pos, len) {
    if (!library || !current()) return;
    if (event === 'error') {
        stopPlayback();
        return toast('Playback failed. Try another track or check the source.');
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
            const id = mediaId(current());
            run(() => change('played', { id }));
        }
    }
    if (event === 'ended') {
        playing = loading = false;
        loaded = false;
        if (
            android &&
            library.queue.index === library.queue.tracks.length - 1 &&
            library.queue.repeat === 'Off'
        )
            android.control(generation, 'pause', 0);
        next(true);
    }
    if (event === 'pause' && loaded) {
        playing = false;
        loading = false;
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
            if (!audio.src || (event === 'error' && !audio.error) || (event === 'pause' && audio.ended))
                return;
            signal(event, audio.currentTime, Number.isFinite(audio.duration) ? audio.duration : 0);
        });
    }
}
function transport() {
    const q = library.queue;
    return el(
        'div',
        'transport',
        circle('Shuffle', 'shuffle', () => change('shuffle'), q.original ? 'active' : ''),
        circle('Previous', 'previous', prev),
        circle(
            loading ? 'Cancel loading' : playing ? 'Pause' : 'Play',
            loading ? 'close' : playing ? 'pause' : 'play',
            toggle,
            'primary',
        ),
        circle('Next', 'next', () => next(), 'skip'),
        circle('Repeat: ' + q.repeat, 'repeat', () => change('repeat'), q.repeat !== 'Off' ? 'active' : ''),
    );
}
function timeline() {
    const input = el('input');
    input.type = 'range';
    input.min = 0;
    input.max = 1000;
    input.setAttribute('aria-label', 'Seek');
    input.oninput = () => input.style.setProperty('--fill', input.value / 10 + '%');
    input.onchange = () => seek((duration * input.value) / 1000);
    return el('div', 'progress', el('time'), input, el('time'));
}
function drawPlayer() {
    const track = current();
    const info = button(
        'Now playing',
        null,
        'info',
        () => (track ? nowPlaying() : navigate('library')),
        true,
    );
    info.append(
        cover(track),
        meta(track?.title || 'Nothing playing', loading ? 'Loading…' : track?.artist || 'Choose a track'),
    );
    const volume = el('input');
    volume.type = 'range';
    volume.min = 0;
    volume.max = 100;
    volume.value = audio.volume * 100;
    volume.setAttribute('aria-label', 'Volume');
    volume.style.setProperty('--fill', volume.value + '%');
    volume.oninput = () => {
        audio.volume = volume.value / 100;
        volume.style.setProperty('--fill', volume.value + '%');
        if (android) android.control(generation, 'volume', audio.volume);
    };
    const tools = el(
        'div',
        'line tools',
        circle('Queue', 'queue', queueSheet, 'queue'),
        track ? circle('Track options', 'more', () => trackMenu(track)) : null,
    );
    if (!android) tools.append(el('span', 'volume', glyph('volume')), volume);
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
            navigator.mediaSession.metadata = new MediaMetadata({ title: track.title, artist: track.artist });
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
        'Now playing',
        cover(track, 'poster'),
        meta(track.title, track.artist),
        timeline(),
        transport(),
        el(
            'div',
            'transport extras',
            heart(track),
            circle('Queue', 'queue', queueSheet),
            circle('More', 'more', () => trackMenu(track)),
        ),
    );
    progress(seconds, duration);
}
function queueSheet() {
    const tracks = library.queue.tracks;
    sheet(
        'Queue',
        el('div', 'queue-list', tracks.length ? rows(tracks, true) : hint('Your queue is empty.')),
        tracks.length
            ? actions(
                  button('Clear queue', 'trash', 'tonal', async () => {
                      stopPlayback();
                      await change('clear');
                      closeSheet();
                  }),
              )
            : null,
    );
}
async function lyrics(track) {
    const target = el('div', '', hint('Loading…'));
    sheet('Lyrics', target);
    try {
        const response = await api('lyrics', track);
        if (!response.text) return target.replaceChildren(hint('No lyrics found.'));
        target.replaceChildren(hint(response.provider));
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
        target.replaceChildren(hint('Lyrics unavailable.'));
    }
}
