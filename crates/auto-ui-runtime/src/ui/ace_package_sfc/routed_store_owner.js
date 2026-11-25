import { inject as injectedAppStores, provide as provideRoutedStore, onBeforeUnmount as releaseRoutedStore } from 'vue'

function createCheckedStoreScope() {
  const stores = new Map();
  let active = true;
  function use(key, fields) {
    if (!active) throw new Error('ace.widget.store: application is unmounted');
    if (stores.has(key)) {
      const entry = stores.get(key);
      if (entry.fields !== fields) throw new Error('ace.widget.store: incompatible checked fields');
      return entry;
    }
    let value = null;
    const subscribers = new Set();
    const entry = {
      fields,
      read: () => value,
      subscribe(callback) {
        subscribers.add(callback);
        return () => subscribers.delete(callback);
      },
      commit(base, next, equals) {
        if (!active) return false;
        if (equals(value, next)) return true;
        if (value !== base) return false;
        value = next;
        for (const subscriber of subscribers) queueMicrotask(subscriber);
        return true;
      },
      close() {
        subscribers.clear();
        value = null;
      },
    };
    stores.set(key, entry);
    return entry;
  }
  function close() {
    active = false;
    for (const entry of stores.values()) entry.close();
    stores.clear();
  }
  return { use, close };
}

const aceAppStoreContext = injectedAppStores('__autoStoreContext', null);
const aceHasAppStoreContext = typeof aceAppStoreContext?.use === 'function'
  && typeof aceAppStoreContext.__autoCollect === 'function';
const aceCheckedStoreScope = aceHasAppStoreContext
  ? aceAppStoreContext.use('__aceCheckedRoutedStores', () => {
    const scope = createCheckedStoreScope();
    aceAppStoreContext.__autoCollect(scope.close);
    return scope;
  })
  : createCheckedStoreScope();
const aceUseRoutedStore = aceCheckedStoreScope.use;
provideRoutedStore(Symbol.for('auto.checked-routed-stores'), aceUseRoutedStore);
if (!aceHasAppStoreContext) releaseRoutedStore(aceCheckedStoreScope.close);
