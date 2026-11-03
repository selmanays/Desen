// The browser projection of Core's semantics tree (spec09 §5.9).
// No source properties, roles or names are inferred here. Core owns them.
const STATE_ATTRIBUTES = {
  selected: 'aria-selected', checked: 'aria-checked', pressed: 'aria-pressed',
  expanded: 'aria-expanded', disabled: 'aria-disabled', busy: 'aria-busy',
  readonly: 'aria-readonly', required: 'aria-required', invalid: 'aria-invalid',
  current: 'aria-current', 'has-popup': 'aria-haspopup', modal: 'aria-modal',
  level: 'aria-level', position: 'aria-posinset', 'set-size': 'aria-setsize',
  orientation: 'aria-orientation', shortcut: 'aria-keyshortcuts', language: 'lang',
  'value-now': 'aria-valuenow', 'value-min': 'aria-valuemin', 'value-max': 'aria-valuemax',
};
let nextProjection = 1;

function pairs(value) {
  if (!Array.isArray(value) || value.some((row) => !Array.isArray(row) || row.length !== 2)) {
    throw Error('invalid semantics pairs');
  }
  return new Map(value);
}

function valid(node) {
  if (!node || typeof node.id !== 'string' || node.id.length === 0
      || node.parent !== null && typeof node.parent !== 'string'
      || !Number.isInteger(node.index) || node.index < 0
      || typeof node.role !== 'string' || typeof node.name !== 'string'
      || typeof node.description !== 'string'
      || node.value !== null && typeof node.value !== 'string'
      || !Array.isArray(node.actions) || node.actions.some((action) => typeof action !== 'string')
      || typeof node.protected !== 'boolean'
      || !['x', 'y', 'width', 'height'].every((key) => Number.isFinite(node.bounds?.[key]))
      || node.bounds.width < 0 || node.bounds.height < 0) throw Error('invalid semantics node');
  pairs(node.states);
  if (node.live !== null && (!node.live || !['off', 'polite', 'assertive'].includes(node.live.politeness)
      || typeof node.live.atomic !== 'boolean' || typeof node.live.busy !== 'boolean')) {
    throw Error('invalid semantics live metadata');
  }
  const relations = pairs(node.relations);
  if ([...relations.values()].some((ids) => !Array.isArray(ids) || ids.some((id) => typeof id !== 'string'))) {
    throw Error('invalid semantics relation');
  }
  if (node.customActions !== undefined && (!Array.isArray(node.customActions)
      || node.customActions.some((action) => typeof action.name !== 'string' || !action.name
        || typeof action.label !== 'string' || !action.label)
      || new Set(node.customActions.map((action) => action.name)).size !== node.customActions.length)) {
    throw Error('invalid semantics custom actions');
  }
  return node;
}

export class SemanticsDOM {
  constructor({ document = globalThis.document, send, assistiveFocus = null }) {
    this.document = document;
    this.send = send;
    this.assistiveFocus = assistiveFocus;
    this.nodes = new Map();
    this.elements = new WeakMap();
    this.actionElements = new WeakMap();
    this.dependents = new Map();
    this.roots = new Set();
    this.root = null;
    this.sequence = 0;
    this.generation = nextProjection++;
    this.density = null;
    this.focus = null;
    this.input = null;
    this.projectingFocus = false;
  }

  mount() {
    if (this.root) return;
    const root = this.document.createElement('div');
    root.setAttribute('role', 'presentation');
    // Opacity keeps the authored canvas unchanged without hiding the AX tree.
    Object.assign(root.style, { position: 'fixed', inset: '0', pointerEvents: 'none', opacity: '0' });
    this.tree = this.document.createElement('div');
    this.tree.setAttribute('role', 'presentation');
    this.announcers = new Map();
    root.appendChild(this.tree);
    for (const politeness of ['polite', 'assertive']) {
      const region = this.document.createElement('div');
      region.setAttribute('aria-live', politeness);
      region.setAttribute('aria-atomic', 'true');
      region.setAttribute('aria-relevant', 'additions text');
      root.appendChild(region);
      this.announcers.set(politeness, region);
    }
    root.addEventListener('click', this.click = (event) => this.onClick(event));
    root.addEventListener('focusin', this.focusIn = (event) => this.onFocus(event));
    root.addEventListener('focusout', this.focusOut = (event) => {
      if (!this.projectingFocus && !root.contains(event.relatedTarget)) this.assistiveFocus?.(null);
    });
    this.document.body.appendChild(root);
    this.root = root;
  }

