import type { AnomalyItem, AnomalyQuery, Paged } from '../types';
import { apiFetch } from './http';

export function listAnomalies(query: AnomalyQuery, signal?: AbortSignal) {
  return apiFetch<Paged<AnomalyItem>>('/anomalies', {
    query: query as Record<string, string | number | boolean | undefined>,
    signal,
  });
}
