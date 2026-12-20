import type { Settings } from '../types';
import { apiFetch } from './http';

export function getSettings(signal?: AbortSignal) {
  return apiFetch<Settings>('/settings', { signal });
}

export function putSettings(settings: Settings) {
  return apiFetch<Settings>('/settings', { method: 'PUT', body: settings });
}
