import type { Items, PatchRemoteProvider, Provider } from '../types';
import { apiFetch } from './http';

export function listProviders(signal?: AbortSignal) {
  return apiFetch<Items<Provider>>('/providers', { signal });
}

export function patchRemoteProvider(payload: PatchRemoteProvider) {
  return apiFetch<Provider>('/providers/remote', { method: 'PATCH', body: payload });
}
