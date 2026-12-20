import type { Paged, TelemetryItem, TelemetryQuery } from '../types';
import { apiFetch } from './http';

export function listTelemetry(query: TelemetryQuery, signal?: AbortSignal) {
  return apiFetch<Paged<TelemetryItem>>('/telemetry', {
    query: query as Record<string, string | number | boolean | undefined>,
    signal,
  });
}
