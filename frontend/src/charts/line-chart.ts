import { formatScore, formatShortTime } from '../format';

export interface ChartPoint {
  timestamp: string;
  value: number;
}

export interface LineChartOptions {
  color?: string;
  height?: number;
  unit?: string;
}

export interface LineChartHandle {
  element: HTMLElement;
  setData: (points: ChartPoint[]) => void;
  destroy: () => void;
}

interface RenderedPoint {
  px: number;
  py: number;
  timestamp: string;
  value: number;
}

const MAX_RENDER_POINTS = 2000;

export function createLineChart(options: LineChartOptions = {}): LineChartHandle {
  const color = options.color ?? '#2563eb';
  const height = options.height ?? 260;

  const wrapper = document.createElement('div');
  wrapper.className = 'chart-wrapper';

  const canvas = document.createElement('canvas');
  canvas.className = 'chart-canvas';
  canvas.style.height = `${height}px`;
  wrapper.append(canvas);

  const tooltip = document.createElement('div');
  tooltip.className = 'chart-tooltip';
  tooltip.hidden = true;
  wrapper.append(tooltip);

  let points: ChartPoint[] = [];
  let rendered: RenderedPoint[] = [];
  let hoverIndex = -1;
  let width = 600;
  let heightPx = height;
  let destroyed = false;
  let rafId: number | null = null;

  const draw = () => {
    rafId = null;
    if (destroyed) return;
    width = Math.max(wrapper.clientWidth, 280);
    heightPx = height;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(heightPx * dpr);
    canvas.style.width = `${width}px`;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, heightPx);

    const padding = { top: 16, right: 16, bottom: 30, left: 58 };
    const plotW = Math.max(width - padding.left - padding.right, 10);
    const plotH = Math.max(heightPx - padding.top - padding.bottom, 10);

    ctx.font = '11px system-ui, -apple-system, Segoe UI, sans-serif';
    ctx.fillStyle = '#64748b';
    ctx.textBaseline = 'middle';

    if (points.length === 0) {
      rendered = [];
      ctx.textAlign = 'center';
      ctx.fillText('No data for this range', width / 2, heightPx / 2);
      return;
    }

    const times = points.map((point) => new Date(point.timestamp).getTime());
    const values = points.map((point) => point.value);
    const minTime = Math.min(...times);
    const maxTime = Math.max(...times);
    const rawMin = Math.min(...values);
    const rawMax = Math.max(...values);
    const span = rawMax - rawMin;
    const pad = span === 0 ? Math.max(Math.abs(rawMin) * 0.1, 1) : span * 0.1;
    const minValue = rawMin - pad;
    const maxValue = rawMax + pad;

    const xFor = (time: number) => {
      if (maxTime === minTime) return padding.left + plotW / 2;
      return padding.left + ((time - minTime) / (maxTime - minTime)) * plotW;
    };
    const yFor = (value: number) => {
      if (maxValue === minValue) return padding.top + plotH / 2;
      return padding.top + (1 - (value - minValue) / (maxValue - minValue)) * plotH;
    };

    // Horizontal grid and Y labels.
    const yTicks = 4;
    ctx.textAlign = 'right';
    for (let i = 0; i <= yTicks; i += 1) {
      const value = minValue + ((maxValue - minValue) * i) / yTicks;
      const y = yFor(value);
      ctx.strokeStyle = '#e2e8f0';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(padding.left, y);
      ctx.lineTo(padding.left + plotW, y);
      ctx.stroke();
      ctx.fillText(formatScore(value), padding.left - 8, y);
    }

    // Vertical grid and time labels.
    const xTicks = Math.min(4, Math.max(1, Math.floor(plotW / 110)));
    ctx.textAlign = 'center';
    ctx.textBaseline = 'top';
    for (let i = 0; i <= xTicks; i += 1) {
      const time = minTime + ((maxTime - minTime) * i) / (xTicks || 1);
      const x = maxTime === minTime ? padding.left + plotW / 2 : xFor(time);
      ctx.strokeStyle = '#e2e8f0';
      ctx.beginPath();
      ctx.moveTo(x, padding.top);
      ctx.lineTo(x, padding.top + plotH);
      ctx.stroke();
      ctx.fillText(formatShortTime(new Date(time)), x, padding.top + plotH + 8);
    }

    // Downsample for rendering only; raw points remain available for the tooltip.
    const stride = Math.max(1, Math.ceil(points.length / MAX_RENDER_POINTS));
    const sampled: { point: ChartPoint; time: number }[] = [];
    for (let i = 0; i < points.length; i += stride) {
      const point = points[i]!;
      sampled.push({ point, time: times[i]! });
    }
    const last = points[points.length - 1]!;
    if (sampled[sampled.length - 1]?.point !== last) {
      sampled.push({ point: last, time: times[times.length - 1]! });
    }

    rendered = sampled.map(({ point, time }) => ({
      px: xFor(time),
      py: yFor(point.value),
      timestamp: point.timestamp,
      value: point.value,
    }));

    ctx.strokeStyle = color;
    ctx.lineWidth = 2;
    ctx.lineJoin = 'round';
    ctx.lineCap = 'round';
    ctx.beginPath();
    rendered.forEach((item, index) => {
      if (index === 0) ctx.moveTo(item.px, item.py);
      else ctx.lineTo(item.px, item.py);
    });
    ctx.stroke();

    if (rendered.length === 1) {
      const item = rendered[0]!;
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.arc(item.px, item.py, 4, 0, Math.PI * 2);
      ctx.fill();
    }

    if (hoverIndex >= 0 && hoverIndex < rendered.length) {
      const item = rendered[hoverIndex]!;
      ctx.strokeStyle = '#94a3b8';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(item.px, padding.top);
      ctx.lineTo(item.px, padding.top + plotH);
      ctx.stroke();
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.arc(item.px, item.py, 4.5, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = '#ffffff';
      ctx.lineWidth = 2;
      ctx.stroke();
    }
  };

  const scheduleDraw = () => {
    if (rafId !== null || destroyed) return;
    rafId = window.requestAnimationFrame(draw);
  };

  const onMouseMove = (event: MouseEvent) => {
    if (rendered.length === 0) return;
    const rect = canvas.getBoundingClientRect();
    const mouseX = event.clientX - rect.left;
    let nearest = 0;
    let bestDistance = Infinity;
    for (let i = 0; i < rendered.length; i += 1) {
      const distance = Math.abs(rendered[i]!.px - mouseX);
      if (distance < bestDistance) {
        bestDistance = distance;
        nearest = i;
      }
    }
    hoverIndex = nearest;
    const item = rendered[nearest]!;
    tooltip.hidden = false;
    tooltip.textContent = `${new Date(item.timestamp).toLocaleString()} — ${formatScore(item.value)}${
      options.unit ? ` ${options.unit}` : ''
    }`;
    const tooltipWidth = tooltip.offsetWidth;
    const left = Math.min(Math.max(item.px - tooltipWidth / 2, 4), Math.max(width - tooltipWidth - 4, 4));
    tooltip.style.left = `${left}px`;
    tooltip.style.top = `${Math.max(item.py - 40, 4)}px`;
    scheduleDraw();
  };

  const onMouseLeave = () => {
    hoverIndex = -1;
    tooltip.hidden = true;
    scheduleDraw();
  };

  canvas.addEventListener('mousemove', onMouseMove);
  canvas.addEventListener('mouseleave', onMouseLeave);

  const resizeObserver = new ResizeObserver(() => scheduleDraw());
  resizeObserver.observe(wrapper);

  scheduleDraw();

  return {
    element: wrapper,
    setData: (nextPoints: ChartPoint[]) => {
      points = [...nextPoints].sort(
        (a, b) => new Date(a.timestamp).getTime() - new Date(b.timestamp).getTime(),
      );
      hoverIndex = -1;
      tooltip.hidden = true;
      scheduleDraw();
    },
    destroy: () => {
      destroyed = true;
      resizeObserver.disconnect();
      canvas.removeEventListener('mousemove', onMouseMove);
      canvas.removeEventListener('mouseleave', onMouseLeave);
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      wrapper.remove();
    },
  };
}