  entryFor(event) {
    if (!this.root?.contains(event.target)) return null;
    const path = event.composedPath?.() ?? [];
    if (path.length === 0) {
      for (let node = event.target; node; node = node.parentNode) path.push(node);
    }
    for (const element of path) {
      const action = this.actionElements.get(element);
      if (action && this.nodes.get(action.entry.node.id) === action.entry) return { ...action, custom: true };
      const entry = this.elements.get(element);
      if (entry && this.nodes.get(entry.node.id) === entry) return { entry, custom: false };
    }
    return null;
  }

  dispatch(entry, action) {
    if (this.nodes.get(entry.node.id) !== entry || pairs(entry.node.states).get('disabled') === 'true') return false;
    const offered = typeof action === 'string' ? entry.node.actions.includes(action)
      : entry.node.customActions?.some((custom) => custom.name === action.invoke);
    if (!offered) return false;
    this.send(entry.node.id, action);
    return true;
  }

  onClick(event) {
    if (event.isTrusted === false) return;
    const owner = this.entryFor(event);
    if (!owner || owner.entry.real && !owner.custom) return;
    if (this.dispatch(owner.entry, owner.custom ? { invoke: owner.name } : 'activate')) {
      event.preventDefault();
      event.stopPropagation();
    }
  }

  onFocus(event) {
    const owner = this.entryFor(event);
    if (!owner || this.projectingFocus) return;
    // This observes actual DOM focus only. A screen reader's virtual cursor
    // is not universally observable through browser DOM events.
    this.assistiveFocus?.(owner.entry.node.id);
  }

  handleKey(event) {
    const owner = this.entryFor(event);
    // A custom action's real button owns its native click. Every other
    // hardware key keeps the ordinary Core keyboard dispatch and modality.
    return owner?.custom === true;
  }

  childHost(entry) { return entry.real ? entry.slot : entry.proxy; }
  siblings(parent) { return parent === null ? this.roots : this.nodes.get(parent).children; }

  upsert(raw, adding) {
    const node = valid(raw);
    let entry = this.nodes.get(node.id);
    if (adding && entry || !adding && !entry) throw Error('invalid semantics add/update identity');
    if (node.parent !== null && !this.nodes.has(node.parent)) throw Error('missing semantics parent');
    for (let parent = node.parent; parent !== null; parent = this.nodes.get(parent)?.node.parent ?? null) {
      if (parent === node.id) throw Error('cyclic semantics parent');
    }
    if (!entry) {
      const slot = this.document.createElement('div'), proxy = this.document.createElement('div');
      slot.setAttribute('role', 'presentation');
      const text = this.document.createTextNode('');
      proxy.appendChild(text);
      slot.appendChild(proxy);
      const description = this.document.createElement('span');
      description.hidden = true;
      slot.appendChild(description);
      entry = { node, slot, proxy, element: proxy, text, description, children: new Set(),
        attributes: new Set(), actionButtons: new Map(), actionsRoot: null, real: null,
        domId: `desen-ax-${this.generation}-${++this.sequence}`, references: new Set() };
      this.nodes.set(node.id, entry);
      this.elements.set(proxy, entry);
    } else {
      this.siblings(entry.node.parent).delete(node.id);
      this.unwatch(entry);
      entry.node = node;
    }
    this.siblings(node.parent).add(node.id);
    this.watch(entry);
    this.bind(entry);
    this.render(entry);
    return entry;
  }

  watch(entry) {
    for (const targets of pairs(entry.node.relations).values()) {
      for (const target of targets) {
        if (!this.dependents.has(target)) this.dependents.set(target, new Set());
        this.dependents.get(target).add(entry.node.id);
        entry.references.add(target);
      }
    }
  }
  unwatch(entry) {
    for (const target of entry.references) {
      const users = this.dependents.get(target);
      users?.delete(entry.node.id);
      if (users?.size === 0) this.dependents.delete(target);
    }
    entry.references.clear();
  }

  setAttribute(entry, name, value) {
    if (value === null || value === undefined || value === '') return;
    entry.element.setAttribute(name, String(value));
    entry.attributes.add(name);
  }

