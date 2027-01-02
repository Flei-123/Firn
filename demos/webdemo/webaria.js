// SPDX-License-Identifier: MPL-2.0
// demos/webdemo/webaria.js -- the DOM mirror of a canvas program for screen readers.
// The module sends what changed in its a11y tree (lib/fui/aria); this file keeps invisible
// elements in step and hands actions back. Loaded by firn.js only for programs that offer it.
//
// A page cannot detect a screen reader, so the mirror is built on request: a hidden first
// button (as Flutter Web does), `?a11y=1`, or a choice remembered from an earlier visit.
// Application text only ever goes in as textContent or an attribute value, never as HTML.
'use strict';

window.firnWebAria = (host) => {
    const { exports: x, canvas, field: ta, str, give, ev, onKey, loader } = host;
    const STORE_KEY = 'fui.a11y';
    const KIND_NODE = '0', KIND_ROW = '1', KIND_HEAD = '4';
    const CLICK = 1, FOCUS = 2, SET = 3;
    const CHECKABLE = new Set(['checkbox', 'radio', 'switch', 'menuitemcheckbox', 'menuitemradio']);
    const SELECTABLE = new Set(['tab', 'treeitem', 'row', 'cell']);
    const CURRENT = new Set(['listitem', 'menuitem']);
    // a11y role names that are no ARIA role, or none worth announcing
    const ROLE_OF = { text: '', generic: '', none: '', image: 'img', terminal: 'log' };
    const elements = new Map(); // id -> element
    let root = null, polite = null, assertive = null, button = null;
    let wanted = null; // the element the program has the keyboard on
    let moving = false; // our own focus() calls must not come back as actions

    const offScreen = { position: 'fixed', width: '1px', height: '1px', overflow: 'hidden', clipPath: 'inset(50%)', whiteSpace: 'nowrap' };

    const act = (el, action, text) => {
        const [kind, node, row, col] = el.dataset.id.split('.').map(Number);
        const value = text === undefined ? [0, 0] : give(text);
        ev(x.firn_web_aria_act(action, kind, node, row, col, ...value));
    };
    const owner = (target) => target && target.closest ? target.closest('[data-id]') : null;

    const tagOf = (r) => {
        if (r.role === 'slider') return 'input';
        if (r.role !== 'textbox') return 'div';
        return !r.secret && (r.value.includes('\n')) ? 'textarea' : 'input';
    };

    const create = (r) => {
        const el = document.createElement(tagOf(r));
        el.dataset.id = r.id;
        // the mouse belongs to the canvas; a reader's click arrives anyway
        Object.assign(el.style, { position: 'fixed', margin: 0, border: 0, padding: 0, pointerEvents: 'none', overflow: 'hidden' });
        return el;
    };

    // The element of a record; a changed tag (a text field that got a second line) is replaced in place.
    const elementFor = (r) => {
        let el = elements.get(r.id);
        if (el && el.localName === tagOf(r)) return el;
        const fresh = create(r);
        if (el) {
            fresh.append(...el.childNodes);
            el.replaceWith(fresh);
        }
        elements.set(r.id, fresh);
        return fresh;
    };

    const attr = (el, name, value) => {
        if (value === null || value === '') el.removeAttribute(name);
        else if (el.getAttribute(name) !== String(value)) el.setAttribute(name, value);
    };

    const states = (el, r, role) => {
        const has = (f) => r.flags.includes(f);
        attr(el, 'aria-checked', CHECKABLE.has(role) ? (has('m') ? 'mixed' : String(has('c'))) : null);
        attr(el, 'aria-pressed', has('p') ? 'true' : null);
        attr(el, 'aria-expanded', has('e') ? 'true' : has('l') ? 'false' : null);
        attr(el, 'aria-disabled', has('d') ? 'true' : null);
        attr(el, 'aria-readonly', has('r') ? 'true' : null);
        attr(el, 'aria-selected', SELECTABLE.has(role) ? String(has('s')) : null);
        attr(el, 'aria-current', CURRENT.has(role) && has('s') ? 'true' : null);
        attr(el, 'aria-modal', role === 'dialog' || role === 'alertdialog' ? 'true' : null);
        // list rows take a reader's focus too, so that it can walk past the ones that show
        const row = r.id.split('.')[0] === KIND_ROW;
        attr(el, 'tabindex', has('f') ? '0' : has('q') || row ? '-1' : null);
    };

    const positions = (el, r, role, parent) => {
        const inTable = role === 'row' && parent && parent.getAttribute('role') === 'table';
        const kind = r.id.split('.')[0];
        attr(el, 'aria-level', r.level > 0 ? r.level : null);
        attr(el, 'aria-posinset', r.pos > 0 && !inTable ? r.pos : null);
        attr(el, 'aria-setsize', r.size > 0 && !inTable ? r.size : null);
        // the header row is row 1, so data row N (from 1) is row N + 1
        attr(el, 'aria-rowindex', inTable && kind === KIND_ROW ? r.pos + 1 : null);
        if (inTable && kind === KIND_ROW) attr(parent, 'aria-rowcount', r.size + 1);
    };

    const control = (el, r, role) => {
        if (role === 'textbox') {
            const type = r.secret ? 'password' : 'text';
            if (el.localName === 'input' && el.type !== type) el.type = type;
            // a secret never reaches the DOM: the module sends none, and nothing typed stays
            const value = r.secret ? '' : r.value;
            if (el.value !== value) el.value = value;
            el.readOnly = r.flags.includes('r');
            // typed into directly: the browser edits it and `input` hands the text over
            if (r.secret || el.readOnly) delete el.dataset.edits;
            else el.dataset.edits = '1';
        } else if (role === 'slider') {
            el.type = 'range';
            Object.assign(el, { min: r.min, max: r.max, step: 'any' });
            if (el.value !== r.now) el.value = r.now;
            attr(el, 'aria-valuetext', r.value);
        } else if (role === 'progressbar') {
            attr(el, 'aria-valuemin', r.min);
            attr(el, 'aria-valuemax', r.max);
            attr(el, 'aria-valuenow', r.now);
            attr(el, 'aria-valuetext', r.value);
        }
    };

    // Plain text is the element's content, everything else carries its name as a label.
    const name = (el, r, role) => {
        const plain = role === '' && el.localName === 'div' && el.childElementCount === 0;
        if (plain) {
            if (el.textContent !== r.name) el.textContent = r.name;
        } else if (el.firstChild && el.firstChild.nodeType === Node.TEXT_NODE) {
            el.firstChild.remove();
        }
        attr(el, 'aria-label', plain ? null : r.name);
        attr(el, 'aria-description', r.desc);
    };

    const place = (el, parent, before) => {
        const next = before ? before.nextSibling : parent.firstChild;
        if (el !== next && (el.parentNode !== parent || el.previousSibling !== before)) parent.insertBefore(el, next);
    };

    const update = (r) => {
        const el = elementFor(r);
        const parent = elements.get(r.parent) || root;
        place(el, parent, elements.get(r.prev) || null);
        const kind = r.id.split('.')[0];
        const role = kind === KIND_HEAD ? 'columnheader' : r.role in ROLE_OF ? ROLE_OF[r.role] : r.role;
        attr(el, 'role', role);
        states(el, r, role);
        positions(el, r, role, parent);
        control(el, r, role);
        name(el, r, role);
        const s = devicePixelRatio || 1;
        Object.assign(el.style, { left: r.x / s + 'px', top: r.y / s + 'px', width: r.w / s + 'px', height: r.h / s + 'px' });
        if (r.flags.includes('f')) wanted = el;
        else if (wanted === el) wanted = null;
    };

    const remove = (id) => {
        const el = elements.get(id);
        if (!el) return;
        if (wanted === el) wanted = null;
        elements.delete(id);
        el.remove();
    };

    const say = (mode, text) => {
        const region = mode === 'a' ? assertive : polite;
        // the same words twice must be two changes of the region
        region.textContent = region.textContent === text ? text + '\u00a0' : text;
    };

    const record = (fields) => {
        if (fields[0] === '-') return remove(fields[1]);
        if (fields[0] === '!') return say(fields[1], fields[2]);
        const [, id, parent, prev, role, flags, label, desc, value, now, min, max, level, pos, size, px, py, w, h] = fields;
        update({ id, parent, prev, role, flags, name: label, desc, value, now, min, max, level: +level, pos: +pos, size: +size, x: +px, y: +py, w: +w, h: +h, secret: flags.includes('x') });
    };

    const quietFocus = (el) => {
        moving = true;
        el.focus({ preventScroll: true });
        moving = false;
    };

    // A password is typed into the program's hidden field (firn.js), so that it never stands in the
    // page: while that has the focus it stands for the mirrored one, and only one is in the tree.
    let standIn = null;
    const shareField = () => {
        const typing = document.activeElement === ta;
        const next = typing && wanted && wanted.type === 'password' ? wanted : null;
        if (standIn && standIn !== next) standIn.removeAttribute('aria-hidden');
        standIn = next;
        if (next) next.setAttribute('aria-hidden', 'true');
        attr(ta, 'aria-label', next ? next.getAttribute('aria-label') : null);
        attr(ta, 'aria-hidden', next ? null : 'true');
        attr(ta, 'tabindex', next ? null : '-1');
    };

    // DOM focus follows the program's focus, but only while it is on this page's surface.
    const followFocus = () => {
        const at = document.activeElement;
        const ours = at === document.body || at === canvas || root.contains(at) || (at === ta && wanted && wanted.dataset.edits);
        // a reader standing inside the focused element (a row of the focused list) stays there
        if (wanted && ours && !wanted.contains(at)) quietFocus(wanted);
        shareField();
    };

    const pull = () => {
        const p = x.firn_web_aria_pull();
        const n = x.firn_web_aria_len();
        if (n) for (const line of str(p, n).split('\x1e')) if (line) record(line.split('\x1f'));
        followFocus();
    };

    const region = (politeness) => {
        const el = document.createElement('div');
        el.setAttribute('aria-live', politeness);
        el.setAttribute('aria-atomic', 'true');
        Object.assign(el.style, offScreen);
        document.body.appendChild(el);
        return el;
    };

    const listen = () => {
        root.addEventListener('click', (e) => {
            const el = owner(e.target);
            if (el && el.getAttribute('role') !== 'textbox' && el.getAttribute('role') !== 'slider') act(el, CLICK);
        });
        root.addEventListener('focusin', (e) => {
            const el = owner(e.target);
            if (el && !moving && el !== wanted) act(el, FOCUS);
        });
        root.addEventListener('input', (e) => {
            const el = owner(e.target);
            if (!el) return;
            const typed = el.value;
            if (el.type === 'password') el.value = '';
            act(el, SET, typed);
        });
        root.addEventListener('keydown', onKey(true));
        root.addEventListener('keyup', onKey(false));
        ta.addEventListener('focus', shareField);
        ta.addEventListener('blur', shareField);
    };

    const enable = () => {
        if (root) return;
        if (button) button.remove();
        try { localStorage.setItem(STORE_KEY, '1'); } catch (e) { /* private mode */ }
        root = document.createElement('div');
        root.id = 'firn-a11y';
        root.style.opacity = '0'; // also hides what a native control draws; readers still see it
        document.body.insertBefore(root, document.body.firstChild);
        polite = region('polite');
        assertive = region('assertive');
        listen();
        x.firn_web_aria_on();
        loader.active = pull;
        loader.field = () => (wanted && wanted.dataset.edits ? wanted : null);
        ev(0);
    };

    const remembered = () => {
        try { return localStorage.getItem(STORE_KEY) === '1'; } catch (e) { return false; }
    };

    if (new URLSearchParams(location.search).get('a11y') === '1' || remembered()) {
        enable();
        return;
    }
    button = document.createElement('button');
    button.textContent = 'Enable screen reader support';
    Object.assign(button.style, offScreen);
    button.addEventListener('click', enable);
    document.body.insertBefore(button, document.body.firstChild);
};
