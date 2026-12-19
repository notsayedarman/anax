/// One labelled metric with a glowing aqua bar.
export function StatusBar({
  label,
  value,
  max = 100,
}: {
  label: string;
  value: number;
  max?: number;
}) {
  const raw = max === 0 ? 0 : Math.round((value / max) * 100);
  const pct = Math.min(100, Math.max(0, raw));
  const now = Math.min(max, Math.max(0, value));
  return (
    <div className="status-bar">
      <div className="status-row">
        <span className="k">{label}</span>
        <span className="v">{pct}%</span>
      </div>
      <div
        className="bar"
        role="progressbar"
        aria-label={label}
        aria-valuenow={now}
        aria-valuemin={0}
        aria-valuemax={max}
      >
        <i style={{ width: `${pct}%` }} />
      </div>
    </div>
  );
}