  render(entry) {
    for (const name of entry.attributes) entry.element.removeAttribute(name);
    entry.attributes.clear();
    const node = entry.node;
    this.setAttribute(entry, 'id', entry.domId);
    this.setAttribute(entry, 'data-desen-node', node.id);
    this.setAttribute(entry, 'tabindex', '-1');
    this.setAttribute(entry, 'aria-live', 'off');
    entry.text.nodeValue = node.role === 'static-text' ? node.name : '';
    if (node.role !== 'static-text') {
      this.setAttribute(entry, 'role', node.role);
      this.setAttribute(entry, 'aria-label', node.name);
    }
    if (!node.protected && node.value !== null) this.setAttribute(entry, 'aria-valuetext', node.value);
    for (const [name, value] of pairs(node.states)) {
      const attribute = STATE_ATTRIBUTES[name];
      if (attribute) this.setAttribute(entry, attribute, value);
    }
    if (node.live) {
      this.setAttribute(entry, 'aria-atomic', String(node.live.atomic));
      this.setAttribute(entry, 'aria-busy', String(node.live.busy));
    }
    entry.description.id = `${entry.domId}-description`;
    entry.description.textContent = node.description;
    if (node.description) this.setAttribute(entry, 'aria-describedby', entry.description.id);
    this.actions(entry);
    this.bounds(entry);
    this.relations(entry);
  }

  relations(entry) {
    for (const name of ['aria-controls', 'aria-labelledby', 'aria-describedby', 'aria-owns']) {
      entry.element.removeAttribute(name);
      entry.attributes.delete(name);
    }
    const relations = pairs(entry.node.relations);
    const ids = (name) => [...new Set((relations.get(name) ?? [])
      .filter((id) => this.nodes.has(id))
      .map((id) => this.nodes.get(id).domId))].join(' ');
    this.setAttribute(entry, 'aria-controls', ids('controls'));
    // Core's explicit label/description outranks relations. These flags carry
    // the winning native NameSource; ARIA otherwise reverses that precedence.
    if (entry.node.nameFromRelation === true) this.setAttribute(entry, 'aria-labelledby', ids('labelled-by'));
    const described = entry.node.descriptionFromRelation === true ? ids('described-by') : '';
    this.setAttribute(entry, 'aria-describedby', described || (entry.node.description ? entry.description.id : ''));
    const owned = (relations.get('owns') ?? []).filter((id) => {
      const target = this.nodes.get(id);
      return target && target !== entry && !entry.element.contains(target.element);
    });
    if (entry.real) owned.unshift(...[...entry.children].sort((a, b) =>
      this.nodes.get(a).node.index - this.nodes.get(b).node.index)); // HTML input cannot contain DOM children.
    this.setAttribute(entry, 'aria-owns', [...new Set(owned)].map((id) => this.nodes.get(id).domId).join(' '));
  }

  bounds(entry) {
    // A bound native input retains the existing IME/caret geometry owner.
    if (entry.real) return;
    const box = entry.node.bounds;
    Object.assign(entry.element.style, { position: 'fixed', pointerEvents: 'none',
      left: `${box.x / this.density}px`, top: `${box.y / this.density}px`,
      width: `${box.width / this.density}px`, height: `${box.height / this.density}px` });
  }

  actions(entry) {
    const wanted = new Map((entry.node.customActions ?? []).map((action) => [action.name, action.label]));
    if (wanted.size && !entry.actionsRoot) {
      entry.actionsRoot = this.document.createElement('div');
      entry.actionsRoot.id = `${entry.domId}-actions`;
      entry.slot.appendChild(entry.actionsRoot);
    }
    for (const [name, button] of entry.actionButtons) {
      if (!wanted.has(name)) {
        this.actionElements.delete(button);
        button.remove();
        entry.actionButtons.delete(name);
      }
    }
    for (const [name, label] of wanted) {
      let button = entry.actionButtons.get(name);
      if (!button) {
        button = this.document.createElement('button');
        button.type = 'button';
        button.tabIndex = -1;
        entry.actionButtons.set(name, button);
        this.actionElements.set(button, { entry, name });
      }
      button.textContent = label;
      entry.actionsRoot.appendChild(button);
    }
    if (wanted.size) this.setAttribute(entry, 'aria-details', entry.actionsRoot.id);
  }

  bind(entry) {
    const real = this.input?.target === entry.node.id ? this.input.element : null;
    if (entry.real === real) return;
    if (entry.real) {
      const previous = entry.real;
      this.elements.delete(previous);
      for (const name of entry.attributes) previous.removeAttribute(name);
      for (const [name, value] of entry.original.attributes) {
        if (value === null) previous.removeAttribute(name);
        else previous.setAttribute(name, value);
      }
      entry.slot.insertBefore(entry.proxy, previous);
      const { parent, next } = entry.original;
      if (parent) parent.insertBefore(previous, next?.parentNode === parent ? next : null);
      else previous.remove();
      entry.real = null;
      entry.element = entry.proxy;
      entry.attributes = entry.proxyAttributes;
    }
    if (real) {
      const names = new Set(['id', 'data-desen-node', 'tabindex', 'aria-hidden', 'role', 'aria-label',
        'aria-valuetext', 'aria-live', 'aria-atomic', 'aria-busy', 'aria-controls', 'aria-labelledby',
        'aria-describedby', 'aria-owns', 'aria-details', ...Object.values(STATE_ATTRIBUTES)]);
      entry.original = { parent: real.parentNode, next: real.nextSibling,
        attributes: new Map([...names].map((name) => [name, real.getAttribute(name)])) };
      for (const name of names) real.removeAttribute(name);
      entry.slot.insertBefore(real, entry.proxy);
      entry.proxy.remove();
      entry.real = real;
      entry.element = real;
      entry.proxyAttributes = entry.attributes;
      entry.attributes = new Set();
      real.removeAttribute('aria-hidden');
      this.elements.set(real, entry);
    }
    for (const id of entry.children) this.childHost(entry).appendChild(this.nodes.get(id).slot);
  }

