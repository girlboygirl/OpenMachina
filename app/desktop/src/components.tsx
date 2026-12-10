import { useCallback, useEffect, useRef, useState } from "react";
import type { ButtonHTMLAttributes, ReactNode } from "react";
import type { PressureProbe, PressureSettings } from "./types";

export function Card({
  title,
  subtitle,
  actions,
  children,
  className = "",
}: {
  title?: string;
  subtitle?: string;
  actions?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={`card ${className}`}>
      {(title || actions) && (
        <header className="card-header">
          <div>
            {title && <h2>{title}</h2>}
            {subtitle && <p>{subtitle}</p>}
          </div>
          {actions && <div className="card-actions">{actions}</div>}
        </header>
      )}
      {children}
    </section>
  );
}

export function Badge({
  tone = "neutral",
  children,
}: {
  tone?: "neutral" | "good" | "warn" | "bad" | "accent";
  children: ReactNode;
}) {
  return <span className={`badge badge-${tone}`}>{children}</span>;
}

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "primary" | "secondary" | "ghost" | "danger";
  size?: "sm" | "md";
};

export function Button({
  variant = "secondary",
  size = "md",
  className = "",
  children,
  ...rest
}: ButtonProps) {
  return (
    <button
      className={`button button-${variant} button-${size} ${className}`}
      {...rest}
    >
      {children}
    </button>
  );
}

export function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <label className="field">
      <span className="field-label">{label}</span>
      {children}
      {hint && <span className="field-hint">{hint}</span>}
    </label>
  );
}

export function Toggle({
  checked,
  onChange,
  label,
  hint,
}: {
  checked: boolean;
  onChange: (value: boolean) => void;
  label: string;
  hint?: string;
}) {
  return (
    <label className="toggle">
      <span>
        <span className="toggle-label">{label}</span>
        {hint && <span className="field-hint">{hint}</span>}
      </span>
      <input
        type="checkbox"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
      />
      <span className="toggle-track" aria-hidden="true">
        <span className="toggle-thumb" />
      </span>
    </label>
  );
}

/// Mirrors `apply_curve` in mk3-midi so the diagram matches the pad output.
function pressureCurve(normalized: number, curve: number, sCurve: number) {
  const n = Math.max(0, Math.min(1, normalized));
  if (n <= 0) return 0;
  const gamma = 2 ** (curve / 100);
  const shaped = n ** (1 / gamma);
  const smooth = shaped * shaped * (3 - 2 * shaped);
  const amount = sCurve / 100;
  return Math.max(0, Math.min(1, shaped + amount * (smooth - shaped)));
}

function trailSegment(
  p0: { x: number; y: number },
  p1: { x: number; y: number },
  p2: { x: number; y: number },
  p3: { x: number; y: number },
) {
  const cp1x = p1.x + (p2.x - p0.x) / 6;
  const cp1y = p1.y + (p2.y - p0.y) / 6;
  const cp2x = p2.x - (p3.x - p1.x) / 6;
  const cp2y = p2.y - (p3.y - p1.y) / 6;
  return `M ${p1.x} ${p1.y} C ${cp1x} ${cp1y}, ${cp2x} ${cp2y}, ${p2.x} ${p2.y}`;
}

