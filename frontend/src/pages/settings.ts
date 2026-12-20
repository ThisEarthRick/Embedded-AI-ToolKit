import { errorMessage } from '../api/http';
import { listProviders, patchRemoteProvider } from '../api/providers';
import { getSettings, putSettings } from '../api/settings';
import {
  createCheckboxField,
  createInputField,
  createSelectField,
} from '../components/form-field';
import { showNotice } from '../components/notice';
import { createCard, createPageHeader } from '../components/table';
import type { PatchRemoteProvider, Provider, Settings } from '../types';

export async function mount(container: HTMLElement): Promise<() => void> {
  let disposed = false;
  const abortController = new AbortController();

  const page = document.createElement('section');
  page.className = 'page';
  page.append(
    createPageHeader('Settings', 'Configure anomaly detection, offline detection, and inference providers.'),
  );

  const settingsCard = createCard('Detection and platform settings');
  const settingsForm = document.createElement('form');
  settingsForm.className = 'form-grid';
  settingsForm.noValidate = true;

  const thresholdField = createInputField({
    label: 'Anomaly threshold (|z|)',
    name: 'anomaly_threshold',
    type: 'number',
    step: 0.1,
    required: true,
    help: 'Finite number greater than 0 and at most 1000. Default 3.0.',
  });
  const warmupField = createInputField({
    label: 'Warm-up samples',
    name: 'anomaly_warmup_samples',
    type: 'number',
    step: 1,
    required: true,
    help: 'Integer from 1 to 1000. Default 20.',
  });
  const windowField = createInputField({
    label: 'Window size',
    name: 'anomaly_window_size',
    type: 'number',
    step: 1,
    required: true,
    help: 'Integer up to 10000, at least the warm-up size. Default 100.',
  });
  const activeProviderField = createSelectField('Active provider', 'active_provider', [
    { value: 'local', label: 'Local (Rust backend Z-score)' },
    { value: 'remote', label: 'Remote (HTTP endpoint)' },
  ]);
  const offlineTimeoutField = createInputField({
    label: 'Device offline timeout (seconds)',
    name: 'device_offline_timeout_seconds',
    type: 'number',
    step: 1,
    required: true,
    help: 'Integer from 5 to 3600. Default 60.',
  });

  const settingsActions = document.createElement('div');
  settingsActions.className = 'form-actions form-grid-full';
  const settingsSubmit = document.createElement('button');
  settingsSubmit.type = 'submit';
  settingsSubmit.className = 'button button-primary';
  settingsSubmit.textContent = 'Save settings';
  settingsActions.append(settingsSubmit);
  const settingsError = document.createElement('p');
  settingsError.className = 'form-error form-grid-full';
  settingsError.hidden = true;

  settingsForm.append(
    thresholdField.wrapper,
    warmupField.wrapper,
    windowField.wrapper,
    activeProviderField.wrapper,
    offlineTimeoutField.wrapper,
    settingsActions,
    settingsError,
  );
  settingsCard.body.append(settingsForm);
  page.append(settingsCard.card);

  const providerCard = createCard('Remote inference provider');
  const providerStatus = document.createElement('div');
  providerStatus.className = 'provider-status';
  const providerForm = document.createElement('form');
  providerForm.className = 'form-grid';
  providerForm.noValidate = true;

  const endpointField = createInputField({
    label: 'Endpoint URL',
    name: 'endpoint_url',
    placeholder: 'http://mock-inference:8090/infer',
    help: 'http:// or https:// URL, at most 512 characters. Required when enabled.',
  });
  const apiKeyEnvField = createInputField({
    label: 'API key environment variable',
    name: 'api_key_env',
    placeholder: 'REMOTE_INFERENCE_API_KEY',
    help: 'Name of an environment variable read by the backend at call time. The key is never stored.',
  });
  const timeoutField = createInputField({
    label: 'Timeout (ms)',
    name: 'timeout_ms',
    type: 'number',
    step: 100,
    help: 'Integer from 100 to 30000. Default 5000.',
  });
  const enabledField = createCheckboxField(
    'Enabled',
    'remote_enabled',
    false,
    'The endpoint URL must be set before enabling the provider.',
  );

  const providerActions = document.createElement('div');
  providerActions.className = 'form-actions form-grid-full';
  const providerSubmit = document.createElement('button');
  providerSubmit.type = 'submit';
  providerSubmit.className = 'button button-primary';
  providerSubmit.textContent = 'Save provider';
  providerActions.append(providerSubmit);
  const providerError = document.createElement('p');
  providerError.className = 'form-error form-grid-full';
  providerError.hidden = true;

  providerForm.append(
    endpointField.wrapper,
    apiKeyEnvField.wrapper,
    timeoutField.wrapper,
    enabledField.wrapper,
    providerActions,
    providerError,
  );
  providerCard.body.append(providerStatus, providerForm);
  page.append(providerCard.card);
  container.append(page);

  const renderProviderStatus = (provider: Provider) => {
    providerStatus.replaceChildren();
    const state = document.createElement('p');
    state.className = 'muted';
    state.textContent = `Status: ${provider.enabled ? 'enabled' : 'disabled'} · API key ${
      provider.api_key_configured ? 'configured in backend environment' : 'not configured'
    }`;
    providerStatus.append(state);
  };

  const fillSettings = (settings: Settings) => {
    thresholdField.input.value = String(settings.anomaly_threshold);
    warmupField.input.value = String(settings.anomaly_warmup_samples);
    windowField.input.value = String(settings.anomaly_window_size);
    activeProviderField.select.value = settings.active_provider;
    offlineTimeoutField.input.value = String(settings.device_offline_timeout_seconds);
  };

  const fillProvider = (provider: Provider) => {
    endpointField.input.value = provider.endpoint_url ?? '';
    apiKeyEnvField.input.value = provider.api_key_env ?? '';
    timeoutField.input.value = String(provider.timeout_ms ?? 5000);
    enabledField.input.checked = provider.enabled;
  };

  const load = async () => {
    try {
      const [settings, providers] = await Promise.all([
        getSettings(abortController.signal),
        listProviders(abortController.signal),
      ]);
      if (disposed) return;
      fillSettings(settings);
      const remote = providers.items.find((item) => item.name === 'remote');
      if (remote) {
        fillProvider(remote);
        renderProviderStatus(remote);
      }
    } catch (err) {
      if (!disposed) showNotice('error', errorMessage(err));
    }
  };

  settingsForm.addEventListener('submit', async (event) => {
    event.preventDefault();
    settingsError.hidden = true;
    const threshold = Number(thresholdField.input.value);
    const warmup = Number(warmupField.input.value);
    const windowSize = Number(windowField.input.value);
    const offlineTimeout = Number(offlineTimeoutField.input.value);

    if (
      !Number.isFinite(threshold) ||
      !Number.isInteger(warmup) ||
      !Number.isInteger(windowSize) ||
      !Number.isInteger(offlineTimeout)
    ) {
      settingsError.textContent = 'Threshold must be a number and the other fields must be integers.';
      settingsError.hidden = false;
      return;
    }

    settingsSubmit.disabled = true;
    try {
      const saved = await putSettings({
        anomaly_threshold: threshold,
        anomaly_warmup_samples: warmup,
        anomaly_window_size: windowSize,
        active_provider: activeProviderField.select.value as 'local' | 'remote',
        device_offline_timeout_seconds: offlineTimeout,
      });
      fillSettings(saved);
      showNotice('success', 'Settings saved. Changes apply immediately.');
    } catch (err) {
      settingsError.textContent = errorMessage(err);
      settingsError.hidden = false;
    } finally {
      settingsSubmit.disabled = false;
    }
  });

  providerForm.addEventListener('submit', async (event) => {
    event.preventDefault();
    providerError.hidden = true;
    const endpoint = endpointField.input.value.trim();
    const apiKeyEnv = apiKeyEnvField.input.value.trim();
    const timeoutMs = Number(timeoutField.input.value);

    if (!Number.isInteger(timeoutMs)) {
      providerError.textContent = 'Timeout must be an integer number of milliseconds.';
      providerError.hidden = false;
      return;
    }

    const payload: PatchRemoteProvider = {
      endpoint_url: endpoint || null,
      api_key_env: apiKeyEnv || null,
      timeout_ms: timeoutMs,
      enabled: enabledField.input.checked,
    };

    providerSubmit.disabled = true;
    try {
      const updated = await patchRemoteProvider(payload);
      fillProvider(updated);
      renderProviderStatus(updated);
      showNotice('success', 'Remote provider updated.');
    } catch (err) {
      providerError.textContent = errorMessage(err);
      providerError.hidden = false;
    } finally {
      providerSubmit.disabled = false;
    }
  });

  await load();

  return () => {
    disposed = true;
    abortController.abort();
    page.remove();
  };
}
