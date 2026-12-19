'use strict';

let station = null,
    startingStation = null,
    stationTrack = null;
let feedbackQueue = Promise.resolve();

function stationEvent(event, elapsed = 0) {
    if (event === 'started') {
        if (!station || current()?.source !== station.source || stationTrack) return;
        stationTrack = { source: station.source, session: station.session, key: current().key };
    }
    if (!stationTrack) return;
    const body = { ...stationTrack, event, seconds: Math.max(0, Math.floor(elapsed)) };
    if (event !== 'started') stationTrack = null;
    feedbackQueue = feedbackQueue.then(() => api('station/feedback', body)).catch(() => {});
}

function disconnectStation(id) {
    if (startingStation?.source === id) startingStation = null;
    if (station?.source === id) {
        stationTrack = null;
        station = null;
    }
}

async function startStation(p) {
    if (!active(p)) return configure(p);
    const request = { source: p.manifest.id };
    startingStation = request;
    drawStations();
    try {
        const batch = await api('station/next', { source: request.source });
        if (startingStation !== request) return;
        request.session = batch.session;
        await change('play', { tracks: batch.tracks, index: 0 }, request);
    } catch (e) {
        if (startingStation === request) toast(e.message);
    } finally {
        if (startingStation === request) startingStation = null;
        drawStations();
    }
}

function extendStation(owner) {
    if (!owner.more) {
        const { source, session } = owner;
        owner.more = api('station/next', { source, session })
            .then((batch) => {
                if (owner === station && session === batch.session)
                    return change('extend', { tracks: batch.tracks }, owner);
            })
            .finally(() => {
                owner.more = null;
            });
    }
    return owner.more;
}

function prefetchStation() {
    const owner = station;
    if (!owner || library.queue.tracks.length - library.queue.index > 3) return;
    extendStation(owner).catch((e) => {
        if (owner === station) toast(e.message);
    });
}

async function advanceStation(ended) {
    const owner = station;
    const id = generation;
    const q = library.queue;
    if (owner && q.index === q.tracks.length - 1 && !(ended && q.repeat === 'One')) {
        try {
            await extendStation(owner);
        } catch (e) {
            if (owner !== station || id !== generation) return;
            if (ended && source(owner.source)?.mix) {
                disconnectStation(owner.source);
                drawPlayer();
            }
            if (ended && android) android.control(id, 'pause', 0);
            throw e;
        }
        if (owner !== station || id !== generation) return;
    }
    return change('advance', { previous: false, ended }, owner);
}

function stationCard(p) {
    const m = p.manifest;
    const play = button(
        m.station,
        null,
        'station-play',
        () => {
            if (startingStation?.source === m.id) {
                startingStation = null;
                return drawStations();
            }
            if (station?.source === m.id) return toggle();
            return startStation(p);
        },
        true,
    );
    if (p.mix) play.classList.add('mix-play');
    play.append(el('span', 'station-icon'), meta(m.station, m.name));
    const waves = el('div', 'station-art');
    waves.setAttribute('aria-hidden', 'true');
    for (let i = 0; i < 36; i++) {
        const bar = el('i');
        bar.style.setProperty(
            '--level',
            12 +
                76 * Math.pow(Math.sin((i * Math.PI * 3) / 35), 2) * (0.62 + 0.38 * Math.cos(i * 0.38)) +
                '%',
        );
        bar.style.setProperty('--delay', -i * 0.085 + 's');
        waves.append(bar);
    }
    const card = el('div', 'station', waves, play);
    if (active(p) && m.fields.some((f) => f.tuning))
        card.append(
            circle(
                tr('station.adjust', { name: m.station }),
                'tune',
                () => configure(p, true),
                'station-tune',
            ),
        );
    card.dataset.station = m.id;
    return card;
}

function drawStations() {
    for (const card of $$('.station[data-station]')) {
        const p = source(card.dataset.station);
        if (!p) continue;
        const tuning = p.manifest.fields.find((f) => f.tuning);
        const selected = station?.source === p.manifest.id;
        const pending = startingStation?.source === p.manifest.id || (selected && loading);
        const running = selected && playing;
        const label = pending
            ? tr('player.cancel')
            : !active(p)
              ? tr('station.connect')
              : running
                ? tr('player.pause')
                : tr('player.play');
        card.classList.toggle('running', running);
        card.classList.toggle('pending', pending);
        const play = $('.station-play', card);
        play.title = tr('station.control', { action: label, name: p.manifest.station });
        play.setAttribute('aria-label', play.title);
        $('.station-icon', card).replaceChildren(glyph(pending ? 'close' : running ? 'pause' : 'play'));
        $('.meta small', card).textContent = pending
            ? tr('common.loading')
            : !active(p)
              ? tr('station.prompt', { name: p.manifest.name })
              : p.mix
                ? tuning?.labels?.[p.values[tuning.key] || tuning.choices[0]] || p.manifest.name
                : p.manifest.name;
    }
}
