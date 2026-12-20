import { errorMessage } from '../api/http';
import { getOverview } from '../api/overview';
import { showNotice } from '../components/notice';
import { createBooleanBadge } from '../components/status-badge';
import { createCard, createPageHeader, createTable, type Column } from '../components/table';
import { formatScore, formatTimestamp, formatValue, locationLabel } from '../format';
import { events } from '../realtime/events';
import type { AnomalyItem, Overview } from '../types';

const baseColumns: Column<AnomalyItem>[] = [
  { header: 'Time', render: (row) => formatTimestamp(row.timestamp) },
  { header: 'Device', render: (row) => row.device_id },
  { header: 'Measurement', render: (row) => row.measurement_name },
  { header: 'Input value', render: (row) => formatValue(row.input_value), className: 'num' },
  { header: 'Score', render: (row) => formatScore(row.score), className: 'num' },
  { header: 'Location', render: (row) => locationLabel(row.inference_location) },
  {
    header: 'Status',
    render: (row) => createBooleanBadge(row.is_anomaly, 'Anomaly', 'Normal'),
  },
];

export async function mount(container: HTMLElement): Promise<() => void> {
  let disposed = false;
  let overview: Overview | null = null;
  const abortController = new AbortController();
  const unsubs: (() => void)[] = [];

  const page = document.createElement('section');
  page.className = 'page';
  page.append(
    createPageHeader('Overview', 'Fleet health, telemetry volume, and recent anomalies.'),
  );

  const statGrid = document.createElement('div');
  statGrid.className = 'stat-grid';
  const statDefs: {
    key: 'total_devices' | 'online_devices' | 'offline_devices' | 'total_measurements';
    label: string;
    tone: string;
  }[] = [
    { key: 'total_devices', label: 'Total devices', tone: 'neutral' },
    { key: 'online_devices', label: 'Online devices', tone: 'online' },
    { key: 'offline_devices', label: 'Offline devices', tone: 'offline' },
    { key: 'total_measurements', label: 'Measurements', tone: 'accent' },
  ];
  const statValues = new Map<string, HTMLElement>();
  for (const def of statDefs) {
    const card = document.createElement('div');
    card.className = `stat-card stat-${def.tone}`;
    const label = document.createElement('div');
    label.className = 'stat-label';
    label.textContent = def.label;
    const value = document.createElement('div');
    value.className = 'stat-value';
    value.textContent = '—';
    statValues.set(def.key, value);
    card.append(label, value);
    statGrid.append(card);
  }
  page.append(statGrid);

  const { card: anomaliesCard, body: anomaliesBody } = createCard('Recent anomalies');
  page.append(anomaliesCard);
  const loading = document.createElement('p');
  loading.className = 'muted';
  loading.textContent = 'Loading…';
  anomaliesBody.append(loading);

  container.append(page);

  const renderStats = () => {
    if (!overview) return;
    for (const def of statDefs) {
      const el = statValues.get(def.key);
      if (el) el.textContent = overview[def.key].toLocaleString();
    }
  };

  const renderAnomalies = (items: AnomalyItem[]) => {
    anomaliesBody.replaceChildren(createTable(baseColumns, items, 'No anomalies detected yet'));
  };

  const load = async () => {
    try {
      const data = await getOverview(abortController.signal);
      if (disposed) return;
      overview = data;
      renderStats();
      renderAnomalies(data.recent_anomalies);
    } catch (err) {
      if (disposed) return;
      if (anomaliesBody.contains(loading)) loading.textContent = 'Failed to load overview.';
      showNotice('error', errorMessage(err));
    }
  };

  unsubs.push(
    events.on('telemetry', () => {
      if (!overview) return;
      overview = { ...overview, total_measurements: overview.total_measurements + 1 };
      renderStats();
    }),
  );
  unsubs.push(
    events.on('device_status', () => {
      void load();
    }),
  );
  unsubs.push(
    events.on('anomaly', (item) => {
      if (!overview || !item.is_anomaly) return;
      const recent = [item, ...overview.recent_anomalies].slice(0, 10);
      overview = { ...overview, recent_anomalies: recent };
      renderAnomalies(recent);
    }),
  );
  unsubs.push(
    events.on('resync', () => {
      void load();
    }),
  );

  await load();

  return () => {
    disposed = true;
    abortController.abort();
    for (const unsubscribe of unsubs) unsubscribe();
    page.remove();
  };
}
