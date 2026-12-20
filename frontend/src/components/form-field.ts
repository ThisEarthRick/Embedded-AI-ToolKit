export interface InputFieldOptions {
  label: string;
  name: string;
  type?: string;
  value?: string;
  placeholder?: string;
  required?: boolean;
  min?: number;
  max?: number;
  step?: number;
  help?: string;
}

export interface InputFieldHandle {
  wrapper: HTMLElement;
  input: HTMLInputElement;
  setError: (message: string | null) => void;
}

function buildFieldWrapper(name: string, labelText: string, help?: string): {
  wrapper: HTMLElement;
  error: HTMLElement;
} {
  const wrapper = document.createElement('div');
  wrapper.className = 'form-field';
  const label = document.createElement('label');
  label.className = 'field-label';
  label.htmlFor = `field-${name}`;
  label.textContent = labelText;
  wrapper.append(label);
  if (help) {
    const helpEl = document.createElement('p');
    helpEl.className = 'field-help';
    helpEl.textContent = help;
    wrapper.append(helpEl);
  }
  const error = document.createElement('p');
  error.className = 'field-error';
  error.hidden = true;
  wrapper.append(error);
  return { wrapper, error };
}

function setFieldError(errorEl: HTMLElement, message: string | null): void {
  if (message) {
    errorEl.textContent = message;
    errorEl.hidden = false;
  } else {
    errorEl.textContent = '';
    errorEl.hidden = true;
  }
}

export function createInputField(options: InputFieldOptions): InputFieldHandle {
  const { wrapper, error } = buildFieldWrapper(options.name, options.label, options.help);
  const input = document.createElement('input');
  input.className = 'input';
  input.id = `field-${options.name}`;
  input.name = options.name;
  input.type = options.type ?? 'text';
  input.value = options.value ?? '';
  if (options.placeholder) input.placeholder = options.placeholder;
  if (options.required) input.required = true;
  if (options.min !== undefined) input.min = String(options.min);
  if (options.max !== undefined) input.max = String(options.max);
  if (options.step !== undefined) input.step = String(options.step);
  wrapper.insertBefore(input, error);
  return {
    wrapper,
    input,
    setError: (message) => setFieldError(error, message),
  };
}

export interface SelectOption {
  value: string;
  label: string;
}

export interface SelectFieldHandle {
  wrapper: HTMLElement;
  select: HTMLSelectElement;
  setError: (message: string | null) => void;
}

export function createSelectField(
  labelText: string,
  name: string,
  options: SelectOption[],
  value?: string,
  help?: string,
): SelectFieldHandle {
  const { wrapper, error } = buildFieldWrapper(name, labelText, help);
  const select = document.createElement('select');
  select.className = 'input';
  select.id = `field-${name}`;
  select.name = name;
  for (const option of options) {
    const el = document.createElement('option');
    el.value = option.value;
    el.textContent = option.label;
    select.append(el);
  }
  if (value !== undefined) select.value = value;
  wrapper.insertBefore(select, error);
  return {
    wrapper,
    select,
    setError: (message) => setFieldError(error, message),
  };
}

export interface CheckboxFieldHandle {
  wrapper: HTMLElement;
  input: HTMLInputElement;
}

export function createCheckboxField(
  labelText: string,
  name: string,
  checked: boolean,
  help?: string,
): CheckboxFieldHandle {
  const wrapper = document.createElement('div');
  wrapper.className = 'form-field form-field-checkbox';
  const label = document.createElement('label');
  label.className = 'checkbox-label';
  label.htmlFor = `field-${name}`;
  const input = document.createElement('input');
  input.type = 'checkbox';
  input.id = `field-${name}`;
  input.name = name;
  input.checked = checked;
  const text = document.createElement('span');
  text.textContent = labelText;
  label.append(input, text);
  wrapper.append(label);
  if (help) {
    const helpEl = document.createElement('p');
    helpEl.className = 'field-help';
    helpEl.textContent = help;
    wrapper.append(helpEl);
  }
  return { wrapper, input };
}
