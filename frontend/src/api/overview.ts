import type { Overview } from '../types';
import { apiFetch } from './http';

export function getOverview(signal?: AbortSignal) {
  return apiFetch<Overview>('/overview', { signal });
}
