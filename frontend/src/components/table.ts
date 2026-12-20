export interface Column<T> {
  header: string;
  render: (row: T) => string | Node;
  className?: string;
}

export function createTable<T>(
  columns: Column<T>[],
  rows: T[],
  emptyText = 'No data yet',
): HTMLElement {
  const wrapper = document.createElement('div');
  wrapper.className = 'table-wrap';
  const table = document.createElement('table');
  table.className = 'data-table';

  const thead = document.createElement('thead');
  const headRow = document.createElement('tr');
  for (const column of columns) {
    const th = document.createElement('th');
    th.scope = 'col';
    th.textContent = column.header;
    if (column.className) th.className = column.className;
    headRow.append(th);
  }
  thead.append(headRow);

  const tbody = document.createElement('tbody');
  if (rows.length === 0) {
    const tr = document.createElement('tr');
    const td = document.createElement('td');
    td.colSpan = Math.max(columns.length, 1);
    td.className = 'empty-cell';
    td.textContent = emptyText;
    tr.append(td);
    tbody.append(tr);
  } else {
    for (const row of rows) {
      const tr = document.createElement('tr');
      for (const column of columns) {
        const td = document.createElement('td');
        if (column.className) td.className = column.className;
        const content = column.render(row);
        if (typeof content === 'string') td.textContent = content;
        else td.append(content);
        tr.append(td);
      }
      tbody.append(tr);
    }
  }

  table.append(thead, tbody);
  wrapper.append(table);
  return wrapper;
}

export function createCard(title: string, className = ''): { card: HTMLElement; body: HTMLElement } {
  const card = document.createElement('section');
  card.className = `card ${className}`.trim();
  const heading = document.createElement('h2');
  heading.className = 'card-title';
  heading.textContent = title;
  const body = document.createElement('div');
  body.className = 'card-body';
  card.append(heading, body);
  return { card, body };
}

export function createPageHeader(title: string, subtitle?: string): HTMLElement {
  const header = document.createElement('header');
  header.className = 'page-header';
  const h1 = document.createElement('h1');
  h1.textContent = title;
  header.append(h1);
  if (subtitle) {
    const p = document.createElement('p');
    p.className = 'page-subtitle';
    p.textContent = subtitle;
    header.append(p);
  }
  return header;
}
