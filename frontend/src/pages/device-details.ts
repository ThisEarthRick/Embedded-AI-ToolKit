import { listAnomalies } from '../api/anomalies';
import { ApiError, errorMessage } from '../api/http';
import { getDevice } from '../api/devices';
import { listTelemetry } from '../api/telemetry';
import { createLineChart, type ChartPoint, type LineChartHandle } from '../charts/line-chart';
import { showNotice } from '../components/notice';
import { createBooleanBadge, createStatusBadge } from '../components/status-badge';
import { createCard, createPageHeader, createTable, type Column } from '../components/table';
import { createTimeRange, type TimeRangeValue } from '../components/time-range';
import { formatScore, formatTimestamp, formatValue, locationLabel } from '../format';
import { events } from '../realtime/events';
import type { AnomalyItem, Device, TelemetryItem } from '../types';

export async function mount(
  container: HTMLElement,
  params: Record<string, string>,
): Promise<() => void> {
  const deviceId = params.id ?? '';
  let disposed = false;
  let deleted = false;
  let device: Device | null = null;
  let recentRows: TelemetryItem[] = [];
  let anomalyRows: AnomalyItem[] = [];
  let chartData = new Map<string, ChartPoint[]>();
  let chartFrom = new Date(Date.now() - 60 * 60 * 1000);
  let chartTo = new Date();
  const charts = new Map<string, LineChartHandle>();
  const abortController = new AbortController();
  const unsubs: (() => void)[] = [];

  const page = document.createElement('section');
  page.className = 'page';
  const back = document.createElement('a');
  back.href = '#/devices';
  back.className = 'back-link';
  back.textContent = '← Back to devices';
  page.append(back);
  container.append(page);

  const headerHost = document.createElement('div');
  page.append(headerHost);

  const infoCard = createCard('Device information');
  const latestCard = createCard('Recent telemetry');
  const chartsCard = createCard('Historical charts');
  const anomaliesCard = createCard('Anomaly history');
  page.append(infoCard.card, latestCard.card, chartsCard.card, anomaliesCard.card);

  infoCard.body.textContent = 'Loading…';
  latestCard.body.textContent = 'Loading…';
  chartsCard.body.textContent = 'Loading…';
  anomaliesCard.body.textContent = 'Loading…';

  const timeRange = createTimeRange((range) => {
    void loadCharts(range);
  }, '1h');
  const chartContainer = document.createElement('div');
  chartContainer.className = 'chart-list';

  const renderHeader = () => {
    headerHost.replaceChildren();
    if (!device) return;
    const header = createPageHeader(device.name, `Device ID: ${device.device_id}`);
    const badgeRow = document.createElement('div');
    badgeRow.className = 'badge-row';
    badgeRow.append(createStatusBadge(device.status));
    header.append(badgeRow);
    headerHost.append(header);
  };

  const renderInfo = () => {
    if (!device) return;
    const dl = document.createElement('dl');
    dl.className = 'info-grid';
    const rows: [string, string][] = [
      ['Device ID', device.device_id],
      ['Name', device.name],
      ['Type', device.device_type],
      ['Platform', device.platform],
      ['Firmware version', device.firmware_version ?? '—'],
      ['Status', device.status],
      ['Created at', formatTimestamp(device.created_at)],
      ['Last seen', formatTimestamp(device.last_seen)],
    ];
    for (const [label, value] of rows) {
      const item = document.createElement('div');
      item.className = 'info-item';
      const dt = document.createElement('dt');
      dt.textContent = label;
      const dd = document.createElement('dd');
      dd.textContent = value;
      item.append(dt, dd);
      dl.append(item);
    }
    infoCard.body.replaceChildren(dl);
  };

  const recentColumns: Column<TelemetryItem>[] = [
    { header: 'Time', render: (row) => formatTimestamp(row.timestamp) },
    { header: 'Measurement', render: (row) => row.measurement_name },
    { header: 'Value', render: (row) => formatValue(row.value), className: 'num' },
    { header: 'Received at', render: (row) => formatTimestamp(row.received_at) },
  ];

  const renderRecent = () => {
    latestCard.body.replaceChildren(
      createTable(recentColumns, recentRows, 'No telemetry received for this device yet'),
    );
  };

  const anomalyColumns: Column<AnomalyItem>[] = [
    { header: 'Time', render: (row) => formatTimestamp(row.timestamp) },
    { header: 'Measurement', render: (row) => row.measurement_name },
    { header: 'Input value', render: (row) => formatValue(row.input_value), className: 'num' },
    { header: 'Score', render: (row) => formatScore(row.score), className: 'num' },
    {
      header: 'Status',
      render: (row) => createBooleanBadge(row.is_anomaly, 'Anomaly', 'Normal'),
    },
    { header: 'Location', render: (row) => locationLabel(row.inference_location) },
  ];

  const renderAnomalies = () => {
    anomaliesCard.body.replaceChildren(
      createTable(anomalyColumns, anomalyRows, 'No inference results for this device yet'),
    );
  };

  const destroyCharts = () => {
    for (const chart of charts.values()) chart.destroy();
    charts.clear();
  };

  const renderCharts = () => {
    destroyCharts();
    chartContainer.replaceChildren();
    if (chartData.size === 0) {
      const empty = document.createElement('p');
      empty.className = 'muted';
      empty.textContent = 'No telemetry in this time range.';
      chartContainer.append(empty);
      return;
    }
    const names = [...chartData.keys()].sort();
    for (const name of names) {
      const points = chartData.get(name) ?? [];
      const block = document.createElement('div');
      block.className = 'chart-block';
      const title = document.createElement('h3');
      title.className = 'chart-title';
      title.textContent = name;
      const chart = createLineChart();
      chart.setData(points);
      charts.set(name, chart);
      block.append(title, chart.element);
      chartContainer.append(block);
    }
  };

  const loadCharts = async (range: TimeRangeValue) => {
    chartFrom = range.from;
    chartTo = range.to;
    try {
      const response = await listTelemetry(
        {
          device_id: deviceId,
          from: range.from.toISOString(),
          to: range.to.toISOString(),
          order: 'asc',
          limit: 5000,
        },
        abortController.signal,
      );
      if (disposed) return;
      const grouped = new Map<string, ChartPoint[]>();
      for (const row of response.items) {
        const list = grouped.get(row.measurement_name) ?? [];
        list.push({ timestamp: row.timestamp, value: row.value });
        grouped.set(row.measurement_name, list);
      }
      chartData = grouped;
      renderCharts();
    } catch (err) {
      if (!disposed) showNotice('error', errorMessage(err));
    }
  };

  const loadRecent = async () => {
    try {
      const response = await listTelemetry(
        { device_id: deviceId, order: 'desc', limit: 20 },
        abortController.signal,
      );
      if (disposed) return;
      recentRows = response.items;
      renderRecent();
    } catch (err) {
      if (!disposed) showNotice('error', errorMessage(err));
    }
  };

  const loadAnomalies = async () => {
    try {
      const response = await listAnomalies(
        { device_id: deviceId, limit: 50 },
        abortController.signal,
      );
      if (disposed) return;
      anomalyRows = response.items;
      renderAnomalies();
    } catch (err) {
      if (!disposed) showNotice('error', errorMessage(err));
    }
  };

  const loadAll = async () => {
    try {
      device = await getDevice(deviceId, abortController.signal);
    } catch (err) {
      if (disposed) return;
      if (err instanceof ApiError && err.status === 404) {
        headerHost.replaceChildren(
          createPageHeader('Device not found', `No device with ID "${deviceId}".`),
        );
      } else {
        headerHost.replaceChildren(createPageHeader('Device', deviceId));
        showNotice('error', errorMessage(err));
      }
      infoCard.card.remove();
      latestCard.card.remove();
      chartsCard.card.remove();
      anomaliesCard.card.remove();
      return;
    }
    if (disposed) return;
    renderHeader();
    renderInfo();
    chartsCard.body.replaceChildren(timeRange.element, chartContainer);
    await Promise.all([loadRecent(), loadCharts(timeRange.getRange()), loadAnomalies()]);
  };

  unsubs.push(
    events.on('device_status', (next) => {
      if (deleted || next.device_id !== deviceId) return;
      device = next;
      renderHeader();
      renderInfo();
    }),
  );
  unsubs.push(
    events.on('telemetry', (row) => {
      if (deleted || row.device_id !== deviceId) return;
      recentRows = [row, ...recentRows].slice(0, 20);
      renderRecent();

      const ts = new Date(row.timestamp).getTime();
      const toMs = chartTo.getTime();
      const nearNow = Math.abs(Date.now() - toMs) < 5 * 60 * 1000;
      if (ts >= chartFrom.getTime() && (ts <= toMs || nearNow)) {
        if (ts > toMs) chartTo = new Date(ts);
        const list = chartData.get(row.measurement_name) ?? [];
        list.push({ timestamp: row.timestamp, value: row.value });
        chartData.set(row.measurement_name, list);
        const chart = charts.get(row.measurement_name);
        if (chart) chart.setData(list);
        else renderCharts();
      }
    }),
  );
  unsubs.push(
    events.on('anomaly', (item) => {
      if (deleted || item.device_id !== deviceId) return;
      anomalyRows = [item, ...anomalyRows].slice(0, 50);
      renderAnomalies();
    }),
  );
  unsubs.push(
    events.on('device_deleted', (data) => {
      if (data.device_id !== deviceId) return;
      deleted = true;
      device = null;
      destroyCharts();
      headerHost.replaceChildren(
        createPageHeader('Device deleted', `Device "${deviceId}" no longer exists.`),
      );
      infoCard.card.remove();
      latestCard.card.remove();
      chartsCard.card.remove();
      anomaliesCard.card.remove();
    }),
  );
  unsubs.push(
    events.on('resync', () => {
      if (!deleted) void loadAll();
    }),
  );

  await loadAll();

  return () => {
    disposed = true;
    abortController.abort();
    destroyCharts();
    for (const unsubscribe of unsubs) unsubscribe();
    page.remove();
  };
}
