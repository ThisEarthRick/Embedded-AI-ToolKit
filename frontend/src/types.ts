export interface Device {
  device_id: string;
  name: string;
  device_type: 'microcontroller' | 'linux' | 'simulator' | string;
  platform: string;
  firmware_version: string | null;
  created_at: string;
  last_seen: string | null;
  status: 'online' | 'offline';
}

export interface TelemetryItem {
  telemetry_id: number;
  device_id: string;
  measurement_name: string;
  value: number;
  timestamp: string;
  received_at: string;
}

export interface AnomalyItem {
  anomaly_id: number;
  device_id: string;
  measurement_name: string;
  input_value: number;
  score: number;
  is_anomaly: boolean;
  inference_location: 'edge' | 'local' | 'remote';
  timestamp: string;
}

export interface Settings {
  anomaly_threshold: number;
  anomaly_warmup_samples: number;
  anomaly_window_size: number;
  active_provider: 'local' | 'remote';
  device_offline_timeout_seconds: number;
}

export interface Provider {
  name: string;
  kind: string;
  enabled: boolean;
  endpoint_url: string | null;
  api_key_env: string | null;
  timeout_ms: number | null;
  api_key_configured: boolean;
}

export interface Overview {
  total_devices: number;
  online_devices: number;
  offline_devices: number;
  total_measurements: number;
  recent_anomalies: AnomalyItem[];
}

export interface Paged<T> {
  items: T[];
  limit: number;
  offset: number;
}

export interface Items<T> {
  items: T[];
}

export interface RegisterDeviceRequest {
  device_id: string;
  name: string;
  device_type: string;
  platform: string;
  firmware_version?: string | null;
}

export interface RegisterDeviceResponse {
  device: Device;
  credential: string;
}

export interface CommandRequest {
  name: string;
  params: Record<string, unknown>;
}

export interface CommandResponse {
  command_id: string;
  name: string;
  params: Record<string, unknown>;
  timestamp: string;
}

export interface InferenceRequest {
  device_id: string;
  measurement_name: string;
  value: number;
  location?: 'local' | 'remote' | 'edge';
}

export interface TelemetryQuery {
  device_id?: string;
  measurement?: string;
  from?: string;
  to?: string;
  order?: 'asc' | 'desc';
  limit?: number;
  offset?: number;
}

export interface AnomalyQuery {
  device_id?: string;
  measurement?: string;
  location?: 'edge' | 'local' | 'remote';
  is_anomaly?: boolean;
  from?: string;
  to?: string;
  limit?: number;
  offset?: number;
}

export interface PatchRemoteProvider {
  endpoint_url?: string | null;
  api_key_env?: string | null;
  timeout_ms?: number;
  enabled?: boolean;
}

export interface WsEventMap {
  hello: { protocol_version: number };
  telemetry: TelemetryItem;
  device_status: Device;
  anomaly: AnomalyItem;
  device_deleted: { device_id: string };
  resync: Record<string, never>;
}

export interface EventBusMap extends WsEventMap {
  ws_connection: boolean;
}
