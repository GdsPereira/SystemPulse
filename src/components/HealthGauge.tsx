interface HealthGaugeProps {
  score: number | null;
  gradeLabel: string;
  scanning: boolean;
}

export function HealthGauge({ score, gradeLabel, scanning }: HealthGaugeProps) {
  const displayScore = score ?? 0;
  const radius = 58;
  const circumference = 2 * Math.PI * radius;
  const dashOffset = circumference - (displayScore / 100) * circumference;
  const color =
    score === null ? "#42566e" : score >= 85 ? "#44c89a" : score >= 65 ? "#e7b65e" : "#e5767e";

  return (
    <div
      role="img"
      className={`health-gauge ${scanning ? "health-gauge-scanning" : ""}`}
      aria-label={
        score === null
          ? "Saúde do sistema não analisada"
          : `Saúde do sistema: ${score} de 100, ${gradeLabel}`
      }
    >
      <svg viewBox="0 0 140 140" role="img" aria-hidden="true">
        <circle cx="70" cy="70" r={radius} className="gauge-track" />
        <circle
          cx="70"
          cy="70"
          r={radius}
          className="gauge-value"
          style={{ stroke: color, strokeDasharray: circumference, strokeDashoffset: dashOffset }}
        />
      </svg>
      <div className="gauge-copy">
        {scanning ? (
          <>
            <span className="gauge-number gauge-number-small">…</span>
            <span className="gauge-caption">Analisando</span>
          </>
        ) : score === null ? (
          <>
            <span className="gauge-number gauge-number-empty">—</span>
            <span className="gauge-caption">Não analisado</span>
          </>
        ) : (
          <>
            <span className="gauge-number">{score}</span>
            <span className="gauge-caption">{gradeLabel}</span>
          </>
        )}
      </div>
    </div>
  );
}
