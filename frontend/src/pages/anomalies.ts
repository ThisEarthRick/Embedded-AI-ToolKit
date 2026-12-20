import { listAnomalies } from '../api/anomalies';
import { errorMessage } from '../api/http';
import { runInference } from '../api/inference';
import {
  createCheckboxField,
  createInputField,
  createSelectField,
} from '../components/form-field';
import { showNotice } from '../components/notice';
import { createBooleanBadge } from '../components/status-badge';
import { createCard, createPageHeader, createTable, type Column } from '../components/table';
import { formatScore, formatTimestamp, formatValue, locationLabel } from '../format';
import { events } from '../realtime/events';
import { refreshDevices, subscribeDevices } from '../state/devices';
import type { AnomalyItem } from '../types';

export async function mount(container: HTMLElement): Promise<() => void> {
  let disposed = false;
  let rows: AnomalyItem[] = [];
  const abortController = new AbortController();
  const unsubs: (() => void)[] = [];

  const page = document.createElement('section');
  page.className = 'page';
  page.append(
    createPageHeader(
      'AI / Anomaly Detection',
      'Inspect inference results from edge, local, and remote providers and test manual inference.',
    ),
  );

  const inferenceCard = createCard('Manual inference test');
  const inferenceForm = document.createElement('form');
  inferenceForm.className = 'form-grid';
  inferenceForm.noValidate = true;

  const infDeviceField = createSelectField('Device', 'inference-device', []);
  const infMeasurementField = createInputField({
    label: 'Measurement',
    name: 'inference-measurement',
    value: 'temperature',
    required: true,
  });
  const infValueField = createInputField({
    label: 'Value',
    name: 'inference-value',
    type: 'number',
    value: '50',
    step: 0.01,
    required: true,
  });
  const infLocationField = createSelectField(
    'Location',
    'inference-location',
    [
      { value: '', label: 'Default (active provider)' },
      { value: 'local', label: 'Local' },
      { value: 'remote', label: 'Remote' },
    ],
    '',
    'Edge inference runs only on a device.',
  );
  const infActions = document.createElement('div');
  infActions.className = 'form-actions form-grid-full';
  const infSubmit = document.createElement('button');
  infSubmit.type = 'submit';
  infSubmit.className = 'button button-primary';
  infSubmit.textContent = 'Run inference';
  infActions.append(infSubmit);
  const infError = document.createElement('p');
  infError.className = 'form-error form-grid-full';
  infError.hidden = true;
  inferenceForm.append(
    infDeviceField.wrapper,
    infMeasurementField.wrapper,
    infValueField.wrapper,
    infLocationField.wrapper,
    infActions,
    infError,
  );
  inferenceCard.body.append(inferenceForm);
  page.append(inferenceCard.card);

  const filtersCard = createCard('Filters');
  const filtersRow = document.createElement('div');
  filtersRow.className = 'controls-grid';
  const filterDeviceField = createSelectField('Device', 'filter-device', [
    { value: '', label: 'All devices' },
  ]);
  const filterLocationField = createSelectField('Location', 'filter-location', [
    { value: '', label: 'All locations' },
    { value: 'edge', label: 'Edge' },
    { value: 'local', label: 'Local' },
    { value: 'remote', label: 'Remote' },
  ]);
  const onlyAnomaliesField = createCheckboxField(
    'Anomalies only',
    'filter-only-anomalies',
    false,
  );
  filtersRow.append(
    filterDeviceField.wrapper,
    filterLocationField.wrapper,
    onlyAnomaliesField.wrapper,
  );
  filtersCard.body.append(filtersRow);
  page.append(filtersCard.card);

  const tableCard = createCard('Inference results');
  const tableHost = document.createElement('div');
  tableCard.body.append(tableHost);
  page.append(tableCard.card);
  container.append(page);

  const columns: Column<AnomalyItem>[] = [
    { header: 'Time', render: (row) => formatTimestamp(row.timestamp) },
    { header: 'Device', render: (row) => row.device_id },
    { header: 'Measurement', render: (row) => row.measurement_name },
    { header: 'Input value', render: (row) => formatValue(row.input_value), className: 'num' },
    { header: 'Score', render: (row) => formatScore(row.score), className: 'num' },
    {
      header: 'Status',
      render: (row) => createBooleanBadge(row.is_anomaly, 'Anomaly', 'Normal'),
    },
    { header: 'Location', render: (row) => locationLabel(row.inference_location) },
  ];

  const renderTable = () => {
    tableHost.replaceChildren(
      createTable(columns, rows, 'No inference results match these filters'),
    );
  };

  const matchesFilters = (item: AnomalyItem): boolean => {
    const device = filterDeviceField.select.value;
    const location = filterLocationField.select.value;
    if (device && item.device_id !== device) return false;
    if (location && item.inference_location !== location) return false;
    if (onlyAnomaliesField.input.checked && !item.is_anomaly) return false;
    return true;
  };

  const load = async () => {
    const device = filterDeviceField.select.value;
    const location = filterLocationField.select.value;
    const onlyAnomalies = onlyAnomaliesField.input.checked;
    try {
      const response = await listAnomalies(
        {
          device_id: device || undefined,
          location: (location || undefined) as 'edge' | 'local' | 'remote' | undefined,
          is_anomaly: onlyAnomalies ? true : undefined,
          limit: 100,
        },
        abortController.signal,
      );
      if (disposed) return;
      rows = response.items;
      renderTable();
    } catch (err) {
      if (!disposed) showNotice('error', errorMessage(err));
    }
  };

  filterDeviceField.select.addEventListener('change', () => {
    void load();
  });
  filterLocationField.select.addEventListener('change', () => {
    void load();
  });
  onlyAnomaliesField.input.addEventListener('change', () => {
    void load();
  });

  inferenceForm.addEventListener('submit', async (event) => {
    event.preventDefault();
    infError.hidden = true;
    const deviceId = infDeviceField.select.value;
    const measurement = infMeasurementField.input.value.trim();
    const value = Number(infValueField.input.value);
    const locationRaw = infLocationField.select.value;

    if (!deviceId) {
      infError.textContent = 'Register and select a device first.';
      infError.hidden = false;
      return;
    }
    if (!measurement) {
      infError.textContent = 'Measurement name is required.';
      infError.hidden = false;
      return;
    }
    if (!Number.isFinite(value)) {
      infError.textContent = 'Value must be a finite number.';
      infError.hidden = false;
      return;
    }

    infSubmit.disabled = true;
    try {
      const result = await runInference({
        device_id: deviceId,
        measurement_name: measurement,
        value,
        location: locationRaw ? (locationRaw as 'local' | 'remote') : undefined,
      });
      const verdict = result.is_anomaly ? 'ANOMALY' : 'normal';
      showNotice(
        'success',
        `Inference result: score ${formatScore(result.score)} → ${verdict} (${result.inference_location}).`,
      );
      await load();
    } catch (err) {
      infError.textContent = errorMessage(err);
      infError.hidden = false;
    } finally {
      infSubmit.disabled = false;
    }
  });

  subscribeDevices((devices) => {
    const infCurrent = infDeviceField.select.value;
    infDeviceField.select.replaceChildren();
    for (const device of devices) {
      const option = document.createElement('option');
      option.value = device.device_id;
      option.textContent = `${device.name} (${device.device_id})`;
      infDeviceField.select.append(option);
    }
    if (devices.some((device) => device.device_id === infCurrent)) {
      infDeviceField.select.value = infCurrent;
    } else {
      infDeviceField.select.value = devices[0]?.device_id ?? '';
    }

    const filterCurrent = filterDeviceField.select.value;
    filterDeviceField.select.replaceChildren();
    const all = document.createElement('option');
    all.value = '';
    all.textContent = 'All devices';
    filterDeviceField.select.append(all);
    for (const device of devices) {
      const option = document.createElement('option');
      option.value = device.device_id;
      option.textContent = `${device.name} (${device.device_id})`;
      filterDeviceField.select.append(option);
    }
    filterDeviceField.select.value = devices.some((d) => d.device_id === filterCurrent)
      ? filterCurrent
      : '';
  });

  unsubs.push(
    events.on('anomaly', (item) => {
      if (!matchesFilters(item)) return;
      rows = [item, ...rows].slice(0, 100);
      renderTable();
    }),
  );
  unsubs.push(
    events.on('resync', () => {
      void load();
    }),
  );

  try {
    await refreshDevices();
  } catch (err) {
    if (!disposed) showNotice('error', errorMessage(err));
  }
  if (!disposed) await load();

  return () => {
    disposed = true;
    abortController.abort();
    for (const unsubscribe of unsubs) unsubscribe();
    page.remove();
  };
}
