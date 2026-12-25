'use strict';

const paths = {
    wave: 'M2 9q5-7 10 0t10 0M2 15q5-7 10 0t10 0',
    down: 'M6 9l6 6 6-6',
    globe: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM3 12h18M12 3c-5 5-5 13 0 18M12 3c5 5 5 13 0 18',
    history: 'M3 5v6h6M3 11a9 9 0 1 1 2 7M12 7v5l3 2',
    artists: 'M16 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0ZM4 21a8 6 0 0 1 16 0Z',
    stats: 'M4 10v4m4-8v12m4-15v18m4-14v10m4-7v4',
    moon: 'M20.8 14.5A9 9 0 0 1 9.5 3.2a9 9 0 1 0 11.3 11.3ZM17 3v6m-3-3h6',
    palette: 'M12 3a9 9 0 1 0 0 18c4 0-1-6 3-6h2c7 0 4-12-5-12ZM7 11h.2M10 7h.2M15 8h.2',
    privacy: 'M12 2l8 3v6q0 7-8 11-8-4-8-11V5Zm-4 9 3 3 5-6',
    library: 'M4 4v16M9 4v16M14 4l5 16',
    settings:
        'M10 3h4l.6 2.4 2 .9 2.4-1 2 3.5-2 1.7v3l2 1.7-2 3.5-2.4-1-2 .9L14 21h-4l-.6-2.4-2-.9-2.4 1-2-3.5 2-1.7v-3L3 8.8l2-3.5 2.4 1 2-.9ZM15.5 12a3.5 3.5 0 1 0-7 0 3.5 3.5 0 1 0 7 0',
    search: 'M18 10.5a7.5 7.5 0 1 0-15 0 7.5 7.5 0 1 0 15 0Zm-2 5.5 5 5',
    air: 'M9 9a4 4 0 0 0 0 6m6-6a4 4 0 0 1 0 6M6 6a8 8 0 0 0 0 12M18 6a8 8 0 0 1 0 12M12 12h.01',
    tune: 'M3 7h3m5 0h10M3 17h10m5 0h3M11 7a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0Zm7 10a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0Z',
    plus: 'M12 4v16M4 12h16',
    close: 'M5 5l14 14M19 5 5 19',
    back: 'M20 12H4m7-7-7 7 7 7',
    upload: 'M4 16v4h16v-4M12 15V3m-6 6 6-6 6 6',
    more: 'M5 12h.01M12 12h.01M19 12h.01',
    right: 'M9 5l7 7-7 7',
    play: 'M7 4.5q0-1.6 1.6-.7l12 7.4q1.2.8 0 1.6l-12 7.4Q7 21 7 19.5Z',
    pause: 'M6 4h4v16H6zM14 4h4v16h-4z',
    next: 'M4 4.5 16 12 4 19.5zM17 5h3v14h-3z',
    previous: 'M20 4.5 8 12l12 7.5zM4 5h3v14H4z',
    favorite: 'M12 20.5 4 13C-3 5.5 7-1 12 6.2 17-1 27 5.5 20 13Z',
    music: 'M9 17V6l11-3v12M9 17a3.3 3.3 0 1 1-6.6 0A3.3 3.3 0 1 1 9 17Zm11-2a3.3 3.3 0 1 1-6.6 0 3.3 3.3 0 1 1 6.6 0Z',
    queue: 'M3 5h17M3 12h10M3 19h8m6-7 5 3.5-5 3.5Z',
    grid: 'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
    list: 'M4 5h.01M4 12h.01M4 19h.01M9 5h12M9 12h12M9 19h12',
    lyrics: 'M4 4h16v13H9l-5 4ZM8 9h8m-8 4h5',
    repeat: 'M4 10V7q0-1 2-1h14l-3-3m3 3-3 3M20 14v3q0 1-2 1H4l3 3m-3-3 3-3',
    shuffle: 'M3 6h2c6 0 8 12 14 12h2l-3-3m3 3-3 3m-4-12c1-2 3-3 5-3h2l-3-3m3 3-3 3M3 18h2q2 0 5-4',
    plugin: 'M4 4h6a2.5 2.5 0 1 1 5 0h5v6a2.5 2.5 0 1 1 0 5v5h-6a2.5 2.5 0 1 0-5 0H4v-5a2.5 2.5 0 1 0 0-5Z',
    check: 'M4 12l5 5L20 6',
    volume: 'M3 9h4l5-5v16l-5-5H3zM16 8a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14',
    muted: 'M3 9h4l5-5v16l-5-5H3zM16 9l6 6m0-6-6 6',
    snow: 'M12 1v22M9 4l3 3 3-3M9 20l3-3 3 3M2.5 6.5l19 11M3.5 11l4-1-1-4M20.5 13l-4 1 1 4M2.5 17.5l19-11M3.5 13l4 1-1 4M20.5 11l-4-1 1-4',
    trash: 'M3 6h18M6 6l1 15h10l1-15M9 6V3h6v3m-5 4v7m4-7v7',
    edit: 'M4 20h4L19 9l-4-4L4 16Zm9-13 4 4',
    image: 'M4 4h16v16H4ZM4 16l5-5 4 4 3-3 4 4M15 9h.01',
    paste: 'M9 3h6v3H9ZM7 4.5H5V21h14V4.5h-2',
    up: 'M12 19V5m-6 6 6-6 6 6',
    lower: 'M12 5v14m-6-6 6 6 6-6',
    undo: 'M9 4 4 9l5 5M4 9h10a5.5 5.5 0 0 1 0 11h-3',
};
function icon(name, filled = false) {
    const solid = filled || ['play', 'pause', 'next', 'previous'].includes(name);
    return (
        '<svg viewBox="0 0 24 24" aria-hidden="true" fill="' +
        (solid ? 'currentColor' : 'none') +
        '" stroke="currentColor" stroke-width="' +
        (name === 'more' ? 3.4 : solid ? 0.6 : 1.95) +
        '" stroke-linecap="round" stroke-linejoin="round"><path d="' +
        paths[name] +
        '"/></svg>'
    );
}
