'use strict';

const catalogs = {};
let locale = 'en';
let plurals = new Intl.PluralRules(locale);
const hostMessages = new Map();

function tr(key, args = {}) {
    const template = catalogs[locale]?.[key] || catalogs.en?.[key] || key;
    return template.replace(/\{(\w+)\}/g, (token, name) => args[name] ?? token);
}

function plural(key, n) {
    const form = key + '.' + plurals.select(n);
    return tr(catalogs[locale]?.[form] ? form : key + '.other', { n });
}

function hostText(text) {
    const key = hostMessages.get(text);
    return key ? tr(key) : text;
}

function localizePlugin(p) {
    const m = p.manifest;
    const dict = { ...p.locales?.en, ...p.locales?.[locale] };
    p.baseName = m.name;
    for (const key of ['name', 'description', 'section', 'screen', 'action', 'station']) {
        if (m[key] && dict[key]) m[key] = dict[key];
    }
    for (const item of m.panels || []) {
        for (const key of ['label', 'description'])
            item[key] = dict['panel.' + item.id + '.' + key] || item[key];
    }
    for (const f of m.fields) {
        f.label = dict['field.' + f.key] || f.label;
        f.hint = dict['hint.' + f.key];
        f.hints = Object.fromEntries(f.choices.map((value) => [value, dict['hint.' + f.key + '.' + value]]));
        f.labels = Object.fromEntries(
            f.choices.map((value) => [value, dict['choice.' + f.key + '.' + value] || value]),
        );
    }
    return p;
}

function applyLanguage() {
    const requested = options().language;
    const system = (window.navigator?.language || 'en').split('-')[0].toLowerCase();
    const code = requested && requested !== 'system' ? requested : system;
    locale = Object.hasOwn(catalogs, code) ? code : 'en';
    plurals = new Intl.PluralRules(locale);
    document.documentElement.lang = locale;
    $('nav').setAttribute('aria-label', tr('nav.main'));
    $('footer').setAttribute('aria-label', tr('settings.playback'));
    android?.language?.(locale);
    window.ipc?.postMessage(
        JSON.stringify([
            tr('tray.show'),
            tr('player.previous'),
            tr('tray.playPause'),
            tr('player.next'),
            tr('tray.quit'),
        ]),
    );
    data.plugins.forEach(localizePlugin);
}

function languageChoice() {
    return choiceField(
        tr('language.title'),
        [
            ['system', tr('language.system'), 'settings'],
            ['ru', 'Русский', 'globe'],
            ['en', 'English', 'globe'],
        ],
        options().language || 'system',
        async (language) => {
            await saveOptions({ language });
            await refresh();
            $('.language-choice')?.focus();
        },
        'globe',
        'language-choice',
    );
}

async function startClient() {
    catalogs.en = await api('en.json');
    catalogs.ru = await api('ru.json').catch(() => ({}));
    for (const [key, label] of Object.entries(catalogs.en)) {
        if (key.startsWith('error.') || key.startsWith('status.') || key === 'login.expired')
            hostMessages.set(label, key);
    }
    await refresh();
}
