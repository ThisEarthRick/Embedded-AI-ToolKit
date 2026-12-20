import { deleteDevice, listDevices, registerDevice } from '../api/devices';
import { errorMessage } from '../api/http';
import { confirmDialog } from '../components/confirm';
import { showCredential } from '../components/credential-banner';
import { createInputField, createSelectField } from '../components/form-field';
import { showNotice } from '../components/notice';
import { createStatusBadge } from '../components/status-badge';
import { createCard, createPageHeader, createTable, type Column } from '../components/table';
import { formatTimestamp } from '../format';
import { events } from '../realtime/events';
import type { Device } from '../types';

export async function mount(container: HTMLElement): Promise<() => void> {
  let disposed = false;
  let devices: Device[] = [];
  const abortController = new AbortController();
  const unsubs: (() => void)[] = [];

  const page = document.createElement('section');
  page.className = 'page';
  page.append(
    createPageHeader('Devices', 'Register devices, inspect connection state, and remove devices.'),
  );

  const registerCard = createCard('Register a device');
  const form = document.createElement('form');
  form.className = 'form-grid';
  form.noValidate = true;

  const deviceIdField = createInputField({
    label: 'Device ID',
    name: 'device_id',
    placeholder: 'sim-001',
    required: true,
    help: 'Letters, digits, - and _ (max 64 characters). Cannot be eai-backend.',
  });
  const nameField = createInputField({
    label: 'Name',
    name: 'name',
    placeholder: 'Simulator 001',
    required: true,
  });
  const typeField = createSelectField(
    'Device type',
    'device_type',
    [
      { value: 'simulator', label: 'Simulator' },
      { value: 'microcontroller', label: 'Microcontroller' },
      { value: 'linux', label: 'Linux' },
    ],
    'simulator',
  );
  const platformField = createInputField({
    label: 'Platform',
    name: 'platform',
    placeholder: 'python-3.12',
    required: true,
  });
  const firmwareField = createInputField({
    label: 'Firmware version',
    name: 'firmware_version',
    placeholder: '0.1.0',
    help: 'Optional.',
  });

  const formActions = document.createElement('div');
  formActions.className = 'form-actions form-grid-full';
  const submitButton = document.createElement('button');
  submitButton.type = 'submit';
  submitButton.className = 'button button-primary';
  submitButton.textContent = 'Register device';
  formActions.append(submitButton);

  const formError = document.createElement('p');
  formError.className = 'form-error form-grid-full';
  formError.hidden = true;

  form.append(
    deviceIdField.wrapper,
    nameField.wrapper,
    typeField.wrapper,
    platformField.wrapper,
    firmwareField.wrapper,
    formActions,
    formError,
  );
  registerCard.body.append(form);
  page.append(registerCard.card);

  const listCard = createCard('Registered devices');
  const tableBody = document.createElement('div');
  const loading = document.createElement('p');
  loading.className = 'muted';
  loading.textContent = 'Loading devices…';
  tableBody.append(loading);
  listCard.body.append(tableBody);
  page.append(listCard.card);

  container.append(page);

  const handleDelete = async (device: Device) => {
    const confirmed = await confirmDialog(
      `Delete device "${device.name}" (${device.device_id})? Its telemetry and anomaly history will be removed.`,
      { title: 'Delete device', confirmLabel: 'Delete', danger: true },
    );
    if (!confirmed || disposed) return;
    try {
      await deleteDevice(device.device_id);
      devices = devices.filter((item) => item.device_id !== device.device_id);
      renderTable();
      showNotice('success', `Device "${device.device_id}" deleted.`);
    } catch (err) {
      if (!disposed) showNotice('error', errorMessage(err));
    }
  };

  const renderTable = () => {
    const columns: Column<Device>[] = [
      {
        header: 'Device ID',
        render: (row) => {
          const link = document.createElement('a');
          link.href = `#/devices/${encodeURIComponent(row.device_id)}`;
          link.textContent = row.device_id;
          return link;
        },
      },
      { header: 'Name', render: (row) => row.name },
      { header: 'Type', render: (row) => row.device_type },
      { header: 'Platform', render: (row) => row.platform },
      { header: 'Firmware', render: (row) => row.firmware_version ?? '—' },
      { header: 'Status', render: (row) => createStatusBadge(row.status) },
      { header: 'Last seen', render: (row) => formatTimestamp(row.last_seen) },
      {
        header: 'Actions',
        render: (row) => {
          const wrap = document.createElement('div');
          wrap.className = 'row-actions';
          const details = document.createElement('a');
          details.className = 'button button-secondary button-small';
          details.href = `#/devices/${encodeURIComponent(row.device_id)}`;
          details.textContent = 'Details';
          const remove = document.createElement('button');
          remove.type = 'button';
          remove.className = 'button button-danger button-small';
          remove.textContent = 'Delete';
          remove.addEventListener('click', () => {
            void handleDelete(row);
          });
          wrap.append(details, remove);
          return wrap;
        },
      },
    ];
    tableBody.replaceChildren(createTable(columns, devices, 'No devices registered yet'));
  };

  const load = async () => {
    try {
      const response = await listDevices(undefined, abortController.signal);
      if (disposed) return;
      devices = response.items;
      renderTable();
    } catch (err) {
      if (disposed) return;
      if (tableBody.contains(loading)) loading.textContent = 'Failed to load devices.';
      showNotice('error', errorMessage(err));
    }
  };

  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    deviceIdField.setError(null);
    nameField.setError(null);
    platformField.setError(null);
    firmwareField.setError(null);
    formError.hidden = true;

    const deviceId = deviceIdField.input.value.trim();
    const name = nameField.input.value.trim();
    const platform = platformField.input.value.trim();
    const firmware = firmwareField.input.value.trim();

    let valid = true;
    if (!deviceId) {
      deviceIdField.setError('Device ID is required');
      valid = false;
    }
    if (!name) {
      nameField.setError('Name is required');
      valid = false;
    }
    if (!platform) {
      platformField.setError('Platform is required');
      valid = false;
    }
    if (!valid) return;

    submitButton.disabled = true;
    try {
      const response = await registerDevice({
        device_id: deviceId,
        name,
        device_type: typeField.select.value,
        platform,
        firmware_version: firmware || null,
      });
      showCredential(response.device.device_id, response.credential);
      form.reset();
      typeField.select.value = 'simulator';
      await load();
    } catch (err) {
      formError.textContent = errorMessage(err);
      formError.hidden = false;
    } finally {
      submitButton.disabled = false;
    }
  });

  unsubs.push(
    events.on('device_status', (device) => {
      const index = devices.findIndex((item) => item.device_id === device.device_id);
      if (index >= 0) {
        devices = devices.map((item, i) => (i === index ? device : item));
        renderTable();
      } else {
        void load();
      }
    }),
  );
  unsubs.push(
    events.on('device_deleted', (data) => {
      const next = devices.filter((item) => item.device_id !== data.device_id);
      if (next.length !== devices.length) {
        devices = next;
        renderTable();
      }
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
