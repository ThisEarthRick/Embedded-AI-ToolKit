import type { AnomalyItem, InferenceRequest } from '../types';
import { apiFetch } from './http';

export function runInference(request: InferenceRequest) {
  return apiFetch<AnomalyItem>('/inference', { method: 'POST', body: request });
}
