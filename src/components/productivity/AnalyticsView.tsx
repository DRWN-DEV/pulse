import React from "react";
import { AlertCircle, BarChart3, CheckCircle2, Clock, Workflow } from "lucide-react";
import { usePulse } from "../../store/PulseContext";
import { HyperText, NumberTicker, SpotlightCard } from "../fx";

export const AnalyticsView: React.FC = () => {
  const { analytics, automations, automationStatus } = usePulse();

  if (!analytics) {
    return (
      <div className="h-full flex items-center justify-center text-xs" style={{ color: "var(--text-muted)" }}>
        Computing telemetry...
      </div>
    );
  }

  const maxFocus = Math.max(30, ...analytics.daily_velocity.map((d) => d.focus_mins));
  const maxDone = Math.max(3, ...analytics.daily_velocity.map((d) => d.completed));
  const enabledFlows =
    automationStatus?.enabled_automations ?? automations.filter((a) => a.enabled).length;
  const totalRuns = automations.reduce((acc, a) => acc + (a.run_count || 0), 0);

  const kpis = [
    {
      label: "Completed This Week",
      numValue: analytics.completed_this_week,
      decimals: 0,
      suffix: "",
      value: String(analytics.completed_this_week),
      sub: `${analytics.completed_today} today · ${analytics.completed_this_month} month`,
      color: "#34D399",
      icon: <CheckCircle2 className="w-4 h-4 text-emerald-400" />,
    },
    {
      label: "Focus Hours (7d)",
      numValue: Number((analytics.focus_mins_week / 60).toFixed(1)),
      decimals: 1,
      suffix: "h",
      value: `${(analytics.focus_mins_week / 60).toFixed(1)}h`,
      sub: `${analytics.focus_mins_today} mins logged today`,
      color: "#818CF8",
      icon: <Clock className="w-4 h-4 text-indigo-400" />,
    },
    {
      label: "Active Automations",
      numValue: null as number | null,
      decimals: 0,
      suffix: "",
      value: `${enabledFlows}/${automations.length}`,
      sub: `${totalRuns} total Rust workflow run(s)`,
      color: "#FBBF24",
      icon: <Workflow className="w-4 h-4 text-amber-400" />,
    },
    {
      label: "Overdue Queue",
      numValue: analytics.overdue_count,
      decimals: 0,
      suffix: "",
      value: String(analytics.overdue_count),
      sub: analytics.overdue_count === 0 ? "Completely clear!" : "Review in Today / Rollover",
      color: "#FB7185",
      icon: <AlertCircle className="w-4 h-4 text-rose-400" />,
    },
  ];

  return (
    <div className="h-full overflow-y-auto px-6 py-5 max-w-6xl mx-auto space-y-5">
      <div>
        <h1 className="text-xl font-semibold tracking-tight flex items-center gap-2">
          <BarChart3 className="w-5 h-5" style={{ color: "var(--accent)" }} />
          <HyperText as="span" duration={420}>
            Productivity Analytics
          </HyperText>
        </h1>
        <p className="text-xs mt-0.5" style={{ color: "var(--text-muted)" }}>
          Real-time SQLite WAL rollups across multi-horizon tasks, focus sessions, tags, and automated workflows.
        </p>
      </div>

      {/* KPI Row */}
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3.5">
        {kpis.map((k) => (
          <SpotlightCard
            key={k.label}
            data-gsap-stagger
            spotlightColor={k.color}
            intensity={0.14}
            borderGlow={0.55}
            proximity={64}
            className="rounded-2xl p-4 space-y-1.5"
          >
            <div className="flex items-center justify-between text-xs" style={{ color: "var(--text-muted)" }}>
              <span>{k.label}</span>
              {k.icon}
            </div>
            <div className="text-2xl font-bold font-mono tracking-tight">
              {k.numValue !== null ? (
                <>
                  <NumberTicker value={k.numValue} decimalPlaces={k.decimals} />
                  {k.suffix}
                </>
              ) : (
                k.value
              )}
            </div>
            <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
              {k.sub}
            </div>
          </SpotlightCard>
        ))}
      </div>

      {/* 14-Day Focus & Completion Velocity SVG Chart */}
      <div
        className="rounded-2xl border p-5 space-y-3"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center justify-between">
          <div>
            <h2 className="text-sm font-semibold">14-Day Deep Work &amp; Completion Velocity</h2>
            <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
              Bars show focus minutes logged; emerald line shows completed tasks per day.
            </p>
          </div>
          <div className="flex items-center gap-4 text-[11px]">
            <span className="flex items-center gap-1.5">
              <span className="w-2.5 h-2.5 rounded-sm" style={{ backgroundColor: "var(--accent)" }} />
              Focus Mins
            </span>
            <span className="flex items-center gap-1.5">
              <span className="w-2.5 h-2.5 rounded-full bg-emerald-400" />
              Tasks Done
            </span>
          </div>
        </div>

        <div className="w-full h-52">
          <svg viewBox="0 0 700 185" className="w-full h-full">
            {[0, 0.25, 0.5, 0.75, 1].map((f) => (
              <line
                key={f}
                x1="32"
                x2="688"
                y1={15 + f * 140}
                y2={15 + f * 140}
                stroke="var(--border-subtle)"
                strokeDasharray="3 4"
              />
            ))}

            {analytics.daily_velocity.map((pt, idx) => {
              const x = 44 + idx * 46;
              const barH = Math.max(2, (pt.focus_mins / maxFocus) * 135);
              return (
                <g key={pt.date}>
                  <rect
                    x={x}
                    y={155 - barH}
                    width={24}
                    height={barH}
                    rx={5}
                    fill="var(--accent)"
                    opacity={0.72}
                  >
                    <title>{`${pt.date}: ${pt.focus_mins}m focus, ${pt.completed} completed`}</title>
                  </rect>
                  <text
                    x={x + 12}
                    y={174}
                    textAnchor="middle"
                    fontSize="9.5"
                    fill="var(--text-muted)"
                    fontFamily="JetBrains Mono, monospace"
                  >
                    {pt.date.slice(5)}
                  </text>
                </g>
              );
            })}

            {/* Task Completion Polyline */}
            <polyline
              fill="none"
              stroke="#10B981"
              strokeWidth="2.5"
              strokeLinecap="round"
              strokeLinejoin="round"
              points={analytics.daily_velocity
                .map((pt, idx) => {
                  const x = 56 + idx * 46;
                  const y = 152 - (pt.completed / maxDone) * 125;
                  return `${x},${y}`;
                })
                .join(" ")}
            />
            {analytics.daily_velocity.map((pt, idx) => {
              const x = 56 + idx * 46;
              const y = 152 - (pt.completed / maxDone) * 125;
              return (
                <circle key={`dot-${pt.date}`} cx={x} cy={y} r={3.5} fill="#10B981">
                  <title>{`${pt.date}: ${pt.completed} tasks completed`}</title>
                </circle>
              );
            })}
          </svg>
        </div>
      </div>

      {/* Bottom 2-Col: Horizon Breakdown & Tag Distribution */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <div
          className="rounded-2xl border p-4 space-y-3"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          <h3 className="text-sm font-semibold">Completion by Horizon</h3>
          <div className="space-y-3">
            {analytics.completion_by_horizon.map((h) => {
              const pct = h.total > 0 ? Math.round((h.completed / h.total) * 100) : 0;
              return (
                <div key={h.horizon} className="space-y-1">
                  <div className="flex justify-between text-xs">
                    <span className="capitalize font-medium">{h.horizon}</span>
                    <span className="font-mono text-[11px]" style={{ color: "var(--text-muted)" }}>
                      {h.completed}/{h.total} ({pct}%)
                    </span>
                  </div>
                  <div className="h-2 rounded-full overflow-hidden" style={{ backgroundColor: "var(--bg-hover)" }}>
                    <div
                      className="h-full rounded-full transition-all duration-500"
                      style={{ width: `${pct}%`, backgroundColor: "var(--accent)" }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        <div
          className="rounded-2xl border p-4 space-y-3"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          <h3 className="text-sm font-semibold">Category &amp; Tag Breakdown</h3>
          {analytics.tag_breakdown.length === 0 ? (
            <p className="text-xs" style={{ color: "var(--text-muted)" }}>
              Add #tags to tasks to see category allocation.
            </p>
          ) : (
            <div className="space-y-2.5">
              {analytics.tag_breakdown.map((tb) => {
                const maxTag = Math.max(1, ...analytics.tag_breakdown.map((x) => x.count));
                const widthPct = Math.round((tb.count / maxTag) * 100);
                return (
                  <div key={tb.tag} className="flex items-center gap-3 text-xs">
                    <span className="w-24 truncate font-mono" style={{ color: tb.color }}>
                      #{tb.tag}
                    </span>
                    <div className="flex-1 h-2 rounded-full overflow-hidden" style={{ backgroundColor: "var(--bg-hover)" }}>
                      <div
                        className="h-full rounded-full"
                        style={{ width: `${widthPct}%`, backgroundColor: tb.color }}
                      />
                    </div>
                    <span className="w-7 text-right font-mono text-[11px]" style={{ color: "var(--text-muted)" }}>
                      {tb.count}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
