// Reads the page for the chat in Site Scripts' boxes (`script_page.rs`;
// channel C27). Constant code, run as a function body in the page's client
// world, main frame, only when the user asks in a box; nothing is changed.
// Returns {"h": HTML, "c": whether it was cut} as JSON.
//
// The HTML is the document as it is now (open shadow roots included), less
// what says nothing about its markup or isn't the model's business: script
// and style code, drawings inside SVGs, what is in form fields and editors,
// queries of addresses, tokens and other long values. "…" marks a value
// that was shortened.
const MAX = 1000000; // characters (UTF-16 units)
const LONG = 200;
const DEEP = 1000;
const SKIP = new Set(['head', 'script', 'style', 'noscript', 'template', 'link', 'meta', 'base']);
const VOID = new Set(['area', 'br', 'col', 'embed', 'hr', 'img', 'input', 'source', 'track', 'wbr']);
const DROP = new Set(['nonce', 'integrity', 'srcset', 'imagesrcset', 'sizes', 'srcdoc', 'crossorigin', 'referrerpolicy', 'ping']);
const NAMES = new Set(['class', 'id', 'name', 'for', 'role', 'style']);
const BUTTONS = new Set(['submit', 'button', 'reset', 'radio', 'checkbox']);
const ADDRESS = /^(href|src|action|formaction|poster|cite|background|xlink:href|data-(src|href|url|link|action).*)$/;
const SECRET = /token|nonce|secret|csrf|xsrf|passw|session|signature|api-?key|auth(?!or)/;

// The DOM's own getters: a form's fields can hide its properties
// (<input name="attributes">).
const getter = (type, key) => {
  const get = Object.getOwnPropertyDescriptor(type.prototype, key).get;
  return (node) => get.call(node);
};
const typeOf = getter(Node, 'nodeType');
const firstOf = getter(Node, 'firstChild');
const nextOf = getter(Node, 'nextSibling');
const textOf = getter(CharacterData, 'data');
const nameOf = getter(Element, 'localName');
const idOf = getter(Element, 'id');
const attributesOf = getter(Element, 'attributes');
const shadowOf = getter(Element, 'shadowRoot');
const editable = getter(HTMLElement, 'isContentEditable');
const has = (el, name) => Element.prototype.hasAttribute.call(el, name);

const out = [];
let left = MAX;
let cut = false;
const put = (s) => {
  if (cut) return;
  if (s.length > left) { s = s.slice(0, left); cut = true; }
  out.push(s);
  left -= s.length;
};

const value = (name, v) => {
  if (SECRET.test(name)) return '…';
  v = v.replace(/\s+/g, ' ').trim();
  if (/^data:/i.test(v)) return 'data:…';
  if (NAMES.has(name)) return v.length > 3 * LONG ? v.slice(0, 3 * LONG) + '…' : v;
  // An address keeps its path: queries carry sessions and tracking.
  if (ADDRESS.test(name) || /^(https?:|\/|\.\.?\/)/i.test(v)) v = v.replace(/\?[^#]*/, '?…');
  v = v.replace(/[\w+/=-]{40,}/g, (s) => (/\d/.test(s) && !s.includes('/') ? '…' : s));
  return v.length > LONG ? v.slice(0, LONG) + '…' : v;
};

const attributes = (el, tag) => {
  let s = '';
  const list = attributesOf(el);
  let type = '';
  for (const a of list) if (a.name === 'type') type = a.value.toLowerCase();
  for (const a of list) {
    const name = a.name.toLowerCase();
    if (DROP.has(name) || name.startsWith('on') || name.startsWith('data-snorkle')) continue;
    if (tag === 'svg' && !NAMES.has(name) && !/^(aria|data)-/.test(name)) continue;
    if (tag === 'input' && name === 'value' && !BUTTONS.has(type)) continue;
    // View modes put classes of their own on the root.
    const own = tag === 'html' && name === 'class';
    const v = value(name, own ? a.value.replace(/(^|\s)snorkle-[\w-]+/g, '') : a.value);
    if (own && !v) continue;
    s += v ? ` ${name}="${v.replace(/"/g, '&quot;')}"` : ' ' + name;
  }
  return s;
};

const children = (node, depth, pre) => {
  for (let n = firstOf(node); n && !cut; n = nextOf(n)) {
    const type = typeOf(n);
    if (type === 1) element(n, depth, pre);
    else if (type === 3) text(textOf(n), pre);
  }
};
const text = (t, pre) => {
  if (!pre) t = t.trim() ? t.replace(/\s+/g, ' ') : t.includes('\n') ? '\n' : ' ';
  put(t.replace(/</g, '&lt;'));
};
const element = (el, depth, pre) => {
  const tag = nameOf(el);
  // Not Snorkle's own (view modes, the notebook's cover).
  if (SKIP.has(tag) || idOf(el).startsWith('__snorkle') || has(el, 'data-snorkle-nb')) return;
  if (depth > DEEP) { cut = true; return; }
  put(`<${tag}${attributes(el, tag)}>`);
  if (VOID.has(tag)) return;
  const root = shadowOf(el);
  if (root) {
    put('<template shadowrootmode="open">');
    children(root, depth + 1, false);
    put('</template>');
  }
  // An editor's text is the user's own, like a form field's.
  const own = tag === 'textarea' || (tag !== 'body' && el instanceof HTMLElement && editable(el));
  if (!own && tag !== 'svg' && tag !== 'iframe') children(el, depth + 1, pre || tag === 'pre');
  put(`</${tag}>`);
};

const top = getter(Document, 'documentElement')(document);
if (!top) return null;
const title = getter(Document, 'title')(document);
if (title) put(`<title>${title.slice(0, 300).replace(/</g, '&lt;')}</title>\n`);
element(top, 0, false);
// Halves of a character (the cut, or the page's own) are not valid JSON
// for the reader.
return JSON.stringify({ h: out.join('').replace(/[\uD800-\uDFFF]/gu, ''), c: cut });
