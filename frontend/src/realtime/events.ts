import type { EventBusMap } from '../types';

type Listener<T> = (data: T) => void;

class EventBus {
  private listeners = new Map<keyof EventBusMap, Set<Listener<never>>>();

  on<K extends keyof EventBusMap>(type: K, listener: Listener<EventBusMap[K]>): () => void {
    let set = this.listeners.get(type);
    if (!set) {
      set = new Set();
      this.listeners.set(type, set);
    }
    set.add(listener as Listener<never>);
    return () => {
      set?.delete(listener as Listener<never>);
    };
  }

  emit<K extends keyof EventBusMap>(type: K, data: EventBusMap[K]): void {
    const set = this.listeners.get(type);
    if (!set) return;
    for (const listener of [...set]) {
      (listener as Listener<EventBusMap[K]>)(data);
    }
  }
}

export const events = new EventBus();