export function PressureDiagram({
  pressure,
  probe,
  compact = false,
}: {
  pressure: PressureSettings;
  probe?: PressureProbe | null;
  compact?: boolean;
}) {
  const width = 360;
  const height = compact ? 126 : 154;
  const left = 34;
  const right = 12;
  const top = 12;
  const bottom = 24;
  const plotWidth = width - left - right;
  const plotHeight = height - top - bottom;
  const curvePoints = Array.from({ length: 65 }, (_, index) => {
    const x = index / 64;
    const y = pressureCurve(x, pressure.curve, pressure.s_curve);
    return `${left + x * plotWidth},${top + (1 - y) * plotHeight}`;
  }).join(" ");
  const raw = probe ? Math.max(0, Math.min(1, probe.raw / 4095)) : null;
  const result = probe ? Math.max(0, Math.min(1, probe.result / 127)) : null;
  const markerX = raw === null ? 0 : left + raw * plotWidth;
  const markerY = result === null ? 0 : top + (1 - result) * plotHeight;
  const [, setFrame] = useState(0);
  const trailRef = useRef<Array<{ x: number; y: number; t: number }>>([]);
  const lastMotionRef = useRef(0);
  const lastFrameRef = useRef(0);
  const rafRef = useRef<number | null>(null);

  const startFrameLoop = useCallback(() => {
    if (rafRef.current !== null) return;
    const tick = () => {
      rafRef.current = null;
      const now = performance.now();
      if (now - lastFrameRef.current >= 1000 / 30) {
        lastFrameRef.current = now;
        trailRef.current = trailRef.current.filter((point) => now - point.t < 2000);
        setFrame((value) => value + 1);
      }
      if (now - lastMotionRef.current < 2000 || trailRef.current.length > 0) {
        rafRef.current = requestAnimationFrame(tick);
      }
    };
    rafRef.current = requestAnimationFrame(tick);
  }, []);

  useEffect(() => {
    if (raw === null || result === null) return;
    const now = performance.now();
    const last = trailRef.current[trailRef.current.length - 1];
    if (last && Math.hypot(last.x - markerX, last.y - markerY) < 0.5) return;
    trailRef.current.push({ x: markerX, y: markerY, t: now });
    if (trailRef.current.length > 96) trailRef.current.shift();
    lastMotionRef.current = now;
    startFrameLoop();
  }, [raw, result, markerX, markerY, startFrameLoop]);

  useEffect(() => {
    return () => {
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
    };
  }, []);

  const now = performance.now();
  const trail = trailRef.current.filter((point) => now - point.t < 2000);
  const trailSegments = trail.slice(0, -1).map((point, index) => {
    const previous = trail[index - 1] ?? point;
    const next = trail[index + 1];
    const after = trail[index + 2] ?? next;
    return {
      d: trailSegment(previous, point, next, after),
      opacity: 0.06 + (index / Math.max(1, trail.length - 1)) * 0.36,
    };
  });

  return (
    <div className={`pressure-diagram ${compact ? "compact" : ""}`}>
      <svg viewBox={`0 0 ${width} ${height}`} role="img" aria-label="MPE pressure response">
        {[0.25, 0.5, 0.75].map((fraction) => (
          <g key={fraction}>
            <line
              x1={left + fraction * plotWidth}
              y1={top}
              x2={left + fraction * plotWidth}
              y2={top + plotHeight}
              className="pressure-grid"
            />
            <line
              x1={left}
              y1={top + fraction * plotHeight}
              x2={left + plotWidth}
              y2={top + fraction * plotHeight}
              className="pressure-grid"
            />
          </g>
        ))}
        <line x1={left} y1={top} x2={left} y2={top + plotHeight} className="pressure-axis" />
        <line
          x1={left}
          y1={top + plotHeight}
          x2={left + plotWidth}
          y2={top + plotHeight}
          className="pressure-axis"
        />
        <polyline points={curvePoints} className="pressure-curve" />
        {trailSegments.map((segment, index) => (
          <path
            key={index}
            d={segment.d}
            className="pressure-trail"
            style={{ opacity: segment.opacity }}
          />
        ))}
        {raw !== null && result !== null && (
          <>
            <line
              x1={markerX}
              y1={top + plotHeight}
              x2={markerX}
              y2={markerY}
              className="pressure-guide"
            />
            <line
              x1={left}
              y1={markerY}
              x2={markerX}
              y2={markerY}
              className="pressure-guide"
            />
            <circle cx={markerX} cy={markerY} r={4} className="pressure-dot" />
          </>
        )}
        <text x={left} y={height - 6} className="pressure-label">
          RAW
        </text>
        <text x={left + plotWidth} y={height - 6} textAnchor="end" className="pressure-label">
          OUT
        </text>
      </svg>
      <div className="pressure-readout">
        <span>
          RAW <strong>{probe ? probe.raw : "—"}</strong>
          {probe ? <small>pad {probe.pad + 1}</small> : null}
        </span>
        <span>
          OUT <strong>{probe ? probe.result : "—"}</strong>
          <small>curve {pressure.curve > 0 ? `+${pressure.curve}` : pressure.curve}</small>
        </span>
      </div>
    </div>
  );
}

