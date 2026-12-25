'use strict';

const motionPreference = matchMedia('(prefers-reduced-motion: reduce)');
let effect, permissionResult;
const motionOff = () => options().reduced_motion || motionPreference.matches;

function colorChoice() {
    return choiceField(
        tr('theme.effect'),
        [
            ['static', tr('theme.static'), 'palette'],
            ['flow', tr('theme.flow'), 'wave'],
            [
                'beat',
                tr('theme.beat'),
                'stats',
                android && !android.canAnalyze() ? tr('theme.permission') : null,
            ],
        ],
        options().color_effect || 'static',
        async (color_effect) => {
            if (color_effect === 'beat' && android && !android.canAnalyze()) {
                const allowed = await new Promise((resolve) => {
                    permissionResult = resolve;
                    android.requestAnalysis();
                });
                if (!allowed) throw new Error(tr('theme.denied'));
            }
            await saveOptions({ color_effect });
        },
        'wave',
        'color-choice',
    );
}

window.analysisPermission = (allowed) => {
    permissionResult?.(allowed);
    permissionResult = null;
};

function colorHint() {
    if (motionOff()) return tr('theme.suspended');
    const mode = options().color_effect;
    if (mode === 'beat' && android && !android.canAnalyze()) return tr('theme.denied');
    if (mode === 'beat') return tr(effect?.failed ? 'theme.unavailable' : 'theme.beatHint');
    return tr(mode === 'flow' ? 'theme.flowHint' : 'theme.staticHint');
}

function accentHue(hex) {
    const [r, g, b] = (/^#[a-f0-9]{6}$/i.test(hex) ? hex : '#6247d6')
        .slice(1)
        .match(/../g)
        .map((pair) => parseInt(pair, 16));
    const max = Math.max(r, g, b);
    const range = max - Math.min(r, g, b);
    if (!range) return 283;
    const hue = max === r ? (g - b) / range : max === g ? 2 + (b - r) / range : 4 + (r - g) / range;
    return (hue * 60 + 33 + 360) % 360;
}

function tint(hue) {
    const root = document.documentElement;
    const dark = root.classList.contains('dark');
    const angle = Math.round(hue) % 360;
    if (effect.angle === angle) return;
    effect.angle = angle;
    root.style.setProperty('--accent', 'oklch(' + (dark ? '82% 0.105 ' : '44% 0.15 ') + angle + ')');
    root.style.setProperty('--tone', 'oklch(' + (dark ? '32% 0.072 ' : '91% 0.05 ') + angle + ')');
    root.style.setProperty('--on', dark ? '#15121d' : '#fff');
}

function bassSample(level, now) {
    const e = effect;
    if (!e || e.mode !== 'beat' || e.failed) return;
    const onset = level > Math.max(0.012, e.average * 1.35) && level > e.previous * 1.12;
    e.average += 0.12 * (level - e.average);
    e.previous = level;
    if (onset && now - e.last > 245) {
        e.last = now;
        e.hue = (e.hue + 19) % 360;
        e.pulse = 23;
    }
    tint(e.hue + e.pulse);
    e.pulse *= 0.76;
}

function unavailable(e) {
    if (effect !== e || e.failed) return;
    e.failed = true;
    clearTimeout(e.timer);
    if ($('.color-hint')) $('.color-hint').textContent = colorHint();
    else toast(tr('theme.unavailable'));
}

window.androidBass = (id, level) => {
    if (!effect || effect.mode !== 'beat' || effect.id !== id) return;
    if (level < 0) unavailable(effect);
    else bassSample(level, Date.now());
};

async function desktopBeat(e) {
    try {
        const graph = await desktopAudio();
        if (effect !== e) return;
        if (!graph.analyzer) {
            graph.analyzer = graph.context.createAnalyser();
            graph.analyzer.fftSize = 2048;
            graph.analyzer.smoothingTimeConstant = 0.18;
        }
        const { context, analyzer } = graph;
        graph.source.connect(analyzer);
        e.connected = true;
        const bins = new Float32Array(analyzer.frequencyBinCount);
        const end = Math.ceil((210 * analyzer.fftSize) / context.sampleRate);
        function sample() {
            if (effect !== e) return;
            analyzer.getFloatFrequencyData(bins);
            let power = 0;
            for (let i = 1; i < end; i++) power += 10 ** (bins[i] / 10);
            bassSample(Math.sqrt(power), Date.now());
            e.timer = setTimeout(sample, 50);
        }
        sample();
    } catch {
        unavailable(e);
    }
}

function syncColors() {
    if (!library) return;
    const requested = options().color_effect;
    const mode =
        motionOff() || document.hidden
            ? 'static'
            : requested === 'flow'
              ? 'flow'
              : requested === 'beat' && playing
                ? 'beat'
                : 'static';
    const id = mode === 'beat' ? generation : 0;
    const root = document.documentElement;
    const own = JSON.stringify(pluginColors());
    const key = [mode, id, library.accent, root.classList.contains('dark'), own].join('/');
    if (effect?.key !== key) {
        if (effect) {
            clearTimeout(effect.timer);
            if (effect.mode === 'beat') {
                if (android) android.analyze(false);
                else if (effect.connected) audioGraph.source.disconnect(audioGraph.analyzer);
            }
        }
        const e = (effect = {
            mode,
            id,
            key,
            hue: accentHue(library.accent || pluginColors().accent),
            average: 0,
            previous: 0,
            last: 0,
            pulse: 0,
        });
        staticAccent();
        if (mode === 'flow') {
            const start = Date.now();
            function flow() {
                if (effect !== e) return;
                tint(e.hue + (Date.now() - start) / 200);
                e.timer = setTimeout(flow, 200);
            }
            flow();
        } else if (mode === 'beat') {
            if (android) android.analyze(true);
            else desktopBeat(e);
        }
    }
    const label = $('.color-hint');
    if (label) label.textContent = colorHint();
}
motionPreference.addEventListener?.('change', syncColors);
document.addEventListener('visibilitychange', syncColors);
