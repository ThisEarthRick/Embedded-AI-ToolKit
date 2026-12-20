import { listDevices } from '../api/devices';
import type { Device } from '../types';

type Subscriber = (devices: Device[]) => void;

let snapshot: Device[] = [];
let loaded = false;
let refreshPromise: Promise<void> | null = null;
const subscribers = new Set<Subscriber>();

function notify(): void {
  for (const subscriber of [...subscribers]) {
    subscriber(snapshot);
  }
}

export function subscribeDevices(subscriber: Subscriber): () => void {
  subscribers.add(subscriber);
  subscriber(snapshot);
  return () => {
    subscribers.delete(subscriber);
  };
}

export function getDevices(): Device[] {
  return snapshot;
}

export function refreshDevices(force = false): Promise<void> {
  if (loaded && !force) return Promise.resolve();
  if (refreshPromise) return refreshPromise;
  refreshPromise = listDevices()
    .then((response) => {
      snapshot = response.items;
      loaded = true;
      notify();
    })
    .finally(() => {
      refreshPromise = null;
    });
  return refreshPromise;
}

export function upsertDevice(device: Device): void {
  const index = snapshot.findIndex((item) => item.device_id === device.device_id);
  if (index >= 0) {
    snapshot = snapshot.map((item, i) => (i === index ? device : item));
  } else {
    snapshot = [...snapshot, device];
  }
  notify();
}

export function removeDevice(deviceId: string): void {
  const next = snapshot.filter((item) => item.device_id !== deviceId);
  if (next.length !== snapshot.length) {
    snapshot = next;
    notify();
  }
}
