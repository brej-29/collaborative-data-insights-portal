import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useRef, useState } from "react";
import { amount, axisLabel, signedAmount } from "../lib/story";
import type { Insights, Move } from "../lib/types";

const HEIGHT = 320;
const PAD = { top: 64, right: 28, bottom: 40, left: 28 };
const DRAW = 1.6; // seconds for the line to draw

/** Smooth path through points with horizontal control handles (never overshoots vertically). */
function smoothPath(pts: [number, number][]): string {
  if (!pts.length) return "";
  let d = `M${pts[0][0]},${pts[0][1]}`;
  for (let i = 1; i < pts.length; i++) {
    const [x0, y0] = pts[i - 1];
    const [x1, y1] = pts[i];
    const h = (x1 - x0) / 2;
    d += ` C${x0 + h},${y0} ${x1 - h},${y1} ${x1},${y1}`;
  }
  return d;
}

function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    if (!ref.current) return;
    const ro = new ResizeObserver(([e]) => setWidth(e.contentRect.width));
    ro.observe(ref.current);
    return () => ro.disconnect();
  }, []);
  return [ref, width] as const;
}

export function TrendChart({ insights, focus, label }: { insights: Insights; focus: Move | null; label: string }) {
  const [ref, width] = useWidth<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const { series, measure, grain, partialLast, peak } = insights;

  const geo = useMemo(() => {
    if (width === 0 || series.length < 2) return null;
    const values = series.map((p) => p.value);
    const min = Math.min(...values);
    const max = Math.max(...values);
    // A filled area must start at zero, or small changes look like crashes.
    const lo = Math.min(0, min);
    const hi = Math.max(0, max) + (Math.max(0, max) - lo || 1) * 0.12;
    const innerW = width - PAD.left - PAD.right;
    const innerH = HEIGHT - PAD.top - PAD.bottom;
    const x = (i: number) => PAD.left + (innerW * i) / (series.length - 1);
    const y = (v: number) => PAD.top + innerH * (1 - (v - lo) / (hi - lo));
    const pts = series.map((p, i) => [x(i), y(p.value)] as [number, number]);
    const full = partialLast ? pts.slice(0, -1) : pts;
    const line = smoothPath(full);
    const tail = partialLast ? smoothPath(pts.slice(-2)) : "";
    const baseY = HEIGHT - PAD.bottom;
    const area = `${smoothPath(pts)} L${pts[pts.length - 1][0]},${baseY} L${pts[0][0]},${baseY} Z`;
    const grid = [0, 0.5, 1].map((t) => PAD.top + innerH * t);
    const every = Math.max(1, Math.ceil(series.length / Math.max(2, Math.floor(innerW / 64))));
    return { pts, line, tail, area, grid, baseY, every, step: innerW / (series.length - 1) };
  }, [width, series, partialLast]);

  const fi = focus?.index ?? null;
  const peakIndex = peak ? series.findIndex((p) => p.period === peak.period) : -1;
  const labelled = new Set([0, series.length - 1, ...(fi !== null ? [fi] : []), ...(peakIndex >= 0 ? [peakIndex] : [])]);
  const delayAt = (i: number) => 0.3 + (DRAW * i) / Math.max(1, series.length - 1);

  const onMove = (e: React.PointerEvent<SVGSVGElement>) => {
    if (!geo) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const i = Math.round((e.clientX - rect.left - PAD.left) / geo.step);
    setHover(Math.min(series.length - 1, Math.max(0, i)));
  };

  return (
    <div ref={ref} className="trend">
      {geo && (
        <svg
          width={width}
          height={HEIGHT}
          role="img"
          aria-label={label}
          onPointerMove={onMove}
          onPointerLeave={() => setHover(null)}
        >
          <defs>
            <linearGradient id="trend-area" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="var(--acc)" stopOpacity="var(--area-top)" />
              <stop offset="1" stopColor="var(--acc)" stopOpacity="0" />
            </linearGradient>
          </defs>
          {geo.grid.map((gy) => (
            <line key={gy} x1={PAD.left} x2={width - PAD.right} y1={gy} y2={gy} stroke="var(--line)" />
          ))}
          {fi !== null && (
            <motion.rect
              x={geo.pts[fi][0] - geo.step * 0.32}
              y={PAD.top - 24}
              width={geo.step * 0.64}
              height={geo.baseY - PAD.top + 24}
              rx={12}
              fill="var(--hot)"
              initial={{ opacity: 0 }}
              animate={{ opacity: 0.08 }}
              transition={{ delay: delayAt(fi), duration: 0.6 }}
            />
          )}
          <motion.path
            d={geo.area}
            fill="url(#trend-area)"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ delay: DRAW * 0.7, duration: 1 }}
          />
          <motion.path
            d={geo.line}
            fill="none"
            stroke="var(--acc)"
            strokeWidth={3}
            strokeLinecap="round"
            className="trend__line"
            initial={{ pathLength: 0 }}
            animate={{ pathLength: 1 }}
            transition={{ delay: 0.3, duration: DRAW, ease: [0.6, 0, 0.2, 1] }}
          />
          {geo.tail && (
            <motion.path
              d={geo.tail}
              fill="none"
              stroke="var(--acc)"
              strokeWidth={2.5}
              strokeDasharray="4 6"
              initial={{ opacity: 0 }}
              animate={{ opacity: 0.7 }}
              transition={{ delay: 0.3 + DRAW }}
            />
          )}
          {geo.pts.map(([px, py], i) =>
            i === fi ? null : (
              <motion.circle
                key={i}
                cx={px}
                cy={py}
                r={i === series.length - 1 ? 5 : 3.5}
                fill={i === series.length - 1 ? "var(--acc)" : "var(--tile)"}
                stroke="var(--acc)"
                strokeWidth={2}
                initial={{ scale: 0 }}
                animate={{ scale: 1 }}
                transition={{ delay: delayAt(i), type: "spring", stiffness: 500, damping: 18 }}
              />
            ),
          )}
          {fi !== null && (
            <g>
              <motion.line
                x1={geo.pts[fi][0]}
                x2={geo.pts[fi][0]}
                y1={PAD.top - 8}
                y2={geo.pts[fi][1] - 12}
                stroke="var(--hot)"
                strokeWidth={1.3}
                strokeDasharray="3 4"
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                transition={{ delay: delayAt(fi) + 0.3 }}
              />
              <motion.g initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ delay: delayAt(fi) + 0.2 }}>
                <motion.circle
                  cx={geo.pts[fi][0]}
                  cy={geo.pts[fi][1]}
                  r={7}
                  fill="var(--hot)"
                  animate={{ scale: [1, 3.4], opacity: [0.55, 0] }}
                  transition={{ duration: 2.2, repeat: Infinity, repeatDelay: 0.4, ease: "easeOut" }}
                  style={{ transformBox: "fill-box", transformOrigin: "center" }}
                />
              </motion.g>
              <motion.circle
                cx={geo.pts[fi][0]}
                cy={geo.pts[fi][1]}
                r={7}
                fill="var(--tile)"
                stroke="var(--hot)"
                strokeWidth={3}
                initial={{ scale: 0 }}
                animate={{ scale: 1 }}
                transition={{ delay: delayAt(fi), type: "spring", stiffness: 420, damping: 12 }}
              />
            </g>
          )}
          {series.map((p, i) => {
            const [px, py] = geo.pts[i];
            const isFocus = i === fi;
            const showAxis = i % geo.every === 0 || i === series.length - 1 || isFocus;
            return (
              <g key={p.period}>
                {showAxis && (
                  <text x={px} y={HEIGHT - 12} textAnchor="middle" className={isFocus ? "trend__axis trend__axis--hot" : "trend__axis"}>
                    {axisLabel(p.period, grain).toUpperCase()}
                  </text>
                )}
                {labelled.has(i) && (
                  <motion.text
                    x={px}
                    y={isFocus ? py + 30 : py - 16}
                    textAnchor={i === 0 ? "start" : i === series.length - 1 ? "end" : "middle"}
                    className={isFocus ? "trend__value trend__value--hot" : "trend__value"}
                    initial={{ opacity: 0, y: 6 }}
                    animate={{ opacity: 1, y: 0 }}
                    transition={{ delay: delayAt(i) + 0.15 }}
                  >
                    {amount(p.value, measure)}
                  </motion.text>
                )}
              </g>
            );
          })}
          {hover !== null && (
            <g pointerEvents="none">
              <line x1={geo.pts[hover][0]} x2={geo.pts[hover][0]} y1={PAD.top - 8} y2={geo.baseY} stroke="var(--mut)" strokeOpacity={0.35} />
              <circle cx={geo.pts[hover][0]} cy={geo.pts[hover][1]} r={6} fill="var(--acc)" />
            </g>
          )}
        </svg>
      )}
      <AnimatePresence>
        {geo && hover !== null && (
          <motion.div
            className="trend__tip"
            initial={{ opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0 }}
            style={{ left: Math.min(Math.max(geo.pts[hover][0], 70), width - 70), top: geo.pts[hover][1] - 58 }}
          >
            <b>{amount(series[hover].value, measure)}</b> {axisLabel(series[hover].period, grain)}
          </motion.div>
        )}
      </AnimatePresence>
      {geo && fi !== null && focus && (
        <motion.div
          className="trend__pill"
          initial={{ opacity: 0, y: 10, scale: 0.96 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          transition={{ delay: DRAW + 0.6, type: "spring", stiffness: 260, damping: 20 }}
          style={{ left: Math.min(Math.max(geo.pts[fi][0], 120), width - 120), top: PAD.top - 48 }}
        >
          <span className="trend__pill-dot" />
          {focus.driver
            ? `${focus.driver.category} ${signedAmount(focus.driver.change, measure)}`
            : `${signedAmount(focus.change, measure)} on the ${grain} before`}
        </motion.div>
      )}
    </div>
  );
}
