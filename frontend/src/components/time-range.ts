export interface TimeRangeValue {
  from: Date;
  to: Date;
}

export interface TimeRangeHandle {
  element: HTMLElement;
  getRange: () => TimeRangeValue;
  setEnabled: (enabled: boolean) => void;
}

const PRESETS: { value: string; label: string; minutes: number }[] = [
  { value: '15m', label: 'Last 15 minutes', minutes: 15 },
  { value: '1h', label: 'Last 1 hour', minutes: 60 },
  { value: '6h', label: 'Last 6 hours', minutes: 360 },
  { value: '24h', label: 'Last 24 hours', minutes: 1440 },
];
const CUSTOM = 'custom';

function toLocalInputValue(date: Date): string {
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(
    date.getHours(),
  )}:${pad(date.getMinutes())}`;
}

export function createTimeRange(
  onChange: (range: TimeRangeValue) => void,
  initialPreset = '1h',
): TimeRangeHandle {
  const wrapper = document.createElement('div');
  wrapper.className = 'time-range';

  const presetLabel = document.createElement('label');
  presetLabel.className = 'field-label';
  presetLabel.htmlFor = 'time-range-preset';
  presetLabel.textContent = 'Time range';

  const select = document.createElement('select');
  select.className = 'input input-inline';
  select.id = 'time-range-preset';
  for (const preset of PRESETS) {
    const option = document.createElement('option');
    option.value = preset.value;
    option.textContent = preset.label;
    select.append(option);
  }
  const customOption = document.createElement('option');
  customOption.value = CUSTOM;
  customOption.textContent = 'Custom range';
  select.append(customOption);
  select.value = initialPreset;

  const customRow = document.createElement('div');
  customRow.className = 'time-range-custom';
  customRow.hidden = true;

  const fromInput = document.createElement('input');
  fromInput.type = 'datetime-local';
  fromInput.className = 'input';
  fromInput.id = 'time-range-from';
  fromInput.setAttribute('aria-label', 'From time');

  const toInput = document.createElement('input');
  toInput.type = 'datetime-local';
  toInput.className = 'input';
  toInput.id = 'time-range-to';
  toInput.setAttribute('aria-label', 'To time');

  const now = new Date();
  fromInput.value = toLocalInputValue(new Date(now.getTime() - 60 * 60 * 1000));
  toInput.value = toLocalInputValue(now);

  const separator = document.createElement('span');
  separator.textContent = 'to';
  separator.className = 'time-range-separator';
  customRow.append(fromInput, separator, toInput);

  const fields = document.createElement('div');
  fields.className = 'time-range-fields';
  fields.append(presetLabel, select);
  wrapper.append(fields, customRow);

  const currentRange = (): TimeRangeValue => {
    if (select.value === CUSTOM) {
      const from = new Date(fromInput.value);
      const to = new Date(toInput.value);
      if (!Number.isNaN(from.getTime()) && !Number.isNaN(to.getTime()) && from <= to) {
        return { from, to };
      }
      const fallbackTo = new Date();
      return { from: new Date(fallbackTo.getTime() - 60 * 60 * 1000), to: fallbackTo };
    }
    const preset = PRESETS.find((item) => item.value === select.value) ?? PRESETS[1];
    const to = new Date();
    return { from: new Date(to.getTime() - preset.minutes * 60 * 1000), to };
  };

  const emit = () => onChange(currentRange());

  select.addEventListener('change', () => {
    customRow.hidden = select.value !== CUSTOM;
    if (select.value === CUSTOM && fromInput.value && toInput.value) {
      const nowDate = new Date();
      if (!toInput.value) toInput.value = toLocalInputValue(nowDate);
    }
    emit();
  });
  fromInput.addEventListener('change', emit);
  toInput.addEventListener('change', emit);

  return {
    element: wrapper,
    getRange: currentRange,
    setEnabled: (enabled: boolean) => {
      select.disabled = !enabled;
      fromInput.disabled = !enabled;
      toInput.disabled = !enabled;
    },
  };
}
