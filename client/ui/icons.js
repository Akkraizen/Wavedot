'use strict';

const paths = {
    library: 'M4 4v16M9 4v16M14 4l5 16',
    settings:
        'M10 3h4l.6 2.4 2 .9 2.4-1 2 3.5-2 1.7v3l2 1.7-2 3.5-2.4-1-2 .9L14 21h-4l-.6-2.4-2-.9-2.4 1-2-3.5 2-1.7v-3L3 8.8l2-3.5 2.4 1 2-.9ZM15.5 12a3.5 3.5 0 1 0-7 0 3.5 3.5 0 1 0 7 0',
    search: 'M18 10.5a7.5 7.5 0 1 0-15 0 7.5 7.5 0 1 0 15 0Zm-2 5.5 5 5',
    air: 'M9 9a4 4 0 0 0 0 6m6-6a4 4 0 0 1 0 6M6 6a8 8 0 0 0 0 12M18 6a8 8 0 0 1 0 12M12 12h.01',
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
    lyrics: 'M4 4h16v13H9l-5 4ZM8 9h8m-8 4h5',
    repeat: 'M4 10V7q0-1 2-1h14l-3-3m3 3-3 3M20 14v3q0 1-2 1H4l3 3m-3-3 3-3',
    shuffle: 'M3 6h2c6 0 8 12 14 12h2l-3-3m3 3-3 3m-4-12c1-2 3-3 5-3h2l-3-3m3 3-3 3M3 18h2q2 0 5-4',
    plugin: 'M4 4h6a2.5 2.5 0 1 1 5 0h5v6a2.5 2.5 0 1 1 0 5v5h-6a2.5 2.5 0 1 0-5 0H4v-5a2.5 2.5 0 1 0 0-5Z',
    check: 'M4 12l5 5L20 6',
    volume: 'M3 9h4l5-5v16l-5-5H3zM16 8a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14',
    trash: 'M3 6h18M6 6l1 15h10l1-15M9 6V3h6v3m-5 4v7m4-7v7',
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