export function Meter({
  value,
  tone = "accent",
  label,
  valueLabel,
}: {
  value: number;
  tone?: "accent" | "good" | "warn" | "bad";
  label?: string;
  valueLabel?: string;
}) {
  const percent = Math.round(Math.max(0, Math.min(1, value)) * 100);
  return (
    <div className="meter">
      {(label || valueLabel) && (
        <div className="meter-header">
          <span>{label}</span>
          <span>{valueLabel ?? `${percent}%`}</span>
        </div>
      )}
      <div className="meter-track">
        <div className={`meter-fill meter-${tone}`} style={{ width: `${percent}%` }} />
      </div>
    </div>
  );
}

export function BipolarMeter({
  value,
  label,
}: {
  value: number;
  label: string;
}) {
  const clamped = Math.max(-1, Math.min(1, value));
  const width = Math.abs(clamped) * 50;
  const left = clamped >= 0 ? 50 : 50 - width;
  return (
    <div className="meter">
      <div className="meter-header">
        <span>{label}</span>
        <span>{clamped.toFixed(2)}</span>
      </div>
      <div className="meter-track meter-bipolar">
        <div
          className="meter-bipolar-fill"
          style={{ left: `${left}%`, width: `${width}%` }}
        />
      </div>
    </div>
  );
}

export function Stat({
  label,
  value,
  tone = "neutral",
  detail,
}: {
  label: string;
  value: ReactNode;
  tone?: "neutral" | "good" | "warn" | "bad" | "accent";
  detail?: ReactNode;
}) {
  return (
    <div className="stat">
      <span className="stat-label">{label}</span>
      <span className={`stat-value stat-${tone}`}>{value}</span>
      {detail && <span className="stat-detail">{detail}</span>}
    </div>
  );
}

export type StatusTone = "neutral" | "good" | "warn" | "bad";

export type StatusIcon =
  | "link"
  | "unlink"
  | "alert"
  | "minus"
  | "play"
  | "record";

function toneIcon(tone: StatusTone): StatusIcon {
  switch (tone) {
    case "good":
      return "link";
    case "warn":
      return "alert";
    case "bad":
      return "unlink";
    default:
      return "minus";
  }
}

/// State is carried by the icon; the label stays in the text role colour.
export function StatusMark({
  tone,
  icon,
}: {
  tone: StatusTone;
  icon?: StatusIcon;
}) {
  const shape = icon ?? toneIcon(tone);
  return (
    <span className={`status-mark status-${tone}`} aria-hidden="true">
      <svg
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {shape === "link" && (
          <>
            <path d="M9 17H7A5 5 0 0 1 7 7h2" />
            <path d="M15 7h2a5 5 0 1 1 0 10h-2" />
            <path d="M8 12h8" />
          </>
        )}
        {shape === "unlink" && (
          <>
            <path d="m18.84 12.25 1.72-1.71a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
            <path d="m5.17 11.75-1.71 1.71a5 5 0 0 0 7.07 7.07l1.71-1.71" />
            <path d="M8 2v3M2 8h3M16 19v3M19 16h3" />
          </>
        )}
        {shape === "alert" && (
          <>
            <path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3" />
            <path d="M12 9v4" />
            <path d="M12 17h.01" />
          </>
        )}
        {shape === "minus" && <path d="M5 12h14" />}
        {shape === "play" && (
          <path d="M7 4.5 19.5 12 7 19.5Z" fill="currentColor" stroke="none" />
        )}
        {shape === "record" && (
          <circle cx="12" cy="12" r="5.5" fill="currentColor" stroke="none" />
        )}
      </svg>
    </span>
  );
}

export function StateText({
  tone,
  icon,
  children,
}: {
  tone: StatusTone;
  icon?: StatusIcon;
  children: ReactNode;
}) {
  return (
    <span className="state-text">
      <StatusMark tone={tone} icon={icon} />
      {children}
    </span>
  );
}

export function StatusItem({
  label,
  value,
  detail,
  tone,
}: {
  label: string;
  value: string;
  detail: string;
  tone: StatusTone;
}) {
  return (
    <div className="status-item">
      <StatusMark tone={tone} />
      <div className="status-copy">
        <span className="status-label">{label}</span>
        <span className="status-value">{value}</span>
        <span className="status-detail">{detail}</span>
      </div>
    </div>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <div className="empty">{children}</div>;
}

export function SectionTitle({
  title,
  detail,
}: {
  title: string;
  detail?: string;
}) {
  return (
    <div className="section-title">
      <h3>{title}</h3>
      {detail && <span>{detail}</span>}
    </div>
  );
}
