import type { AnomalyItem, Device, TelemetryItem } from '../types';
import { events } from './events';

let socket: WebSocket | null = null;
let reconnectTimer: number | null = null;
let backoffMs = 1000;
let stopped = false;

export function startWebSocket(): void {
  stopped = false;
  connect();
}

export function stopWebSocket(): void {
  stopped = true;
  if (reconnectTimer !== null) {
    window.clearTimeout(reconnectTimer);
    reconnectTimer = null;
  }
  socket?.close();
  socket = null;
}

function scheduleReconnect(): void {
  if (stopped || reconnectTimer !== null) return;
  const jitter = Math.random() * 500;
  reconnectTimer = window.setTimeout(() => {
    reconnectTimer = null;
    connect();
  }, backoffMs + jitter);
  backoffMs = Math.min(backoffMs * 2, 30_000);
}

function connect(): void {
  if (stopped) return;
  const scheme = window.location.protocol === 'https:' ? 'wss' : 'ws';
  const url = `${scheme}://${window.location.host}/api/v1/ws`;

  try {
    socket = new WebSocket(url);
  } catch {
    scheduleReconnect();
    return;
  }

  socket.addEventListener('open', () => {
    backoffMs = 1000;
    events.emit('ws_connection', true);
    // Refetch REST data after any reconnect; the hello frame is sent by the server.
    events.emit('resync', {});
  });

  socket.addEventListener('message', (message) => {
    if (typeof message.data !== 'string') return;
    let frame: { type?: unknown; data?: unknown };
    try {
      frame = JSON.parse(message.data) as { type?: unknown; data?: unknown };
    } catch {
      return;
    }
    if (typeof frame.type !== 'string') return;
    switch (frame.type) {
      case 'telemetry':
        events.emit('telemetry', frame.data as TelemetryItem);
        break;
      case 'device_status':
        events.emit('device_status', frame.data as Device);
        break;
      case 'anomaly':
        events.emit('anomaly', frame.data as AnomalyItem);
        break;
      case 'device_deleted':
        events.emit('device_deleted', frame.data as { device_id: string });
        break;
      case 'resync':
        events.emit('resync', {});
        break;
      case 'hello':
      default:
        break;
    }
  });

  socket.addEventListener('close', () => {
    socket = null;
    events.emit('ws_connection', false);
    scheduleReconnect();
  });

  socket.addEventListener('error', () => {
    socket?.close();
  });
}
