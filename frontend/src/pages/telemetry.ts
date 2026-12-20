import { errorMessage } from '../api/http';
import { listTelemetry } from '../api/telemetry';
import { createLineChart, type LineChartHandle } from '../charts/line-chart';
import { createSelectField } from '../components/form-field';
import { showNotice } from '../components/notice';
import { createCard, createPageHeader, createTable, type Column } from '../components/table';
import { createTimeRange, type TimeRangeValue } from '../components/time-range';
import { formatTimestamp, formatValue } from '../format';
import { events } from '../realtime/events';
import { refreshDevices, subscribeDevices } from '../state/devices';
import type { TelemetryItem } from '../types';

const MAX_TABLE_ROWS = 300;

export async function mount(container: HTMLElement): Promise<() => void> {
  let disposed = false;
  let rows: TelemetryItem[] = [];
  let currentRange: TimeRangeValue = { from: new Date(), to: new Date() };
  let chart: LineChartHandle | null = null;
  const abortController = new AbortController();
  const unsubs: (() => void)[] = [];

  const page = document.createElement('section');
  page.className = 'page';
  page.append(
    createPageHeader('Telemetry', 'Browse measurements, inspect values, and plot history.'),
  );

  const controlsCard = createCard('Filters');
  const chartCard = createCard('Chart');
  const dataCard = createCard('Measurements');
  page.append(controlsCard.card, chartCard.card, dataCard.card);
  container.append(page);

  const deviceField = createSelectField('Device', 'telemetry-device', [
    { value: '', label: 'All devices' },
  ]);
  const measurementField = createSelectField('Measurement', 'telemetry-measurement', [
    { value: '', label: 'All measurements' },
  ]);
  const timeRange = createTimeRange((range) => {
    void loadData(range);
  }, '1h');

  const controls = document.createElement('div');
  controls.className = 'controls-grid';
  controls.append(deviceField.wrapper, measurementField.wrapper, timeRange.element);
  controlsCard.body.append(controls);

  const chartHint = document.createElement('p');
  chartHint.className = 'muted';
  chartHint.textContent = 'Select a measurement to display the chart.';
  chart = createLineChart();
  chartCard.body.append(chartHint, chart.element);

  const summary = document.createElement('p');
  summary.className = 'muted';
  const tableHost = document.createElement('div');
  dataCard.body.append(summary, tableHost);

  const columns: Column<TelemetryItem>[] = [
    { header: 'Timestamp', render: (row) => formatTimestamp(row.timestamp) },
    { header: 'Device', render: (row) => row.device_id },
    { header: 'Measurement', render: (row) => row.measurement_name },
    { header: 'Value', render: (row) => formatValue(row.value), className: 'num' },
    { header: 'Received at', render: (row) => formatTimestamp(row.received_at) },
  ];

  const renderTable = () => {
    const displayRows = [...rows].reverse().slice(0, MAX_TABLE_ROWS);
    summary.textContent = `Showing ${displayRows.length} of ${rows.length} rows in this range (newest first).`;
    tableHost.replaceChildren(
      createTable(columns, displayRows, 'No telemetry matches these filters'),
    );
  };

  const renderChart = () => {
    if (!chart) return;
    const measurement = measurementField.select.value;
    if (!measurement) {
      chart.element.hidden = true;
      chartHint.hidden = false;
      return;
    }
    chart.element.hidden = false;
    chartHint.hidden = true;
    chart.setData(rows.map((row) => ({ timestamp: row.timestamp, value: row.value })));
  };

  const loadData = async (range: TimeRangeValue) => {
    currentRange = range;
    const deviceId = deviceField.select.value;
    const measurement = measurementField.select.value;
    try {
      const response = await listTelemetry(
        {
          device_id: deviceId || undefined,
          measurement: measurement || undefined,
          from: range.from.toISOString(),
          to: range.to.toISOString(),
          order: 'asc',
          limit: 5000,
        },
        abortController.signal,
      );
      if (disposed) return;
      rows = response.items;
      renderTable();
      renderChart();
    } catch (err) {
      if (!disposed) showNotice('error', errorMessage(err));
    }
  };

  const populateMeasurements = (names: string[], preferred?: string) => {
    const current = preferred ?? measurementField.select.value;
    measurementField.select.replaceChildren();
    const all = document.createElement('option');
    all.value = '';
    all.textContent = 'All measurements';
    measurementField.select.append(all);
    for (const name of names) {
      const option = document.createElement('option');
      option.value = name;
      option.textContent = name;
      measurementField.select.append(option);
    }
    measurementField.select.value = names.includes(current) ? current : '';
  };

  const loadMeasurements = async (reload = true) => {
    const deviceId = deviceField.select.value;
    try {
      const response = await listTelemetry(
        { device_id: deviceId || undefined, order: 'desc', limit: 2000 },
        abortController.signal,
      );
      if (disposed) return;
      const names = [...new Set(response.items.map((item) => item.measurement_name))].sort();
      populateMeasurements(names);
      if (reload) await loadData(timeRange.getRange());
    } catch (err) {
      if (!disposed) showNotice('error', errorMessage(err));
    }
  };

  deviceField.select.addEventListener('change', () => {
    void loadMeasurements();
  });
  measurementField.select.addEventListener('change', () => {
    void loadData(timeRange.getRange());
  });

  const deviceUnsubscribe = subscribeDevices((devices) => {
    const current = deviceField.select.value;
    deviceField.select.replaceChildren();
    const all = document.createElement('option');
    all.value = '';
    all.textContent = 'All devices';
    deviceField.select.append(all);
    for (const device of devices) {
      const option = document.createElement('option');
      option.value = device.device_id;
      option.textContent = `${device.name} (${device.device_id})`;
      deviceField.select.append(option);
    }
    const stillExists = devices.some((device) => device.device_id === current);
    deviceField.select.value = stillExists ? current : '';
    if (current && !stillExists && !disposed) {
      void loadMeasurements();
    }
  });

  unsubs.push(deviceUnsubscribe);
  unsubs.push(
    events.on('telemetry', (item) => {
      const deviceId = deviceField.select.value;
      const measurement = measurementField.select.value;
      if (deviceId && item.device_id !== deviceId) return;
      if (measurement && item.measurement_name !== measurement) return;
      const ts = new Date(item.timestamp).getTime();
      const nearNow = Math.abs(Date.now() - currentRange.to.getTime()) < 5 * 60 * 1000;
      if (ts < currentRange.from.getTime()) return;
      if (ts > currentRange.to.getTime()) {
        if (!nearNow) return;
        currentRange = { from: currentRange.from, to: new Date(ts) };
      }
      rows = [...rows, item];
      renderTable();
      renderChart();
    }),
  );
  unsubs.push(
    events.on('resync', () => {
      void loadData(currentRange);
    }),
  );

  try {
    await refreshDevices();
  } catch (err) {
    if (!disposed) showNotice('error', errorMessage(err));
  }
  if (!disposed) await loadMeasurements();

  return () => {
    disposed = true;
    abortController.abort();
    chart?.destroy();
    for (const unsubscribe of unsubs) unsubscribe();
    page.remove();
  };
}