  setInput(target, element) {
    const old = this.input?.target;
    this.input = typeof target === 'string' && element ? { target, element } : null;
    for (const id of new Set([old, this.input?.target])) {
      const entry = this.nodes.get(id);
      if (entry) { this.bind(entry); this.render(entry); }
    }
  }

  order(parent) {
    const entry = parent === null ? null : this.nodes.get(parent);
    if (parent !== null && !entry) return;
    const host = entry ? this.childHost(entry) : this.tree;
    const children = [...(entry?.children ?? this.roots)]
      .map((id) => this.nodes.get(id)).sort((a, b) => a.node.index - b.node.index);
    for (const child of children) host.appendChild(child.slot);
    if (entry) this.relations(entry);
  }

  remove(id, changed, parents) {
    const entry = this.nodes.get(id);
    if (!entry) return;
    for (const child of [...entry.children]) this.remove(child, changed, parents);
    if (entry.real) {
      if (this.input?.target === id) this.input = null;
      this.bind(entry);
    }
    this.siblings(entry.node.parent).delete(id);
    parents.add(entry.node.parent);
    this.unwatch(entry);
    this.nodes.delete(id);
    this.elements.delete(entry.proxy);
    for (const button of entry.actionButtons.values()) this.actionElements.delete(button);
    entry.slot.remove();
    changed.add(id);
  }

  announce(messages) {
    const touched = new Set();
    for (const message of messages) {
      const region = this.announcers.get(message.politeness);
      if (!region) throw Error('invalid live announcement politeness');
      if (!touched.has(message.politeness)) {
        region.replaceChildren();
        touched.add(message.politeness);
      }
      const span = this.document.createElement('span');
      span.textContent = message.text;
      region.appendChild(span);
    }
  }

  apply(diff, { density } = {}) {
    if (!diff && !this.root) return;
    if (!Number.isFinite(density) || density <= 0) throw Error('semantics requires actual window density');
    this.mount();
    const resized = this.density !== density;
    this.density = density;
    const parents = new Set(), changed = new Set();
    if (diff) {
      for (const node of diff.add) {
        this.upsert(node, true); parents.add(node.parent); changed.add(node.id);
      }
      for (const node of diff.update) {
        parents.add(this.nodes.get(node.id)?.node.parent ?? null);
        this.upsert(node, false); parents.add(node.parent); changed.add(node.id);
      }
      for (const id of diff.remove) this.remove(id, changed, parents);
      for (const parent of parents) this.order(parent);
      for (const target of changed) {
        for (const user of this.dependents.get(target) ?? []) {
          const entry = this.nodes.get(user);
          if (entry) this.relations(entry);
        }
      }
      if (diff.focus !== this.focus) {
        const previous = this.nodes.get(this.focus)?.element;
        this.focus = diff.focus;
        const element = this.nodes.get(this.focus)?.element;
        if (element && this.document.activeElement !== element
            || !element && previous && this.document.activeElement === previous) {
          this.projectingFocus = true;
          try {
            if (element) element.focus({ preventScroll: true });
            else if (!this.input || previous !== this.input.element) previous.blur();
          } finally { this.projectingFocus = false; }
        }
      }
      this.announce(diff.announcements);
    }
    if (resized) for (const entry of this.nodes.values()) this.bounds(entry);
  }

  reset() {
    this.setInput(null, null);
    this.root?.removeEventListener('click', this.click);
    this.root?.removeEventListener('focusin', this.focusIn);
    this.root?.removeEventListener('focusout', this.focusOut);
    this.root?.remove();
    this.nodes.clear();
    this.roots.clear();
    this.dependents.clear();
    this.elements = new WeakMap();
    this.actionElements = new WeakMap();
    this.root = null;
    this.focus = null;
    this.density = null;
    this.generation = nextProjection++;
  }
}
