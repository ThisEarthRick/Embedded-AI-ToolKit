export function createStatusBadge(status: string): HTMLElement {
  const badge = document.createElement('span');
  const normalized = status === 'online' ? 'online' : 'offline';
  badge.className = `badge badge-${normalized}`;
  const dot = document.createElement('span');
  dot.className = 'badge-dot';
  dot.setAttribute('aria-hidden', 'true');
  badge.append(dot, document.createTextNode(normalized === 'online' ? 'Online' : 'Offline'));
  return badge;
}

export function createBooleanBadge(value: boolean, trueLabel: string, falseLabel: string): HTMLElement {
  const badge = document.createElement('span');
  badge.className = `badge ${value ? 'badge-danger' : 'badge-neutral'}`;
  badge.textContent = value ? trueLabel : falseLabel;
  return badge;
}
