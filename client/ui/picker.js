'use strict';

const picker = document.querySelector('#picker');
let pickerOwner;
function closePicker() {
    if (!picker.open) return;
    const owner = pickerOwner;
    pickerOwner = null;
    picker.close();
    picker.replaceChildren();
    owner.setAttribute('aria-expanded', 'false');
    owner.focus({ preventScroll: true });
}

function positionPicker() {
    if (!picker.open) return;
    if (!pickerOwner.isConnected) return closePicker();
    if (matchMedia('(max-width:740px)').matches) {
        picker.removeAttribute('style');
        return;
    }
    const rect = pickerOwner.getBoundingClientRect();
    const width = Math.min(Math.max(rect.width, 280), 440, window.innerWidth - 24);
    picker.style.width = width + 'px';
    const below = window.innerHeight - rect.bottom - 20;
    const above = rect.top - 20;
    const up = below < Math.min(picker.scrollHeight, 360) && above > below;
    picker.style.maxHeight = Math.max(up ? above : below, 120) + 'px';
    picker.style.left = Math.max(12, Math.min(rect.left, window.innerWidth - width - 12)) + 'px';
    picker.style.top = Math.max(12, up ? rect.top - picker.offsetHeight - 8 : rect.bottom + 8) + 'px';
    picker.style.transformOrigin = up ? 'bottom' : 'top';
}

function choiceField(label, items, current, onChange, iconName, extra = '') {
    const field = button(label, null, 'choice-field ' + extra, open, true);
    const value = el('b');
    field.setAttribute('aria-haspopup', 'listbox');
    field.setAttribute('aria-expanded', 'false');
    field.append(
        ...[
            iconName ? el('span', 'choice-symbol', glyph(iconName)) : null,
            el('span', 'choice-copy', el('small', '', label), value),
            el('span', 'choice-chevron', glyph('down')),
        ].filter(Boolean),
    );
    function set(item) {
        field.value = item[0];
        value.textContent = item[1];
        field.setAttribute('aria-label', label + ' · ' + item[1]);
    }
    set(items.find(([id]) => id === current) || items[0]);
    async function choose(item) {
        closePicker();
        if (field.value === item[0]) return;
        if (!onChange) return set(item);
        field.disabled = true;
        try {
            await onChange(item[0]);
            set(item);
        } finally {
            field.disabled = false;
            if (field.isConnected) field.focus({ preventScroll: true });
        }
    }
    function open() {
        if (picker.open || !field.isConnected) return;
        pickerOwner = field;
        const title = el('h2', '', label);
        title.id = 'picker-title';
        const list = el('div', 'choice-list');
        list.setAttribute('role', 'listbox');
        list.setAttribute('aria-labelledby', title.id);
        const entries = items.map((item) => {
            const [id, name, symbol, detail] = item;
            const selected = id === field.value;
            const entry = button(name, null, 'choice-option', () => choose(item), true);
            entry.setAttribute('role', 'option');
            entry.setAttribute('aria-selected', String(selected));
            entry.tabIndex = selected ? 0 : -1;
            if (symbol) entry.append(glyph(symbol));
            if (detail) entry.setAttribute('aria-description', detail);
            entry.append(
                el('span', 'choice-name', name, detail ? el('small', '', detail) : null),
                el('span', 'choice-mark', glyph('check')),
            );
            list.append(entry);
            return entry;
        });
        let typed = '',
            last = 0;
        list.onkeydown = (e) => {
            const i = entries.indexOf(e.target);
            const n = entries.length;
            let next = { ArrowDown: (i + 1) % n, ArrowUp: (i + n - 1) % n, Home: 0, End: n - 1 }[e.key];
            if (e.key.length === 1 && e.key !== ' ' && !e.altKey && !e.ctrlKey && !e.metaKey) {
                const now = Date.now();
                typed = (now - last > 700 ? '' : typed) + e.key.toLocaleLowerCase(locale);
                last = now;
                next = items.findIndex((item) => item[1].toLocaleLowerCase(locale).startsWith(typed));
            }
            if (!entries[next]) return;
            e.preventDefault();
            entries.forEach((entry, k) => (entry.tabIndex = k === next ? 0 : -1));
            entries[next].focus();
        };
        picker.replaceChildren(
            el('div', 'choice-grip'),
            el('header', '', title, circle(tr('common.close'), 'close', closePicker)),
            list,
        );
        field.setAttribute('aria-expanded', 'true');
        picker.showModal();
        positionPicker();
        entries.find((e) => e.tabIndex === 0)?.focus();
    }
    field.onkeydown = (e) => {
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
            e.preventDefault();
            open();
        }
    };
    return field;
}

picker.addEventListener('cancel', (e) => {
    e.preventDefault();
    closePicker();
});
picker.addEventListener('click', (e) => {
    if (e.target !== picker) return;
    const r = picker.getBoundingClientRect();
    if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) closePicker();
});
window.addEventListener('resize', positionPicker);
