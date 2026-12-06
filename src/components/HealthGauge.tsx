import { Play, RefreshCw } from "lucide-react";

interface HealthGaugeProps {
  score: number | null;
  gradeLabel: string;
  scanning: boolean;
  onScan: () => void;
}

export function HealthGauge({ score, gradeLabel, scanning, onScan }: HealthGaugeProps) {
  const displayScore = score ?? 100;
  const radius = 74;
  const circumference = 2 * Math.PI * radius;
  const dashOffset = circumference - (displayScore / 100) * circumference;

  const strokeColor =
    displayScore >= 90 ? "#10b981" : displayScore >= 70 ? "#f59e0b" : "#f43f5e";

  return (
    <div className="scan-circle-wrap">
      <svg
        width="170"
        height="170"
        viewBox="0 0 170 170"
        style={{ position: "absolute", inset: 0, transform: "rotate(-90deg)" }}
      >
        <circle
          cx="85"
          cy="85"
          r={radius}
          fill="none"
          stroke="#1e293b"
          strokeWidth="8"
        />
        <circle
          cx="85"
          cy="85"
          r={radius}
          fill="none"
          stroke={strokeColor}
          strokeWidth="8"
          strokeLinecap="round"
          strokeDasharray={circumference}
          strokeDashoffset={dashOffset}
          style={{ transition: "stroke-dashoffset 0.55s ease, stroke 0.3s ease" }}
        />
      </svg>
      <button className="scan-circle-btn" onClick={onScan} disabled={scanning}>
        {scanning ? (
          <>
            <RefreshCw size={22} className="spin" />
            <span style={{ fontSize: 12 }}>ANALISANDO</span>
          </>
        ) : score === null ? (
          <>
            <Play size={22} />
            <span>SCAN</span>
          </>
        ) : (
          <>
            <span style={{ fontSize: 30, lineHeight: 1 }}>{score}</span>
            <span style={{ fontSize: 10.5, opacity: 0.85 }}>{gradeLabel}</span>
          </>
        )}
      </button>
    </div>
  );
}
