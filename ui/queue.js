export class Queue {
  constructor(state = {}) {
    this.items = Array.isArray(state.items) ? state.items.filter(Number.isSafeInteger) : [];
    this.revision = 0;
    this.index = Number.isInteger(state.index) && state.index >= 0 && state.index < this.items.length ? state.index : -1;
    this.shuffle = Boolean(state.shuffle);
    this.repeat = ['off', 'all', 'one'].includes(state.repeat) ? state.repeat : 'off';
    this.order = null;
  }

  get current() { return this.items[this.index]; }

  set(ids, index) {
    this.revision++;
    this.items = [...ids];
    this.index = index;
    this.order = null;
  }

  add(id, next = false) {
    this.revision++;
    if (next) this.items.splice(this.index + 1, 0, id);
    else this.items.push(id);
    this.order = null;
    if (next && this.shuffle && this.index >= 0) {
      this.ahead();
      this.order = [this.index + 1, ...this.order.filter(i => i !== this.index + 1)];
    }
  }

  remove(index) {
    this.revision++;
    this.items.splice(index, 1);
    if (index < this.index) this.index--;
    if (this.index >= this.items.length) this.index = this.items.length - 1;
    this.order = null;
  }

  move(from, to) {
    if (from === to || from < 0 || to < 0 || from >= this.items.length || to >= this.items.length) return;
    this.revision++;
    const [item] = this.items.splice(from, 1);
    this.items.splice(to, 0, item);
    if (this.index === from) this.index = to;
    else if (from < this.index && to >= this.index) this.index--;
    else if (from > this.index && to <= this.index) this.index++;
    this.order = null;
  }

  ahead(automatic = false) {
    if (automatic && this.repeat === 'one' && this.index >= 0) return this.index;
    if (this.index < 0) return this.items.length ? 0 : -1;
    if (this.shuffle) {
      if (this.order === null || (!this.order.length && this.repeat === 'all')) {
        this.order = this.items.map((_, i) => i).filter(i => i !== this.index);
        for (let i = this.order.length - 1; i > 0; i--) {
          const j = Math.floor(Math.random() * (i + 1));
          [this.order[i], this.order[j]] = [this.order[j], this.order[i]];
        }
      }
      return this.order[0] ?? (this.repeat === 'all' ? this.index : -1);
    }
    if (this.index + 1 < this.items.length) return this.index + 1;
    return this.repeat === 'all' && this.items.length ? 0 : -1;
  }

  select(index) {
    this.index = index;
    const seen = this.order?.indexOf(index) ?? -1;
    if (seen >= 0) this.order.splice(seen, 1);
  }

  state(savedRevision) {
    const state = { index: this.index, shuffle: this.shuffle, repeat: this.repeat };
    if (this.revision !== savedRevision) state.items = this.items;
    return state;
  }
}

