import type {
  CommandRequest,
  CommandResponse,
  Device,
  Items,
  RegisterDeviceRequest,
  RegisterDeviceResponse,
} from '../types';
import { apiFetch } from './http';

export function listDevices(status?: 'online' | 'offline', signal?: AbortSignal) {
  return apiFetch<Items<Device>>('/devices', { query: { status }, signal });
}

export function getDevice(deviceId: string, signal?: AbortSignal) {
  return apiFetch<Device>(`/devices/${encodeURIComponent(deviceId)}`, { signal });
}

export function registerDevice(payload: RegisterDeviceRequest) {
  return apiFetch<RegisterDeviceResponse>('/devices', { method: 'POST', body: payload });
}

export function deleteDevice(deviceId: string) {
  return apiFetch<void>(`/devices/${encodeURIComponent(deviceId)}`, { method: 'DELETE' });
}

export function sendCommand(deviceId: string, payload: CommandRequest) {
  return apiFetch<CommandResponse>(`/devices/${encodeURIComponent(deviceId)}/commands`, {
    method: 'POST',
    body: payload,
  });
}
